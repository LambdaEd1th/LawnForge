//! Read-only content mounted in the archive preview's existing focus scope.
use lawnforge_browser::format_bytes;
use lawnforge_handoff::EntryFile;
use lawnforge_handoff::{AudioFormat, TextEncoding, ToolKind};
use nsh_base::{Editor, EditorApi, EditorContextMenuEvent, EditorSelection, editor};
use nsh_core::{prelude::*, t};

use super::{Viewer, controls};
use crate::{
    open_in_tool::OpenInTool,
    ui::{
        Palette,
        editor::{EditMenu, editor_scrollbars, editor_styles},
        expressive::{self, Edge},
        icons, label, studio, tooltip,
        workspace::document_shadow,
    },
    workspaces::{rton, wem},
};

#[derive(Clone, Copy)]
pub(super) enum Content {
    Text(TextEncoding),
    Hex { failed: bool },
    Audio(AudioFormat),
}

impl Content {
    pub(super) fn detect(source: &EntryFile, named_text: bool) -> Self {
        if (named_text || !source.bytes().is_empty())
            && let Some(encoding) = TextEncoding::detect(source.bytes())
        {
            Self::Text(encoding)
        } else {
            Self::Hex { failed: named_text }
        }
    }

    pub(super) fn icon(self) -> &'static str {
        match self {
            Self::Text(_) => icons::tool(ToolKind::CompiledText),
            Self::Hex { .. } => studio::GRID,
            Self::Audio(_) => icons::tool(ToolKind::Wem),
        }
    }

    pub(super) fn title(self) -> String {
        match self {
            Self::Text(_) => t!("archive.text-preview"),
            Self::Hex { .. } => t!("archive.hex-preview"),
            Self::Audio(_) => t!("archive.audio-preview"),
        }
    }
}

#[derive(Clone)]
pub(super) struct FilePreview {
    pub source: EntryFile,
    pub content: Content,
    pub target: Option<(ToolKind, OpenInTool)>,
}

impl FilePreview {
    pub(super) fn fallback(source: EntryFile) -> Self {
        Self {
            source,
            content: Content::Hex { failed: true },
            target: None,
        }
    }

    pub(super) fn metadata(&self, p: Palette) -> View {
        let tag = match self.content {
            Content::Text(encoding) => encoding.label(),
            Content::Hex { .. } => "Hex",
            Content::Audio(format) => format.label(),
        };
        let size = format_bytes(self.source.bytes().len() as u64);
        let detail = format!("{size} · {}", t!("archive.read-only"));
        view()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(controls::format_badge(tag.to_owned(), p))
            .child(
                label(detail.clone(), 12.0, 520, p.muted)
                    .test_id("archive-preview-info")
                    .min_w(px(0.0))
                    .truncate()
                    .tooltip(tooltip(detail)),
            )
    }

    pub(super) fn panel(
        self,
        viewer: Viewer,
        p: Palette,
        narrow: Memo<bool>,
        full: Memo<bool>,
        locale: Signal<&'static str>,
    ) -> View {
        let panel = studio::surface(p)
            .test_id("rsb-preview-dialog")
            .w_full()
            .max_h_full()
            .shadow(document_shadow(p.dark))
            .overflow_hidden()
            .child(controls::header(viewer, p, narrow));
        if let Content::Audio(format) = self.content {
            return panel.max_w(px(900.0)).rounded(px(28.0)).child(
                scroll().min_h(px(0.0)).flex_shrink(1.0).child(
                    view()
                        .px(move || px(if narrow.get() { 12.0 } else { 20.0 }))
                        .pb(px(16.0))
                        .child(wem::archive_player(self.source, format, p, move || {
                            viewer.fallback()
                        })),
                ),
            );
        }

        let raw = signal(matches!(self.content, Content::Hex { .. }));
        let page = signal(0usize);
        let pages = TextEncoding::pages(self.source.bytes());
        let file = self.source;
        let text = match self.content {
            Content::Text(encoding) => Some(encoding),
            _ => None,
        };
        let body = view()
            .flex_1()
            .min_h(px(0.0))
            .min_w(px(0.0))
            .bg(rgb(p.card))
            .rounded(px(18.0))
            .overflow_hidden()
            .child(dynamic(move || {
                if let Some(encoding) = text.filter(|_| !raw.get()) {
                    if let Some(chunk) = encoding.page(file.bytes(), page.get()) {
                        return reader(chunk.into_owned(), language(&file.name), p, viewer, locale);
                    }
                    after_answer(move || viewer.fallback());
                    return view();
                }
                view()
                    .test_id("archive-hex-preview")
                    .flex_1()
                    .min_h(px(0.0))
                    .child(rton::hex_preview(file.clone(), locale))
            }));
        panel
            .h_full()
            .max_w(move || px(if full.get() { window().width.0 } else { 1120.0 }))
            .max_h(move || px(if full.get() { window().height.0 } else { 816.0 }))
            .rounded(move || px(if full.get() { 0.0 } else { 32.0 }))
            .child(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .px(move || px(if narrow.get() { 8.0 } else { 16.0 }))
                    .pb(px(14.0))
                    .gap(px(10.0))
                    .child(body)
                    .child(text.map(|_| text_controls(p, raw, page, pages)))
                    .child(
                        matches!(self.content, Content::Hex { failed: true }).then(|| {
                            label(t!("archive.hex-fallback"), 12.0, 520, p.muted)
                                .test_id("archive-hex-fallback")
                                .px(px(8.0))
                                .role(AccessibilityRole::Status)
                        }),
                    ),
            )
    }
}

fn language(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    match ext.to_ascii_lowercase().as_str() {
        "json" => "json",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "xml" => "xml",
        _ => "text",
    }
}

fn reader(
    body: String,
    language: &'static str,
    p: Palette,
    viewer: Viewer,
    locale: Signal<&'static str>,
) -> View {
    let bars = editor_scrollbars();
    let handle = component_ref::<Editor>();
    let menu = EditMenu::reader(handle, move || viewer.close());
    after_answer(move || {
        if let Some(api) = handle.api::<EditorApi>() {
            api.focus();
        }
    });
    view()
        .test_id("archive-text-preview")
        .element_ref(&menu.editor_frame)
        .relative()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .py(px(12.0))
        .px(px(8.0))
        .bg(rgb(p.card))
        .child(
            editor()
                .component_ref(&handle)
                .default_value(SharedString::from(body))
                .language(language)
                .accessibility_label(t!("archive.text-preview"))
                .read_only(true)
                .on_selection_change(move |selections: &Vec<EditorSelection>| {
                    menu.selection_changed(selections, true)
                })
                .on_context_menu(move |event: &EditorContextMenuEvent| menu.show(event))
                .on_focus(move || menu.editor_focused.set(true))
                .on_blur(move || menu.editor_focused.set(false))
                .placeholder(t!("archive.preview-empty"))
                .line_numbers(true)
                .soft_wrap(true)
                .auto_close(false)
                .auto_indent(false)
                .active_line(false)
                .folding(false)
                .indent_guides(false)
                .scroll_beyond_last_line(false)
                .highlighting(language != "text")
                .styles(move || editor_styles(Palette::current()))
                .font_size(Points(13.0))
                .line_height(Points(21.0))
                .size_full(),
        )
        .child(bars)
        .child(menu.popup(locale))
}

fn text_controls(p: Palette, raw: Signal<bool>, page: Signal<usize>, pages: usize) -> View {
    view()
        .test_id("archive-preview-modes")
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .child(
            expressive::connected()
                .child(
                    expressive::choice(
                        p,
                        t!("rton.hex-inspector-text"),
                        Edge::First,
                        move || !raw.get(),
                        move || raw.set(false),
                    )
                    .test_id("archive-show-text"),
                )
                .child(
                    expressive::choice(
                        p,
                        "Hex",
                        Edge::Last,
                        move || raw.get(),
                        move || raw.set(true),
                    )
                    .test_id("archive-show-hex"),
                ),
        )
        .child(when(
            move || pages > 1 && !raw.get(),
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .child(
                        studio::icon_action(p, t!("common.previous"), studio::PREV, move || {
                            page.update(|page| *page = page.saturating_sub(1))
                        })
                        .test_id("archive-text-prev")
                        .disabled(move || page.get() == 0),
                    )
                    .child(dynamic(move || {
                        label(format!("{} / {pages}", page.get() + 1), 12.0, 580, p.muted)
                    }))
                    .child(
                        studio::icon_action(p, t!("common.next"), studio::NEXT, move || {
                            page.update(|page| *page = (*page + 1).min(pages - 1))
                        })
                        .test_id("archive-text-next")
                        .disabled(move || page.get() + 1 == pages),
                    )
            },
        ))
}

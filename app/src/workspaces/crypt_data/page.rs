use lawnforge_handoff::ToolKind;
mod options;
mod preview;

use options::{flow, settings};
use preview::previews;

use super::workspace::{CryptWorkspace, Tone};
use crate::ui::{form, sections::Sections, studio};
use crypt_data_tool::model::{
    CryptTab, DEFAULT_LIMIT, PreviewLine, SourceKind, format_bytes, glyph_path, output_kind_key,
    preview_lines,
};
use nsh_core::{LiveRegion, element::AutoFill, prelude::*};

use crate::ui::{Palette, card, document_tabs as tabs, icon, label};

#[cfg(target_arch = "wasm32")]
fn listen_to_browser_drops(state: CryptWorkspace) {
    use crate::platform::files::web::{FileDrag, drops};
    use futures_util::StreamExt;

    let Ok(mut messages) = drops("crypt-workspace", false) else {
        return;
    };
    drop(spawn(async move {
        while let Some(message) = messages.next().await {
            match message {
                FileDrag::Hovered(hovered) => state.drag_over.set(hovered && !state.busy()),
                FileDrag::Dropped(files) => {
                    state.drag_over.set(false);
                    state.open_selected(files.files);
                }
            }
        }
    }));
}

pub(crate) fn crypt_page(state: CryptWorkspace, palette: Palette, width: Memo<f32>) -> View {
    #[cfg(target_arch = "wasm32")]
    listen_to_browser_drops(state);

    let sections = Sections::new();
    let page = crate::ui::workspace::frame()
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
        .test_id("crypt-workspace")
        .child(when(
            move || !state.tabs.with(Vec::is_empty),
            move || {
                dynamic(move || {
                    tab_strip(state, palette, width.get())
                        .child(sections.converter(Palette::current()))
                })
            },
        ))
        .child(
            view()
                .bg(rgb(palette.background))
                .test_id("crypt-card")
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || match state.active.get() {
                    Some(id) => document_view(sections, state, palette, id).into_element(),
                    None => empty_view(state, palette).into_element(),
                }))
                .child(dynamic(move || {
                    state.status.get().map(|(message, tone)| {
                        let color = match tone {
                            Tone::Normal => palette.muted,
                            Tone::Warning => palette.warning,
                            Tone::Error => palette.error,
                        };
                        view()
                            .test_id("crypt-status")
                            .flex_shrink_0()
                            .min_h(px(32.0))
                            .min_w(px(0.0))
                            .bg(rgb(crate::ui::mix(palette.tool_surface(), color, 5)))
                            .rounded(px(13.0))
                            .px(px(12.0))
                            .py(px(6.0))
                            .mt(px(7.0))
                            .justify_center()
                            .tooltip(crate::ui::tooltip(message.clone()))
                            .role(if tone == Tone::Error {
                                AccessibilityRole::Alert
                            } else {
                                AccessibilityRole::Summary
                            })
                            .accessibility_live_region(move || {
                                if tone == Tone::Error {
                                    LiveRegion::Assertive
                                } else {
                                    LiveRegion::Polite
                                }
                            })
                            .child(label(message, 12.0, 500, color).number_of_lines(3))
                    })
                }))
                .child(dynamic(move || {
                    state.drag_over.get().then(|| {
                        crate::ui::workspace::drop_indicator(
                            palette,
                            nsh_core::t!("launch.crypt-drop"),
                        )
                    })
                }))
                .child(when(
                    move || state.activity.with(|phase| phase.shows_feedback()),
                    move || busy_notice(palette),
                )),
        );
    #[cfg(not(target_arch = "wasm32"))]
    let page = page
        .on_file_drag_enter(move || state.drag_over.set(!state.busy()))
        .on_file_drag_leave(move || state.drag_over.set(false))
        .on_file_drop(move |event: &FileDropEvent| state.drop_files(event));
    page
}

fn busy_notice(palette: Palette) -> View {
    card(palette, 12.0)
        .test_id("crypt-busy")
        .absolute()
        .top(px(12.0))
        .right(px(14.0))
        .z_index(14)
        .pointer_events(PointerEvents::None)
        .role(AccessibilityRole::Summary)
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .py(px(8.0))
        .px(px(11.0))
        .bg(rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        }))
        .shadow(crate::ui::workspace::document_shadow(palette.dark))
        .child(
            view()
                .test_id("crypt-busy-spinner")
                .size(px(10.0))
                .rounded_full()
                .border_2()
                .border_color(rgb(palette.accent).alpha(0.28))
                .border_t_color(rgb(palette.accent))
                .style_with(|style| {
                    if reduce_motion() {
                        style
                    } else {
                        style.animation(KeyframeAnimation::new(Keyframes::Spin).duration(700.0))
                    }
                }),
        )
        .child(
            label(
                nsh_core::t!("converter.crypt-busy"),
                11.0,
                400,
                palette.muted,
            )
            .line_height(px(14.0)),
        )
}

fn tab_strip(state: CryptWorkspace, palette: Palette, width: f32) -> View {
    let width = tabs::width(width);
    tabs::strip(palette).child(tabs::with_actions(
        tabs::scroll(nsh_core::t!("converter.crypt-files")),
        tabs::list().child(each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let id = tab.with_untracked(|tab| tab.id);
                let name =
                    computed(move || tab.with(|tab| SharedString::from(tab.document.name.clone())));
                let selected = move || state.active.get() == Some(id);
                let busy = move || state.busy();
                let dirty = move || tab.with(CryptTab::dirty);
                tabs::tab(
                    palette,
                    width,
                    selected,
                    tabs::tab_label(
                        palette,
                        move || name.get(),
                        selected,
                        dirty,
                        move || state.activate(id),
                    )
                    .focusable(true)
                    .disabled(busy)
                    .child(when(dirty, move || {
                        tabs::pending_dot().test_id("crypt-tab-unsaved")
                    })),
                    tabs::close_button(
                        palette,
                        move || SharedString::from(nsh_core::t!("common.close", name = name.get())),
                        selected,
                        move || state.close(id),
                    )
                    .disabled(busy),
                )
            },
        )),
        tabs::add_button(palette, nsh_core::t!("studio-import-files"), move || {
            state.open()
        })
        .test_id("crypt-open-tab")
        .disabled(move || state.busy()),
    ))
}

fn empty_view(state: CryptWorkspace, palette: Palette) -> View {
    use crate::ui::{launch, workspace};
    launch::landing(
        palette,
        ToolKind::CryptData,
        "crypt-empty-visual",
        view()
            .test_id("crypt-empty")
            .child(
                launch::title(palette, nsh_core::t!("launch.crypt-title"))
                    .test_id("crypt-empty-title"),
            )
            .child(launch::description(
                palette,
                nsh_core::t!("launch.crypt-intro"),
            ))
            .child(
                launch::action(
                    palette,
                    nsh_core::t!("launch.choose"),
                    Some(workspace::OPEN_FOLDER),
                    true,
                    move || state.open(),
                )
                .mt(px(12.0))
                .test_id("crypt-open")
                .disabled(move || state.busy()),
            )
            .child(launch::note(palette, nsh_core::t!("launch.crypt-hint"))),
    )
}

fn document_view(sections: Sections, state: CryptWorkspace, p: Palette, id: u64) -> View {
    let Some(tab) = untracked(|| state.tab(id)) else {
        return view();
    };
    let doc = tab.document;
    let operation = nsh_core::t!(doc.source_kind.operation_key());
    let wide = || window().width.0 >= 930.0;
    let ready = move || state.tab(id).is_some_and(|tab| !tab.dirty());
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(
            studio::bar(p)
                .test_id("crypt-document-header")
                .child(
                    studio::identity(
                        p,
                        ToolKind::CryptData,
                        "crypt-file-name",
                        doc.name.clone(),
                        format!(
                            "{}  ·  {}  ·  {operation}",
                            nsh_core::t!(doc.source_kind.label_key()),
                            format_bytes(doc.source.len())
                        ),
                    )
                    .style_when(|| window().width.0 > 720.0, |s| s.flex_1()),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(10.0))
                        .items_center()
                        .justify_between()
                        .flex_shrink_0()
                        .child(dynamic(move || {
                            state.tab(id).map(|tab| {
                                let text = if !tab.dirty() {
                                    nsh_core::t!("studio-built")
                                } else if tab.result.is_some() {
                                    nsh_core::t!("desk-changed")
                                } else {
                                    nsh_core::t!("studio-pending")
                                };
                                label(
                                    text,
                                    13.0,
                                    570,
                                    if tab.dirty() { p.muted } else { p.accent_text },
                                )
                                .test_id("crypt-output-state")
                                .truncate()
                            })
                        }))
                        .child(dynamic(move || {
                            studio::action(
                                p,
                                nsh_core::t!("converter.export-result"),
                                glyph_path("download"),
                                ready(),
                                move || state.export(id),
                            )
                            .test_id("crypt-export")
                            .disabled(move || state.busy() || !ready())
                            .flex_shrink_0()
                        })),
                ),
        )
        .child(
            scroll()
                .test_id("crypt-document")
                .flex_1()
                .min_h(px(0.0))
                .child(
                    view()
                        .test_id("crypt-main")
                        .min_w(px(0.0))
                        .gap(px(10.0))
                        .style_when(move || wide() && sections.all(), |s| s.flex_row())
                        .child(
                            view()
                                .min_w(px(0.0))
                                .gap(px(10.0))
                                .style_when(move || sections.secondary(), |s| s.hidden())
                                .style_when(
                                    move || sections.primary(),
                                    |s| s.w_full().max_w(px(640.0)).self_center(),
                                )
                                .style_when(
                                    move || wide() && sections.all(),
                                    |s| s.w(percentage(0.32)).max_w(px(445.0)).min_w(px(305.0)),
                                )
                                .child(settings(state, p, id, doc.source_kind))
                                .child(dynamic(move || state.tab(id).map(|tab| flow(p, &tab)))),
                        )
                        .child(
                            view()
                                .min_w(px(0.0))
                                .style_when(wide, |s| s.flex_1())
                                .style_when(move || sections.primary(), |s| s.hidden())
                                .child(dynamic(move || {
                                    state.tab(id).map(|tab| previews(p, &tab, sections))
                                })),
                        ),
                ),
        )
}

const PREVIEW_MONO: &str = "ui-monospace, SFMono-Regular, Menlo, monospace";

fn glyph(name: &str, color: u32, size: f32) -> Svg {
    icon(glyph_path(name), color, size)
}

use compiled_text_tool::model::{SourceKind, compiled_output_name};
use compiled_text_worker::HeaderVariant;
use nsh_base::{editor, input};
use nsh_core::{LiveRegion, element::AutoFill, keymap::Keystroke, prelude::*};

use crate::{
    compiled_workspace::{Confirmation, TextTab, Workspace},
    file_io::with_drop,
    ui::editor::editor_styles,
    ui::workspace::{self as ui, ARCHIVE, FILE, SETTINGS},
    ui::{Palette, button, card, icon, label},
};

const KEY: &str = "M15 11a4 4 0 1 0-4-4 4 4 0 0 0 4 4Zm-3-1-8 8v3h3v-2h2v-2l4-4";
const NEW: &str = "M6 3h8l4 4v14H6zM14 3v5h5M12 11v7M8.5 14.5h7";
const PIPE: &str = "M3 7h4c5 0 5 10 10 10h4M3 17h4c5 0 5-10 10-10h4m-3-3 3 3-3 3m0 4 3 3-3 3";

const EXPORT_TEXT: &str = "M5 4h14v16H5zM8 8h8M8 12h8M8 16h5";
const EXPORT_BINARY: &str = "M12 3v12M7 10l5 5 5-5M5 20h14";
const LOCK: &str = "M7 11V8a5 5 0 0 1 10 0v3M5 11h14v10H5z";
const WORKSPACE_RADIUS: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Desktop,
    SplitBelow,
    Compact,
    Phone,
}

impl Layout {
    fn at(viewport: f32) -> Self {
        if viewport <= 480.0 {
            Self::Phone
        } else if viewport <= 720.0 {
            Self::Compact
        } else if viewport <= 980.0 {
            Self::SplitBelow
        } else {
            Self::Desktop
        }
    }

    fn compact(self) -> bool {
        matches!(self, Self::Compact | Self::Phone)
    }

    fn metric_columns(self) -> u16 {
        match self {
            Self::Desktop | Self::SplitBelow => 4,
            Self::Compact => 2,
            Self::Phone => 1,
        }
    }
}

pub(super) fn page(
    state: Workspace,
    shown: Memo<bool>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
) -> View {
    let layout = computed(move || Layout::at(viewport.get()));
    let panel = ui::workspace_card(
        Palette::current(),
        state.io,
        "松开以打开原始文本或 Compiled Text",
    )
    .test_id("compiled-document-card")
    .relative()
    .rounded(px(WORKSPACE_RADIUS))
    .bg(move || rgb(Palette::current().card))
    .border_color(move || rgb(Palette::current().border))
    .style_with(|style| style.shadow(ui::document_shadow(Palette::current().dark)))
    .child(when(
        move || state.active.get().is_none(),
        move || dynamic(move || empty(state, Palette::current())),
    ))
    .child(each(
        state.tabs,
        |tab| tab.id,
        move |tab, _| {
            let tab = tab.get_untracked();
            view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .style_with(move |style| {
                    if state.active.get() == Some(tab) {
                        style.flex().flex_col()
                    } else {
                        style.hidden()
                    }
                })
                .child(document(state, tab, layout, viewport, viewport_height))
        },
    ))
    .child(dynamic(move || {
        ui::status(state.io, Palette::current())
            .test_id("compiled-status")
            .absolute()
            .left(px(18.0))
            .right(px(18.0))
            .bottom(px(16.0))
            .z_index(6)
            .pointer_events(PointerEvents::None)
    }))
    .child(when(
        move || shown.get() && state.io.busy.get(),
        || dynamic(|| busy_overlay(Palette::current())),
    ));
    let page = ui::drawerless_frame()
        .style_with(move |style| {
            if shown.get() {
                style.flex().flex_col()
            } else {
                style.hidden()
            }
        })
        .capture_keys(KeyCapture::keys(
            ["cmd+o", "ctrl+o", "cmd+s", "ctrl+s"]
                .into_iter()
                .filter_map(|key| Keystroke::parse_with(key, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if shown.get() && (event.modifiers.cmd || event.modifiers.ctrl) && !event.modifiers.alt
            {
                match event.key.as_str() {
                    "o" | "O" => state.choose(),
                    "s" | "S" => {
                        if let Some(tab) = state.active.get_untracked() {
                            let compiled = tab.model.with_untracked(|m| m.encoded_current());
                            state.export(tab, compiled);
                        }
                    }
                    _ => {}
                }
            }
        })
        .child(when(
            move || !state.tabs.with(|tabs| tabs.is_empty()),
            move || dynamic(move || tabs(state, Palette::current(), viewport.get())),
        ))
        .child(panel)
        .child(dynamic(move || {
            if !shown.get() {
                return None;
            }
            state
                .confirmation
                .get()
                .map(|change| confirm(state, Palette::current(), change))
        }));
    with_drop(page, "compiled-workspace", state.io, move |files| {
        state.load(files)
    })
}

fn busy_overlay(palette: Palette) -> View {
    view()
        .test_id("compiled-busy")
        .role(AccessibilityRole::Summary)
        .accessibility_live_region(|| LiveRegion::Polite)
        .absolute()
        .inset_0()
        .z_index(8)
        .rounded(px(WORKSPACE_RADIUS))
        .bg(rgb(palette.tool_surface()).alpha(0.68))
        .backdrop_blur(px(7.0))
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .child(
            view()
                .test_id("compiled-busy-spinner")
                .accessibility_elements_hidden(true)
                .size(px(15.0))
                .flex_shrink_0()
                .rounded_full()
                .border_2()
                .border_color(rgb(palette.border))
                .border_t_color(rgb(palette.accent))
                .animation(KeyframeAnimation::new(Keyframes::Spin).duration(800.0)),
        )
        .child(
            label("正在后台处理 Compiled Text…", 11.0, 800, palette.ink)
                .test_id("compiled-busy-label"),
        )
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    ui::tab_row(palette, |row| {
        row.child(each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let tab = tab.get_untracked();
                dynamic(move || {
                    ui::file_tab(
                        palette,
                        width,
                        tab.model.with(|doc| doc.name.clone()),
                        state.active.get() == Some(tab),
                        (!tab.model.with(|doc| doc.encoded_current()))
                            .then_some(ui::TabChange::Pending),
                        move || state.active.set(Some(tab)),
                        move || state.request(Confirmation::Close(tab)),
                    )
                })
            },
        ))
        .child(
            button("新建文本", move || state.blank())
                .test_id("compiled-blank-tab")
                .w(px(34.0))
                .h(px(32.0))
                .flex_shrink_0()
                .focusable(true)
                .rounded_t(px(10.0))
                .hover(move |style| style.bg(rgb(palette.accent_soft)))
                .focus_visible(move |style| {
                    style
                        .inset_ring(px(2.0))
                        .inset_ring_color(rgb(palette.accent))
                })
                .disabled(move || state.io.busy.get())
                .disabled_style(|style| style.opacity(0.38))
                .child(icon(NEW, palette.muted, 14.0)),
        )
        .child(
            ui::add_tab(palette, move || state.choose())
                .test_id("compiled-open-tab")
                .ml(px(3.0))
                .disabled(move || state.io.busy.get()),
        )
    })
}

fn empty(state: Workspace, palette: Palette) -> View {
    const EMPTY_TEXT: &str = "M5 4h14v16H5zM8 8h8M8 12h8M8 16h5";
    const EMPTY_KEY: &str = "M14 9a5 5 0 1 1-1 6l-4 4H6v-3H3v-3l4-4a5 5 0 0 1 7 0z";
    const EMPTY_FILE: &str = "M6 3h8l4 4v14H6zM14 3v5h5M9 13h6M9 17h6";
    const EMPTY_OPEN: &str = "M3 7h6l2 2h10v10H3zM3 7V5h7l2 2";
    const EMPTY_NEW: &str = "M6 3h8l4 4v14H6zM14 3v5h5M12 11v7M8.5 14.5h7";

    // These are viewport rules, not the narrower width of the sidebar's slot.
    let small = move || window().width.0 <= 480.0;
    let title_size = move || (window().width.0 * 0.03).clamp(20.0, 28.0);
    let surface = if palette.dark {
        palette.surface
    } else {
        palette.card
    };
    let badge = |id: &str, glyph: &str, codec: bool| {
        let color = if codec {
            palette.accent_text
        } else {
            palette.muted
        };
        // The key border mixes the legacy accent into the neutral border at 45%.
        let border = match (codec, palette.dark) {
            (true, true) => 0x317771,
            (true, false) => 0x91d6d0,
            _ => palette.border,
        };
        view()
            .test_id(id)
            .flex_shrink_0()
            .size(move || px(if small() { 44.0 } else { 54.0 }))
            .rounded(move || px(if small() { 14.0 } else { 18.0 }))
            .border_1()
            .border_color(rgb(border))
            .bg(rgb(if codec { palette.accent_soft } else { surface }))
            .items_center()
            .justify_center()
            .child(crate::ui::icon(glyph, color, 24.0))
    };
    let arrow = || label("→", 16.0, 400, palette.faint).line_height(px(18.0));

    fn action(
        palette: Palette,
        surface: u32,
        title: &'static str,
        glyph: &str,
        primary: bool,
        press: impl Fn() + 'static,
    ) -> View {
        let ink = if primary { 0xffffff } else { palette.ink };
        crate::ui::button(title, press)
            .focusable(true)
            .flex_shrink_0()
            .min_h(px(38.0))
            .px(px(17.0))
            .gap(px(8.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(if primary {
                rgba(0)
            } else {
                rgb(palette.border)
            })
            .bg(rgb(if primary { palette.accent } else { surface }))
            .when(primary, move |button| {
                button.shadow([BoxShadow {
                    offset_y: px(10.0),
                    blur: px(24.0),
                    color: rgb(palette.accent).alpha(0.24).into(),
                    ..Default::default()
                }])
            })
            .disabled_style(|style| style.opacity(0.4).cursor(Cursor::Default))
            .child(crate::ui::icon(glyph, ink, 17.0))
            .child(label(title, 11.0, 800, ink).line_height(px(15.0)))
    }

    view()
        .test_id("compiled-empty")
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .p(move || px(if small() { 20.0 } else { 34.0 }))
        .items_center()
        .justify_center()
        .child(
            view()
                .test_id("compiled-empty-visual")
                .accessible(false)
                .flex_row()
                .items_center()
                .gap(move || px(if small() { 7.0 } else { 14.0 }))
                .mb(px(22.0))
                .child(badge("compiled-empty-text", EMPTY_TEXT, false))
                .child(arrow())
                .child(badge("compiled-empty-codec", EMPTY_KEY, true))
                .child(arrow())
                .child(badge("compiled-empty-file", EMPTY_FILE, false)),
        )
        .child(
            label("COMPILED TEXT WORKSPACE", 9.0, 850, palette.accent_text)
                .test_id("compiled-empty-eyebrow")
                .letter_spacing(px(1.44))
                .line_height(px(11.0))
                .text_center(),
        )
        .child(
            label("编辑、编码或解码 Compiled Text", 20.0, 600, palette.ink)
                .test_id("compiled-empty-heading")
                .role(AccessibilityRole::Header)
                .accessibility_level(2)
                .text_size(move || px(title_size()))
                .line_height(move || px((title_size() * 1.4).round()))
                .mt(px(9.0))
                .mb(px(8.0))
                .text_center(),
        )
        .child(
            label(
                "本地完成 SMF/zlib、Rijndael-192-CBC 与 Base64 流程；每个文件保留独立 Seed 和编码参数。",
                12.0,
                400,
                palette.muted,
            )
            .test_id("compiled-empty-caption")
            .max_w(px(610.0))
            .line_height(px(21.0))
            .text_center(),
        )
        .child(
            view()
                .test_id("compiled-empty-actions")
                .flex_row()
                .flex_wrap()
                .justify_center()
                .max_w(percentage(1.0))
                .gap(px(9.0))
                .mt(px(24.0))
                .child(
                    action(palette, surface, "打开文件", EMPTY_OPEN, true, move || state.choose())
                        .test_id("compiled-open")
                        .disabled(move || state.io.busy.get()),
                )
                .child(
                    action(palette, surface, "新建文本", EMPTY_NEW, false, move || state.blank())
                        .test_id("compiled-blank")
                        .disabled(move || state.io.busy.get()),
                ),
        )
        .child(
            label(
                "支持多文件标签、拖拽打开、32/64-bit SMF 头和 0–9 级 zlib 压缩",
                9.0,
                400,
                palette.faint,
            )
            .test_id("compiled-empty-footnote")
            .line_height(px(13.0))
            .mt(px(14.0))
            .text_center(),
        )
}

fn document(
    state: Workspace,
    tab: TextTab,
    layout: Memo<Layout>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
) -> View {
    view().flex_1().min_h(px(0.0)).min_w(px(0.0)).child(
        scroll().flex_1().min_h(px(0.0)).child(
            view()
                .min_w(px(0.0))
                .p(move || px(if layout.get().compact() { 13.0 } else { 19.0 }))
                .child(dynamic(move || {
                    doc_heading(state, tab, Palette::current(), layout, viewport)
                }))
                .child(dynamic(move || metrics(tab, Palette::current(), layout)))
                .child(
                    view()
                        .test_id("compiled-document-grid")
                        .grid()
                        .grid_template_columns(move || {
                            SharedString::from(if layout.get() == Layout::Desktop {
                                "minmax(0px, 1.6fr) minmax(270px, 0.72fr)"
                            } else {
                                "minmax(0px, 1fr)"
                            })
                        })
                        .gap(px(11.0))
                        .mt(px(11.0))
                        .min_w(px(0.0))
                        // In wide layouts the old main tracks fill the frame.
                        // On stacked layouts size by content: the old CSS's
                        // zero-min editor row could crop nearly all the text.
                        .min_h(move || {
                            px(if layout.get() == Layout::Desktop {
                                (viewport_height.get() - 354.0).max(460.0)
                            } else {
                                0.0
                            })
                        })
                        .child(editor_card(state, tab))
                        .child(
                            view()
                                .test_id("compiled-side")
                                .grid()
                                .grid_cols(move || {
                                    if layout.get() == Layout::SplitBelow {
                                        2u16
                                    } else {
                                        1u16
                                    }
                                })
                                .min_w(px(0.0))
                                .gap(px(11.0))
                                .self_start()
                                .child(dynamic(move || encoding(state, tab, Palette::current())))
                                .child(dynamic(move || pipeline(tab, Palette::current()))),
                        ),
                ),
        ),
    )
}

fn doc_heading(
    state: Workspace,
    tab: TextTab,
    palette: Palette,
    layout: Memo<Layout>,
    viewport: Memo<f32>,
) -> View {
    let header = tab.model.with(|model| {
        let length = if tab.initial.with(Option::is_some) {
            tab.text.with(|text| text.len())
        } else {
            model.source.len()
        };
        view()
            .min_w(px(0.0))
            .flex_shrink(1.0)
            .pt(px(6.0))
            .child(compiled_kicker(palette, "COMPILED TEXT"))
            .child(
                label(model.name.clone(), 18.0, 600, palette.ink)
                    .line_height(px(21.0))
                    .test_id("compiled-filename")
                    .mt(px(5.0))
                    .max_w(move || px((viewport.get() * 0.54).min(700.0)))
                    .truncate(),
            )
            .child(
                label(
                    format!("{} · {}", model.kind.label(), ui::units(length as u64)),
                    10.0,
                    400,
                    palette.muted,
                )
                .mt(px(2.0))
                .line_height(px(14.0)),
            )
    });
    view()
        .test_id("compiled-document-header")
        .min_w(px(0.0))
        .gap(px(18.0))
        .style_with(move |style| {
            if layout.get().compact() {
                style.flex_col().items_start()
            } else {
                style.flex_row().items_center().justify_between()
            }
        })
        .child(header)
        .child(
            view()
                .test_id("compiled-export-actions")
                .gap(px(7.0))
                .flex_shrink_0()
                .style_with(move |style| match layout.get() {
                    Layout::Phone => style.flex_col().w_full(),
                    Layout::Compact => style.flex_row().w_full(),
                    _ => style.flex_row(),
                })
                .child(
                    export_button(palette, false, layout, move || state.export(tab, false))
                        .test_id("compiled-save-text")
                        .disabled(move || state.io.busy.get() || tab.initial.with(Option::is_none)),
                )
                .child(
                    export_button(palette, true, layout, move || state.export(tab, true))
                        .test_id("compiled-save-encoded")
                        .disabled(move || {
                            state.io.busy.get() || !tab.model.with(|model| model.encoded_current())
                        }),
                ),
        )
}

fn compiled_kicker(palette: Palette, value: &'static str) -> Text {
    label(value, 9.0, 850, palette.accent_text)
        .line_height(px(11.0))
        .letter_spacing(px(1.44))
}

fn export_button(
    palette: Palette,
    encoded: bool,
    layout: Memo<Layout>,
    activate: impl Fn() + 'static,
) -> View {
    let (name, glyph, width) = if encoded {
        ("导出编译文件", EXPORT_BINARY, 110.0)
    } else {
        ("导出文本", EXPORT_TEXT, 90.0)
    };
    let ink = if encoded { 0xffffff } else { palette.ink };
    button(name, activate)
        .h(px(34.0))
        .min_w(px(0.0))
        .gap(px(7.0))
        .px(px(12.0))
        .rounded(px(11.0))
        .border_1()
        .border_color(if encoded {
            rgba(0)
        } else {
            rgb(palette.border)
        })
        .bg(rgb(if encoded {
            palette.accent
        } else {
            palette.tool_surface()
        }))
        .focusable(true)
        .focus_visible(move |style| {
            style
                .inset_ring(px(2.0))
                .inset_ring_color(rgb(palette.accent))
        })
        .disabled_style(|style| style.opacity(0.38).cursor(Cursor::Default))
        .style_with(move |style| match layout.get() {
            Layout::Phone => style.w_full().flex_shrink_0(),
            Layout::Compact => style.flex_1(),
            _ => style.w(px(width)).flex_shrink_0(),
        })
        .child(icon(glyph, ink, 17.0))
        .child(label(name, 10.0, 800, ink).line_height(px(15.0)).truncate())
}

fn metrics(tab: TextTab, palette: Palette, layout: Memo<Layout>) -> View {
    tab.model.with(|model| {
        let kind = model.kind.label().to_string();
        let plain = model.metadata.map_or_else(
            || {
                if tab.initial.with(Option::is_some) {
                    ui::units(tab.text.with(|text| text.len()) as u64)
                } else {
                    "待解码".into()
                }
            },
            |value| ui::units(value.decoded_size),
        );
        let cipher = model
            .metadata
            .map_or_else(|| "—".into(), |value| ui::units(value.ciphertext_size));
        let header = model
            .metadata
            .map_or(model.variant, |metadata| metadata.variant)
            .label()
            .to_owned();
        view()
            .test_id("compiled-metrics")
            .grid()
            .grid_cols(move || layout.get().metric_columns())
            .gap(px(9.0))
            .mt(px(17.0))
            .children(
                [
                    ("输入类型", kind),
                    ("明文大小", plain),
                    ("密文大小", cipher),
                    ("SMF 头", header),
                ]
                .map(move |(name, value)| {
                    let height = if value.is_ascii() || value == "—" {
                        15.0
                    } else {
                        17.0
                    };
                    card(palette, 14.0)
                        .test_id("compiled-metric")
                        .bg(rgb(palette.tool_surface()).alpha(0.88))
                        .min_w(px(0.0))
                        .px(px(15.0))
                        .py(px(13.0))
                        .gap(px(5.0))
                        .child(
                            label(name, 8.0, 800, palette.faint)
                                .line_height(px(11.0))
                                .letter_spacing(px(0.8))
                                .truncate(),
                        )
                        .child(
                            label(value, 12.0, 700, palette.ink)
                                .line_height(px(height))
                                .truncate(),
                        )
                }),
            )
    })
}

fn editor_card(state: Workspace, tab: TextTab) -> View {
    let palette = Palette::current();
    let focused = signal(false);
    card(palette, 17.0)
        .test_id("compiled-editor-card")
        .min_w(px(0.0))
        .p(px(17.0))
        .bg(move || rgb(Palette::current().tool_surface()).alpha(0.92))
        .border_color(move || rgb(Palette::current().border))
        .child(dynamic(move || {
            compiled_side_heading(Palette::current(), "TEXT", "文本内容", EXPORT_TEXT)
        }))
        .child(dynamic(move || match tab.initial.get() {
            Some(initial) => view()
                .flex_1()
                .min_h(px(344.0))
                .min_w(px(0.0))
                .test_id(&format!("compiled-editor-{}", tab.id))
                .relative()
                .p(px(17.0))
                .cursor(Cursor::Text)
                .focusable(false)
                // Draw the chrome behind the editor, outside its focus path.
                // Otherwise NSH insets the halo when the stacked page scrolls.
                .child(
                    view()
                        .test_id("compiled-text-frame")
                        .absolute()
                        .inset_0()
                        .pointer_events(PointerEvents::None)
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(|| rgb(Palette::current().faint))
                        .bg(|| rgb(Palette::current().card))
                        .style_when(
                            move || focused.get(),
                            |style| {
                                style
                                    .ring(px(3.0))
                                    .ring_color(|| rgb(Palette::current().accent_soft))
                                    .outline(px(2.0))
                                    .outline_offset(px(1.0))
                                    .outline_color(|| {
                                        let palette = Palette::current();
                                        rgb(if palette.dark {
                                            palette.accent
                                        } else {
                                            palette.accent_text
                                        })
                                    })
                            },
                        ),
                )
                .child(
                    editor()
                        .default_value(initial)
                        .language("text")
                        .accessibility_label("文本内容")
                        .soft_wrap(true)
                        .line_numbers(false)
                        .auto_indent(false)
                        .auto_close(false)
                        .folding(false)
                        .indent_guides(false)
                        .highlighting(false)
                        .font_size(Points(11.0))
                        .line_height(Points(18.7))
                        .read_only(move || state.io.busy.get())
                        .on_focus(move || focused.set(true))
                        .on_blur(move || focused.set(false))
                        .styles(move || compiled_editor_styles(Palette::current()))
                        .on_change(move |text: &SharedString| tab.edit(text))
                        .size_full(),
                ),
            None => locked_message(),
        }))
        .child(when(
            move || tab.initial.with(Option::is_some),
            move || {
                dynamic(move || {
                    let palette = Palette::current();
                    let (count, lines) = tab
                        .text
                        .with(|text| (text.chars().count(), text.lines().count().max(1)));
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(13.0))
                        .mt(px(10.0))
                        .child(label(format!("{count} 字符"), 9.0, 400, palette.faint))
                        .child(label(format!("{lines} 行"), 9.0, 400, palette.faint))
                        .child(tab.model.with(|model| model.invalid_utf8).then(|| {
                            label("输入含无效 UTF-8，编辑器使用了替换字符", 9.0, 750, 0xd39a43)
                        }))
                })
            },
        ))
}

fn compiled_editor_styles(palette: Palette) -> nsh_base::EditorStyles {
    let mut styles = editor_styles(palette);
    styles.content = Some(
        nsh_core::element::Style::from(
            nsh_core::element::StyleRefinement::default()
                .bg(rgba(0))
                .text_color(rgb(palette.ink)),
        )
        .into(),
    );
    styles.active_line = Some(
        nsh_core::element::Style::from(nsh_core::element::StyleRefinement::default().bg(rgba(0)))
            .into(),
    );
    styles
}

fn locked_message() -> View {
    let palette = Palette::current();
    card(palette, 13.0)
        .flex_1()
        .min_h(px(310.0))
        .border_dashed()
        .justify_center()
        .items_center()
        .p(px(28.0))
        .bg(rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        })
        .alpha(0.58))
        .child(icon(LOCK, palette.accent_text, 30.0))
        .child(label("文本尚未解锁", 13.0, 700, palette.ink).mt(px(13.0)))
        .child(
            label(
                "输入正确的 Seed 后执行解码。错误 Seed 通常会在 SMF 校验阶段被拒绝。",
                10.0,
                400,
                palette.muted,
            )
            .max_w(px(390.0))
            .mt(px(7.0))
            .line_height(px(16.5))
            .text_center(),
        )
}

fn encoding(state: Workspace, tab: TextTab, palette: Palette) -> View {
    let busy = move || state.io.busy.get();
    compiled_side_card(palette)
        .test_id("compiled-settings")
        .child(compiled_side_heading(
            palette,
            "PARAMETERS",
            "编解码设置",
            SETTINGS,
        ))
        .child(
            view()
                .mb(px(12.0))
                .gap(px(7.0))
                .child(compiled_field_label("输入类型", palette))
                .child(dynamic(move || {
                    let kind = tab.model.with(|model| model.kind);
                    compiled_segment_rail(palette)
                        .test_id("compiled-source-kind")
                        .children(
                            [
                                ("原始文本", SourceKind::Plain),
                                ("Compiled", SourceKind::Compiled),
                            ]
                            .map(|(name, choice)| {
                                compiled_segment(palette, name, choice == kind, move || {
                                    state.request(Confirmation::Reinterpret(tab, choice));
                                })
                                .disabled(busy)
                            }),
                        )
                })),
        )
        .child(
            view()
                .mb(px(12.0))
                .gap(px(7.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(compiled_field_label("Seed", palette))
                        .child(label("UTF-8", 8.0, 800, palette.faint)),
                )
                .child(
                    input()
                        .label("Seed")
                        .placeholder("输入加密 Seed")
                        .masked(true)
                        .auto_fill(AutoFill::Off)
                        .test_id("compiled-seed")
                        .value(move || tab.model.with(|model| model.seed.clone()))
                        .on_change(move |seed: &str| tab.set_seed(seed))
                        .disabled(busy)
                        .w_full()
                        .h(px(40.0))
                        .px(px(11.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(rgb(palette.faint))
                        .bg(rgb(palette.card))
                        .text_color(rgb(palette.ink))
                        .placeholder_color(rgb(palette.faint))
                        .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                        .text_size(px(10.0))
                        .focus_visible(move |style| {
                            let ink = if palette.dark {
                                palette.accent
                            } else {
                                palette.accent_text
                            };
                            style
                                .outline(px(2.0))
                                .outline_offset(px(1.0))
                                .outline_color(rgb(ink))
                        }),
                ),
        )
        .child(
            view()
                .mb(px(12.0))
                .gap(px(7.0))
                .child(compiled_field_label("SMF 头部", palette))
                .child(dynamic(move || {
                    let variant = tab.model.with(|model| model.variant);
                    compiled_segment_rail(palette)
                        .test_id("compiled-smf-variant")
                        .children(
                            [
                                ("32-bit", HeaderVariant::Compact32),
                                ("64-bit", HeaderVariant::Extended64),
                            ]
                            .map(|(name, choice)| {
                                compiled_segment(palette, name, choice == variant, move || {
                                    tab.set_variant(choice);
                                })
                                .disabled(busy)
                            }),
                        )
                })),
        )
        .child(compiled_level(
            palette,
            "zlib 压缩级别",
            move || tab.model.with(|model| model.level),
            busy,
            move |level| tab.set_level(level),
        ))
        .child(dynamic(move || {
            let locked = tab.initial.with(Option::is_none);
            let needs_encoding = !locked && !tab.model.with(|model| model.encoded_current());
            let (title, glyph) = if locked {
                ("解码并打开文本", KEY)
            } else if tab.model.with(|model| model.encoded.is_some()) {
                ("应用并重新编码", FILE)
            } else {
                ("编码为 Compiled Text", FILE)
            };
            let ink = if needs_encoding {
                0xffffff
            } else {
                palette.ink
            };
            crate::ui::button(title, move || state.process(tab))
                .test_id("compiled-process")
                .focusable(true)
                .w_full()
                .min_h(px(37.0))
                .flex_shrink_0()
                .mb(px(11.0))
                .px(px(6.0))
                .rounded(px(11.0))
                .border_1()
                .border_color(if needs_encoding {
                    rgba(0)
                } else {
                    rgb(if palette.dark { 0x31736d } else { 0x96d7d2 })
                })
                .bg(rgb(if needs_encoding {
                    palette.accent
                } else {
                    palette.accent_soft
                }))
                .focus_visible(move |style| {
                    style
                        .outline(px(2.0))
                        .outline_offset(px(1.0))
                        .outline_color(rgb(palette.accent_text))
                })
                .disabled_style(|style| style.opacity(0.38))
                .disabled(move || busy() || tab.model.with(|model| model.seed.is_empty()))
                .child(crate::ui::icon(glyph, ink, 17.0).flex_shrink_0())
                .child(label(title, 10.0, 850, ink))
        }))
        .child(
            label(
                "Seed 仅保存在当前本地标签页中；桌面端和 Web 端都在后台线程处理。",
                8.0,
                400,
                palette.faint,
            )
            .line_height(px(12.4)),
        )
}

fn pipeline(tab: TextTab, palette: Palette) -> View {
    let stages = ["UTF-8", "SMF / zlib", "Rijndael-192", "Base64"];
    compiled_side_card(palette)
        .test_id("compiled-pipeline")
        .child(compiled_side_heading(palette, "PIPELINE", "格式链路", PIPE))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .mb(px(13.0))
                .gap(px(5.0))
                .children(stages.into_iter().enumerate().map(|(index, stage)| {
                    view()
                        .flex_row()
                        .gap(px(5.0))
                        .flex_shrink_0()
                        .items_center()
                        .child((index > 0).then(|| label("→", 8.0, 400, palette.faint)))
                        .child(
                            view()
                                .rounded(px(8.0))
                                .px(px(7.0))
                                .py(px(5.0))
                                .bg(rgb(if palette.dark {
                                    palette.control
                                } else {
                                    palette.card
                                }))
                                .child(
                                    label(stage, 8.0, 400, palette.muted)
                                        .font_family(
                                            "ui-monospace, SFMono-Regular, Menlo, monospace",
                                        )
                                        .line_height(px(10.0)),
                                ),
                        )
                })),
        )
        .child(dynamic(move || {
            tab.model.with(|model| {
                let encoded = model
                    .metadata
                    .map_or_else(|| "—".into(), |value| ui::units(value.encoded_size));
                let container = model
                    .metadata
                    .map_or_else(|| "—".into(), |value| ui::units(value.container_size));
                view().gap(px(7.0)).children(
                    [
                        ("Base64 大小", encoded),
                        ("SMF 容器", container),
                        ("输出文件", compiled_output_name(&model.name)),
                    ]
                    .map(|(name, value)| {
                        view()
                            .flex_row()
                            .gap(px(10.0))
                            .justify_between()
                            .items_center()
                            .border_t_1()
                            .border_color(rgb(palette.border))
                            .pt(px(7.0))
                            .child(label(name, 9.0, 400, palette.faint).flex_shrink_0())
                            .child(
                                label(value, 9.0, 400, palette.muted)
                                    .text_right()
                                    .truncate(),
                            )
                    }),
                )
            })
        }))
}

fn compiled_side_card(palette: Palette) -> View {
    let surface = if palette.dark {
        palette.surface
    } else {
        palette.card
    };
    card(palette, 17.0)
        .flex_shrink_0()
        .p(px(17.0))
        .bg(rgb(surface).alpha(0.92))
}

fn compiled_side_heading(
    palette: Palette,
    eyebrow: &'static str,
    title: &'static str,
    glyph: &'static str,
) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(38.0))
        .mb(px(15.0))
        .gap(px(12.0))
        .child(
            view()
                .pt(px(4.0))
                .gap(px(3.0))
                .child(label(eyebrow, 9.0, 850, palette.accent_text).letter_spacing(px(1.44)))
                .child(label(title, 13.0, 600, palette.ink)),
        )
        .child(
            view()
                .w(px(31.0))
                .h(px(31.0))
                .rounded(px(10.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .child(crate::ui::icon(glyph, palette.accent_text, 17.0)),
        )
}

fn compiled_field_label(title: &'static str, palette: Palette) -> Text {
    label(title, 9.0, 800, palette.muted).line_height(px(12.0))
}

fn compiled_segment_rail(palette: Palette) -> View {
    let surface = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    card(palette, 11.0)
        .flex_row()
        .p(px(3.0))
        .bg(rgb(surface).alpha(0.7))
}

fn compiled_segment(
    palette: Palette,
    title: &'static str,
    selected: bool,
    run: impl Fn() + 'static,
) -> View {
    let surface = if palette.dark {
        palette.surface
    } else {
        palette.card
    };
    crate::ui::button(title, run)
        .focusable(true)
        .flex_1()
        .min_w(px(0.0))
        .h(px(28.0))
        .rounded(px(8.0))
        .bg(rgb(surface).alpha(if selected { 1.0 } else { 0.0 }))
        .style_when(selected, |style| {
            style.shadow([BoxShadow {
                offset_y: px(3.0),
                blur: px(10.0),
                color: rgba(0x00000017).into(),
                ..Default::default()
            }])
        })
        .focus_visible(move |style| {
            style
                .inset_ring(px(2.0))
                .inset_ring_color(rgb(palette.accent_text))
        })
        .child(
            label(
                title,
                9.0,
                800,
                if selected { palette.ink } else { palette.muted },
            )
            .truncate(),
        )
}

fn compiled_level(
    palette: Palette,
    title: &'static str,
    value: impl Fn() -> u32 + Copy + 'static,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(u32) + 'static,
) -> View {
    view()
        .test_id("compiled-zlib")
        .mb(px(15.0))
        .gap(px(7.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(compiled_field_label(title, palette))
                .child(
                    view()
                        .w(px(24.0))
                        .h(px(15.0))
                        .rounded(px(7.0))
                        .items_center()
                        .justify_center()
                        .bg(rgb(palette.accent_soft))
                        .child(dynamic(move || {
                            label(value().to_string(), 9.0, 800, palette.accent_text)
                        })),
                ),
        )
        .child(
            nsh_base::slider()
                .min(0.0)
                .max(9.0)
                .step(1.0)
                .value(move || nsh_base::SliderValue::Single(value() as f64))
                .disabled(disabled)
                .accessibility_label(title)
                .track_style(|style| style.h(px(20.0)).px(px(3.0)).justify_center())
                .indicator_style(move |style| {
                    style
                        .h(px(8.0))
                        .rounded(px(4.0))
                        .bg(rgb(palette.control_hover))
                })
                .range_style(move |style| style.rounded(px(4.0)).bg(rgb(palette.accent)))
                .thumb_style(|style| {
                    style
                        .w(px(22.0))
                        .h(px(16.0))
                        .rounded(px(8.0))
                        .bg(rgb(0xffffff))
                })
                .on_change(move |current: &nsh_base::SliderValue| {
                    if let nsh_base::SliderValue::Single(level) = current {
                        change(level.round().clamp(0.0, 9.0) as u32);
                    }
                }),
        )
}

fn confirm(state: Workspace, palette: Palette, change: Confirmation) -> Dialog {
    let (tab, command, confirm) = match change {
        Confirmation::Close(tab) => (tab, "关闭标签页", "放弃并关闭"),
        Confirmation::Reinterpret(tab, _) => (tab, "切换输入类型", "放弃并切换"),
    };
    let name = tab.model.with_untracked(|model| model.name.clone());
    nsh_core::element::modal()
        .animation(ModalAnimation::None)
        .close_on_escape(true)
        .on_cancel(move || state.confirmation.set(None))
        .bg(rgba(0x00000066))
        .items_center()
        .justify_center()
        .px(px(12.0))
        .label("未保存的修改")
        .child(
            card(palette, 17.0)
                .w_full()
                .max_w(px(420.0))
                .p(px(14.0))
                .gap(px(10.0))
                .child(label("未保存的修改", 16.0, 710, palette.ink))
                .child(label(
                    format!("{name} 有未保存的修改。要放弃修改并{command}吗？"),
                    12.0,
                    520,
                    palette.muted,
                ))
                .child(
                    view()
                        .flex_row()
                        .justify_end()
                        .gap(px(6.0))
                        .child(ui::action(palette, "取消", None, false, move || {
                            state.confirmation.set(None)
                        }))
                        .child(ui::action(
                            palette,
                            confirm,
                            Some(ARCHIVE),
                            true,
                            move || state.confirm(change),
                        )),
                ),
        )
}

#[cfg(test)]
mod layout_tests {
    use super::Layout;

    #[test]
    fn layout_steps_at_legacy_viewport_breakpoints() {
        for (width, expected, metrics) in [
            (390.0, Layout::Phone, 1),
            (480.0, Layout::Phone, 1),
            (481.0, Layout::Compact, 2),
            (720.0, Layout::Compact, 2),
            (721.0, Layout::SplitBelow, 4),
            (980.0, Layout::SplitBelow, 4),
            (981.0, Layout::Desktop, 4),
        ] {
            assert_eq!(Layout::at(width), expected);
            assert_eq!(Layout::at(width).metric_columns(), metrics);
        }
    }
}

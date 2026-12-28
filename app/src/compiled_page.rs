use crate::{
    navigation::AppRoute,
    ui::{sections::Sections, studio},
};
use compiled_text_tool::model::{SourceKind, compiled_output_name};
use compiled_text_worker::HeaderVariant;
use nsh_base::{editor, input};
use nsh_core::{LiveRegion, element::AutoFill, keymap::Keystroke, prelude::*};

use crate::{
    compiled_workspace::{Confirmation, TextTab, Workspace},
    file_io::with_drop,
    ui::dialog,
    ui::editor::editor_styles,
    ui::workspace::{self as ui, FILE, SETTINGS},
    ui::{Palette, button, card, icon, label},
};

const KEY: &str = "M15 11a4 4 0 1 0-4-4 4 4 0 0 0 4 4Zm-3-1-8 8v3h3v-2h2v-2l4-4";
const NEW: &str = "M6 3h8l4 4v14H6zM14 3v5h5M12 11v7M8.5 14.5h7";
const PIPE: &str = "M3 7h4c5 0 5 10 10 10h4M3 17h4c5 0 5-10 10-10h4m-3-3 3 3-3 3m0 4 3 3-3 3";

const EXPORT_TEXT: &str = "M5 4h14v16H5zM8 8h8M8 12h8M8 16h5";
const EXPORT_BINARY: &str = "M12 3v12M7 10l5 5 5-5M5 20h14";
const LOCK: &str = "M7 11V8a5 5 0 0 1 10 0v3M5 11h14v10H5z";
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
}

pub(super) fn page(
    state: Workspace,
    shown: Memo<bool>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
) -> View {
    let sections = Sections::new();
    let layout = computed(move || Layout::at(viewport.get()));
    let panel = ui::workspace_card(
        Palette::current(),
        state.io,
        "松开以打开原始文本或 Compiled Text",
    )
    .test_id("compiled-document-card")
    .relative()
    .rounded(px(0.0))
    .border(px(0.0))
    .bg(|| rgb(Palette::current().background))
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
                .child(document(sections, state, tab, layout, viewport_height))
        },
    ))
    .child(dynamic(move || {
        view()
            .test_id("compiled-status")
            .flex_shrink_0()
            .child(ui::board_status(
                state.io,
                Palette::current(),
                "compiled-message",
            ))
    }))
    .child(when(
        move || shown.get() && state.io.busy.get(),
        || dynamic(|| busy_overlay(Palette::current())),
    ));
    let page = ui::frame()
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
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
            move || {
                dynamic(move || {
                    tabs(state, Palette::current(), viewport.get())
                        .child(sections.text(Palette::current()))
                })
            },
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
        .rounded(px(24.0))
        .bg(dialog::scrim())
        .items_center()
        .justify_center()
        .child(
            ui::busy_badge(palette)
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
                    label("正在后台处理 Compiled Text…", 13.0, 600, palette.ink)
                        .test_id("compiled-busy-label"),
                ),
        )
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    ui::tab_row(
        palette,
        each(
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
        ),
        view()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .gap(px(1.0))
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
            ),
    )
}

fn empty(state: Workspace, palette: Palette) -> View {
    use crate::ui::launch;
    let busy = move || state.io.busy.get();
    let open = launch::action(
        palette,
        "打开文件",
        Some(ui::OPEN_FOLDER),
        true,
        move || state.choose(),
    )
    .disabled(busy)
    .test_id("compiled-open");
    let new = launch::action(palette, "新建文本", Some(NEW), false, move || {
        state.blank()
    })
    .disabled(busy)
    .test_id("compiled-blank");
    let caption =
        "本地完成 SMF/zlib、Rijndael-192-CBC 与 Base64 流程。每个文件保留独立 Seed 和编码参数。";
    let note = "支持多文件标签、拖拽打开、32/64-bit SMF 头和 0–9 级 zlib 压缩";
    launch::landing(
        palette,
        AppRoute::CompiledText,
        "compiled-empty-visual",
        view()
            .test_id("compiled-empty")
            .child(
                launch::title(palette, "编辑、编码或解码 Compiled Text")
                    .test_id("compiled-empty-heading"),
            )
            .child(launch::description(palette, caption).test_id("compiled-empty-caption"))
            .child(
                launch::actions()
                    .test_id("compiled-empty-actions")
                    .child(open)
                    .child(new),
            )
            .child(launch::note(palette, note).test_id("compiled-empty-footnote")),
    )
}

fn document(
    sections: Sections,
    state: Workspace,
    tab: TextTab,
    layout: Memo<Layout>,
    height: Memo<f32>,
) -> View {
    let wide = move || layout.get() == Layout::Desktop;
    let locked = move || tab.initial.with(Option::is_none);
    // Keep the same editor instance (and its undo stack) for every layout.
    // On phones the seed and decode action precede a locked document.
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(10.0))
        .child(dynamic(move || {
            doc_heading(state, tab, Palette::current(), layout)
        }))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .test_id("compiled-document-grid")
                    .min_w(px(0.0))
                    .gap(px(10.0))
                    .style_when(move || wide() && sections.all(), |s| s.flex_row())
                    .style_when(
                        move || !wide() && locked() && sections.all(),
                        |s| s.flex_col_reverse(),
                    )
                    .child(
                        editor_card(state, tab)
                            .style_when(move || sections.secondary(), |s| s.hidden())
                            .style_when(move || wide() && sections.all(), |s| s.flex_1())
                            .h(move || {
                                px(if sections.primary() || wide() {
                                    (height.get()
                                        - if layout.get().compact() { 325.0 } else { 284.0 })
                                    .max(375.0)
                                } else if locked() {
                                    235.0
                                } else {
                                    (height.get() * 0.55).clamp(320.0, 490.0)
                                })
                            }),
                    )
                    .child(
                        view()
                            .test_id("compiled-side")
                            .min_w(px(0.0))
                            .gap(px(10.0))
                            .style_when(move || sections.primary(), |s| s.hidden())
                            .style_when(
                                move || wide() && sections.all(),
                                |s| s.w(percentage(0.31)).min_w(px(334.0)).max_w(px(445.0)),
                            )
                            .style_when(
                                move || sections.secondary() && layout.get().compact(),
                                |s| s.w_full().max_w(px(630.0)).self_center(),
                            )
                            .style_when(
                                move || {
                                    (sections.secondary() && wide())
                                        || layout.get() == Layout::SplitBelow
                                },
                                |s| s.grid().grid_cols(2),
                            )
                            .child(dynamic(move || encoding(state, tab, Palette::current())))
                            .child(dynamic(move || pipeline(tab, Palette::current()))),
                    ),
            ),
        )
}

fn doc_heading(state: Workspace, tab: TextTab, p: Palette, layout: Memo<Layout>) -> View {
    let compact = move || layout.get().compact();
    let busy = move || state.io.busy.get();
    let locked = move || tab.initial.with(Option::is_none);
    let encoded = move || tab.model.with(|m| m.encoded_current());
    studio::bar(p)
        .test_id("compiled-document-header")
        .child(dynamic(move || {
            tab.model.with(|m| {
                let size = if locked() {
                    m.source.len()
                } else {
                    tab.text.with(|t| t.len())
                };
                let status = if locked() {
                    nsh_core::t!("studio-locked")
                } else if m.encoded_current() {
                    nsh_core::t!("studio-built")
                } else {
                    nsh_core::t!("desk-edit")
                };
                studio::identity(
                    p,
                    AppRoute::CompiledText,
                    "compiled-filename",
                    m.name.clone(),
                    format!(
                        "{}  ·  {}  ·  {status}",
                        m.kind.label(),
                        ui::units(size as u64)
                    ),
                )
                .style_when(move || !compact(), |s| s.flex_1())
            })
        }))
        .child(
            view()
                .test_id("compiled-export-actions")
                .flex_row()
                .gap(px(7.0))
                .flex_shrink_0()
                .child(
                    studio::action(p, "导出文本", EXPORT_TEXT, false, move || {
                        state.export(tab, false)
                    })
                    .test_id("compiled-save-text")
                    .disabled(move || busy() || locked())
                    .style_when(compact, |s| s.flex_1().px(px(6.0))),
                )
                .child(
                    studio::action(p, "导出编译文件", EXPORT_BINARY, true, move || {
                        state.export(tab, true)
                    })
                    .test_id("compiled-save-encoded")
                    .disabled(move || busy() || !encoded())
                    .style_when(compact, |s| s.flex_grow(1.25).px(px(6.0))),
                ),
        )
}

fn editor_card(state: Workspace, tab: TextTab) -> View {
    let wrap = signal(true);
    let numbers = signal(true);
    let focused = signal(false);
    studio::panel(Palette::current())
        .test_id("compiled-editor-card")
        .bg(|| rgb(Palette::current().tool_surface()))
        .child(dynamic(move || {
            let p = Palette::current();
            studio::heading(p, EXPORT_TEXT, "文本内容")
                .mb(px(12.0))
                .child(view().flex_1())
                .child(when(
                    move || tab.initial.with(Option::is_some),
                    move || {
                        view()
                            .flex_row()
                            .gap(px(5.0))
                            .child(
                                studio::toggle(
                                    p,
                                    nsh_core::t!("studio-numbers"),
                                    studio::LINES,
                                    move || numbers.get(),
                                    move || numbers.update(|v| *v = !*v),
                                )
                                .test_id("compiled-lines"),
                            )
                            .child(
                                studio::toggle(
                                    p,
                                    nsh_core::t!("studio-wrap"),
                                    studio::WRAP,
                                    move || wrap.get(),
                                    move || wrap.update(|v| *v = !*v),
                                )
                                .test_id("compiled-wrap"),
                            )
                    },
                ))
        }))
        .child(dynamic(move || match tab.initial.get() {
            Some(initial) => view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .test_id(&format!("compiled-editor-{}", tab.id))
                .relative()
                .p(px(12.0))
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
                        .border_color(|| rgb(Palette::current().border))
                        .bg(|| rgb(Palette::current().tool_surface()))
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
                        .soft_wrap(move || wrap.get())
                        .line_numbers(move || numbers.get())
                        .auto_indent(false)
                        .auto_close(false)
                        .folding(false)
                        .indent_guides(false)
                        .highlighting(false)
                        .font_size(Points(14.0))
                        .line_height(Points(23.0))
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
                    let (count, lines) = tab.text.with(|text| {
                        (
                            text.chars().count(),
                            text.as_bytes().iter().filter(|b| **b == b'\n').count() + 1,
                        )
                    });
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(13.0))
                        .mt(px(10.0))
                        .child(label(format!("{count} 字符"), 12.0, 490, palette.muted))
                        .child(label(format!("{lines} 行"), 12.0, 490, palette.muted))
                        .child(tab.model.with(|model| model.invalid_utf8).then(|| {
                            label(
                                "输入含无效 UTF-8，编辑器使用了替换字符",
                                11.0,
                                650,
                                palette.warning,
                            )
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
        .min_h(px(120.0))
        .border_dashed()
        .justify_center()
        .items_center()
        .p(px(15.0))
        .bg(rgb(palette.strong_surface()))
        .child(icon(LOCK, palette.accent_text, 30.0))
        .child(label("文本尚未解锁", 13.0, 700, palette.ink).mt(px(13.0)))
        .child(
            label(
                "输入正确的 Seed 后执行解码。错误 Seed 通常会在 SMF 校验阶段被拒绝。",
                11.0,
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
    studio::panel(palette)
        .test_id("compiled-settings")
        .child(studio::heading(palette, SETTINGS, "编解码设置").mb(px(16.0)))
        .child(
            view()
                .mb(px(12.0))
                .gap(px(7.0))
                .child(compiled_field_label("输入类型", palette))
                .child(dynamic(move || {
                    let kind = tab.model.with(|model| model.kind);
                    studio::rail(palette)
                        .test_id("compiled-source-kind")
                        .children(
                            [
                                ("原始文本", SourceKind::Plain),
                                ("Compiled", SourceKind::Compiled),
                            ]
                            .map(|(name, choice)| {
                                studio::segment(
                                    palette,
                                    name,
                                    move || choice == kind,
                                    move || {
                                        state.request(Confirmation::Reinterpret(tab, choice));
                                    },
                                )
                                .flex_1()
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
                        .child(label("UTF-8", 11.0, 650, palette.faint)),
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
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                        .text_color(rgb(palette.ink))
                        .placeholder_color(rgb(palette.faint))
                        .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                        .text_size(px(14.0))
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
                    studio::rail(palette)
                        .test_id("compiled-smf-variant")
                        .children(
                            [
                                ("32-bit", HeaderVariant::Compact32),
                                ("64-bit", HeaderVariant::Extended64),
                            ]
                            .map(|(name, choice)| {
                                studio::segment(
                                    palette,
                                    name,
                                    move || choice == variant,
                                    move || {
                                        tab.set_variant(choice);
                                    },
                                )
                                .flex_1()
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
            studio::action(palette, title, glyph, locked || needs_encoding, move || {
                state.process(tab)
            })
            .test_id("compiled-process")
            .w_full()
            .mb(px(10.0))
            .disabled(move || busy() || tab.model.with(|model| model.seed.is_empty()))
        }))
        .child(label("Seed 仅保存在当前标签页中。", 11.0, 400, palette.faint).line_height(px(14.0)))
}

fn pipeline(tab: TextTab, p: Palette) -> View {
    studio::panel(p)
        .test_id("compiled-pipeline")
        .child(studio::heading(p, PIPE, "格式链路").mb(px(10.0)))
        .child(dynamic(move || {
            tab.model.with(|m| {
                let info = m.metadata;
                let plain = if tab.initial.with(Option::is_some) {
                    ui::units(tab.text.with(|s| s.len()) as u64)
                } else {
                    "待解码".into()
                };
                let size = |bytes: Option<u64>| bytes.map(ui::units).unwrap_or_else(|| "—".into());
                let mut stages = [
                    ("UTF-8", plain),
                    ("SMF / zlib", size(info.map(|meta| meta.container_size))),
                    ("Rijndael-192", size(info.map(|meta| meta.ciphertext_size))),
                    ("Base64", size(info.map(|meta| meta.encoded_size))),
                ];
                if tab.initial.with(Option::is_none) {
                    stages.reverse();
                }
                view()
                    .min_w(px(0.0))
                    .gap(px(4.0))
                    .child(
                        (info.is_some() && !m.encoded_current()).then(|| {
                            label(nsh_core::t!("studio-last-build"), 12.0, 600, p.warning)
                        }),
                    )
                    .children(stages.into_iter().enumerate().map(|(i, (name, value))| {
                        view()
                            .test_id("compiled-step")
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                view()
                                    .size(px(24.0))
                                    .rounded(px(8.0))
                                    .items_center()
                                    .justify_center()
                                    .bg(rgb(p.accent_soft))
                                    .child(label((i + 1).to_string(), 12.0, 620, p.on_soft)),
                            )
                            .child(studio::fact(p, name, value).flex_1())
                    }))
                    .child(studio::fact(
                        p,
                        "SMF 头",
                        info.map_or(m.variant, |meta| meta.variant).label(),
                    ))
                    .child(studio::fact(p, "输出文件", compiled_output_name(&m.name)))
            })
        }))
}

fn compiled_field_label(title: &'static str, p: Palette) -> Text {
    label(title, 13.0, 570, p.ink)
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
                        .h(px(21.0))
                        .rounded(px(7.0))
                        .items_center()
                        .justify_center()
                        .bg(rgb(palette.accent_soft))
                        .child(dynamic(move || {
                            label(value().to_string(), 12.0, 650, palette.accent_text)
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
    dialog::discard(
        palette,
        "compiled-discard",
        "未保存的修改",
        format!("{name} 有未保存的修改。要放弃修改并{command}吗？"),
        confirm,
        move || state.confirmation.set(None),
        move || state.confirm(change),
    )
}

#[cfg(test)]
mod layout_tests {
    use super::Layout;

    #[test]
    fn editor_and_settings_share_a_row_only_on_wide_windows() {
        for (width, expected) in [
            (390.0, Layout::Phone),
            (480.0, Layout::Phone),
            (481.0, Layout::Compact),
            (720.0, Layout::Compact),
            (721.0, Layout::SplitBelow),
            (980.0, Layout::SplitBelow),
            (981.0, Layout::Desktop),
        ] {
            assert_eq!(Layout::at(width), expected);
            assert_eq!(Layout::at(width).compact(), width <= 720.0);
        }
    }
}

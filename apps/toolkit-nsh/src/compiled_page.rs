use compiled_text_tool::model::{SourceKind, compiled_output_name};
use compiled_text_worker::HeaderVariant;
use nsh_base::{editor, input};
use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    compiled_workspace::{Confirmation, TextTab, Workspace},
    file_io::with_drop,
    ui::editor::editor_styles,
    ui::workspace::{self as ui, ARCHIVE, DOWNLOAD, FILE, FOLDER, SETTINGS, TEXT},
    ui::{Palette, card, label},
};

const KEY: &str = "M15 11a4 4 0 1 0-4-4 4 4 0 0 0 4 4Zm-3-1-8 8v3h3v-2h2v-2l4-4";
const NEW: &str = "M6 3h8l4 4v14H6V3Zm8 0v5h4m-6 3v6m-3-3h6";
const PIPE: &str = "M3 7h4c5 0 5 10 10 10h4M3 17h4c5 0 5-10 10-10h4m-3-3 3 3-3 3m0 4 3 3-3 3";

pub(super) fn page(state: Workspace, shown: Memo<bool>, width: Memo<f32>) -> View {
    let narrow = computed(move || width.get() <= 760.0);
    let panel = ui::workspace_card(
        Palette::current(),
        state.io,
        "松开以打开文本或 Compiled Text",
    )
    .bg(move || rgb(Palette::current().card))
    .border_color(move || rgb(Palette::current().border))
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
                .child(document(state, tab, narrow))
        },
    ))
    .child(dynamic(move || {
        ui::status(state.io, Palette::current()).test_id("compiled-status")
    }));
    let page = view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(9.0))
        .py(px(10.0))
        .pl(move || px(if narrow.get() { 8.0 } else { 78.0 }))
        .pr(move || px(if narrow.get() { 8.0 } else { 12.0 }))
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
            move || dynamic(move || tabs(state, Palette::current())),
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

fn tabs(state: Workspace, palette: Palette) -> View {
    ui::tab_row(palette).child(
        scroll().horizontal().w_full().h_full().child(
            view()
                .flex_row()
                .items_center()
                .gap(px(5.0))
                .px(px(6.0))
                .child(each(
                    state.tabs,
                    |tab| tab.id,
                    move |tab, _| {
                        let tab = tab.get_untracked();
                        dynamic(move || {
                            ui::file_tab(
                                palette,
                                tab.model.with(|doc| doc.name.clone()),
                                state.active.get() == Some(tab),
                                !tab.model.with(|doc| doc.encoded_current()),
                                move || state.active.set(Some(tab)),
                                move || state.request(Confirmation::Close(tab)),
                            )
                        })
                    },
                ))
                .child(
                    ui::action(palette, "新建文本", Some(NEW), false, move || {
                        state.blank()
                    })
                    .test_id("compiled-blank-tab")
                    .h(px(30.0))
                    .disabled(move || state.io.busy.get()),
                )
                .child(
                    ui::add_tab(palette, move || state.choose())
                        .test_id("compiled-open-tab")
                        .disabled(move || state.io.busy.get()),
                ),
        ),
    )
}

fn empty(state: Workspace, palette: Palette) -> View {
    view().flex_1().min_h(px(0.0)).items_center().justify_center().gap(px(11.0)).p(px(18.0))
        .child(view().flex_row().items_center().gap(px(12.0)).mb(px(8.0))
            .child(ui::badge(palette, TEXT, 54.0))
            .child(label("→", 15.0, 550, palette.muted))
            .child(ui::badge(palette, KEY, 54.0))
            .child(label("→", 15.0, 550, palette.muted))
            .child(ui::badge(palette, FILE, 54.0)))
        .child(ui::kicker(palette, "COMPILED TEXT WORKSPACE"))
        .child(label("编辑、编码或解码 Compiled Text", 23.0, 740, palette.ink).text_center())
        .child(label("本地完成 SMF/zlib、Rijndael-192-CBC 与 Base64 流程；每个文件保留独立 Seed 和编码参数。",
            12.0, 520, palette.muted).text_center())
        .child(view().flex_row().items_center().gap(px(6.0)).mt(px(6.0))
            .child(ui::action(palette, "打开文件", Some(FOLDER), true, move || state.choose())
                .test_id("compiled-open").disabled(move || state.io.busy.get()))
            .child(ui::action(palette, "新建文本", Some(NEW), false, move || state.blank())
                .test_id("compiled-blank").disabled(move || state.io.busy.get())))
        .child(label("支持多文件标签、拖拽打开、32/64-bit SMF 头和 0–9 级 zlib 压缩",
            10.0, 530, palette.faint).text_center())
}

fn document(state: Workspace, tab: TextTab, narrow: Memo<bool>) -> View {
    view().flex_1().min_h(px(0.0)).min_w(px(0.0)).child(
        scroll().flex_1().min_h(px(0.0)).child(
            view()
                .min_w(px(0.0))
                .p(move || px(if narrow.get() { 10.0 } else { 17.0 }))
                .gap(px(10.0))
                .child(dynamic(move || doc_heading(state, tab, Palette::current())))
                .child(dynamic(move || {
                    metrics(tab, Palette::current(), narrow.get())
                }))
                .child(
                    view()
                        .gap(px(9.0))
                        .min_w(px(0.0))
                        .style_with(move |style| {
                            if narrow.get() {
                                style.flex_col()
                            } else {
                                style.flex_row()
                            }
                        })
                        .child(editor_card(state, tab, narrow))
                        .child(
                            view()
                                .min_w(px(0.0))
                                .gap(px(9.0))
                                .flex_1()
                                .child(dynamic(move || encoding(state, tab, Palette::current())))
                                .child(dynamic(move || pipeline(tab, Palette::current()))),
                        ),
                ),
        ),
    )
}

fn doc_heading(state: Workspace, tab: TextTab, palette: Palette) -> View {
    let header = tab.model.with(|model| {
        let length = if tab.initial.with(Option::is_some) {
            tab.text.with(|text| text.len())
        } else {
            model.source.len()
        };
        view()
            .gap(px(3.0))
            .min_w(px(0.0))
            .child(ui::kicker(palette, "COMPILED TEXT"))
            .child(label(model.name.clone(), 18.0, 710, palette.ink).number_of_lines(1))
            .child(label(
                format!("{} · {}", model.kind.label(), ui::units(length as u64)),
                11.0,
                530,
                palette.muted,
            ))
    });
    view()
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .justify_between()
        .items_center()
        .gap(px(6.0))
        .child(header)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .child(
                    ui::action(palette, "导出文本", Some(TEXT), false, move || {
                        state.export(tab, false)
                    })
                    .test_id("compiled-save-text")
                    .disabled(move || state.io.busy.get() || tab.initial.with(Option::is_none)),
                )
                .child(
                    ui::action(
                        palette,
                        "导出编译文件",
                        Some(DOWNLOAD),
                        true,
                        move || state.export(tab, true),
                    )
                    .test_id("compiled-save-encoded")
                    .disabled(move || {
                        state.io.busy.get() || !tab.model.with(|model| model.encoded_current())
                    }),
                ),
        )
}

fn metrics(tab: TextTab, palette: Palette, narrow: bool) -> View {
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
        view().flex_row().flex_wrap().gap(px(7.0)).children(
            [
                ("输入类型", kind),
                ("明文大小", plain),
                ("密文大小", cipher),
                ("SMF 头", header),
            ]
            .map(|(name, value)| ui::metric(palette, name, value, None, narrow)),
        )
    })
}

fn editor_card(state: Workspace, tab: TextTab, narrow: Memo<bool>) -> View {
    let palette = Palette::current();
    card(palette, 17.0)
        .min_w(px(0.0))
        .gap(px(10.0))
        .p(px(12.0))
        .h(move || {
            px(if narrow.get() {
                365.0
            } else {
                (window().height.0 - 335.0).clamp(370.0, 850.0)
            })
        })
        .flex_grow(move || if narrow.get() { 0.0 } else { 2.25_f32 })
        .bg(move || rgb(Palette::current().surface))
        .border_color(move || rgb(Palette::current().border))
        .child(dynamic(move || {
            ui::panel_heading(Palette::current(), "TEXT", "文本内容", TEXT)
        }))
        .child(dynamic(move || match tab.initial.get() {
            Some(initial) => view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .test_id(&format!("compiled-editor-{}", tab.id))
                .rounded(px(10.0))
                .overflow_hidden()
                .border_1()
                .border_color(move || rgb(Palette::current().border))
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
                        .font_size(Points(12.0))
                        .line_height(Points(19.0))
                        .read_only(move || state.io.busy.get())
                        .styles(move || editor_styles(Palette::current()))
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
                        .gap(px(8.0))
                        .child(label(format!("{count} 字符"), 10.0, 530, palette.muted))
                        .child(label(format!("{lines} 行"), 10.0, 530, palette.muted))
                        .child(tab.model.with(|model| model.invalid_utf8).then(|| {
                            label(
                                "输入含无效 UTF-8，编辑器使用了替换字符",
                                10.0,
                                650,
                                palette.warning,
                            )
                        }))
                })
            },
        ))
}

fn locked_message() -> View {
    let palette = Palette::current();
    card(palette, 10.0)
        .flex_1()
        .justify_center()
        .items_center()
        .p(px(12.0))
        .gap(px(10.0))
        .bg(rgb(palette.card))
        .child(ui::badge(palette, KEY, 42.0))
        .child(label("输入 Seed 后解码", 15.0, 670, palette.ink))
        .child(
            label(
                "解码前保留原始编译文件，不显示密文。",
                11.0,
                530,
                palette.muted,
            )
            .text_center(),
        )
}

fn encoding(state: Workspace, tab: TextTab, palette: Palette) -> View {
    let busy = move || state.io.busy.get();
    card(palette, 17.0)
        .min_w(px(0.0))
        .p(px(12.0))
        .gap(px(11.0))
        .bg(rgb(palette.surface))
        .child(ui::panel_heading(
            palette,
            "PARAMETERS",
            "编解码设置",
            SETTINGS,
        ))
        .child(
            view()
                .gap(px(4.0))
                .child(label("输入类型", 10.0, 550, palette.muted))
                .child(dynamic(move || {
                    let kind = tab.model.with(|model| model.kind);
                    card(palette, 8.0)
                        .flex_row()
                        .p(px(2.0))
                        .gap(px(3.0))
                        .children(
                            [
                                ("原始文本", SourceKind::Plain),
                                ("Compiled", SourceKind::Compiled),
                            ]
                            .map(|(name, choice)| {
                                ui::segment(palette, name, choice == kind, move || {
                                    state.request(Confirmation::Reinterpret(tab, choice));
                                })
                                .disabled(busy)
                            }),
                        )
                })),
        )
        .child(
            view()
                .gap(px(4.0))
                .child(
                    view()
                        .flex_row()
                        .justify_between()
                        .child(label("Seed", 10.0, 620, palette.muted))
                        .child(label("UTF-8", 9.0, 620, palette.faint)),
                )
                .child(
                    input()
                        .label("Seed")
                        .placeholder("输入加密 Seed")
                        .test_id("compiled-seed")
                        .value(move || tab.model.with(|model| model.seed.clone()))
                        .on_change(move |seed: &str| tab.set_seed(seed))
                        .disabled(busy)
                        .w_full()
                        .h(px(36.0))
                        .px(px(9.0))
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                        .text_color(rgb(palette.ink)),
                ),
        )
        .child(
            view()
                .gap(px(4.0))
                .child(label("SMF 头部", 10.0, 550, palette.muted))
                .child(dynamic(move || {
                    let variant = tab.model.with(|model| model.variant);
                    card(palette, 8.0)
                        .flex_row()
                        .p(px(2.0))
                        .gap(px(3.0))
                        .children(
                            [
                                ("32-bit", HeaderVariant::Compact32),
                                ("64-bit", HeaderVariant::Extended64),
                            ]
                            .map(|(name, choice)| {
                                ui::segment(palette, name, choice == variant, move || {
                                    tab.set_variant(choice);
                                })
                                .disabled(busy)
                            }),
                        )
                })),
        )
        .child(ui::level(
            palette,
            "zlib 压缩级别",
            move || tab.model.with(|model| model.level),
            busy,
            move |level| tab.set_level(level),
        ))
        .child(dynamic(move || {
            let (title, glyph) = if tab.initial.with(Option::is_none) {
                ("解码并打开文本", KEY)
            } else if tab.model.with(|model| model.encoded.is_some()) {
                ("应用并重新编码", FILE)
            } else {
                ("编码为 Compiled Text", FILE)
            };
            ui::action(palette, title, Some(glyph), true, move || {
                state.process(tab)
            })
            .test_id("compiled-process")
            .w_full()
            .disabled(move || busy() || tab.model.with(|model| model.seed.is_empty()))
        }))
        .child(label(
            "Seed 仅保存在当前本地标签页中；桌面端和 Web 端都在后台线程处理。",
            10.0,
            520,
            palette.faint,
        ))
}

fn pipeline(tab: TextTab, palette: Palette) -> View {
    let stages = ["UTF-8", "SMF / zlib", "Rijndael-192", "Base64"];
    card(palette, 17.0)
        .min_w(px(0.0))
        .p(px(12.0))
        .gap(px(10.0))
        .bg(rgb(palette.surface))
        .child(ui::panel_heading(palette, "PIPELINE", "格式链路", PIPE))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(5.0))
                .children(stages.into_iter().enumerate().map(|(index, stage)| {
                    view()
                        .flex_row()
                        .gap(px(4.0))
                        .items_center()
                        .child((index > 0).then(|| label("→", 10.0, 530, palette.faint)))
                        .child(
                            card(palette, 6.0)
                                .px(px(5.0))
                                .py(px(3.0))
                                .bg(rgb(palette.control))
                                .child(label(stage, 10.0, 580, palette.muted)),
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
                view().children(
                    [
                        ("Base64 大小", encoded),
                        ("SMF 容器", container),
                        ("输出文件", compiled_output_name(&model.name)),
                    ]
                    .map(|(name, value)| ui::fact(palette, name, value)),
                )
            })
        }))
}

fn confirm(state: Workspace, palette: Palette, change: Confirmation) -> Modal {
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

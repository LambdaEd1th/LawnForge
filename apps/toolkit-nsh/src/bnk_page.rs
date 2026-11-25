use std::{collections::BTreeMap, sync::Arc};

use bnk_archive::{BankChunk, HierarchyKind};
use bnk_tool::model::*;
use nsh_base::editor;
use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    bnk_workspace::{Tab, Workspace},
    file_io::{Tone, with_drop},
    ui::editor::editor_styles,
    ui::workspace::{self as ui, DOWNLOAD, FILE, FOLDER, SHIELD},
    ui::{
        Palette, button, card, dialog::dialog_layer, form::input_field, icon, label,
        list::live_rows,
    },
};

const BANK: &str = "M3 8l9-5 9 5H3Zm2 2v8m5-8v8m4-8v8m5-8v8M3 20h18";
const CHUNKS: &str = "m12 3 9 5-9 5-9-5 9-5Zm-9 9 9 5 9-5M3 16l9 5 9-5";
const TREE: &str = "M10 3h4v4h-4zM12 7v6m-7 3v-3h14v3M3 16h4v4H3zm14 0h4v4h-4z";
const AUDIO: &str =
    "M9 18V5l12-2v13m-12 2a3 3 0 1 0-6 0 3 3 0 0 0 6 0Zm12-2a3 3 0 1 0-6 0 3 3 0 0 0 6 0Z";
const WARNING: &str = "M12 4 3 20h18L12 4Zm0 6v4m0 3h.01";
const PLAY: &str = "m8 5 12 7-12 7V5Z";
const CHECK: &str = "m4 12 5 5 11-11";
const REPLACE: &str = "M4 7h16l-4-4m4 14H4l4 4";
const NEXT: &str = "m9 6 6 6-6 6";
const SECTIONS: [BrowserSection; 4] = [
    BrowserSection::Overview,
    BrowserSection::Chunks,
    BrowserSection::Hierarchy,
    BrowserSection::Media,
];

pub(super) fn page(state: Workspace, palette: Palette, width: f32, height: Memo<f32>) -> View {
    let page = ui::drawer_frame(width, if width <= 480.0 { 5.0 } else { 10.0 }, state.drawer)
        .pt(px(4.0))
        .capture_keys(KeyCapture::keys(
            ["ctrl+s", "cmd+s", "ctrl+o", "cmd+o"]
                .into_iter()
                .filter_map(|binding| Keystroke::parse_with(binding, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if (event.modifiers.cmd || event.modifiers.ctrl)
                && !event.modifiers.alt
                && state.discard.get_untracked().is_none()
            {
                match event.key.as_str() {
                    "o" | "O" => state.choose(),
                    "s" | "S" => {
                        if let Some(tab) = state.active.get_untracked() {
                            state.save(tab);
                        }
                    }
                    _ => {}
                }
            }
        })
        .child(when(
            move || state.tabs.with(|tabs| !tabs.is_empty()),
            move || tabs(state, palette, width),
        ))
        .child(
            ui::workspace_card(palette, state.io, "拖放一个或多个 BNK 以打开")
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => document(state, tab, palette, width, height),
                    None => empty(state, palette),
                }))
                .child(status(state, palette, width <= 720.0)),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .left(px(if width > 720.0 { -12.0 } else { 0.0 }))
                .pointer_events(PointerEvents::None)
                .child(
                    state
                        .drawer
                        .overlay(palette, width, move || drawer(state, palette)),
                ),
        )
        .child(dynamic(move || {
            state.discard.get().map(|tab| discard(state, tab, palette))
        }));
    with_drop(page, "bnk-workspace", state.io, move |files| {
        state.drop_files(files)
    })
}

fn drawer(state: Workspace, palette: Palette) -> View {
    view()
        .gap(px(8.0))
        .child(ui::panel_heading(palette, "SOUNDBANK", "BNK Archive", BANK))
        .child(
            ui::action(palette, "打开 BNK", Some(FOLDER), true, move || {
                state.choose()
            })
            .disabled(move || state.io.busy.get()),
        )
        .child(
            ui::action(
                palette,
                "校验当前 BNK",
                Some(SHIELD),
                false,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.validate(tab);
                    }
                },
            )
            .disabled(move || state.io.busy.get() || state.active.get().is_none()),
        )
        .child(
            ui::action(
                palette,
                "重建并另存当前 BNK",
                Some(DOWNLOAD),
                false,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.save(tab);
                    }
                },
            )
            .disabled(move || state.io.busy.get() || state.active.get().is_none()),
        )
        .child(note(palette, "实验性 · 请保留原文件备份"))
}

fn status(state: Workspace, palette: Palette, compact: bool) -> View {
    view()
        .absolute()
        .left(px(10.0))
        .right(px(10.0))
        .bottom(px(9.0))
        .items_center()
        .pointer_events(PointerEvents::None)
        .z_index(5)
        .child(dynamic(move || {
            state.io.status.get().map(|(message, tone)| {
                let (color, role) = match tone {
                    Tone::Normal => (palette.accent_text, AccessibilityRole::Summary),
                    Tone::Warning => (palette.warning, AccessibilityRole::Summary),
                    Tone::Error => (palette.error, AccessibilityRole::Alert),
                };
                card(palette, 12.0)
                    .when(compact, |v| v.w_full())
                    .max_w(px(520.0))
                    .p(px(7.0))
                    .px(px(11.0))
                    .bg(rgb(palette.card))
                    .child(
                        label(message, 11.0, 540, color)
                            .role(role)
                            .test_id("bnk-status"),
                    )
            })
        }))
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    ui::tab_row(palette).child(
        scroll().horizontal().w_full().h_full().child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .child(each(
                    state.tabs,
                    |tab| tab.id,
                    move |tab, _| {
                        let tab = tab.get_untracked();
                        dynamic(move || {
                            ui::file_tab(
                                palette,
                                tab.doc.with(|doc| doc.name.clone()),
                                state.active.get() == Some(tab),
                                tab.dirty.get(),
                                move || state.activate(tab),
                                move || state.close_request(tab),
                            )
                            .w(px(if width <= 480.0 {
                                150.0
                            } else {
                                260.0
                            }))
                        })
                    },
                ))
                .child(
                    ui::add_tab(palette, move || state.choose())
                        .test_id("bnk-open-tab")
                        .disabled(move || state.io.busy.get()),
                ),
        ),
    )
}

fn empty(state: Workspace, palette: Palette) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .justify_center()
        .items_center()
        .p(px(12.0))
        .child(
            scroll().w_full().max_h(percentage(1.0)).child(
                view()
                    .items_center()
                    .justify_center()
                    .gap(px(11.0))
                    .p(px(12.0))
                    .child(ui::badge(palette, BANK, 65.0))
                    .child(ui::kicker(palette, "EXPERIMENTAL SOUNDBANK WORKSPACE"))
                    .child(label("打开 Wwise BNK", 23.0, 730, palette.ink).text_center())
                    .child(
                        label(
                            "浏览并编辑 BKHD、版本化 HIRC 结构和内嵌 WEM，再重建为新的 SoundBank。",
                            12.0,
                            525,
                            palette.muted,
                        )
                        .text_center()
                        .max_w(px(500.0)),
                    )
                    .child(note(
                        palette,
                        "请保留原文件备份 · 部分插件私有数据只能保留，尚不能进行语义编辑。",
                    ))
                    .child(
                        ui::action(palette, "选择 BNK", Some(FOLDER), true, move || {
                            state.choose()
                        })
                        .test_id("bnk-open")
                        .disabled(move || state.io.busy.get()),
                    )
                    .child(label(
                        "也可以把一个或多个 .bnk 文件拖到这里",
                        10.0,
                        530,
                        palette.faint,
                    )),
            ),
        )
}

fn document(state: Workspace, tab: Tab, palette: Palette, width: f32, height: Memo<f32>) -> View {
    let compact = width <= 720.0;
    let medium = width <= 1006.0;
    let content = view()
        .when(!compact, |v| v.flex_1())
        .min_h(px(0.0))
        .min_w(px(0.0))
        .p(px(if compact { 7.0 } else { 12.0 }))
        .gap(px(8.0))
        .child(dynamic(move || banner(&tab.doc.get(), palette, compact)))
        .child(dynamic(move || metrics(&tab.doc.get(), palette, compact)))
        .child(if medium {
            let panes = view()
                .min_h(px(0.0))
                .gap(px(9.0))
                .when(!compact, |v| v.flex_1());
            let browser_row = view()
                .gap(px(9.0))
                .min_h(px(0.0))
                .when(!compact, |v| v.flex_row().flex_grow(1.0))
                .child(navigation(tab, palette, width))
                .child(browser(tab, palette, compact).when(compact, |v| {
                    v.h(move || px((height.get() * 0.58).clamp(360.0, 640.0)))
                        .flex_shrink_0()
                }));
            panes.child(browser_row).child(
                inspector(state, tab, palette, compact, !compact).when(!compact, |v| {
                    v.h(move || px((height.get() * 0.29).clamp(195.0, 294.0)))
                }),
            )
        } else {
            view()
                .flex_row()
                .gap(px(9.0))
                .flex_1()
                .min_h(px(0.0))
                .child(navigation(tab, palette, width))
                .child(browser(tab, palette, false))
                .child(
                    inspector(state, tab, palette, false, false)
                        .w(px((width * 0.29).clamp(270.0, 450.0)))
                        .flex_shrink_0(),
                )
        });
    if compact {
        view()
            .flex_1()
            .min_h(px(0.0))
            .child(scroll().flex_1().min_h(px(0.0)).w_full().child(content))
    } else {
        content
    }
}

fn banner(doc: &BankDocument, palette: Palette, compact: bool) -> View {
    let color = if doc.parse_mode == ParseMode::Strict {
        palette.accent_text
    } else {
        palette.warning
    };
    card(palette, 14.0).flex_row().items_center().gap(px(8.0))
        .bg(rgba((palette.warning << 8) | 0x18))
        .border_color(rgba((palette.warning << 8) | 0x51))
        .flex_shrink_0().p(px(8.0))
        .child(view().w(px(33.0)).h(px(33.0)).flex_shrink_0().rounded(px(11.0))
            .items_center().justify_center().bg(rgba((palette.warning << 8) | 0x24))
            .child(icon(WARNING, palette.warning, 16.0)))
        .child(view().flex_1().min_w(px(0.0)).gap(px(3.0))
            .child(label("BNK Archive 目前是实验性功能", 11.0, 680, palette.ink))
            .child((!compact).then(|| label("编辑后会完整重建 BNK，而不是原位修改。未知块会保留；保存前仍请备份并校验游戏内行为。", 10.0, 525, palette.muted))))
        .child(view().rounded(px(8.0)).px(px(7.0)).py(px(4.0)).flex_shrink_0()
            .bg(rgba((color << 8) | 0x23))
            .child(label(doc.parse_mode.label(), 9.0, 720, color).test_id("bnk-parse-mode")))
}

fn metrics(doc: &BankDocument, palette: Palette, compact: bool) -> View {
    let values = [
        ("Wwise 版本", doc.bank.version().number().to_string(), FILE),
        ("数据块", doc.chunks.len().to_string(), CHUNKS),
        ("HIRC 对象", doc.hierarchy.len().to_string(), TREE),
        ("内嵌 WEM", doc.media.len().to_string(), AUDIO),
    ];
    let row = |start: usize, end: usize| {
        view()
            .flex_row()
            .gap(px(8.0))
            .children(values[start..end].iter().map(|(name, value, glyph)| {
                ui::metric(palette, name, value.clone(), Some(glyph), false)
            }))
    };
    if compact {
        view()
            .gap(px(7.0))
            .flex_shrink_0()
            .child(row(0, 2))
            .child(row(2, 4))
    } else {
        row(0, 4).flex_shrink_0()
    }
}

fn section_icon(section: BrowserSection) -> &'static str {
    match section {
        BrowserSection::Overview => BANK,
        BrowserSection::Chunks => CHUNKS,
        BrowserSection::Hierarchy => TREE,
        BrowserSection::Media => AUDIO,
    }
}

fn panel(palette: Palette) -> View {
    card(palette, 18.0)
        .bg(rgb(palette.surface))
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
}

fn heading(palette: Palette, eyebrow: &'static str, title: &'static str) -> View {
    view()
        .gap(px(3.0))
        .px(px(12.0))
        .py(px(10.0))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(ui::kicker(palette, eyebrow))
        .child(label(title, 14.0, 710, palette.ink))
}

fn navigation(tab: Tab, palette: Palette, width: f32) -> View {
    let compact = width <= 720.0;
    let entries = move |sections: &[BrowserSection]| {
        sections
            .iter()
            .copied()
            .map(|section| {
                dynamic(move || {
                    let selected = tab.section.get() == section;
                    let glyph = section_icon(section);
                    let count = tab.doc.with(|doc| match section {
                        BrowserSection::Overview => "SoundBank 信息".into(),
                        BrowserSection::Chunks => format!("{} 项", doc.chunks.len()),
                        BrowserSection::Hierarchy => format!("{} 项", doc.hierarchy.len()),
                        BrowserSection::Media => format!("{} 项", doc.media.len()),
                    });
                    button(section.label(), move || tab.select_section(section))
                        .test_id("bnk-section")
                        .focusable(true)
                        .flex_shrink_0()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(6.0))
                        .h(px(if compact { 35.0 } else { 46.0 }))
                        .when(compact, |v| v.flex_grow(1.0).justify_center())
                        .when(!compact, |v| v.justify_start().w_full())
                        .rounded(px(9.0))
                        .bg(rgb(if selected {
                            palette.accent_soft
                        } else {
                            palette.surface
                        }))
                        .hover(move |style| {
                            style.bg(rgb(if selected {
                                palette.accent_soft
                            } else {
                                palette.control
                            }))
                        })
                        .accessibility_state(AccessibilityState {
                            selected,
                            ..Default::default()
                        })
                        .child(
                            icon(
                                glyph,
                                if selected {
                                    palette.accent_text
                                } else {
                                    palette.muted
                                },
                                14.0,
                            )
                            .flex_shrink_0(),
                        )
                        .child(
                            view()
                                .min_w(px(0.0))
                                .when(!compact, |v| v.flex_1())
                                .child(
                                    label(section.label(), 11.0, 670, palette.ink)
                                        .number_of_lines(1),
                                )
                                .child((!compact).then(|| label(count, 10.0, 530, palette.muted))),
                        )
                        .child((!compact).then(|| icon(NEXT, palette.faint, 11.0)))
                })
            })
            .collect::<Vec<_>>()
    };
    if compact {
        let row =
            |items: &[BrowserSection]| view().flex_row().gap(px(4.0)).children(entries(items));
        panel(palette)
            .p(px(4.0))
            .gap(px(4.0))
            .flex_shrink_0()
            .child(row(if width <= 480.0 {
                &SECTIONS[..2]
            } else {
                &SECTIONS[..]
            }))
            .child((width <= 480.0).then(|| row(&SECTIONS[2..])))
    } else {
        panel(palette)
            .w(px((width * 0.18).clamp(170.0, 240.0)))
            .flex_shrink_0()
            .child(heading(palette, "BANK", "结构"))
            .child(
                scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(view().p(px(6.0)).gap(px(4.0)).children(entries(&SECTIONS))),
            )
            .child(dynamic(move || {
                let doc = tab.doc.get();
                card(palette, 11.0)
                    .m(px(7.0))
                    .p(px(7.0))
                    .gap(px(4.0))
                    .child(ui::kicker(palette, "BKHD"))
                    .child(label(doc.name.clone(), 11.0, 675, palette.ink).number_of_lines(1))
                    .child(
                        label(
                            format!(
                                "ID {} · {}",
                                doc.bank.header.id,
                                format_bytes(doc.source_bytes.len())
                            ),
                            10.0,
                            530,
                            palette.muted,
                        )
                        .number_of_lines(1),
                    )
            }))
    }
}

fn browser(tab: Tab, palette: Palette, compact: bool) -> View {
    panel(palette)
        .when(!compact, |v| v.flex_1())
        .test_id("bnk-browser")
        .child(dynamic(move || {
            let section = tab.section.get();
            if section == BrowserSection::Overview {
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(heading(palette, "BROWSER", section.label()))
                    .child(
                        scroll()
                            .flex_1()
                            .min_h(px(0.0))
                            .child(dynamic(move || overview(&tab.doc.get(), palette))),
                    )
            } else {
                browser_list(tab, section, palette, compact)
            }
        }))
}

fn browser_list(tab: Tab, section: BrowserSection, palette: Palette, compact: bool) -> View {
    let found = computed(move || {
        visible_rows(
            &tab.doc.get(),
            section,
            &tab.query.get(),
            tab.sort.get(),
            tab.page.get(),
        )
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(heading(palette, "BROWSER", section.label()))
        .child(
            view()
                .px(px(9.0))
                .py(px(6.0))
                .gap(px(6.0))
                .flex_shrink_0()
                .when(!compact, |v| v.flex_row().items_center())
                .child(
                    input_field(
                        palette,
                        "搜索 ID、类型或块…",
                        tab.query,
                        move || tab.page.set(0),
                    )
                    .flex_1()
                    .test_id("bnk-search"),
                )
                .child(
                    view().flex_row().gap(px(4.0)).children(
                        [
                            ("名称", BrowserSortKey::Name),
                            ("类型", BrowserSortKey::Type),
                            ("大小", BrowserSortKey::Size),
                        ]
                        .map(|(name, key)| {
                            button(name, move || {
                                batch(|| {
                                    tab.sort.update(|sort| *sort = sort.toggled(key));
                                    tab.page.set(0);
                                })
                            })
                            .h(px(30.0))
                            .px(px(6.0))
                            .rounded(px(7.0))
                            .bg(rgb(palette.card))
                            .focusable(true)
                            .child(dynamic(move || {
                                label(
                                    format!("{name} {}", tab.sort.get().indicator(key)),
                                    10.0,
                                    650,
                                    palette.muted,
                                )
                            }))
                        }),
                    ),
                ),
        )
        .child(when(
            move || found.with(|(rows, _)| !rows.is_empty()),
            move || {
                live_rows(
                    move || found.with(|(rows, _)| rows.len()),
                    44.0,
                    move |i| {
                        found
                            .with(|(rows, _)| rows.get(i).cloned())
                            .map_or_else(view, |row| browser_row(tab, palette, row, compact))
                    },
                )
            },
        ))
        .child(when(
            move || found.with(|(rows, _)| rows.is_empty()),
            move || {
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .p(px(8.0))
                    .child(ui::badge(palette, FILE, 35.0))
                    .child(label("没有匹配项", 13.0, 695, palette.ink))
                    .child(label(
                        "尝试清除搜索文本或切换分类。",
                        11.0,
                        530,
                        palette.muted,
                    ))
            },
        ))
        .child(when(
            move || found.with(|(_, total)| *total > ROW_PAGE_SIZE),
            move || {
                let count = move || found.with(|(_, total)| total.div_ceil(ROW_PAGE_SIZE));
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(5.0))
                    .px(px(8.0))
                    .py(px(4.0))
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    .child(
                        ui::action(palette, "上一页", None, false, move || {
                            tab.page.update(|page| *page = page.saturating_sub(1))
                        })
                        .disabled(move || tab.page.get() == 0),
                    )
                    .child(dynamic(move || {
                        label(
                            format!(
                                "第 {} / {} 页 · {} 项",
                                tab.page.get() + 1,
                                count(),
                                found.with(|(_, total)| *total)
                            ),
                            10.0,
                            590,
                            palette.muted,
                        )
                    }))
                    .child(
                        ui::action(palette, "下一页", None, false, move || {
                            tab.page.update(|page| *page += 1)
                        })
                        .disabled(move || tab.page.get() + 1 >= count()),
                    )
            },
        ))
}

fn browser_row(tab: Tab, palette: Palette, row: RowModel, compact: bool) -> View {
    let selection = row.selection;
    let glyph = match row.glyph {
        "audio" => AUDIO,
        "hierarchy" => TREE,
        _ => CHUNKS,
    };
    button(row.title.clone(), move || tab.selection.set(selection))
        .test_id("bnk-row")
        .focusable(true)
        .w_full()
        .min_w(px(0.0))
        .h(px(44.0))
        .flex_row()
        .items_center()
        .justify_start()
        .px(px(10.0))
        .gap(px(8.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .bg(move || {
            rgb(if tab.selection.get() == selection {
                palette.accent_soft
            } else {
                palette.surface
            })
        })
        .hover(move |style| style.bg(rgb(palette.control)))
        .child(ui::badge(palette, glyph, 28.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(label(row.title, 11.0, 670, palette.ink).number_of_lines(1))
                .child(
                    label(
                        format!("{} · {}", row.type_label, row.detail),
                        10.0,
                        530,
                        palette.muted,
                    )
                    .number_of_lines(1),
                ),
        )
        .child((!compact).then(|| label(row.meta, 10.0, 565, palette.muted).flex_shrink_0()))
}

fn overview(doc: &BankDocument, palette: Palette) -> View {
    let mut kinds = BTreeMap::new();
    for summary in &doc.hierarchy {
        *kinds
            .entry(hierarchy_kind_label(summary.kind))
            .or_insert(0_u32) += 1;
    }
    view()
        .p(px(9.0))
        .gap(px(8.0))
        .child(properties(
            palette,
            "SoundBank header",
            [
                ("文件", doc.name.clone()),
                ("Bank ID", doc.bank.header.id.to_string()),
                ("语言", doc.bank.header.language.to_string()),
                ("Wwise 版本", doc.bank.version().number().to_string()),
                ("源文件大小", format_bytes(doc.source_bytes.len())),
                ("解析策略", doc.parse_mode.label().into()),
            ],
        ))
        .child(
            section_card(palette, "HIRC composition").child(if kinds.is_empty() {
                label("该 SoundBank 不包含 HIRC 对象。", 11.0, 530, palette.muted).into_element()
            } else {
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children(kinds.into_iter().take(12).map(|(kind, count)| {
                        card(palette, 7.0).px(px(6.0)).py(px(4.0)).child(label(
                            format!("{count} {kind}"),
                            10.0,
                            575,
                            palette.ink,
                        ))
                    }))
                    .into_element()
            }),
        )
        .child(doc.strict_error.as_ref().map(|error| {
            section_card(palette, "严格解析没有通过")
                .test_id("bnk-fallback")
                .child(label(error.clone(), 11.0, 520, palette.warning))
                .child(label(
                    "当前内容以保留模式载入；未知或异常块会按原始字节保留。",
                    10.0,
                    525,
                    palette.muted,
                ))
        }))
}

fn inspector(state: Workspace, tab: Tab, palette: Palette, compact: bool, split: bool) -> View {
    panel(palette)
        .test_id("bnk-inspector")
        .flex_shrink_0()
        .child(dynamic(move || {
            heading(
                palette,
                "INSPECTOR",
                match tab.selection.get() {
                    BankSelection::Overview => "SoundBank",
                    BankSelection::Chunk(_) => "数据块",
                    BankSelection::Hierarchy { .. } => "HIRC 对象",
                    BankSelection::Media { .. } => "内嵌媒体",
                },
            )
        }))
        .child(if compact {
            view().child(dynamic(move || {
                inspector_content(state, tab, palette, false)
            }))
        } else {
            view()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    scroll()
                        .flex_1()
                        .min_h(px(0.0))
                        .w_full()
                        .child(dynamic(move || {
                            inspector_content(state, tab, palette, split)
                        })),
                )
        })
}

fn inspector_content(state: Workspace, tab: Tab, palette: Palette, split: bool) -> View {
    let content = view().p(px(9.0)).gap(px(8.0));
    match tab.selection.get() {
        BankSelection::Overview => content
            .when(split, |v| v.flex_row().items_start())
            // Keep the form mounted when a submission updates the bank.
            .child(dynamic(move || {
                let doc = tab.doc.get();
                properties(
                    palette,
                    "SoundBank",
                    [
                        ("名称", doc.name.clone()),
                        ("版本", doc.bank.version().number().to_string()),
                        (
                            "Header 扩展",
                            format_bytes(doc.bank.header.header_expand.len()),
                        ),
                        ("解析模式", doc.parse_mode.label().into()),
                    ],
                )
                .when(split, |v| v.flex_1())
            }))
            .child(header_editor(state, tab, palette).when(split, |v| v.flex_1())),
        BankSelection::Chunk(index) => {
            let doc = tab.doc.get();
            let Some(summary) = doc.chunks.get(index) else {
                return content.child(missing(palette));
            };
            content
                .when(split, |v| v.flex_row().items_start())
                .child(
                    properties(
                        palette,
                        "Chunk",
                        [
                            ("标识", summary.title.clone()),
                            ("顺序", format!("#{}", index + 1)),
                            ("内容", summary.detail.clone()),
                        ],
                    )
                    .when(split, |v| v.flex_1()),
                )
                .child(chunk_content(&doc.bank.chunks[index], palette).when(split, |v| v.flex_1()))
        }
        BankSelection::Hierarchy {
            chunk_index,
            object_index,
        } => {
            let doc = tab.doc.get();
            let Some(object) = hierarchy_object(&doc.bank, chunk_index, object_index) else {
                return content.child(missing(palette));
            };
            content
                .when(split, |v| v.flex_row().items_start())
                .child(
                    properties(
                        palette,
                        "HIRC object",
                        [
                            ("对象 ID", object.id.to_string()),
                            ("类型", hierarchy_kind_label(object.kind).into()),
                            ("类型码", format!("0x{:02X}", object.type_code)),
                            ("摘要", hierarchy_object_detail(object, doc.bank.version())),
                        ],
                    )
                    .when(split, |v| v.flex_1()),
                )
                .child(
                    hirc_editor(
                        state,
                        tab,
                        palette,
                        (chunk_index, object_index),
                        hierarchy_json(object),
                    )
                    .when(split, |v| v.flex_grow(1.8)),
                )
        }
        BankSelection::Media {
            index_chunk,
            entry_index,
        } => {
            let doc = tab.doc.get();
            let Some(media) = doc
                .media
                .iter()
                .find(|media| media.index_chunk == index_chunk && media.entry_index == entry_index)
            else {
                return content.child(missing(palette));
            };
            content
                .when(split, |v| v.flex_row().items_start())
                .child(
                    properties(
                        palette,
                        "Embedded WEM",
                        [
                            ("媒体 ID", media.id.to_string()),
                            ("DATA 偏移", media.offset.to_string()),
                            ("大小", format_bytes(media.size as usize)),
                            (
                                "数据状态",
                                if media.data_chunk.is_some() {
                                    "可读取"
                                } else {
                                    "缺少相邻 DATA"
                                }
                                .into(),
                            ),
                        ],
                    )
                    .when(split, |v| v.flex_1()),
                )
                .child(media_actions(state, tab, palette, media).when(split, |v| v.flex_1()))
        }
    }
}

fn header_editor(state: Workspace, tab: Tab, palette: Palette) -> View {
    let field = |name, value, test| {
        view()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .child(label(name, 10.0, 575, palette.muted).flex_1())
            .child(
                input_field(palette, name, value, || {})
                    .keyboard_type(KeyboardType::Number)
                    .submit_behavior(SubmitBehavior::Submit)
                    .on_submit(move |_: &str| state.edit_header(tab))
                    .text_right()
                    .w(percentage(0.55))
                    .flex_shrink_0()
                    .h(px(37.0))
                    .test_id(test)
                    .disabled(move || state.io.busy.get()),
            )
    };
    section_card(palette, "Editable BKHD")
        .bg(rgba((palette.accent_soft << 8) | 0x53))
        .border_color(rgba((palette.accent << 8) | 0x45))
        .gap(px(7.0))
        .child(field("Bank ID", tab.bank_id, "bnk-bank-id"))
        .child(field("语言 / Language ID", tab.language, "bnk-language"))
        .child(
            ui::action(
                palette,
                "应用 BKHD 更改",
                Some(CHECK),
                true,
                move || state.edit_header(tab),
            )
            .disabled(move || state.io.busy.get()),
        )
        .child(label(
            "BKHD 更改会进入当前标签的待保存状态；版本和 Header 扩展暂不允许从 GUI 修改。",
            10.0,
            525,
            palette.muted,
        ))
}

fn hirc_editor(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    key: (usize, usize),
    initial: String,
) -> View {
    let initial: Arc<str> = initial.into();
    let baseline = initial.clone();
    let version = signal(0_u32);
    section_card(palette, "Version-aware structure")
        .child(dynamic(move || {
            // Do not track draft edits here. Remount only on a deliberate Reset
            // or after the underlying selected object changes.
            version.get();
            let start = tab
                .hirc_drafts
                .with_untracked(|drafts| drafts.get(&key).cloned())
                .unwrap_or_else(|| baseline.clone());
            let baseline = baseline.clone();
            view()
                .w_full()
                .h(px(225.0))
                .min_w(px(0.0))
                .rounded(px(8.0))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(palette.border))
                .test_id("bnk-hirc-editor")
                .child(
                    editor()
                        .default_value(SharedString::from(start.to_string()))
                        .language("json")
                        .accessibility_label("HIRC JSON 编辑器")
                        .soft_wrap(true)
                        .line_numbers(false)
                        .folding(false)
                        .indent_guides(false)
                        .font_size(Points(11.0))
                        .line_height(Points(17.0))
                        .read_only(move || state.io.busy.get())
                        .styles(editor_styles(palette))
                        .on_change(move |text: &SharedString| {
                            tab.hirc_drafts.update(|drafts| {
                                if text.as_str() == baseline.as_ref() {
                                    drafts.remove(&key);
                                } else {
                                    drafts.insert(key, Arc::from(text.as_str()));
                                }
                            });
                        })
                        .size_full(),
                )
        }))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(5.0))
                .child(
                    ui::action(palette, "重置", None, false, move || {
                        tab.hirc_drafts.update(|drafts| {
                            drafts.remove(&key);
                        });
                        version.update(|count| *count = count.wrapping_add(1));
                    })
                    .disabled(move || state.io.busy.get()),
                )
                .child(
                    ui::action(palette, "应用 JSON", Some(CHECK), true, move || {
                        let draft = tab
                            .hirc_drafts
                            .with_untracked(|drafts| drafts.get(&key).cloned());
                        state.edit_hierarchy(
                            tab,
                            key.0,
                            key.1,
                            draft.as_deref().unwrap_or(&initial),
                        );
                    })
                    .disabled(move || state.io.busy.get()),
                ),
        )
        .child(label(
            "对象会先反序列化并通过 bnk-archive 结构校验，成功后才进入待保存状态。",
            10.0,
            525,
            palette.muted,
        ))
}

fn media_actions(state: Workspace, tab: Tab, palette: Palette, media: &MediaSummary) -> View {
    let disabled = media.data_chunk.is_none() || media.size == 0;
    let blocked = move || disabled || state.io.busy.get();
    let (open, save, replace) = (media.clone(), media.clone(), media.clone());
    view()
        .gap(px(6.0))
        .child(
            ui::action(
                palette,
                "在 WEM Audio 中打开",
                Some(PLAY),
                true,
                move || state.open_media(tab, open.clone()),
            )
            .disabled(blocked),
        )
        .child(
            ui::action(palette, "提取 WEM", Some(DOWNLOAD), false, move || {
                state.export_media(tab, save.clone())
            })
            .disabled(blocked),
        )
        .child(
            ui::action(palette, "替换 WEM", Some(REPLACE), false, move || {
                state.replace_media(tab, replace.clone())
            })
            .disabled(blocked),
        )
        .child(note(
            palette,
            "替换时仅重建该 DIDX/DATA 对，并采用 16 字节 WEM 对齐；其他块和媒体顺序保持不变。",
        ))
}

fn chunk_content(chunk: &BankChunk, palette: Palette) -> View {
    match chunk {
        BankChunk::MediaIndex(entries) => properties(
            palette,
            "Media index",
            [
                ("条目", entries.len().to_string()),
                (
                    "载荷总量",
                    ui::units(entries.iter().map(|entry| u64::from(entry.size)).sum()),
                ),
            ],
        ),
        BankChunk::MediaData(data) => properties(
            palette,
            "Media data",
            [("原始数据", format_bytes(data.len()))],
        ),
        BankChunk::Plugins(plugins) => properties(
            palette,
            "Plugins",
            std::iter::once(("插件", plugins.len().to_string())).chain(
                plugins
                    .iter()
                    .take(8)
                    .map(|plugin| ("ID", format!("{} · {}", plugin.id, plugin.library))),
            ),
        ),
        BankChunk::GameSynchronization(settings) => properties(
            palette,
            "Game synchronization",
            [
                ("State groups", settings.state_groups.len().to_string()),
                ("Switch groups", settings.switch_groups.len().to_string()),
                (
                    "Game parameters",
                    settings.game_parameters.len().to_string(),
                ),
                ("最大 voices", settings.maximum_voice_instances.to_string()),
            ],
        ),
        BankChunk::Hierarchy(objects) => properties(
            palette,
            "Hierarchy",
            [
                ("对象", objects.len().to_string()),
                (
                    "未知类型",
                    objects
                        .iter()
                        .filter(|object| object.kind == HierarchyKind::Unknown)
                        .count()
                        .to_string(),
                ),
            ],
        ),
        BankChunk::References(refs) => properties(
            palette,
            "References",
            [
                ("记录", refs.entries.len().to_string()),
                ("标记", refs.marker.to_string()),
            ],
        ),
        BankChunk::Environments(_) => {
            note(palette, "ENVS 包含 obstruction 与 occlusion 曲线设置。")
        }
        BankChunk::Platform(platform) => {
            properties(palette, "Platform", [("平台", platform.name.clone())])
        }
        BankChunk::Unknown(raw) => view()
            .gap(px(6.0))
            .child(properties(
                palette,
                "Raw chunk",
                [("原始字节", format_bytes(raw.data.len()))],
            ))
            .child(note(
                palette,
                "未知块会原样保留，实验性界面不会修改其内容。",
            )),
    }
}

fn section_card(palette: Palette, title: &'static str) -> View {
    card(palette, 11.0)
        .min_w(px(0.0))
        .p(px(8.0))
        .gap(px(4.0))
        .child(ui::kicker(palette, title))
}

fn properties(
    palette: Palette,
    title: &'static str,
    facts: impl IntoIterator<Item = (&'static str, String)>,
) -> View {
    section_card(palette, title).children(
        facts
            .into_iter()
            .map(|(key, value)| ui::fact(palette, key, value)),
    )
}

fn note(palette: Palette, text: &'static str) -> View {
    card(palette, 10.0)
        .p(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .child(icon(WARNING, palette.warning, 14.0).flex_shrink_0())
        .child(label(text, 10.0, 550, palette.muted).min_w(px(0.0)))
}

fn missing(palette: Palette) -> View {
    note(palette, "所选条目已经不存在。")
}

fn discard(state: Workspace, tab: Tab, palette: Palette) -> Modal {
    dialog_layer("未保存的修改", move || state.discard.set(None)).child(
        card(palette, 18.0)
            .w_full()
            .max_w(px(400.0))
            .p(px(16.0))
            .gap(px(9.0))
            .test_id("bnk-discard")
            .child(label("未保存的修改", 16.0, 710, palette.ink))
            .child(label(
                format!(
                    "{} 有未保存的修改。要放弃修改并关闭吗？",
                    tab.doc.with_untracked(|doc| doc.name.clone())
                ),
                12.0,
                530,
                palette.muted,
            ))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(7.0))
                    .child(ui::action(palette, "取消", None, false, move || {
                        state.discard.set(None)
                    }))
                    .child(ui::action(palette, "放弃修改", None, true, move || {
                        state.close(tab)
                    })),
            ),
    )
}

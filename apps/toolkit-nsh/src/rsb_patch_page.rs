use std::sync::Arc;

use nsh_base::{
    DataTableCell, DataTableColumn, DataTableHeaderCell, DataTableRows, DataTableSelection,
    DataTableStyles, data_table,
};
use nsh_core::{Color, PropertyValue, StyleKey, element::Style, keymap::Keystroke, prelude::*};
use rsb_patch_worker::{PatchMode, PatchRecordSummary, PatchSummary};

use crate::{
    file_io::with_drop,
    rsb_patch_workspace::{
        ARCHIVE_ACCEPT, Input, PATCH_ACCEPT, RECORD_PAGE, Tab, Workflow, Workspace,
    },
    ui::workspace::{self as ui, ARCHIVE, DOWNLOAD, FILE, FOLDER},
    ui::{Palette, button, card, dialog::dialog_layer, form::input_field, icon, label},
};

const DIFFERENCE: &str = "M4 6h16m-16 6h11m-11 6h16m-2-8v4";
const APPLY: &str = "M3 12h15m-5-5 5 5-5 5m8-13v16";
const CHECK: &str = "m5 12 4 4L19 6";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";
const PACKAGE: &str = "m12 3 8 4.5v9L12 21l-8-4.5v-9L12 3Zm0 9v9M4 7.5l8 4.5 8-4.5";
const SEARCH: &str = "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0Zm-2 4 6 6";

pub fn page(state: Workspace, palette: Palette, width: f32) -> View {
    let page = ui::drawer_frame(width, 10.0, state.drawer)
        .pt(px(3.0))
        .pr(px(if width > 720.0 { 10.0 } else { 8.0 }))
        .gap(px(10.0))
        .capture_keys(KeyCapture::keys(
            ["ctrl+o", "cmd+o", "ctrl+s", "cmd+s"]
                .into_iter()
                .filter_map(|binding| Keystroke::parse_with(binding, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if (event.modifiers.cmd || event.modifiers.ctrl)
                && !event.modifiers.alt
                && state.draft.workflow.get_untracked().is_none()
            {
                match event.key.as_str() {
                    "o" | "O" => state.choose(),
                    "s" | "S" => {
                        if let Some(tab) = state.active.get_untracked() {
                            state.export(tab);
                        }
                    }
                    _ => {}
                }
            }
        })
        .child(when(
            move || state.tabs.with(|tabs| !tabs.is_empty()),
            move || tabs(state, palette),
        ))
        .child(
            ui::workspace_card(palette, state.io, "松开以打开 RSBP 补丁")
                .rounded(px(18.0))
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => document(tab, palette, width),
                    None => empty(state, palette),
                }))
                .child(when(
                    move || state.draft.workflow.get().is_none(),
                    move || ui::status(state.io, palette).test_id("rsb-patch-status"),
                )),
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
                        .overlay(palette, width, move || drawer_actions(state, palette)),
                ),
        )
        .child(dynamic(move || {
            state
                .draft
                .workflow
                .get()
                .map(|workflow| workflow_dialog(state, workflow, palette, width))
        }));
    with_drop(page, "rsb-patch-workspace", state.io, move |files| {
        state.open(files)
    })
}

fn tabs(state: Workspace, palette: Palette) -> View {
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
                                tab.summary().name.clone(),
                                state.active.get() == Some(tab),
                                false,
                                move || {
                                    state.active.set(Some(tab));
                                    if !state.io.busy.get_untracked() {
                                        state.io.status.set(None);
                                    }
                                },
                                move || state.close(tab),
                            )
                            .w(px(260.0))
                        })
                    },
                ))
                .child(
                    ui::add_tab(palette, move || state.choose())
                        .test_id("rsb-patch-open-tab")
                        .disabled(move || state.io.busy.get()),
                ),
        ),
    )
}

fn drawer_actions(state: Workspace, palette: Palette) -> View {
    view()
        .gap(px(8.0))
        .child(
            ui::action(palette, "打开 RSBP", Some(FOLDER), false, move || {
                state.choose()
            })
            .disabled(move || state.io.busy.get()),
        )
        .child(
            ui::action(
                palette,
                "创建补丁",
                Some(DIFFERENCE),
                false,
                move || state.workflow(Workflow::Create, None),
            )
            .disabled(move || state.io.busy.get()),
        )
        .child(
            ui::action(palette, "应用补丁", Some(APPLY), false, move || {
                state.workflow(Workflow::Apply, state.active.get_untracked())
            })
            .disabled(move || state.io.busy.get()),
        )
        .child(
            ui::action(palette, "导出补丁", Some(DOWNLOAD), true, move || {
                if let Some(tab) = state.active.get_untracked() {
                    state.export(tab);
                }
            })
            .disabled(move || state.io.busy.get() || state.active.get().is_none()),
        )
        .child(dynamic(move || {
            let count = state
                .active
                .get()
                .map_or(0, |tab| tab.summary().packet_count);
            label(format!("RSBP · {count} RSG"), 10.0, 650, palette.muted)
        }))
}

fn empty(state: Workspace, palette: Palette) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .p(px(16.0))
        .child(
            view()
                .flex_row()
                .gap(px(11.0))
                .items_center()
                .mb(px(9.0))
                .child(format_tile(palette, "RSB", false))
                .child(icon(DIFFERENCE, palette.muted, 18.0))
                .child(format_tile(palette, "RSBP", true)),
        )
        .child(ui::kicker(palette, "RESOURCE STREAM BUNDLE PATCH"))
        .child(label("创建、检查或应用 RSB 补丁", 22.0, 740, palette.ink).text_center())
        .child(
            label(
                "补丁使用规范化 RSBP 容器与 VCDIFF，可选择直接处理已压缩 RSG，或使用 raw packet 模式。",
                11.0,
                540,
                palette.muted,
            )
            .text_center(),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .justify_center()
                .gap(px(7.0))
                .mt(px(7.0))
                .child(
                    ui::action(palette, "打开补丁", Some(FOLDER), true, move || state.choose())
                        .disabled(move || state.io.busy.get()),
                )
                .child(
                    ui::action(palette, "创建补丁", Some(DIFFERENCE), false, move || {
                        state.workflow(Workflow::Create, None)
                    })
                    .disabled(move || state.io.busy.get()),
                )
                .child(
                    ui::action(palette, "应用补丁", Some(APPLY), false, move || {
                        state.workflow(Workflow::Apply, None)
                    })
                    .disabled(move || state.io.busy.get()),
                ),
        )
}

fn format_tile(palette: Palette, format: &'static str, accent: bool) -> View {
    card(palette, 15.0)
        .h(px(54.0))
        .w(px(73.0))
        .items_center()
        .justify_center()
        .bg(rgb(if accent {
            palette.accent_soft
        } else {
            palette.surface
        }))
        .child(label(
            format,
            14.0,
            760,
            if accent {
                palette.accent_text
            } else {
                palette.muted
            },
        ))
}

fn document(tab: Tab, palette: Palette, width: f32) -> View {
    let summary = tab.summary();
    let items = [
        (
            "补丁大小",
            ui::units(summary.container_size),
            format!("VCDIFF {}", ui::units(summary.total_delta_size)),
            ARCHIVE,
        ),
        (
            "目标归档",
            ui::units(summary.target_archive_size),
            "重建后的有效大小".to_string(),
            APPLY,
        ),
        (
            "RSG 记录",
            summary.packet_count.to_string(),
            format!("{} 个发生变化", summary.changed_packet_count),
            DIFFERENCE,
        ),
        (
            "信息区",
            if summary.information_changed {
                "已变化"
            } else {
                "未变化"
            }
            .to_string(),
            ui::units(summary.information_delta_size),
            FILE,
        ),
    ];
    let compact_metrics = width <= 980.0;
    let metric_row = |items: &[(&'static str, String, String, &'static str)]| {
        view()
            .flex_row()
            .gap(px(8.0))
            .children(items.iter().map(|(name, value, detail, glyph)| {
                metric(
                    palette,
                    name,
                    value.clone(),
                    detail.clone(),
                    glyph,
                    width > 520.0,
                )
            }))
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .p(px(10.0))
        .gap(px(10.0))
        .child(metric_row(if compact_metrics {
            &items[..2]
        } else {
            &items
        }))
        .child(compact_metrics.then(|| metric_row(&items[2..])))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .gap(px(10.0))
                .child(records(tab, summary.clone(), palette, width))
                .child((width > 720.0).then(|| {
                    details(
                        tab,
                        summary,
                        palette,
                        if compact_metrics {
                            220.0
                        } else {
                            (width - 50.0) * (0.3 / 1.3)
                        },
                    )
                })),
        )
}

fn metric(
    palette: Palette,
    name: &'static str,
    value: String,
    detail: String,
    glyph: &'static str,
    show_icon: bool,
) -> View {
    card(palette, 14.0)
        .bg(rgb(palette.surface))
        .h(px(if show_icon { 70.0 } else { 62.0 }))
        .flex_1()
        .min_w(px(0.0))
        .px(px(if show_icon { 11.0 } else { 8.0 }))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(show_icon.then(|| ui::badge(palette, glyph, 34.0)))
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .child(label(name, 10.0, 540, palette.muted))
                .child(label(value, 14.0, 710, palette.ink).number_of_lines(1))
                .child(label(detail, 10.0, 530, palette.muted).number_of_lines(1)),
        )
}

fn records(tab: Tab, summary: Arc<PatchSummary>, palette: Palette, width: f32) -> View {
    let show_size = width > 520.0;
    let total = summary.records.len();
    let all = summary.clone();
    let filtered = computed(move || {
        let query = tab.query.with(|v| v.trim().to_ascii_lowercase());
        all.records
            .iter()
            .enumerate()
            .filter(|(_, record)| {
                query.is_empty() || record.name.to_ascii_lowercase().contains(&query)
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>()
    });
    let displayed = computed(move || {
        let limit = tab.limit.get();
        filtered.with(|indices| indices[..limit.min(indices.len())].to_vec())
    });
    card(palette, 15.0)
        .bg(rgb(palette.surface))
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .child(
            view()
                .when(show_size, |v| v.flex_row().items_center())
                .gap(px(12.0))
                .px(px(12.0))
                .py(px(10.0))
                .flex_shrink_0()
                .child(
                    view()
                        .min_w(px(110.0))
                        .flex_shrink_0()
                        .gap(px(2.0))
                        .child(label("Packet records", 11.0, 700, palette.ink))
                        .child(dynamic(move || {
                            label(
                                format!("{} / {total}", filtered.with(Vec::len)),
                                9.0,
                                540,
                                palette.muted,
                            )
                        })),
                )
                .child(
                    card(palette, 11.0)
                        .when(show_size, |v| v.flex_1())
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .pl(px(9.0))
                        .bg(rgb(palette.card))
                        .child(icon(SEARCH, palette.faint, 13.0))
                        .child(
                            input_field(palette, "搜索 RSG…", tab.query, move || {
                                tab.limit.set(RECORD_PAGE);
                                tab.selected.set(None);
                            })
                            .flex_1()
                            .border_color(rgb(palette.card))
                            .bg(rgb(palette.card))
                            .test_id("rsb-patch-search"),
                        ),
                ),
        )
        .child(record_table(tab, summary, displayed, palette, width))
        .child(when(
            move || displayed.with(Vec::len) < filtered.with(Vec::len),
            move || {
                ui::action(palette, "再显示 500 项", None, false, move || {
                    tab.limit
                        .update(|limit| *limit = limit.saturating_add(RECORD_PAGE));
                })
                .mx(px(8.0))
                .my(px(5.0))
                .flex_shrink_0()
            },
        ))
}

fn record_table(
    tab: Tab,
    summary: Arc<PatchSummary>,
    displayed: Memo<Vec<usize>>,
    palette: Palette,
    width: f32,
) -> View {
    let show_size = width > 520.0;
    let full = width > 720.0;
    let status = if full { 92.0 } else { 66.0 } + if show_size { 8.0 } else { 12.0 };
    let delta = if show_size {
        if full { 104.0 } else { 88.0 }
    } else {
        0.0
    };
    // The surrounding drawer and details pane can take width independently
    // of the page breakpoint; size the leading column from the actual table.
    let measured_width = signal((width - 48.0).max(140.0));
    let rows = {
        let summary = summary.clone();
        computed(move || {
            displayed.with(|indices| {
                let records = || indices.iter().map(|&index| &summary.records[index]);
                let rows = DataTableRows::new(indices.len())
                    .texts("rsg", records().map(|record| record.name.as_str()))
                    .texts("status", records().map(record_status));
                if show_size {
                    rows.texts(
                        "delta",
                        records().map(|record| ui::units(record.delta_size)),
                    )
                } else {
                    rows
                }
            })
        })
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .on_layout(move |frame: &Bounds<Points>| {
            let measured = frame.size.width.0;
            if measured > 0.0 {
                measured_width.set(measured);
            }
        })
        .child(
            data_table()
                .test_id("rsb-patch-records-table")
                .accessibility_label("Packet records")
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .header_height(px(31.0))
                .row_height(px(37.0))
                .row_header(false)
                .resizable_columns(false)
                .movable_columns(false)
                .column_selectable(false)
                .scrollbar(false)
                .columns(move || {
                    let name = (measured_width.get() - status - delta).max(20.0);
                    let mut columns = vec![
                        record_column("rsg", "RSG", name),
                        record_column("status", "状态", status),
                    ];
                    if show_size {
                        columns.push(record_column("delta", "Delta", delta));
                    }
                    columns
                })
                .data(move || rows.get())
                .selection(move || {
                    let mut selection = DataTableSelection::default();
                    selection.row = tab
                        .selected
                        .get()
                        .and_then(|selected| {
                            displayed.with(|rows| rows.iter().position(|index| *index == selected))
                        })
                        .and_then(|row| u32::try_from(row).ok());
                    Some(selection)
                })
                .on_selection_change(move |selection: &Option<DataTableSelection>| {
                    let original = selection
                        .and_then(|selection| selection.row)
                        .and_then(|row| {
                            displayed.with_untracked(|indices| indices.get(row as usize).copied())
                        });
                    tab.selected.set(original);
                })
                .styles(packet_table_styles(palette))
                .render_header_cell(move |cell: &DataTableHeaderCell| {
                    let name = cell.key.as_str() == "rsg";
                    label(
                        cell.title.clone(),
                        11.0,
                        if name { 650 } else { 530 },
                        palette.muted,
                    )
                    .pl(px(if name { 12.0 } else { 0.0 }))
                    .number_of_lines(1)
                })
                .render_cell(move |cell: &DataTableCell| {
                    let summary = summary.clone();
                    let key = cell.key.clone();
                    let row = cell.row as usize;
                    dynamic(move || {
                        displayed
                            .with(|indices| indices.get(row).copied())
                            .map(|index| {
                                record_cell(index, &summary.records[index], key.as_str(), palette)
                            })
                    })
                })
                .empty(
                    label("没有匹配的 RSG 记录", 11.0, 530, palette.muted)
                        .pl(px(12.0))
                        .pt(px(12.0)),
                ),
        )
}

fn record_column(key: &'static str, title: &'static str, width: f32) -> DataTableColumn {
    let mut column = DataTableColumn::default();
    column.key = key.into();
    column.title = Some(title.into());
    column.width = Some(px(width));
    column.max_width = Some(px(width.max(1200.0)));
    column
}

fn packet_table_styles(palette: Palette) -> DataTableStyles {
    let background = |color: u32| {
        Style::default().with(
            StyleKey::BackgroundColor,
            PropertyValue::Color(Some(Color((color << 8) | 0xff))),
        )
    };
    let divider = |style: Style| {
        style
            .with(StyleKey::BorderBottomWidth, PropertyValue::Points(px(1.0)))
            .with(
                StyleKey::BorderBottomColor,
                PropertyValue::Color(Some(Color((palette.border << 8) | 0xff))),
            )
    };
    let mut styles = DataTableStyles::default();
    styles.header = Some(divider(background(palette.surface)).into());
    styles.row = Some(divider(Style::default()).into());
    styles.row_hover = Some(background(palette.accent_soft).into());
    styles.row_selected = Some(background(palette.accent_soft).into());
    styles
}

fn record_status(record: &PatchRecordSummary) -> &'static str {
    if record.changed { "Changed" } else { "Reused" }
}

fn record_cell(index: usize, record: &PatchRecordSummary, key: &str, palette: Palette) -> View {
    match key {
        "rsg" => view()
            .test_id(&format!("rsb-patch-record-{index}"))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .child(icon(PACKAGE, palette.accent_text, 13.0).flex_shrink_0())
            .child(
                label(record.name.clone(), 11.0, 560, palette.ink)
                    .number_of_lines(1)
                    .min_w(px(0.0)),
            ),
        "status" => view()
            .test_id(&format!("rsb-patch-record-status-{index}"))
            .items_start()
            .child(change_badge(palette, record_status(record), record.changed)),
        "delta" => view()
            .pr(px(12.0))
            .child(label(ui::units(record.delta_size), 10.0, 540, palette.muted).text_right()),
        _ => view(),
    }
}

fn change_badge(palette: Palette, text: &'static str, changed: bool) -> View {
    view()
        .px(px(7.0))
        .py(px(3.0))
        .rounded(px(10.0))
        .bg(rgb(if changed {
            palette.accent_soft
        } else {
            palette.control_hover
        }))
        .child(label(
            text,
            9.0,
            670,
            if changed {
                palette.accent_text
            } else {
                palette.muted
            },
        ))
}

fn details(tab: Tab, summary: Arc<PatchSummary>, palette: Palette, width: f32) -> View {
    card(palette, 15.0)
        .bg(rgb(palette.surface))
        .w(px(width))
        .flex_shrink_0()
        .overflow_hidden()
        .test_id("rsb-patch-details")
        .child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
            let selected = tab.selected.get().and_then(|i| summary.records.get(i));
            let details = view()
                .p(px(18.0))
                .gap(px(8.0))
                .child(ui::badge(palette, PACKAGE, 40.0).mb(px(8.0)))
                .child(ui::kicker(palette, "RSG RECORD"));
            match selected {
                Some(record) => details
                    .child(label(record.name.clone(), 13.0, 700, palette.ink).number_of_lines(2))
                    .child(view().items_start().mb(px(12.0)).child(change_badge(
                        palette,
                        if record.changed {
                            "包含 VCDIFF"
                        } else {
                            "复用原始包"
                        },
                        record.changed,
                    )))
                    .child(detail_fact(
                        palette,
                        "Delta size",
                        ui::units(record.delta_size),
                    ))
                    .child(detail_fact(
                        palette,
                        "Before MD5",
                        record.before_md5.clone(),
                    )),
                None => details.child(label(
                    "选择一条 RSG 记录查看差分信息。",
                    11.0,
                    540,
                    palette.muted,
                )),
            }
        })))
}

fn detail_fact(palette: Palette, caption: &'static str, value: String) -> View {
    view()
        .pt(px(8.0))
        .gap(px(4.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(label(caption, 9.0, 640, palette.faint).letter_spacing(px(0.8)))
        .child(label(value, 10.0, 550, palette.muted).number_of_lines(2))
}

fn workflow_dialog(state: Workspace, workflow: Workflow, palette: Palette, width: f32) -> Modal {
    let (title, description, second_title, second_hint, second_accept, submit, glyph) =
        match workflow {
            Workflow::Create => (
                "创建 RSBP",
                "比较两个 RSB v4 归档，并生成可复用的差分补丁。",
                "After archive",
                "目标 RSB / OBB",
                ARCHIVE_ACCEPT,
                "创建补丁",
                DIFFERENCE,
            ),
            Workflow::Apply => (
                "应用 RSBP",
                "验证原始归档的 MD5，并重建补丁对应的目标 RSB。",
                "Patch file",
                "RSBP / .rsbpatch",
                PATCH_ACCEPT,
                "应用并导出",
                APPLY,
            ),
        };
    dialog_layer(title, move || state.cancel()).child(
        card(palette, 19.0)
            .w_full()
            .max_w(px(620.0))
            .max_h(percentage(0.92))
            .p(px(14.0))
            .gap(px(10.0))
            .test_id("rsb-patch-workflow")
            .child(
                view()
                    .flex_row()
                    .justify_between()
                    .gap(px(10.0))
                    .flex_shrink_0()
                    .child(
                        view()
                            .min_w(px(0.0))
                            .flex_1()
                            .gap(px(4.0))
                            .child(ui::kicker(palette, "RSBP WORKFLOW"))
                            .child(label(title, 19.0, 720, palette.ink))
                            .child(label(description, 11.0, 540, palette.muted)),
                    )
                    .child(
                        button("关闭", move || state.cancel())
                            .h(px(29.0))
                            .w(px(29.0))
                            .focusable(true)
                            .disabled(move || state.io.busy.get())
                            .child(icon(CLOSE, palette.muted, 13.0)),
                    ),
            )
            .child(
                scroll().min_h(px(0.0)).child(
                    view()
                        .gap(px(10.0))
                        .child(
                            view()
                                .when(width > 720.0, |v| v.flex_row())
                                .gap(px(8.0))
                                .child(file_slot(
                                    state,
                                    state.draft.before,
                                    palette,
                                    "Before archive",
                                    if workflow == Workflow::Create {
                                        "原始 RSB / OBB"
                                    } else {
                                        "补丁对应的原始 RSB / OBB"
                                    },
                                    ARCHIVE_ACCEPT,
                                    width > 720.0,
                                ))
                                .child(file_slot(
                                    state,
                                    state.draft.other,
                                    palette,
                                    second_title,
                                    second_hint,
                                    second_accept,
                                    width > 720.0,
                                )),
                        )
                        .child(label("Packet mode", 12.0, 660, palette.ink))
                        .child(label(
                            "创建和应用时必须使用同一种模式",
                            11.0,
                            540,
                            palette.muted,
                        ))
                        .child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .child(mode_option(
                                    state,
                                    palette,
                                    PatchMode::Stored,
                                    "Stored",
                                    "直接比较已压缩 RSG",
                                ))
                                .child(mode_option(
                                    state,
                                    palette,
                                    PatchMode::Raw,
                                    "Raw",
                                    "解压后比较并重压缩",
                                )),
                        ),
                ),
            )
            .child(ui::status(state.io, palette).test_id("rsb-patch-workflow-status"))
            .child(
                view()
                    .flex_shrink_0()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        ui::action(palette, "取消", None, false, move || state.cancel())
                            .disabled(move || state.io.busy.get()),
                    )
                    .child(
                        ui::action(palette, submit, Some(glyph), true, move || state.submit())
                            .disabled(move || {
                                state.io.busy.get()
                                    || state.draft.before.with(Option::is_none)
                                    || state.draft.other.with(Option::is_none)
                            }),
                    ),
            ),
    )
}

fn file_slot(
    state: Workspace,
    slot: Signal<Option<Input>>,
    palette: Palette,
    title: &'static str,
    hint: &'static str,
    accept: &'static str,
    horizontal: bool,
) -> View {
    button(title, move || state.choose_input(slot, accept))
        .when(horizontal, |v| v.flex_1())
        .min_w(px(0.0))
        .min_h(px(66.0))
        .flex_row()
        .gap(px(8.0))
        .p(px(8.0))
        .justify_start()
        .focusable(true)
        .rounded(px(12.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .disabled(move || state.io.busy.get())
        .child(dynamic(move || {
            ui::badge(
                palette,
                if slot.with(Option::is_some) {
                    CHECK
                } else {
                    FOLDER
                },
                31.0,
            )
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(label(title, 11.0, 670, palette.ink))
                .child(dynamic(move || {
                    let (name, size) = slot.with(|input| {
                        input.as_ref().map_or_else(
                            || (hint.to_owned(), "点击选择文件".to_string()),
                            |input| (input.name().to_owned(), ui::units(input.size())),
                        )
                    });
                    view()
                        .gap(px(2.0))
                        .child(label(name, 11.0, 570, palette.ink).number_of_lines(1))
                        .child(label(size, 10.0, 540, palette.muted))
                })),
        )
}

fn mode_option(
    state: Workspace,
    palette: Palette,
    mode: PatchMode,
    title: &'static str,
    description: &'static str,
) -> View {
    let selected = move || state.draft.mode.get() == mode;
    button(title, move || state.draft.mode.set(mode))
        .min_w(px(0.0))
        .flex_1()
        .items_start()
        .flex_col()
        .gap(px(3.0))
        .p(px(8.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(move || {
            rgb(if selected() {
                palette.accent
            } else {
                palette.border
            })
        })
        .bg(move || {
            rgb(if selected() {
                palette.accent_soft
            } else {
                palette.control
            })
        })
        .focusable(true)
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .disabled(move || state.io.busy.get())
        .child(label(title, 11.0, 710, palette.ink))
        .child(label(description, 10.0, 550, palette.muted))
}

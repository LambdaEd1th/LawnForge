use std::sync::Arc;

use nsh_base::{
    DataTable, DataTableApi, DataTableCell, DataTableColumn, DataTableColumnPress,
    DataTableHeaderCell, DataTablePress, DataTableRows, DataTableSelection, DataTableStyles,
    data_table,
};
use nsh_core::{
    Color, PropertyValue, StyleKey,
    element::Style,
    keymap::{Keystroke, When},
    prelude::*,
};
use rsb_patch_worker::{PatchMode, PatchRecordSummary, PatchSummary};

use crate::{
    file_io::{Tone, with_drop},
    rsb_patch_workspace::{
        ARCHIVE_ACCEPT, Input, PATCH_ACCEPT, RECORD_PAGE, Tab, Workflow, Workspace,
    },
    ui::workspace::{self as ui, DOWNLOAD, FOLDER},
    ui::{
        Palette, button, card, dialog::toolbar_shade, form::input_field, icon, icon_with_stroke,
        label, mix,
    },
};

const DIFFERENCE: &str = "M4 6h16m-16 6h11m-11 6h16m-2-8v4";
const APPLY: &str = "M3 12h15m-5-5 5 5-5 5m8-13v16";
const CHECK: &str = "m5 12 4 4L19 6";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";
const PACKAGE: &str = "M4 7l8-4 8 4v10l-8 4-8-4zM4 7l8 4 8-4M12 11v10";
const SEARCH: &str = "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0Zm-2 4 6 6";

pub fn page(state: Workspace, palette: Palette, width: f32, viewport_width: f32) -> View {
    let keyboard_owner = stored(None::<ElementRef>);
    let drawer_margin = ui::drawer_margin(viewport_width);
    let page = ui::document_frame(width, viewport_width, state.drawer)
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
            move || tabs(state, palette, width, keyboard_owner),
        ))
        .child(
            ui::document_card(palette, state.io, || "松开以打开 RSBP 补丁")
                .test_id("rsb-patch-board")
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => document(tab, palette, width, viewport_width, keyboard_owner),
                    None => empty(state, palette, viewport_width),
                }))
                .child(workspace_status(state, palette)),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .left(px(drawer_margin))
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

fn workspace_status(state: Workspace, palette: Palette) -> impl IntoElement {
    dynamic(move || {
        if state.draft.workflow.get().is_some() {
            return None;
        }
        let status = state.io.status.get();
        let idle = status.is_none() && state.active.get().is_none();
        status
            .or_else(|| {
                idle.then(|| {
                    (
                        "打开 RSBP，或创建、应用一个 RSB 差分补丁。".into(),
                        Tone::Normal,
                    )
                })
            })
            .map(|(message, tone)| {
                let (ink, role) = match tone {
                    Tone::Normal if !idle && !state.io.busy.get() => {
                        (palette.accent_text, AccessibilityRole::Summary)
                    }
                    Tone::Normal => (palette.muted, AccessibilityRole::Summary),
                    Tone::Warning => (palette.warning, AccessibilityRole::Summary),
                    Tone::Error => (palette.error, AccessibilityRole::Alert),
                };
                // The legacy notice occupies the edge of the workspace, not a
                // row. Its containing board now has the same inset on phones.
                view()
                    .test_id("rsb-patch-status")
                    .absolute()
                    .left(px(14.0))
                    .right(px(14.0))
                    .bottom(px(14.0))
                    .min_h(px(30.0))
                    .justify_center()
                    .z_index(5)
                    .pointer_events(PointerEvents::None)
                    .child(
                        label(message, 11.0, 400, ink)
                            .line_height(px(14.0))
                            .number_of_lines(3)
                            .role(role)
                            .pointer_events(PointerEvents::None),
                    )
            })
    })
}

fn remember_focus(owner: Stored<Option<ElementRef>>) -> ElementRef {
    let field = element_ref();
    field.on_focus_in(move || {
        owner.replace(Some(field));
    });
    field.on_focus_out(move || {
        owner.replace(None);
    });
    field
}

fn tabs(state: Workspace, palette: Palette, width: f32, owner: Stored<Option<ElementRef>>) -> View {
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
                        tab.summary().name.clone(),
                        state.active.get() == Some(tab),
                        None,
                        move || {
                            state.active.set(Some(tab));
                            if !state.io.busy.get_untracked() {
                                state.io.status.set(None);
                            }
                        },
                        move || state.close(tab),
                    )
                })
            },
        ))
        .child(
            ui::add_tab(palette, move || state.choose())
                .element_ref(&remember_focus(owner))
                .test_id("rsb-patch-open-tab")
                .disabled(move || state.io.busy.get()),
        )
    })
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

fn empty(state: Workspace, palette: Palette, viewport_width: f32) -> View {
    let size = (viewport_width * 0.03).clamp(20.0, 30.0);
    let stacked = viewport_width <= 520.0;
    let action = |name, glyph, workflow: Option<Workflow>| {
        let primary = workflow.is_none();
        let ink = if primary { 0x062b3a } else { palette.ink };
        ui::landing_action(
            name,
            Some(glyph),
            ink,
            (11.0, 750),
            move || match workflow {
                Some(workflow) => state.workflow(workflow, None),
                None => state.choose(),
            },
        )
        .px(px(16.0))
        .gap(px(8.0))
        .rounded(px(12.0))
        .border_color(if primary {
            rgb(palette.accent).alpha(0.70)
        } else {
            rgb(palette.border)
        })
        .bg(if primary {
            rgb(palette.accent_text)
        } else {
            rgb(palette.strong_surface()).alpha(0.78)
        })
        .hover(move |s| {
            s.bg(rgb(palette.accent_soft)).border_color(rgb(mix(
                palette.border,
                palette.accent,
                48,
            )))
        })
        .when(stacked, |v| v.w_full())
        .disabled(move || state.io.busy.get())
    };
    ui::centered_landing(view().p(px(34.0))
        .child(view()
            .test_id("rsb-patch-hero-mark")
            .flex_row().gap(px(14.0)).items_center().mb(px(24.0))
            .accessibility_elements_hidden(true)
            .child(format_tile(palette, "RSB", false))
            .child(card(palette, 15.0).size(px(44.0)).items_center().justify_center()
                .border_color(rgb(mix(palette.border, palette.accent, 38)))
                .bg(rgb(palette.accent_soft))
                .child(icon("M8 4v16M16 4v16M4 8h8M12 16h8", palette.accent_text, 17.0)))
            .child(format_tile(palette, "RSBP", true)))
        .child(label("RESOURCE STREAM BUNDLE PATCH", 9.0, 800, palette.accent_text)
            .line_height(px(11.0)).letter_spacing(px(1.26)).text_center())
        .child(label("创建、检查或应用 RSB 补丁", size, 600, palette.ink)
            .test_id("rsb-patch-hero-title")
            .mt(px(9.0)).mb(px(10.0)).line_height(px(size * 1.4)).letter_spacing(px(-0.035 * size)).text_center())
        .child(label("补丁使用规范化 RSBP 容器与 VCDIFF，可选择直接处理已压缩 RSG，或使用 raw packet 模式。", 12.0, 400, palette.muted)
            .max_w(px(620.0)).line_height(px(21.0)).text_center())
        .child(view()
            .test_id("rsb-patch-hero-actions")
            .when(stacked, |v| v.w_full().max_w(px(280.0)))
            .when(!stacked, |v| v.flex_row().flex_wrap().justify_center())
            .gap(px(8.0)).mt(px(24.0))
            .child(action("打开补丁", ui::OPEN_FOLDER, None))
            .child(action("创建补丁", "M4 5h7l2 2h7v12H4zM12 10v6M9 13h6", Some(Workflow::Create)))
            .child(action("应用补丁", "M4 5h7l2 2h7v12H4zM8 13h8M13 10l3 3-3 3", Some(Workflow::Apply)))))
}

fn format_tile(palette: Palette, format: &'static str, accent: bool) -> View {
    card(palette, 19.0)
        .h(px(58.0))
        .min_w(px(58.0))
        .px(px(14.0))
        .items_center()
        .justify_center()
        .bg(if accent {
            rgb(palette.accent_soft)
        } else {
            rgb(palette.strong_surface()).alpha(0.82)
        })
        .when(accent, |v| {
            v.border_color(rgb(mix(palette.border, palette.accent, 38)))
        })
        .child(
            label(
                format,
                12.0,
                800,
                if accent {
                    palette.accent_text
                } else {
                    palette.muted
                },
            )
            .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
            .line_height(px(12.0)),
        )
}

fn document(
    tab: Tab,
    palette: Palette,
    width: f32,
    viewport_width: f32,
    owner: Stored<Option<ElementRef>>,
) -> View {
    let phone = viewport_width <= 720.0;
    let summary = tab.summary();
    let items = [
        (
            "补丁大小",
            ui::units(summary.container_size),
            format!("VCDIFF {}", ui::units(summary.total_delta_size)),
            "M4 5h16v4H4zM5 9h14v11H5zM10 13h4",
        ),
        (
            "目标归档",
            ui::units(summary.target_archive_size),
            "重建后的有效大小".to_string(),
            "M12 3a9 9 0 1 0 9 9M12 7a5 5 0 1 0 5 5M12 11a1 1 0 1 0 1 1",
        ),
        (
            "RSG 记录",
            summary.packet_count.to_string(),
            format!("{} 个发生变化", summary.changed_packet_count),
            "M4 7l8-4 8 4-8 4zM4 12l8 4 8-4M4 17l8 4 8-4",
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
            "M12 8h.01M11 12h1v5h1M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20z",
        ),
    ];
    let compact_metrics = viewport_width <= 980.0;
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
                    viewport_width > 520.0,
                )
            }))
    };
    let body_width = signal(width - if viewport_width <= 1200.0 { 26.0 } else { 42.0 });
    let detail_width = computed(move || {
        if compact_metrics {
            220.0
        } else {
            // The legacy split is minmax(0, 1fr) / minmax(230px, .3fr).
            // Measure the full track so opening the docked drawer also
            // updates the split, without feeding back from either column.
            ((body_width.get() - 10.0) * (0.3 / 1.3)).max(230.0)
        }
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .p(px(10.0))
        .gap(px(10.0))
        .child(
            view()
                .test_id("rsb-patch-metrics")
                .flex_shrink_0()
                .gap(px(8.0))
                .child(metric_row(if compact_metrics {
                    &items[..2]
                } else {
                    &items
                }))
                .child(compact_metrics.then(|| metric_row(&items[2..]))),
        )
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .gap(px(10.0))
                .on_layout(move |bounds: &Bounds<Points>| {
                    let measured = bounds.size.width.0;
                    if measured > 0.0 && measured != body_width.get_untracked() {
                        body_width.set(measured);
                    }
                })
                .child(records(tab, summary.clone(), palette, width, owner))
                .child((!phone).then(|| details(tab, summary, palette, detail_width))),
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
    // The CJK labels and the ASCII byte counts have different line boxes.
    // Let the tallest card in each flex row determine its natural height.
    let value_height = if value.is_ascii() { 17.0 } else { 20.0 };
    let detail_height = if detail.is_ascii() { 11.0 } else { 13.0 };
    card(palette, 14.0)
        .test_id("rsb-patch-summary-card")
        .bg(rgb(palette.strong_surface()).alpha(0.68))
        .py(px(if show_icon { 10.0 } else { 8.0 }))
        .flex_1()
        .min_w(px(0.0))
        .px(px(if show_icon { 11.0 } else { 8.0 }))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(show_icon.then(|| {
            view()
                .size(px(34.0))
                .flex_shrink_0()
                .rounded(px(11.0))
                .bg(rgb(palette.accent_soft))
                .items_center()
                .justify_center()
                .child(icon(glyph, palette.accent_text, 17.0))
        }))
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(2.0))
                .child(
                    label(name, 9.0, 400, palette.muted)
                        .line_height(px(13.0))
                        .number_of_lines(1),
                )
                .child(
                    label(value, 14.0, 700, palette.ink)
                        .line_height(px(value_height))
                        .number_of_lines(1),
                )
                .child(
                    label(detail, 9.0, 400, palette.muted)
                        .line_height(px(detail_height))
                        .number_of_lines(1),
                ),
        )
}

fn records(
    tab: Tab,
    summary: Arc<PatchSummary>,
    palette: Palette,
    width: f32,
    owner: Stored<Option<ElementRef>>,
) -> View {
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
                .test_id("rsb-patch-record-header")
                .when(show_size, |v| v.flex_row().items_center())
                .border_b_1()
                .border_color(rgb(palette.border))
                .gap(px(12.0))
                .px(px(12.0))
                .py(px(10.0))
                .flex_shrink_0()
                .child(
                    view()
                        .min_w(px(110.0))
                        .flex_shrink_0()
                        .gap(px(2.0))
                        .child(
                            label("Packet records", 11.0, 700, palette.ink).line_height(px(13.0)),
                        )
                        .child(dynamic(move || {
                            label(
                                format!("{} / {total}", filtered.with(Vec::len)),
                                9.0,
                                400,
                                palette.muted,
                            )
                            .line_height(px(11.0))
                        })),
                )
                .child(record_search(
                    tab,
                    palette,
                    show_size,
                    remember_focus(owner),
                )),
        )
        .child(record_table(tab, summary, displayed, palette, width, owner))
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

fn record_search(tab: Tab, palette: Palette, inline: bool, field: ElementRef) -> View {
    let solid = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    let focus = if palette.dark {
        palette.accent
    } else {
        palette.accent_text
    };
    card(palette, 11.0)
        .test_id("rsb-patch-search-box")
        .when(inline, |v| v.flex_1())
        .min_w(px(0.0))
        // The field itself is 40px in both layouts; only its surrounding
        // icon shell grows in the stacked header.
        .h(px(if inline { 32.0 } else { 42.0 }))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .px(px(10.0))
        .gap(px(8.0))
        .bg(rgb(solid).alpha(0.74))
        // Like the legacy label, the icon and the field's padding focus
        // the same editor without adding a second keyboard stop.
        .focusable(false)
        .role(AccessibilityRole::Group)
        .on_press(move || field.focus())
        .child(icon(SEARCH, palette.faint, 14.0))
        .child(
            input_field(palette, "搜索 RSG…", tab.query, move || {
                tab.limit.set(RECORD_PAGE);
                tab.selected.set(None);
            })
            .test_id("rsb-patch-search")
            .element_ref(&field)
            .flex_1()
            .h(px(40.0))
            .px(px(10.0))
            .rounded(px(12.0))
            .border_color(rgb(palette.faint))
            .bg(rgb(palette.card))
            .text_size(px(10.0))
            .focus(move |style| {
                style
                    .outline(px(2.0))
                    .outline_color(rgb(focus))
                    .outline_offset(px(1.0))
            }),
        )
}

fn record_table(
    tab: Tab,
    summary: Arc<PatchSummary>,
    displayed: Memo<Vec<usize>>,
    palette: Palette,
    width: f32,
    owner: Stored<Option<ElementRef>>,
) -> View {
    let frame = element_ref();
    let table = component_ref::<DataTable>();
    let focused = signal(false);
    frame.on_focus_in(move || focused.set(true));
    frame.on_focus_out(move || focused.set(false));
    effect(move || {
        if focused.get() {
            // Stock DataTable binds Tab to cell navigation even though
            // this table only selects rows. Let the platform traverse its
            // controls while leaving the grid's row and editing keys alone.
            for key in ["tab", "shift+tab"] {
                on_key_with(
                    key,
                    KeyOptions {
                        when: When::NotEditing,
                        for_focus: true,
                        over_focused: nsh_core::keymap::OverFocused::Always,
                        pass_through: true,
                        repeat: true,
                        ..Default::default()
                    },
                    |_| {},
                );
            }
        }
    });
    let release_pointer_keys = move || {
        // NSH now moves native focus as well as enabling the grid's shortcuts.
        // Keep mouse selection independent of the Tab order and search caret.
        if !focused.get_untracked()
            && let Some(api) = table.api::<DataTableApi>()
        {
            api.blur();
            if let Some(previous) = owner.get() {
                previous.focus_in_place();
            }
        }
    };
    let show_size = width > 520.0;
    let full = width > 720.0;
    // Include the inter-column gap, or the trailing inset on the last cell.
    let status = if full {
        92.0 + 8.0
    } else if show_size {
        74.0 + 8.0
    } else {
        66.0 + 12.0
    };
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
        .element_ref(&frame)
        .focusable(false)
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
                .component_ref(&table)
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
                .on_row_press(move |_: &DataTablePress| release_pointer_keys())
                .on_column_press(move |_: &DataTableColumnPress| release_pointer_keys())
                .styles(packet_table_styles(palette))
                .render_header_cell(move |cell: &DataTableHeaderCell| {
                    let name = cell.key.as_str() == "rsg";
                    label(cell.title.clone(), 8.0, 800, palette.faint)
                        .label(cell.title.clone())
                        .uppercase()
                        .letter_spacing(px(0.64))
                        .pl(px(if name { 12.0 } else { 0.0 }))
                        .number_of_lines(1)
                })
                .render_cell(move |cell: &DataTableCell| {
                    let summary = summary.clone();
                    let key = cell.key.clone();
                    let row = cell.row as usize;
                    let selected = cell.selected;
                    dynamic(move || {
                        displayed
                            .with(|indices| indices.get(row).copied())
                            .map(|index| {
                                record_cell(
                                    index,
                                    &summary.records[index],
                                    key.as_str(),
                                    palette,
                                    selected,
                                )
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
                PropertyValue::Color(Some(Color((palette.border << 8) | 0xb8))),
            )
    };
    let mut styles = DataTableStyles::default();
    styles.header = Some(divider(background(palette.strong_surface())).into());
    styles.row = Some(divider(Style::default()).into());
    styles.row_hover = Some(background(palette.accent_soft).into());
    styles.row_selected = Some(background(palette.accent_soft).into());
    styles
}

fn record_status(record: &PatchRecordSummary) -> &'static str {
    if record.changed { "Changed" } else { "Reused" }
}

fn record_cell(
    index: usize,
    record: &PatchRecordSummary,
    key: &str,
    palette: Palette,
    selected: bool,
) -> View {
    let ink = if selected { palette.ink } else { palette.muted };
    match key {
        "rsg" => view()
            .test_id(&format!("rsb-patch-record-{index}"))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .pl(px(12.0))
            .pr(px(8.0))
            .child(icon(PACKAGE, palette.accent_text, 14.0).flex_shrink_0())
            .child(
                label(record.name.clone(), 10.0, 400, ink)
                    .number_of_lines(1)
                    .min_w(px(0.0)),
            ),
        "status" => view()
            .test_id(&format!("rsb-patch-record-status-{index}"))
            .items_start()
            .child(change_badge(palette, record_status(record), record.changed)),
        "delta" => view().pr(px(12.0)).child(
            label(ui::units(record.delta_size), 10.0, 400, ink)
                .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                .text_right(),
        ),
        _ => view(),
    }
}

fn change_badge(palette: Palette, text: &'static str, changed: bool) -> View {
    view()
        .px(px(7.0))
        .py(px(4.0))
        .rounded_full()
        .bg(if changed {
            rgb(palette.accent_soft)
        } else {
            rgb(palette.muted).alpha(0.09)
        })
        .child(
            label(
                text,
                8.0,
                750,
                if changed {
                    palette.accent_text
                } else {
                    palette.faint
                },
            )
            .line_height(px(10.0)),
        )
}

fn details(tab: Tab, summary: Arc<PatchSummary>, palette: Palette, width: Memo<f32>) -> View {
    let count = summary.records.len();
    let has_selected = computed(move || tab.selected.get().is_some_and(|i| i < count));
    let surface = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    card(palette, 16.0)
        .bg(rgb(surface).alpha(0.54))
        .w(move || px(width.get()))
        .flex_shrink_0()
        .overflow_hidden()
        .test_id("rsb-patch-details")
        .child(
            when(
                move || has_selected.get(),
                move || {
                    let summary = summary.clone();
                    scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
                        tab.selected
                            .get()
                            .and_then(|i| summary.records.get(i))
                            .map(|record| selected_detail(record, palette))
                    }))
                },
            )
            .otherwise(move || empty_detail(palette)),
        )
}

fn selected_detail(record: &PatchRecordSummary, palette: Palette) -> View {
    view()
        .p(px(18.0))
        .gap(px(8.0))
        .child(ui::badge(palette, PACKAGE, 40.0).mb(px(8.0)))
        .child(ui::kicker(palette, "RSG RECORD"))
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
        ))
}

fn empty_detail(palette: Palette) -> View {
    const PACKET: &str = "M4 7l8-4 8 4v10l-8 4-8-4zM4 7l8 4 8-4M12 11v10";
    view().flex_1().min_h(px(0.0)).p(px(18.0)).child(
        // Center the entire prompt in the available board height rather
        // than in the intrinsic content box of the selected-detail scroll.
        view()
            .test_id("rsb-patch-detail-empty")
            .flex_1()
            .min_h(px(0.0))
            .items_center()
            .justify_center()
            .child(
                view()
                    .w_full()
                    .items_center()
                    .child(
                        icon_with_stroke(PACKET, palette.accent_text, 28.0, 1.8)
                            .test_id("rsb-patch-detail-empty-icon")
                            .flex_shrink_0()
                            .mb(px(12.0)),
                    )
                    .child(
                        label("选择一个 RSG 记录", 11.0, 700, palette.ink)
                            .test_id("rsb-patch-detail-empty-title")
                            .line_height(px(16.0))
                            .text_center(),
                    )
                    .child(
                        label(
                            "这里会显示该包是否包含差分、VCDIFF 大小与原始 MD5。",
                            9.0,
                            400,
                            palette.muted,
                        )
                        .test_id("rsb-patch-detail-empty-description")
                        .w_full()
                        .max_w(px(210.0))
                        .mt(px(8.0))
                        .line_height(px(14.85))
                        .text_center(),
                    ),
            ),
    )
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

const WORKFLOW_NOTICE_HEIGHT: f32 = 56.0;

fn workflow_dialog(
    state: Workspace,
    workflow: Workflow,
    palette: Palette,
    workspace_width: f32,
) -> Dialog {
    let (title, description, second_title, second_hint, second_accept, submit, glyph) =
        match workflow {
            Workflow::Create => (
                "创建 RSBP",
                "比较两个 RSB v4 归档，并生成可复用的差分补丁。",
                "After archive",
                "目标 RSB / OBB",
                ARCHIVE_ACCEPT,
                "创建补丁",
                "M4 5h7l2 2h7v12H4zM12 10v6M9 13h6",
            ),
            Workflow::Apply => (
                "应用 RSBP",
                "验证原始归档的 MD5，并重建补丁对应的目标 RSB。",
                "Patch file",
                "RSBP / .rsbpatch",
                PATCH_ACCEPT,
                "应用并导出",
                "M4 5h7l2 2h7v12H4zM8 13h8M13 10l3 3-3 3",
            ),
        };
    let panel_width = || (window().width.0 - 32.0).clamp(0.0, 610.0);
    let panel_height = || (window().height.0 - 32.0).clamp(0.0, 720.0);
    let side_by_side = computed(|| window().width.0 > 720.0);
    let shade = rgb(0x030a12).alpha(0.66);
    let content_height = signal(0.0_f32);
    let preferred_height = move || match content_height.get() {
        0.0 if side_by_side.get() => 406.0,
        0.0 => 502.0,
        body => body + 2.0,
    };
    let notice_bottom = || {
        let width = window().width.0;
        if width > 1200.0 {
            37.0
        } else if width > 720.0 {
            29.0
        } else {
            24.0
        }
    };
    let has_notice = move || state.io.status.with(Option::is_some);
    // Use the legacy bottom notice when clear of the dialog. On shallow
    // screens, reserve a separate readable tray instead of covering the
    // scrolling form or moving the action buttons when a result arrives.
    let in_card = computed(move || {
        let free_below = (window().height.0 - preferred_height()) / 2.0;
        free_below < notice_bottom() + WORKFLOW_NOTICE_HEIGHT + 8.0
    });
    let tray = move || {
        if in_card.get() && has_notice() {
            WORKFLOW_NOTICE_HEIGHT.min((panel_height() - 76.0).max(0.0))
        } else {
            0.0
        }
    };
    let wrap = move || {
        SharedString::from(if side_by_side.get() {
            "repeat(2, minmax(0, 1fr))"
        } else {
            "minmax(0, 1fr)"
        })
    };
    let body = view()
        .w_full()
        .p(px(22.0))
        .gap(px(18.0))
        .on_layout(move |bounds: &Bounds<Points>| {
            let height = bounds.size.height.0;
            if content_height.get_untracked() != height {
                content_height.set(height);
            }
        })
        .child(
            view()
                .test_id("rsb-patch-workflow-heading")
                .flex_row()
                .justify_between()
                .items_start()
                .gap(px(18.0))
                .child(
                    view()
                        .min_w(px(0.0))
                        .flex_1()
                        .pt(px(7.0))
                        .child(
                            label("RSBP WORKFLOW", 8.0, 850, palette.accent_text)
                                .test_id("rsb-patch-workflow-kicker")
                                .line_height(px(10.0))
                                .letter_spacing(px(1.12)),
                        )
                        .child(
                            label(title, 20.0, 600, palette.ink)
                                .role(AccessibilityRole::Header)
                                .test_id("rsb-patch-workflow-title")
                                .line_height(px(28.0))
                                .letter_spacing(px(-0.2))
                                .mt(px(6.0)),
                        )
                        .child(
                            label(description, 10.0, 400, palette.muted)
                                .test_id("rsb-patch-workflow-caption")
                                .line_height(px(16.0))
                                .mt(px(5.0)),
                        ),
                )
                .child(
                    button("关闭", move || state.cancel())
                        .test_id("rsb-patch-workflow-close")
                        .h(px(40.0))
                        .w(px(34.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .focusable(true)
                        .focus(move |style| {
                            style.outline(px(2.0)).outline_color(rgb(if palette.dark {
                                0x9cc9ff
                            } else {
                                0x1e5fbc
                            }))
                        })
                        .hover(move |style| style.bg(rgb(palette.accent_soft)))
                        .disabled(move || state.io.busy.get())
                        .child(icon(CLOSE, palette.muted, 16.0).translate_x(px(7.0))),
                ),
        )
        .child(
            view()
                .test_id("rsb-patch-workflow-slots")
                .grid()
                .grid_template_columns(wrap)
                .gap(px(10.0))
                .child(
                    file_slot(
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
                    )
                    .test_id("rsb-patch-workflow-before"),
                )
                .child(
                    file_slot(
                        state,
                        state.draft.other,
                        palette,
                        second_title,
                        second_hint,
                        second_accept,
                    )
                    .test_id("rsb-patch-workflow-other"),
                ),
        )
        .child(workflow_modes(state, palette))
        .child(
            view()
                .test_id("rsb-patch-workflow-footer")
                .flex_row()
                .justify_end()
                .gap(px(8.0))
                .child(
                    workflow_button(palette, "取消", None, move || state.cancel())
                        .test_id("rsb-patch-workflow-cancel")
                        .disabled(move || state.io.busy.get()),
                )
                .child(
                    workflow_button(palette, submit, Some(glyph), move || state.submit())
                        .test_id("rsb-patch-workflow-submit")
                        .disabled(move || {
                            state.io.busy.get()
                                || state.draft.before.with(Option::is_none)
                                || state.draft.other.with(Option::is_none)
                        }),
                ),
        );
    nsh_core::element::modal()
        .animation(ModalAnimation::None)
        .label(title)
        .close_on_escape(move || !state.io.busy.get())
        .close_on_backdrop_press(false)
        .on_cancel(move || state.cancel())
        .bg(rgba(0))
        .items_center()
        .justify_center()
        .child(
            view()
                .test_id("rsb-patch-workflow-backdrop")
                .absolute()
                .inset_0()
                .focusable(false)
                .on_press(move || state.cancel())
                .child(
                    view()
                        .absolute()
                        .inset_0()
                        .pointer_events(PointerEvents::None)
                        .top(move || px(crate::shell::topbar_bottom(window().width.0)))
                        .bg(shade)
                        .backdrop_blur(px(8.0)),
                )
                .child(toolbar_shade(
                    shade,
                    rgb(0x030a12).alpha(if palette.dark { 0.0 } else { 0.075 }),
                )),
        )
        .child(when(
            move || !in_card.get() && has_notice(),
            move || {
                let inset = || {
                    if window().width.0 > 1200.0 {
                        37.0
                    } else {
                        17.0
                    }
                };
                workflow_notice(state, palette, false)
                    .test_id("rsb-patch-workflow-status")
                    .absolute()
                    .left(move || {
                        let [origin, _] = crate::shell::drawer_workspace_origin(
                            window().width.0,
                            workspace_width,
                        );
                        px(origin + inset())
                    })
                    .right(move || px(inset()))
                    .bottom(move || px(notice_bottom()))
            },
        ))
        .child(
            card(palette, 28.0)
                .test_id("rsb-patch-workflow")
                .shadow(workflow_shadow(palette))
                .w(move || px(panel_width()))
                // The legacy grid starts at its 22px inset when a narrow
                // 100vw-32px panel is wider than the grid's content box.
                .translate_x(move || px((22.0 - (window().width.0 - panel_width()) / 2.0).max(0.0)))
                .overflow_hidden()
                .child(
                    scroll()
                        .w_full()
                        .min_h(px(0.0))
                        .max_h(move || {
                            let reserved = tray();
                            let cap = if reserved > 0.0 {
                                panel_height().min(preferred_height())
                            } else {
                                panel_height()
                            };
                            px((cap - 2.0 - reserved).max(0.0))
                        })
                        .child(body),
                )
                .child(when(
                    move || tray() > 0.0,
                    move || {
                        workflow_notice(state, palette, true)
                            .test_id("rsb-patch-workflow-status")
                            .h(move || px(tray()))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .border_t_1()
                            .border_color(rgb(palette.border))
                    },
                )),
        )
}

fn workflow_notice(state: Workspace, palette: Palette, in_card: bool) -> View {
    view()
        .min_h(px(30.0))
        .justify_center()
        .pointer_events(PointerEvents::None)
        .child(dynamic(move || {
            state.io.status.get().map(|(message, tone)| {
                // The root-level notice sits on the shaded workspace. Use
                // the bright variants so feedback stays legible on that shade.
                let color = match (in_card, tone) {
                    (true, Tone::Normal) => palette.muted,
                    (true, Tone::Warning) => palette.warning,
                    (true, Tone::Error) => palette.error,
                    (false, Tone::Normal) => 0xf4f5f6,
                    (false, Tone::Warning) => 0xffdea0,
                    (false, Tone::Error) => 0xffbcb3,
                };
                label(message, 11.0, 400, color)
                    .line_height(px(14.0))
                    .number_of_lines(3)
                    .role(if tone == Tone::Error {
                        AccessibilityRole::Alert
                    } else {
                        AccessibilityRole::Summary
                    })
            })
        }))
}

fn workflow_surface(palette: Palette) -> Rgba {
    rgb(if palette.dark {
        palette.control
    } else {
        palette.card
    })
}

fn workflow_shadow(palette: Palette) -> [BoxShadow; 3] {
    let colors = if palette.dark {
        [0xffffff14, 0x00000059, 0x00000073]
    } else {
        [0x141a260f, 0x141a261a, 0x141a2638]
    };
    let shadow = |index: usize, y, blur, spread| BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color: rgba(colors[index]).into(),
        ..Default::default()
    };
    [
        shadow(0, 0.0, 0.0, 1.0),
        shadow(1, 4.0, 8.0, -2.0),
        shadow(2, 16.0, 32.0, -10.0),
    ]
}

fn workflow_button(
    palette: Palette,
    title: &'static str,
    glyph: Option<&'static str>,
    press: impl Fn() + 'static,
) -> View {
    let primary = glyph.is_some();
    let ink = if primary { 0x062b3a } else { palette.ink };
    button(title, press)
        .h(px(40.0))
        .px(px(16.0))
        .gap(px(8.0))
        .focusable(true)
        .rounded_full()
        .border_1()
        .bg(if primary {
            rgb(palette.accent_text)
        } else {
            workflow_surface(palette).alpha(0.78)
        })
        .border_color(if primary {
            rgb(palette.accent).alpha(0.7)
        } else {
            rgb(palette.border)
        })
        .when(!primary, |button| {
            button.hover(move |style| {
                style
                    .bg(rgb(palette.accent_soft))
                    .border_color(rgb(workflow_outline(palette, 48)))
            })
        })
        .disabled_style(|style| style.opacity(0.4))
        .child(glyph.map(|glyph| icon(glyph, ink, 17.0)))
        .child(label(title, 12.0, 600, ink).number_of_lines(1))
}

fn workflow_outline(palette: Palette, accent: u32) -> u32 {
    let c = |shift: u32| -> u32 {
        (((palette.accent >> shift) & 0xff_u32) * accent
            + ((palette.border >> shift) & 0xff_u32) * (100 - accent)
            + 50_u32)
            / 100_u32
    };
    (c(16) << 16) | (c(8) << 8) | c(0)
}

fn file_slot(
    state: Workspace,
    slot: Signal<Option<Input>>,
    palette: Palette,
    title: &'static str,
    hint: &'static str,
    accept: &'static str,
) -> View {
    let loaded = move || slot.with(Option::is_some);
    button(title, move || state.choose_input(slot, accept))
        .min_w(px(0.0))
        .h(px(86.0))
        .w_full()
        .flex_row()
        .gap(px(12.0))
        .p(px(12.0))
        .justify_start()
        .focusable(true)
        .rounded(px(15.0))
        .border_1()
        .border_dashed()
        .border_color(rgb(workflow_outline(palette, 28)))
        .bg(workflow_surface(palette).alpha(0.62))
        .style_when(loaded, move |style| {
            style
                .border_solid()
                .border_color(rgb(workflow_outline(palette, 46)))
                .bg(rgb(palette.accent_soft))
        })
        .hover(move |style| {
            style
                .border_solid()
                .border_color(rgb(workflow_outline(palette, 46)))
                .bg(rgb(palette.accent_soft))
        })
        .disabled(move || state.io.busy.get())
        .child(
            view()
                .test_id("rsb-patch-workflow-slot-icon")
                .size(px(36.0))
                .flex_shrink_0()
                .rounded(px(11.0))
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .child(dynamic(move || {
                    icon(if loaded() { CHECK } else { FOLDER }, palette.muted, 16.0)
                })),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(
                    label(title, 10.0, 700, palette.ink)
                        .line_height(px(14.0))
                        .number_of_lines(1),
                )
                .child(dynamic(move || {
                    let (name, size) = slot.with(|input| {
                        input.as_ref().map_or_else(
                            || (hint.to_owned(), "点击选择文件".to_string()),
                            |input| (input.name().to_owned(), ui::units(input.size())),
                        )
                    });
                    view()
                        .gap(px(4.0))
                        .child(
                            label(name, 9.0, 400, palette.muted)
                                .line_height(px(12.0))
                                .number_of_lines(1),
                        )
                        .child(
                            label(size, 9.0, 400, palette.muted)
                                .line_height(px(12.0))
                                .number_of_lines(1),
                        )
                })),
        )
}

fn workflow_modes(state: Workspace, palette: Palette) -> View {
    view()
        .test_id("rsb-patch-workflow-mode")
        .border_t_1()
        .border_color(rgb(palette.border))
        .pt(px(16.0))
        .gap(px(10.0))
        .child(
            view()
                .test_id("rsb-patch-workflow-mode-heading")
                .gap(px(3.0))
                .child(label("Packet mode", 10.0, 700, palette.ink).line_height(px(14.0)))
                .child(
                    label("创建和应用时必须使用同一种模式", 9.0, 400, palette.muted)
                        .line_height(px(11.0)),
                ),
        )
        .child(
            view()
                .test_id("rsb-patch-workflow-options")
                .role(AccessibilityRole::Group)
                .label("Packet mode")
                .flex_row()
                .gap(px(8.0))
                .child(
                    mode_option(
                        state,
                        palette,
                        PatchMode::Stored,
                        "Stored",
                        "直接比较已压缩 RSG",
                    )
                    .test_id("rsb-patch-workflow-stored"),
                )
                .child(
                    mode_option(state, palette, PatchMode::Raw, "Raw", "解压后比较并重压缩")
                        .test_id("rsb-patch-workflow-raw"),
                ),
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
        .min_h(px(53.0))
        .items_start()
        .justify_center()
        .flex_col()
        .gap(px(4.0))
        .px(px(12.0))
        .py(px(11.0))
        .rounded_full()
        .border_1()
        .border_color(move || {
            rgb(if selected() {
                workflow_outline(palette, 50)
            } else {
                palette.border
            })
        })
        .bg(move || {
            if selected() {
                rgb(palette.accent_soft)
            } else {
                workflow_surface(palette).alpha(0.62)
            }
        })
        .hover(move |style| {
            style
                .bg(rgb(palette.accent_soft))
                .border_color(rgb(workflow_outline(palette, 50)))
        })
        .focusable(true)
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .disabled(move || state.io.busy.get())
        .child(dynamic(move || {
            label(
                title,
                10.0,
                700,
                if selected() {
                    palette.accent_text
                } else {
                    palette.muted
                },
            )
            .line_height(px(14.0))
        }))
        .child(label(description, 9.0, 400, palette.muted).line_height(px(11.0)))
}

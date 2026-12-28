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
    ui::panels,
    ui::workspace::{self as ui, FOLDER},
    ui::{
        Palette, button, dialog,
        expressive::{self, Edge},
        form::input_field,
        icon, label, mix, studio,
    },
};

const CHECK: &str = "m5 12 4 4L19 6";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";
const PACKAGE: &str = "M4 7l8-4 8 4v10l-8 4-8-4zM4 7l8 4 8-4M12 11v10";
// Leave room for three lines of feedback without shifting the record viewport.
const STATUS_SPACE: f32 = 48.0;
const SHORT_HEIGHT: f32 = 560.0;
const SEARCH: &str = "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0Zm-2 4 6 6";

pub fn page(
    state: Workspace,
    palette: Palette,
    width: f32,
    viewport_width: f32,
    height: Memo<f32>,
) -> View {
    let short = computed(move || height.get() < SHORT_HEIGHT);
    let keyboard_owner = stored(None::<ElementRef>);
    let page = ui::document_frame(viewport_width)
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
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
                .bg(rgb(palette.background))
                .rounded(px(0.0))
                .border(px(0.0))
                .child(dynamic(move || {
                    match state.active.get() {
                        Some(tab) => document(
                            tab,
                            palette,
                            width,
                            viewport_width,
                            short,
                            keyboard_owner,
                            state.show_details,
                        ),
                        None => empty(state, palette),
                    }
                    .style_when(
                        move || {
                            state.active.get().is_some() || state.io.status.with(Option::is_some)
                        },
                        |s| s.mb(px(STATUS_SPACE)),
                    )
                }))
                .child(workspace_status(state, palette)),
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
        state.io.status.get().map(|(message, tone)| {
            let (ink, role) = match tone {
                Tone::Normal if !state.io.busy.get() => {
                    (palette.accent_text, AccessibilityRole::Summary)
                }
                Tone::Normal => (palette.muted, AccessibilityRole::Summary),
                Tone::Warning => (palette.warning, AccessibilityRole::Summary),
                Tone::Error => (palette.error, AccessibilityRole::Alert),
            };
            view()
                .test_id("rsb-patch-status")
                .absolute()
                .left(px(10.0))
                .right(px(10.0))
                .bottom(px(5.0))
                .min_h(px(36.0))
                .px(px(12.0))
                .rounded(px(14.0))
                .bg(rgb(crate::ui::mix(palette.tool_surface(), ink, 7)))
                .justify_center()
                .z_index(5)
                .pointer_events(PointerEvents::None)
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::notice_mark(ink, tone, state.io.busy.get()))
                .child(
                    label(message, 12.0, 520, ink)
                        .flex_1()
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
    use crate::ui::commands as bar;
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
                        tab.summary().name.clone(),
                        state.active.get() == Some(tab),
                        None,
                        move || state.activate(tab),
                        move || state.close(tab),
                    )
                })
            },
        ),
        ui::add_tab(palette, move || state.choose())
            .element_ref(&remember_focus(owner))
            .test_id("rsb-patch-open-tab")
            .disabled(move || state.io.busy.get()),
    )
    .child(bar::group(state.active, move |tab, row| {
        row.child(
            bar::command(
                palette,
                "patch-quick-apply",
                nsh_core::t!("desk-apply"),
                bar::RUN,
                bar::Action::First,
                move || state.workflow(Workflow::Apply, Some(tab)),
            )
            .disabled(move || state.io.busy.get()),
        )
        .child(
            bar::command(
                palette,
                "patch-quick-export",
                nsh_core::t!("desk-export"),
                bar::DOWNLOAD,
                bar::Action::Primary,
                move || state.export(tab),
            )
            .disabled(move || state.io.busy.get()),
        )
    }))
}

fn empty(state: Workspace, palette: Palette) -> View {
    use crate::ui::launch::{self, AppRoute};
    let action = |name: &'static str, glyph: &'static str, workflow: Option<Workflow>| {
        launch::action(
            palette,
            name,
            Some(glyph),
            workflow.is_none(),
            move || match workflow {
                Some(workflow) => state.workflow(workflow, None),
                None => state.choose(),
            },
        )
        .disabled(move || state.io.busy.get())
    };
    let caption = "对比两个 RSB 生成补丁，或打开已有的 RSBP，检查内容后应用到原归档。";
    let actions = launch::actions()
        .test_id("rsb-patch-hero-actions")
        .child(action("打开补丁", ui::OPEN_FOLDER, None))
        .child(action(
            "创建补丁",
            "M4 5h7l2 2h7v12H4zM12 10v6M9 13h6",
            Some(Workflow::Create),
        ))
        .child(action(
            "应用补丁",
            "M4 5h7l2 2h7v12H4zM8 13h8M13 10l3 3-3 3",
            Some(Workflow::Apply),
        ));
    launch::landing(
        palette,
        AppRoute::RsbPatch,
        "rsb-patch-hero-mark",
        view()
            .child(
                launch::title(palette, "创建、检查或应用 RSB 补丁").test_id("rsb-patch-hero-title"),
            )
            .child(launch::description(palette, caption))
            .child(actions),
    )
}

fn document(
    tab: Tab,
    palette: Palette,
    width: f32,
    viewport_width: f32,
    short: Memo<bool>,
    owner: Stored<Option<ElementRef>>,
    show_details: Signal<bool>,
) -> View {
    let summary = tab.summary();
    let narrow = viewport_width <= 720.0;
    let available = width - if viewport_width <= 1200.0 { 4.0 } else { 20.0 };
    let info = panels::Panel::new("panels/rsb-patch-details-width", 236.0, 520.0);
    let right = panels::Layout::new(
        move || available,
        if width >= 1024.0 { 520.0 } else { 420.0 },
        || None,
        move || (!narrow && show_details.get()).then(|| info.request((width * 0.265).min(354.0))),
    )
    .right(info);
    let header = summary.clone();
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(8.0))
        .child(dynamic(move || {
            if narrow {
                compact_summary(tab, &header, palette, short.get())
            } else {
                studio::bar(palette)
                    .test_id("rsb-patch-metrics")
                    .child(
                        studio::identity(
                            palette,
                            crate::navigation::AppRoute::RsbPatch,
                            "rsb-patch-name",
                            header.name.clone(),
                            format!(
                                "RSBP  ·  {} RSG  ·  VCDIFF {}",
                                header.packet_count,
                                ui::units(header.total_delta_size)
                            ),
                        )
                        .flex_1(),
                    )
                    .child(
                        size_comparison(&header, palette).w(px((width * 0.4).clamp(248.0, 416.0))),
                    )
                    .child(panels::toggle(
                        palette,
                        "rsb-patch-toggle-details",
                        nsh_core::t!("desk-details"),
                        panels::DETAILS,
                        show_details,
                    ))
            }
        }))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(records(tab, summary.clone(), palette, width, short, owner))
                .child((!narrow).then(|| right.divider(palette, "rsb-patch-inspector-splitter")))
                .child((!narrow).then(|| right.dock(details(tab, summary, palette).flex_1()))),
        )
}

// A selected packet replaces the summary on a phone. Keep its height fixed so
// the next press or arrow key addresses the same table row.
fn compact_summary(tab: Tab, summary: &PatchSummary, p: Palette, short: bool) -> View {
    let selected = tab.selected.get().and_then(|i| summary.records.get(i));
    let (title, description) = match selected {
        Some(record) => (
            format!("{}  ·  {}", record.name, ui::units(record.delta_size)),
            format!("MD5  {}", record.before_md5),
        ),
        None => (
            format!(
                "{}  →  {}  RSB",
                ui::units(summary.container_size),
                ui::units(summary.target_archive_size)
            ),
            format!(
                "VCDIFF {}  ·  {} {}",
                ui::units(summary.total_delta_size),
                nsh_core::t!("studio-patch-header"),
                ui::units(summary.information_delta_size)
            ),
        ),
    };
    studio::surface(p)
        .test_id("rsb-patch-metrics")
        .flex_shrink_0()
        .h(px(if short { 52.0 } else { 68.0 }))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(13.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(label(title, 14.0, 640, p.ink).truncate())
                .child(label(description, 11.0, 520, p.muted).truncate()),
        )
        .child(if selected.is_some() {
            studio::icon_action(p, nsh_core::t!("pam.close_menu"), CLOSE, move || {
                tab.selected.set(None)
            })
            .test_id("patch-clear-selection")
        } else {
            studio::badge(p, "RSBP")
        })
}

fn size_comparison(summary: &PatchSummary, p: Palette) -> View {
    let total = summary.container_size.max(summary.target_archive_size);
    view().gap(px(5.0)).children(
        [
            (
                nsh_core::t!("studio-patch-size"),
                summary.container_size,
                p.accent,
            ),
            (
                nsh_core::t!("studio-patch-target"),
                summary.target_archive_size,
                p.muted,
            ),
        ]
        .into_iter()
        .map(|(title, size, color)| {
            view()
                .flex_row()
                .gap(px(10.0))
                .items_center()
                .child(label(title, 12.0, 520, p.muted).w(px(86.0)).truncate())
                .child(view().flex_1().child(studio::meter(p, size, total, color)))
                .child(
                    label(ui::units(size), 12.0, 610, p.ink)
                        .w(px(78.0))
                        .text_right(),
                )
        }),
    )
}

fn packet_filters(tab: Tab, summary: &PatchSummary, p: Palette) -> View {
    let changed = summary.changed_packet_count;
    let total = summary.packet_count;
    studio::rail(p).test_id("patch-filters").children(
        [
            (
                "patch-filter-all",
                nsh_core::t!("studio-patch-all"),
                None,
                total,
            ),
            (
                "patch-filter-changed",
                nsh_core::t!("studio-patch-changed"),
                Some(true),
                changed,
            ),
            (
                "patch-filter-reused",
                nsh_core::t!("studio-patch-reused"),
                Some(false),
                total.saturating_sub(changed),
            ),
        ]
        .into_iter()
        .map(|(id, title, choice, count)| {
            studio::segment(
                p,
                format!("{title}  {count}"),
                move || tab.changed.get() == choice,
                move || {
                    if tab.changed.get_untracked() != choice {
                        batch(|| {
                            tab.changed.set(choice);
                            tab.selected.set(None);
                            tab.limit.set(RECORD_PAGE);
                        });
                    }
                },
            )
            .test_id(id)
            .px(px(9.0))
            .style_when(|| window().width.0 <= 1020.0, |s| s.flex_1())
        }),
    )
}

fn records(
    tab: Tab,
    summary: Arc<PatchSummary>,
    palette: Palette,
    width: f32,
    short: Memo<bool>,
    owner: Stored<Option<ElementRef>>,
) -> View {
    let inline = move || width >= 1024.0;
    let total = summary.records.len();
    let all = summary.clone();
    let filtered = computed(move || {
        let query = tab.query.with(|v| v.trim().to_ascii_lowercase());
        let changed = tab.changed.get();
        all.records
            .iter()
            .enumerate()
            .filter(|(_, record)| {
                changed.is_none_or(|expected| expected == record.changed)
                    && (query.is_empty() || record.name.to_ascii_lowercase().contains(&query))
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>()
    });
    let displayed = computed(move || {
        let limit = tab.limit.get();
        filtered.with(|indices| indices[..limit.min(indices.len())].to_vec())
    });
    studio::surface(palette)
        .flex_1()
        .overflow_hidden()
        .child(
            view()
                .test_id("rsb-patch-record-header")
                .style_when(inline, |v| v.flex_row().items_center())
                .gap(px(6.0))
                .px(px(10.0))
                .py(move || px(if short.get() { 5.0 } else { 10.0 }))
                .flex_shrink_0()
                .child(packet_filters(tab, &summary, palette))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .style_when(inline, |s| s.flex_1())
                        .min_w(px(0.0))
                        .gap(px(10.0))
                        .child(record_search(tab, palette, remember_focus(owner)))
                        .child(dynamic(move || {
                            label(
                                format!("{} / {total}", filtered.with(Vec::len)),
                                12.0,
                                590,
                                palette.muted,
                            )
                            .flex_shrink_0()
                            .pr(px(4.0))
                        })),
                ),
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

fn record_search(tab: Tab, palette: Palette, field: ElementRef) -> View {
    let focus = if palette.dark {
        palette.accent
    } else {
        palette.accent_text
    };
    view()
        .test_id("rsb-patch-search-box")
        .flex_1()
        .min_w(px(0.0))
        .h(px(40.0))
        .flex_row()
        .items_center()
        .pl(px(12.0))
        .rounded(px(14.0))
        .bg(rgb(palette.control))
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
            .border(px(0.0))
            .bg(rgba(0))
            .text_size(px(13.0))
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
    // Size the leading column from the space left by the details pane.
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
                .header_height(px(33.0))
                .row_height(px(43.0))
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
                    label(cell.title.clone(), 11.0, 650, palette.faint)
                        .label(cell.title.clone())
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
    let ink = if selected {
        palette.on_soft
    } else {
        palette.ink
    };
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
                label(record.name.clone(), 13.0, 520, ink)
                    .number_of_lines(1)
                    .min_w(px(0.0)),
            ),
        "status" => view()
            .test_id(&format!("rsb-patch-record-status-{index}"))
            .items_start()
            .child(change_badge(palette, record_status(record), record.changed)),
        "delta" => view().pr(px(12.0)).child(
            label(ui::units(record.delta_size), 12.0, 500, ink)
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
                11.0,
                650,
                if changed {
                    palette.accent_text
                } else {
                    palette.faint
                },
            )
            .line_height(px(14.0)),
        )
}

fn details(tab: Tab, summary: Arc<PatchSummary>, p: Palette) -> View {
    studio::surface(p)
        .flex_shrink_0()
        .overflow_hidden()
        .test_id("rsb-patch-details")
        .child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
            let selected = tab.selected.get().and_then(|i| summary.records.get(i));
            let mut body = view().p(px(16.0)).gap(px(16.0));
            if let Some(record) = selected {
                body = body.child(
                    view()
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(studio::heading(p, PACKAGE, "RSG"))
                                .child(
                                    studio::icon_action(
                                        p,
                                        nsh_core::t!("pam.close_menu"),
                                        CLOSE,
                                        move || tab.selected.set(None),
                                    )
                                    .test_id("patch-clear-selection"),
                                ),
                        )
                        .child(label(record.name.clone(), 16.0, 620, p.ink).number_of_lines(3))
                        .child(view().items_start().child(change_badge(
                            p,
                            if record.changed {
                                "包含 VCDIFF"
                            } else {
                                "复用原始包"
                            },
                            record.changed,
                        )))
                        .child(studio::fact(p, "Delta size", ui::units(record.delta_size)))
                        .child(
                            view()
                                .p(px(12.0))
                                .gap(px(6.0))
                                .rounded(px(14.0))
                                .bg(rgb(p.control))
                                .child(label("Before MD5", 12.0, 590, p.muted))
                                .child(
                                    label(record.before_md5.clone(), 12.0, 530, p.ink)
                                        .number_of_lines(2),
                                ),
                        ),
                );
            }
            body = body.child(
                view()
                    .test_id("patch-overview")
                    .gap(px(5.0))
                    .child(studio::heading(
                        p,
                        studio::STATS,
                        nsh_core::t!("studio-patch-details"),
                    ))
                    .child(studio::fact(
                        p,
                        "VCDIFF",
                        ui::units(summary.total_delta_size),
                    ))
                    .child(studio::fact(
                        p,
                        "RSG",
                        ui::units(
                            summary
                                .total_delta_size
                                .saturating_sub(summary.information_delta_size),
                        ),
                    ))
                    .child(studio::fact(
                        p,
                        nsh_core::t!("studio-patch-header"),
                        format!(
                            "{} · {}",
                            if summary.information_changed {
                                nsh_core::t!("studio-patch-changed")
                            } else {
                                nsh_core::t!("studio-patch-reused")
                            },
                            ui::units(summary.information_delta_size)
                        ),
                    ))
                    .child(studio::meter(
                        p,
                        summary.changed_packet_count,
                        summary.packet_count,
                        p.accent,
                    ))
                    .child(studio::fact(
                        p,
                        nsh_core::t!("studio-patch-changed"),
                        format!(
                            "{} / {} RSG",
                            summary.changed_packet_count, summary.packet_count
                        ),
                    )),
            );
            if selected.is_none()
                && let Some((index, largest)) = summary
                    .records
                    .iter()
                    .enumerate()
                    .filter(|(_, record)| record.changed)
                    .max_by_key(|(_, record)| record.delta_size)
            {
                let name = largest.name.clone();
                body = body.child(
                    button(name.clone(), move || {
                        batch(|| {
                            tab.changed.set(Some(true));
                            tab.query.set(name.clone());
                            tab.limit.set(RECORD_PAGE.max(index + 1));
                            tab.selected.set(Some(index));
                        });
                    })
                    .test_id("patch-open-largest")
                    .flex_col()
                    .items_start()
                    .gap(px(8.0))
                    .p(px(15.0))
                    .rounded(px(16.0))
                    .focusable(true)
                    .bg(rgb(p.accent_soft))
                    .hover(move |s| s.bg(rgb(p.control_hover)))
                    .child(label(
                        nsh_core::t!("studio-patch-largest"),
                        12.0,
                        560,
                        p.on_soft,
                    ))
                    .child(label(largest.name.clone(), 15.0, 650, p.ink).truncate())
                    .child(
                        view()
                            .flex_row()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(label(ui::units(largest.delta_size), 13.0, 580, p.on_soft))
                            .child(icon(studio::NEXT, p.on_soft, 17.0)),
                    ),
                );
            }
            body
        })))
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
                nsh_core::t!("studio-patch-create"),
                nsh_core::t!("studio-patch-compare"),
                nsh_core::t!("studio-patch-target"),
                "RSB / OBB",
                ARCHIVE_ACCEPT,
                nsh_core::t!("studio-patch-make"),
                "M4 5h7l2 2h7v12H4zM12 10v6M9 13h6",
            ),
            Workflow::Apply => (
                nsh_core::t!("studio-patch-apply"),
                nsh_core::t!("studio-patch-rebuild"),
                nsh_core::t!("studio-patch-file"),
                "RSBP / .rsbpatch",
                PATCH_ACCEPT,
                nsh_core::t!("studio-patch-export"),
                "M4 5h7l2 2h7v12H4zM8 13h8M13 10l3 3-3 3",
            ),
        };
    let panel_width = || (window().width.0 - 32.0).clamp(0.0, 648.0);
    let panel_height = || (window().height.0 - 32.0).clamp(0.0, 720.0);
    let side_by_side = computed(|| window().width.0 >= 610.0);
    let content_height = signal(0.0_f32);
    let footer_height = signal(72.0_f32);
    let inset = move || px(if side_by_side.get() { 24.0 } else { 16.0 });
    let preferred_height = move || match content_height.get() {
        0.0 if side_by_side.get() => 406.0,
        0.0 => 502.0,
        body => body + footer_height.get() + 2.0,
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
    // Use a separate bottom notice when clear of the dialog. On shallow
    // screens, reserve a separate readable tray instead of covering the
    // scrolling form or moving the action buttons when a result arrives.
    let in_card = computed(move || {
        let free_below = (window().height.0 - preferred_height()) / 2.0;
        free_below < notice_bottom() + WORKFLOW_NOTICE_HEIGHT + 8.0
    });
    let tray = move || {
        if in_card.get() && has_notice() {
            WORKFLOW_NOTICE_HEIGHT.min((panel_height() - footer_height.get() - 48.0).max(0.0))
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
        .px(inset)
        .pt(inset)
        .gap(px(16.0))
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
                .gap(px(12.0))
                .child(when(
                    move || side_by_side.get(),
                    move || {
                        view()
                            .size(px(48.0))
                            .rounded(px(17.0))
                            .items_center()
                            .justify_center()
                            .bg(rgb(palette.accent_soft))
                            .child(icon(glyph, palette.on_soft, 25.0))
                    },
                ))
                .child(
                    view()
                        .min_w(px(0.0))
                        .flex_1()
                        .child(
                            label(title.clone(), 22.0, 660, palette.ink)
                                .role(AccessibilityRole::Header)
                                .test_id("rsb-patch-workflow-title")
                                .line_height(px(28.0))
                                .letter_spacing(px(-0.2)),
                        )
                        .child(
                            label(description, 13.0, 450, palette.muted)
                                .test_id("rsb-patch-workflow-caption")
                                .line_height(px(19.0))
                                .mt(px(6.0)),
                        ),
                )
                .child(
                    studio::icon_action(palette, nsh_core::t!("studio-close"), CLOSE, move || {
                        state.cancel()
                    })
                    .focus_visible(move |s| s.outline(px(0.0)).bg(rgb(palette.control_hover)))
                    .test_id("rsb-patch-workflow-close")
                    .disabled(move || state.io.busy.get()),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(dynamic(move || {
                    let files = u64::from(state.draft.before.with(Option::is_some))
                        + u64::from(state.draft.other.with(Option::is_some));
                    view()
                        .flex_1()
                        .gap(px(8.0))
                        .child(
                            label(
                                format!("{}   {files} / 2", nsh_core::t!("studio-entries")),
                                14.0,
                                620,
                                palette.ink,
                            )
                            .test_id("patch-input-count"),
                        )
                        .child(expressive::connected().children((0..2).map(move |index| {
                            view()
                                .flex_1()
                                .h(px(6.0))
                                .rounded_full()
                                .bg(rgb(if index < files {
                                    palette.accent
                                } else {
                                    palette.control_hover
                                }))
                        })))
                }))
                .child((workflow == Workflow::Create).then(|| {
                    studio::icon_action(
                        palette,
                        nsh_core::t!("studio-swap-sources"),
                        "M3 7h17m-4-4 4 4-4 4m5 6H4m4-4-4 4 4 4",
                        move || {
                            let draft = state.draft;
                            let left = draft.before.get_untracked();
                            let right = draft.other.get_untracked();
                            batch(|| {
                                draft.before.set(right);
                                draft.other.set(left);
                                state.io.status.set(None);
                            });
                        },
                    )
                    .test_id("patch-swap-sources")
                    .disabled(move || {
                        state.io.busy.get()
                            || (state.draft.before.with(Option::is_none)
                                && state.draft.other.with(Option::is_none))
                    })
                })),
        )
        .child(
            view()
                .test_id("rsb-patch-workflow-slots")
                .grid()
                .grid_template_columns(wrap)
                .gap(px(3.0))
                .child(
                    file_slot(
                        state,
                        state.draft.before,
                        palette,
                        nsh_core::t!("studio-patch-source"),
                        "RSB / OBB",
                        ARCHIVE_ACCEPT,
                        true,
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
                        false,
                    )
                    .test_id("rsb-patch-workflow-other"),
                ),
        )
        .child(workflow_modes(state, palette));
    // The two actions can wrap in translation. Measure the actual footer
    // and give the remaining space to the independently scrollable form.
    let footer = view()
        .test_id("rsb-patch-workflow-footer")
        .w_full()
        .flex_shrink_0()
        .px(inset)
        .pt(px(16.0))
        .pb(inset)
        .on_layout(move |b: &Bounds<Points>| {
            if b.size.height.0 != footer_height.get_untracked() {
                footer_height.set(b.size.height.0);
            }
        })
        .child(
            view()
                .test_id("rsb-patch-workflow-buttons")
                .flex_row()
                .flex_wrap()
                .justify_end()
                .gap(px(8.0))
                .child(
                    workflow_button(palette, nsh_core::t!("studio-cancel"), None, move || {
                        state.cancel()
                    })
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
    crate::ui::dialog::workspace_modal()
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
                .child(dialog::workspace_scrim())
                .child(dialog::toolbar_shade()),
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
                        let [origin, _] =
                            crate::shell::workspace_origin(window().width.0, workspace_width);
                        px(origin + inset())
                    })
                    .right(move || px(inset()))
                    .bottom(move || px(notice_bottom()))
            },
        ))
        .child(
            dialog::panel(palette)
                .test_id("rsb-patch-workflow")
                .w(move || px(panel_width()))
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
                            px((cap - 2.0 - reserved - footer_height.get()).max(0.0))
                        })
                        .test_id("rsb-patch-workflow-scroll")
                        .child(body),
                )
                .child(footer)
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

fn workflow_notice(state: Workspace, p: Palette, in_card: bool) -> View {
    view()
        .min_h(px(38.0))
        .justify_center()
        .pointer_events(PointerEvents::None)
        .when(!in_card, |s| {
            s.rounded(px(16.0))
                .bg(rgb(p.tool_surface()))
                .px(px(14.0))
                .py(px(7.0))
                .shadow(ui::document_shadow(p.dark))
        })
        .child(dynamic(move || {
            state.io.status.get().map(|(message, tone)| {
                let (ink, role) = match tone {
                    Tone::Normal => (p.accent_text, AccessibilityRole::Summary),
                    Tone::Warning => (p.warning, AccessibilityRole::Summary),
                    Tone::Error => (p.error, AccessibilityRole::Alert),
                };
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(9.0))
                    .child(ui::notice_mark(ink, tone, state.io.busy.get()))
                    .child(
                        label(message, 12.0, 540, ink)
                            .flex_1()
                            .line_height(px(17.0))
                            .number_of_lines(3)
                            .role(role),
                    )
            })
        }))
}

fn workflow_button(
    palette: Palette,
    title: impl Into<SharedString>,
    glyph: Option<&'static str>,
    press: impl Fn() + 'static,
) -> View {
    let title = title.into();
    let action = if let Some(glyph) = glyph {
        studio::action(palette, title, glyph, true, press)
    } else {
        button(title.clone(), press)
            .h(px(40.0))
            .px(px(18.0))
            .rounded_full()
            .focusable(true)
            .bg(rgb(palette.control))
            .hover(move |s| s.bg(rgb(palette.control_hover)))
            .disabled_style(|s| s.opacity(0.4))
            .child(label(title, 14.0, 600, palette.ink))
    };
    Edge::Single
        .shape(action, 40.0)
        .style_when(|| window().width.0 < 440.0, |s| s.flex_grow(1.0))
}

fn file_slot(
    state: Workspace,
    slot: Signal<Option<Input>>,
    palette: Palette,
    title: impl Into<SharedString>,
    hint: &'static str,
    accept: &'static str,
    first: bool,
) -> View {
    let title = title.into();
    let loaded = move || slot.with(Option::is_some);
    button(title.clone(), move || state.choose_input(slot, accept))
        .min_w(px(0.0))
        .h(px(92.0))
        .w_full()
        .flex_row()
        .gap(px(12.0))
        .p(px(12.0))
        .justify_start()
        .focusable(true)
        .rounded(px(6.0))
        .style_when(
            || window().width.0 >= 610.0,
            move |s| {
                if first {
                    s.rounded_l(px(22.0))
                } else {
                    s.rounded_r(px(22.0))
                }
            },
        )
        .style_when(
            || window().width.0 < 610.0,
            move |s| {
                if first {
                    s.rounded_t(px(22.0))
                } else {
                    s.rounded_b(px(22.0))
                }
            },
        )
        .border_1()
        .border_dashed()
        .border_color(rgb(mix(palette.border, palette.muted, 42)))
        .bg(rgb(palette.control))
        .style_when(loaded, move |style| {
            style
                .border_solid()
                .border_color(rgb(palette.accent_soft))
                .bg(rgb(palette.accent_soft))
        })
        .hover(move |style| {
            style
                .border_solid()
                .border_color(rgb(palette.accent_text))
                .bg(rgb(mix(palette.accent_soft, palette.accent, 8)))
        })
        .transition_colors()
        .duration(160.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .disabled(move || state.io.busy.get())
        .child(
            view()
                .test_id("rsb-patch-workflow-slot-icon")
                .size(px(40.0))
                .flex_shrink_0()
                .rounded(move || px(if loaded() { 20.0 } else { 13.0 }))
                .items_center()
                .justify_center()
                .bg(move || {
                    rgb(if loaded() {
                        palette.accent
                    } else {
                        palette.tool_surface()
                    })
                })
                .child(dynamic(move || {
                    if loaded() {
                        icon(CHECK, Palette::ON_ACCENT, 20.0)
                    } else {
                        icon(FOLDER, palette.accent_text, 20.0)
                    }
                })),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(
                    label(title, 15.0, 640, palette.ink)
                        .line_height(px(17.0))
                        .number_of_lines(1),
                )
                .child(dynamic(move || {
                    let (name, size) = slot.with(|input| {
                        input.as_ref().map_or_else(
                            || (hint.to_owned(), nsh_core::t!("desk-open").to_string()),
                            |input| (input.name().to_owned(), ui::units(input.size())),
                        )
                    });
                    view()
                        .gap(px(4.0))
                        .child(
                            label(name.clone(), 13.0, 540, palette.muted)
                                .tooltip(crate::ui::tooltip(name))
                                .line_height(px(16.0))
                                .truncate(),
                        )
                        .child(
                            label(size, 12.0, 540, palette.accent_text)
                                .line_height(px(14.0))
                                .number_of_lines(1),
                        )
                })),
        )
}

fn workflow_modes(state: Workspace, p: Palette) -> View {
    let title = nsh_core::t!("studio-patch-mode");
    view()
        .test_id("rsb-patch-workflow-mode")
        .gap(px(10.0))
        .child(
            view()
                .test_id("rsb-patch-workflow-mode-heading")
                .gap(px(3.0))
                .child(label(title.clone(), 16.0, 640, p.ink).line_height(px(21.0)))
                .child(
                    label(nsh_core::t!("studio-patch-match"), 13.0, 460, p.muted)
                        .line_height(px(18.0)),
                ),
        )
        .child(
            expressive::connected()
                .test_id("rsb-patch-workflow-options")
                .role(AccessibilityRole::Group)
                .label(title)
                .items_stretch()
                .child(
                    mode_option(
                        state,
                        p,
                        PatchMode::Stored,
                        "Stored",
                        nsh_core::t!("studio-patch-stored"),
                    )
                    .test_id("rsb-patch-workflow-stored"),
                )
                .child(
                    mode_option(
                        state,
                        p,
                        PatchMode::Raw,
                        "Raw",
                        nsh_core::t!("studio-patch-raw"),
                    )
                    .test_id("rsb-patch-workflow-raw"),
                ),
        )
}

fn mode_option(
    state: Workspace,
    p: Palette,
    mode: PatchMode,
    title: &'static str,
    description: impl Into<SharedString>,
) -> View {
    let selected = move || state.draft.mode.get() == mode;
    let action = button(title, move || state.draft.mode.set(mode))
        .min_w(px(0.0))
        .flex_1()
        .min_h(px(72.0))
        .items_start()
        .justify_start()
        .flex_col()
        .gap(px(4.0))
        .px(px(14.0))
        .py(px(10.0))
        .bg(move || rgb(if selected() { p.accent_soft } else { p.control }))
        .hover(move |s| s.bg(rgb(mix(p.accent_soft, p.accent, 10))))
        .focusable(true)
        .accessibility_state(move || AccessibilityState {
            pressed: Some(crate::ui::checked(selected())),
            ..Default::default()
        })
        .disabled(move || state.io.busy.get())
        .child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .gap(px(8.0))
                .child(
                    label(title, 15.0, 660, p.ink)
                        .flex_1()
                        .line_height(px(20.0))
                        .text_color(move || rgb(if selected() { p.on_soft } else { p.ink })),
                )
                .child(
                    view()
                        .size(px(20.0))
                        .rounded_full()
                        .border_1()
                        .border_color(move || rgb(if selected() { p.accent } else { p.faint }))
                        .bg(move || if selected() { rgb(p.accent) } else { rgba(0) })
                        .items_center()
                        .justify_center()
                        .child(when(selected, move || {
                            icon(CHECK, Palette::ON_ACCENT, 14.0)
                        })),
                ),
        )
        .child(
            label(description, 12.0, 480, p.muted)
                .line_height(px(17.0))
                .text_color(move || rgb(if selected() { p.on_soft } else { p.muted })),
        );
    let edge = if mode == PatchMode::Stored {
        Edge::First
    } else {
        Edge::Last
    };
    edge.shape(action, 40.0)
        .style_when(selected, |s| s.rounded_l(px(20.0)).rounded_r(px(20.0)))
}

//! Packet filters, search and keyboard-accessible record table.
use super::*;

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

pub(super) fn records(
    tab: Tab,
    summary: Arc<PatchSummary>,
    palette: Palette,
    width: Memo<f32>,
    short: Memo<bool>,
    owner: Stored<Option<ElementRef>>,
) -> View {
    let inline = move || width.get() >= 1024.0;
    let columns = computed(move || (width.get() > 520.0, width.get() > 720.0));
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
        .child(dynamic(move || {
            columns.get();
            record_table(
                tab,
                summary.clone(),
                displayed,
                palette,
                width.get_untracked(),
                owner,
            )
        }))
        .child(when(
            move || displayed.with(Vec::len) < filtered.with(Vec::len),
            move || {
                ui::action(
                    palette,
                    nsh_core::t!("patch.more"),
                    None,
                    false,
                    move || {
                        tab.limit
                            .update(|limit| *limit = limit.saturating_add(RECORD_PAGE));
                    },
                )
                .mx(px(8.0))
                .my(px(5.0))
                .flex_shrink_0()
            },
        ))
}

fn record_search(tab: Tab, palette: Palette, field: ElementRef) -> View {
    let query = form::bound_input(
        palette,
        nsh_core::t!("patch.search"),
        tab.query,
        move || {
            tab.limit.set(RECORD_PAGE);
            tab.selected.set(None);
        },
    )
    .test_id("rsb-patch-search");
    form::search_box(palette, field, query)
        .test_id("rsb-patch-search-box")
        .flex_1()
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
                        record_column("status", nsh_core::t!("common.status"), status),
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
                    label(cell.title.clone(), 11.0, 650, palette.muted)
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
                    label(nsh_core::t!("patch.no-match"), 11.0, 530, palette.muted)
                        .pl(px(12.0))
                        .pt(px(12.0)),
                ),
        )
}

fn record_column(key: &'static str, title: impl Into<SharedString>, width: f32) -> DataTableColumn {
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

fn record_status(record: &PatchRecordSummary) -> String {
    nsh_core::t!(if record.changed {
        "patch.changed"
    } else {
        "patch.reused"
    })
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

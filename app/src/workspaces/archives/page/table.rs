//! Virtualized file rows, table sorting and context actions.
use super::*;
use lawnforge_handoff::EntryAction;

pub(super) fn file_table(state: Workspace, tab: Tab, palette: Palette, rows: ArchiveRows) -> View {
    let kind = state.kind;
    let width = signal(0.0);
    let height = signal(0.0);
    let narrow = computed(move || width.get() < 575.0);
    let columns = computed(move || {
        if tab.tiles.get() {
            browser::tile_columns(width.get())
        } else {
            1
        }
    });
    let count = computed(move || rows.visible.get().div_ceil(columns.get()));
    let blank_height =
        move || (height.get() - count.get() as f32 * browser::row_pitch(tab.tiles.get())).max(0.0);
    let choices = rows.choices(tab);
    browser::table(palette, "archive-file-table")
        .child(toolbar::list_header(state, tab, palette, narrow, choices))
        .child(
            choices.region(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(dynamic(move || {
                        table_header(kind, tab, palette, narrow.get() || tab.tiles.get(), choices)
                    }))
                    .child(
                        browser::entries().child(
                            view()
                                .flex_1()
                                .min_h(px(0.0))
                                .relative()
                                .on_layout(move |bounds: &Bounds<Points>| {
                                    height.set(bounds.size.height.0);
                                    width.set(bounds.size.width.0);
                                })
                                .child(when(
                                    move || count.get() > 0,
                                    move || {
                                        dynamic(move || {
                                            let tiles = tab.tiles.get();
                                            let cols = columns.get();
                                            let compact = narrow.get();
                                            browser::entry_rows(
                                                move || rows.visible.get(),
                                                cols,
                                                tiles,
                                                move |index| {
                                                    file_row(
                                                        state, tab, palette, rows, index, compact,
                                                        tiles,
                                                    )
                                                },
                                            )
                                            .test_id("archive-entry-list")
                                        })
                                    },
                                ))
                                // The blank area is a sibling of the rows, not an ancestor.
                                // NSH then never sees a row's held finger on both triggers.
                                .child(when(
                                    move || blank_height() > 0.5,
                                    move || {
                                        archive_menu(state, tab, palette, None, None)
                                            .absolute()
                                            .left_0()
                                            .right_0()
                                            .bottom_0()
                                            .h(move || px(blank_height()))
                                            .trigger(
                                                view()
                                                    .w_full()
                                                    .h_full()
                                                    .focusable(true)
                                                    .role(AccessibilityRole::Group)
                                                    .label(nsh_core::t!("archive-actions"))
                                                    .test_id("archive-list-blank")
                                                    .child(when(
                                                        move || rows.visible.get() == 0,
                                                        move || {
                                                            empty_file_list(
                                                                state.kind, tab, palette,
                                                            )
                                                        },
                                                    )),
                                            )
                                    },
                                )),
                        ),
                    ),
            ),
        )
        .child(when(
            move || rows.more() > 0,
            move || {
                button(nsh_core::t!("archive.more"), move || {
                    tab.limit.update(|limit| *limit += state.kind.page_size())
                })
                .h(px(32.0))
                .focusable(true)
                .flex_shrink_0()
                .child(dynamic(move || {
                    let shown = rows.visible.get();
                    let total = rows.data.with(|rows| rows.len());
                    label(
                        nsh_core::t!(
                            "archive.more-count",
                            count = (total - shown).min(state.kind.page_size()),
                            shown = shown,
                            total = total
                        ),
                        11.0,
                        600,
                        palette.accent_text,
                    )
                }))
            },
        ))
}

fn empty_file_list(kind: Kind, tab: Tab, palette: Palette) -> View {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .p(px(12.0))
        .child(dynamic(move || {
            let (glyph, title, hint) =
                if !tab.query.with(String::is_empty) || tab.scope.get() != Scope::Directory {
                    (
                        SEARCH,
                        nsh_core::t!("desk-no-results"),
                        nsh_core::t!("archive.retry-search"),
                    )
                } else {
                    let hint = match kind {
                        Kind::Pak => nsh_core::t!("archive.add-hint"),
                        Kind::Dzip => nsh_core::t!("archive.folder-hint"),
                    };
                    (FOLDER, nsh_core::t!("archive.empty"), hint)
                };
            view()
                .items_center()
                .gap(px(4.0))
                .child(icon(glyph, palette.muted, 24.0))
                .child(label(title, 12.0, 620, palette.muted))
                .child(label(hint, 11.0, 500, palette.muted))
        }))
}

fn table_cells(kind: Kind, compact: bool) -> View {
    browser::columns(match (kind, compact) {
        (_, true) => "minmax(0px,1fr) 62px 68px",
        (Kind::Pak, false) => "minmax(0px,1fr) 67px 81px 158px",
        (Kind::Dzip, false) => "minmax(0px,1fr) 89px 84px 78px 54px",
    })
}

fn table_header(
    kind: Kind,
    tab: Tab,
    palette: Palette,
    compact: bool,
    choices: SelectionList<Row>,
) -> View {
    let sort = move |title, key, right| {
        browser::sort_button(palette, tab.sort, title, key, right, move || {
            tab.clicks.set(Default::default());
        })
    };
    if tab.tiles.get() {
        return choices.grid_header(palette, tab.sort, "archive-table-head");
    }
    browser::table_header(table_cells(kind, compact), palette, "archive-table-head")
        .pr(px(17.0))
        .pl(px(if is_desktop() { 17.0 } else { 8.0 }))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .min_w(px(0.0))
                .h_full()
                .child(choices.master(palette))
                .child(sort(nsh_core::t!("archive-name"), BrowserSortKey::Name, false).flex_1()),
        )
        .children(columns_for(kind, compact).into_iter().map(|(title, key)| {
            match key {
                Some(key) => sort(
                    title,
                    key,
                    key == BrowserSortKey::Size || kind == Kind::Dzip,
                ),
                None => view().child(
                    label(title, 11.0, 600, palette.muted)
                        .when(kind == Kind::Dzip, |text| text.text_right())
                        .when(kind == Kind::Pak, |t| t.ml(px(12.0))),
                ),
            }
        }))
}

fn columns_for(kind: Kind, compact: bool) -> Vec<(String, Option<BrowserSortKey>)> {
    use BrowserSortKey::{Size, Type};
    match kind {
        Kind::Pak if compact => vec![
            (nsh_core::t!("archive-type"), Some(Type)),
            (nsh_core::t!("archive-size"), Some(Size)),
        ],
        Kind::Dzip if compact => vec![
            (nsh_core::t!("archive-codec"), Some(Type)),
            (nsh_core::t!("archive-original"), Some(Size)),
        ],
        Kind::Pak => vec![
            (nsh_core::t!("archive-type"), Some(Type)),
            (nsh_core::t!("archive-size"), Some(Size)),
            (nsh_core::t!("desk-properties"), None),
        ],
        Kind::Dzip => vec![
            (nsh_core::t!("archive-original"), Some(Size)),
            (nsh_core::t!("archive-packed"), None),
            (nsh_core::t!("archive-codec"), Some(Type)),
            (nsh_core::t!("studio-volumes"), None),
        ],
    }
}

fn file_row(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    rows: ArchiveRows,
    index: usize,
    compact: bool,
    tiles: bool,
) -> View {
    let Some(row) = rows.data.with(|items| items.get(index).cloned()) else {
        return view();
    };
    let choices = rows.choices(tab);
    let styled = row.target.clone();
    let opened = styled.clone();
    let check = choices.checkbox(palette, &row.path, "archive-row-check", index, &row.target);
    let name = row.name().to_owned();
    let is_folder = row.kind == PakEntryKind::Directory;
    let pak = state.kind == Kind::Pak;
    let size = if pak {
        pak::format_bytes(row.size)
    } else {
        ui::units(row.size)
    };
    let codec = match row.compression {
        Some(value) => compression_label(value).to_string(),
        None if is_folder => nsh_core::t!("studio-folders"),
        None => "—".into(),
    };
    let packed = row.packed.map_or_else(|| "—".into(), ui::units);
    let volume = row
        .volume
        .map_or_else(|| "—".into(), |volume| volume.to_string());
    let detail = match &row.detail {
        RowDetail::Folder(count) if pak => nsh_core::t!("archive-entry-count", count = count),
        RowDetail::Folder(count) => nsh_core::t!("archive-file-count", count = count),
        RowDetail::Pak(timestamp) => pak::timestamp_label(*timestamp),
        RowDetail::Zip(method) => pak::zip_compression_label(*method).into(),
        RowDetail::Dzip => format!("{packed} · Vol. {volume}"),
    };
    let outside = tab.scope.get() != Scope::Directory || !tab.query.with(String::is_empty);
    let subtitle = if outside {
        row.path.clone()
    } else {
        detail.clone()
    };
    let values = match (pak, compact) {
        (true, true) => vec![entry_kind(row.kind), size.clone()],
        (true, false) => vec![entry_kind(row.kind), size.clone(), detail],
        (false, true) => vec![codec.clone(), size.clone()],
        (false, false) => vec![size.clone(), packed, codec.clone(), volume],
    };
    let marked = move || tab.selection.with(|s| s.targets.contains(&styled));
    let ink_selected = marked.clone();
    let hover_ink = marked.clone();
    let trigger = if tiles {
        view()
            .w_full()
            .h_full()
            .gap(px(5.0))
            .p(px(11.0))
            .justify_center()
    } else {
        table_cells(state.kind, compact)
            .h(px(browser::ROW_HEIGHT))
            .pr(px(9.0))
            .pl(px(if is_desktop() { 9.0 } else { 0.0 }))
    };
    let trigger = browser::row(trigger, palette, marked, tiles)
        .label(name.clone())
        .test_id(if is_folder {
            "archive-directory-row"
        } else {
            "archive-file-row"
        })
        .text_color(move || {
            rgb(if ink_selected() {
                palette.ink
            } else {
                palette.muted
            })
        })
        .hover(move |s| {
            s.text_color(move || {
                rgb(if pak || hover_ink() {
                    palette.ink
                } else {
                    palette.muted
                })
            })
        });
    let trigger = choices.bind(trigger, index, row.target.clone(), move || {
        state.open_target(tab, opened.clone());
    });
    let title = table_row_text(name, 13.0, 630)
        .text_color(rgb(palette.ink))
        .test_id("archive-row-name");
    let action = if row.kind == PakEntryKind::File {
        EntryAction::from_path(&row.path)
    } else {
        EntryAction::Unknown
    };
    let badge = table_row_badge(row.kind, action, palette);
    let trigger = if tiles {
        let meta = if is_folder {
            size
        } else {
            format!("{size} · {codec}")
        };
        trigger
            .items_center()
            .child(browser::tile_check(check))
            .child(badge)
            .child(title.text_center())
            .child(label(meta, 11.0, 550, palette.muted).truncate())
    } else {
        trigger
            .child(
                browser::name_cell(
                    Some(check),
                    badge,
                    title,
                    (compact || outside || (!pak && is_folder))
                        .then(|| label(subtitle, 11.0, 450, palette.muted)),
                    compact,
                )
                .pr(px(9.0)),
            )
            .children(values.into_iter().enumerate().map(move |(index, value)| {
                table_row_text(value, 12.0, 510)
                    .when(pak && index == 2, |t| t.ml(px(12.0)))
                    .when(!pak || index == 1, |text| {
                        text.text_right().font_family(ARCHIVE_MONO)
                    })
                    .when(!pak && index == if compact { 0 } else { 2 }, |text| {
                        text.text_color(rgb(palette.accent_text))
                    })
            }))
    };
    view().h_full().min_w(px(0.0)).child(
        archive_menu(
            state,
            tab,
            palette,
            Some(row.target.clone()),
            (row.kind == PakEntryKind::File).then_some(action),
        )
        .trigger(trigger),
    )
}

fn table_row_text(value: String, size: f32, weight: u16) -> Text {
    text(value)
        .text_size(px(size))
        .line_height(px(size * 1.35))
        .font_weight(FontWeight(weight))
        .min_w(px(0.0))
        .number_of_lines(1)
}

fn table_row_badge(kind: PakEntryKind, action: EntryAction, palette: Palette) -> View {
    let glyph = match action {
        EntryAction::Tool(kind) => crate::ui::icons::tool(kind),
        EntryAction::Image => browser::preview::IMAGE,
        EntryAction::Text => crate::ui::icons::tool(lawnforge_handoff::ToolKind::CompiledText),
        EntryAction::Audio(_) => crate::ui::icons::tool(lawnforge_handoff::ToolKind::Wem),
        _ => entry_icon(kind),
    };
    let (fill, ink) = match kind {
        PakEntryKind::Directory => (rgb(palette.warning).alpha(0.12), palette.warning),
        PakEntryKind::File => (rgb(palette.accent_soft), palette.on_soft),
        PakEntryKind::Symlink => (
            rgb(if palette.dark { 0x2c3f4f } else { 0xebf6ff }),
            if palette.dark { 0x6dbeff } else { 0x0075b1 },
        ),
    };
    browser::file_badge(glyph, ink, fill).test_id("archive-row-icon")
}

fn archive_menu(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    target: Option<Target>,
    action: Option<EntryAction>,
) -> ContextMenuElement {
    let select = target.clone();
    let can_edit = target.is_some();
    let multiple = move || tab.selection.with(|s| s.targets.len() > 1);
    let menu = file_menu::context(palette)
        .disabled(move || state.io.busy.get())
        .on_open_change(move |event: &ContextMenuEvents| {
            if matches!(event, ContextMenuEvents::OpenChange(true, _))
                && let Some(target) = &select
                && !tab.selection.with_untracked(|s| s.targets.contains(target))
            {
                tab.selection.set(Selection::one(target.clone()));
            }
        });
    let menu = match (target.clone(), action) {
        (Some(open @ Target::Directory(_)), _) => menu.child(
            file_menu::item(palette, nsh_core::t!("archive-open"), FOLDER, move || {
                state.open_target(tab, open.clone())
            })
            .disabled(multiple),
        ),
        (Some(open), Some(hint)) => {
            browser::entry::menu(menu, palette, hint, multiple, move |mode| {
                state.open_as(tab, open.clone(), mode)
            })
        }
        _ => menu,
    };
    menu.child(file_menu::item(
        palette,
        nsh_core::t!("archive-extract"),
        DOWNLOAD,
        move || state.extract(tab),
    ))
    .child(file_menu::divider(palette))
    .child((state.kind == Kind::Pak).then(|| {
        file_menu::item(
            palette,
            nsh_core::t!("studio-folder-new"),
            file_menu::FOLDER_ADD,
            move || state.show(Dialog::Folder(tab)),
        )
    }))
    .child(
        file_menu::item(palette, nsh_core::t!("archive-rename"), PENCIL, move || {
            if let Some(rename) = &target {
                state.ask_rename(tab, rename.clone());
            }
        })
        .disabled(move || !can_edit || multiple()),
    )
    .child(
        file_menu::remove(palette, nsh_core::t!("archive-delete"), move || {
            state.ask_delete(tab)
        })
        .disabled(!can_edit),
    )
}

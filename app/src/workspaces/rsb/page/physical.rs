use super::*;

pub(super) fn file_browser(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    host_width: f32,
) -> View {
    let narrow = host_width <= 700.0;
    let panes = browser_panes(state, state.file_details, host_width);
    let columns = computed(move || {
        PhysicalColumns::for_width(host_width - panes.left.space() - panes.right.space())
    });
    let show_details = move || host_width > 920.0 && state.file_details.get();
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-file-browser")
        .gap(px(8.0))
        .child(browser_heading(state, tab, palette, host_width))
        .child(
            panes.body(
                palette,
                ["rsb-folders-splitter", "rsb-inspector-splitter"],
                (!narrow).then(|| panes.left.dock(file_panes::tree(tab, palette).flex_1())),
                browser::table(palette, "rsb-file-table")
                    .child(file_panes::address(tab, palette, host_width))
                    .child(dynamic(move || {
                        tab.file_route_revision.get();
                        let columns = columns.get();
                        match tab.packet.get() {
                            Some(packet) => {
                                packet_files(tab, palette, packet, columns, show_details())
                            }
                            None => archive_packets(tab, palette, columns, show_details()),
                        }
                    })),
                when(show_details, move || {
                    panes
                        .right
                        .dock(file_panes::inspector(tab, palette).flex_1())
                }),
            ),
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PhysicalColumns {
    Desktop,
    Compact,
    Phone,
}

impl PhysicalColumns {
    fn for_width(host_width: f32) -> Self {
        if host_width < 455.0 {
            Self::Phone
        } else if host_width < 600.0 {
            Self::Compact
        } else {
            Self::Desktop
        }
    }

    fn grid(self) -> View {
        let tracks = match self {
            Self::Desktop => "minmax(0px, 1.8fr) minmax(100px, 0.9fr) 90px 90px 62px",
            Self::Compact => "minmax(0px, 1fr) 100px 86px 58px",
            Self::Phone => "minmax(0px, 1fr) 74px 52px",
        };
        browser::columns(tracks)
            .gap(px(if self == Self::Phone { 6.0 } else { 10.0 }))
            .px(px(if self == Self::Phone { 9.0 } else { 14.0 }))
            .when(!is_desktop(), |s| s.pl(px(0.0)))
    }

    fn entry_cells(
        self,
        row: View,
        palette: Palette,
        kind: impl Into<SharedString>,
        size: impl Into<SharedString>,
        packed: impl Into<SharedString>,
        ratio: impl Into<SharedString>,
    ) -> View {
        row.child(
            label(kind, 11.0, 400, palette.muted)
                .line_height(px(14.0))
                .number_of_lines(2),
        )
        .child((self != Self::Phone).then(|| physical_number(palette.muted, size, 400)))
        .child((self == Self::Desktop).then(|| physical_number(palette.muted, packed, 400)))
        .child(physical_number(palette.muted, ratio, 400))
    }
}

enum FileBadge {
    Packet,
    BrokenPacket,
    Directory,
    File,
    Texture,
}

fn physical_entry(
    palette: Palette,
    name: impl Into<SharedString>,
    details: impl Into<SharedString>,
    badge: FileBadge,
    check: CheckboxElement,
    narrow: bool,
) -> View {
    let (glyph, ink, tint) = match badge {
        FileBadge::Packet => (
            PACKAGE,
            palette.accent_text,
            (palette.accent_soft << 8) | 0xff,
        ),
        FileBadge::BrokenPacket => (PACKAGE, 0xba5c5c, 0xc9676721),
        FileBadge::Directory => (FOLDER_BADGE, 0xb18436, 0xd6a64d26),
        FileBadge::File => (FILE, 0x6682a4, 0x708eb31f),
        FileBadge::Texture => (IMAGE_BADGE, 0x6682a4, 0x708eb31f),
    };
    browser::name_cell(
        Some(check),
        browser::file_badge(glyph, ink, rgba(tint)).test_id("rsb-file-badge"),
        label(name, 13.0, 620, palette.ink),
        Some(label(details, 11.0, 490, palette.muted)),
        narrow,
    )
}

fn physical_number(ink: u32, text: impl Into<SharedString>, weight: u16) -> Text {
    label(text, 12.0, weight, ink)
        .tabular_nums()
        .text_right()
        .number_of_lines(1)
}

fn focused_position(choices: PhysicalList) -> Option<usize> {
    choices
        .selection
        .file_selection
        .with_untracked(|selection| {
            let focused = selection.focused.as_ref()?;
            choices
                .items
                .with_untracked(|keys| keys.iter().position(|key| key == focused))
        })
}

fn physical_table(
    choices: PhysicalList,
    palette: Palette,
    columns: PhysicalColumns,
    show_details: bool,
    list: impl IntoElement,
) -> View {
    let narrow = columns == PhysicalColumns::Phone;
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(file_panes::toolbar(choices, palette, show_details, narrow))
        .child(
            choices.region(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .min_w(px(0.0))
                    .child(file_table_header(choices, palette, columns))
                    .child(list),
            ),
        )
}

fn archive_packets(
    tab: RsbTab,
    palette: Palette,
    columns: PhysicalColumns,
    show_details: bool,
) -> View {
    let rows = computed(move || {
        tab.data.with(|data| {
            ArchiveRowSource::new(&data.document, data.edits.clone(), data.removed.clone())
                .build_rows()
        })
    });
    let indices = computed(move || {
        if !tab
            .file_kind
            .with(|kind| matches!(kind.as_str(), "" | "all" | "packet"))
        {
            return Arc::new(Vec::new());
        }
        ArchiveRowFilter {
            rows: rows.get(),
            query: tab.packet_query.get(),
            sort: tab.packet_sort.get(),
        }
        .indices()
    });
    let choices = browser::SelectionList {
        selection: tab,
        items: computed(move || {
            rows.with(|rows| {
                indices.with(|indices| {
                    Arc::new(
                        indices
                            .iter()
                            .map(|&i| RowSelection::Packet(rows[i].index))
                            .collect(),
                    )
                })
            })
        }),
    };
    physical_table(
        choices,
        palette,
        columns,
        show_details,
        restore_file_list(
            tab,
            live_rows(
                move || indices.with(|indices| indices.len()),
                browser::ROW_HEIGHT,
                move |position| {
                    let index = indices.with(|indices| indices.get(position).copied());
                    let Some(row) = index.and_then(|i| rows.with(|rows| rows.get(i).cloned()))
                    else {
                        return view();
                    };
                    let target = RowSelection::Packet(row.index);
                    let check =
                        choices.checkbox(palette, &row.name, "rsb-file-check", position, &target);
                    let trigger = physical_row(choices, position, palette, target.clone(), columns)
                        .test_id("rsb-packet-row")
                        .label(row.name.clone())
                        .child(physical_entry(
                            palette,
                            row.name,
                            row.subtitle,
                            if row.error {
                                FileBadge::BrokenPacket
                            } else {
                                FileBadge::Packet
                            },
                            check,
                            columns == PhysicalColumns::Phone,
                        ));
                    let trigger = columns.entry_cells(
                        trigger,
                        palette,
                        row.compression,
                        row.unpacked_size,
                        row.stored_size,
                        row.ratio,
                    );
                    context::row(tab, palette, target, trigger)
                },
            ),
            browser::ROW_HEIGHT,
            focused_position(choices),
        )
        .test_id("rsb-packets"),
    )
}

fn packet_files(
    tab: RsbTab,
    palette: Palette,
    packet: Arc<PacketDocument>,
    columns: PhysicalColumns,
    show_details: bool,
) -> View {
    let items = computed({
        let packet = packet.clone();
        move || {
            let kind = tab.file_kind.get();
            PacketItemSource {
                index: Some(packet.directory_index.clone()),
                files: Some(packet.files.clone()),
                directory: tab.packet_dir.get(),
                virtual_directories: tab.virtual_dirs(packet.record.index),
                query: tab.packet_query.get(),
                sort: tab.packet_sort.get(),
            }
            .filtered_items(|item| {
                matches!(
                    (kind.as_str(), item),
                    ("" | "all", _)
                        | ("directory", BrowserItem::Directory { .. })
                        | ("file", BrowserItem::File { .. })
                )
            })
        }
    });
    let choices = browser::SelectionList {
        selection: tab,
        items: computed(move || {
            items.with(|items| {
                Arc::new(
                    items
                        .iter()
                        .map(|item| match item {
                            BrowserItem::File { file_index, .. } => RowSelection::File(*file_index),
                            BrowserItem::Directory { path, .. } => {
                                RowSelection::Directory(path.clone())
                            }
                        })
                        .collect(),
                )
            })
        }),
    };
    physical_table(
        choices,
        palette,
        columns,
        show_details,
        context::packet_list(
            tab,
            palette,
            restore_file_list(
                tab,
                live_rows(
                    move || items.with(|items| items.len()),
                    browser::ROW_HEIGHT,
                    move |position| match items.with(|items| items.get(position).cloned()) {
                        Some(BrowserItem::Directory {
                            name,
                            path,
                            byte_len,
                            file_count,
                        }) => {
                            let target = RowSelection::Directory(path);
                            let check = choices.checkbox(
                                palette,
                                &name,
                                "rsb-file-check",
                                position,
                                &target,
                            );
                            let row =
                                physical_row(choices, position, palette, target.clone(), columns)
                                    .label(name.clone())
                                    .test_id("rsb-packet-directory-row")
                                    .child(physical_entry(
                                        palette,
                                        name,
                                        nsh_core::t!("rsb.file-count", file_count = file_count),
                                        FileBadge::Directory,
                                        check,
                                        columns == PhysicalColumns::Phone,
                                    ));
                            let row = columns.entry_cells(
                                row,
                                palette,
                                nsh_core::t!("archive-folder"),
                                format_bytes(byte_len),
                                "—",
                                "—",
                            );
                            context::row(tab, palette, target, row)
                        }
                        Some(BrowserItem::File { name, file_index }) => {
                            let file = &packet.files[file_index];
                            let kind = file_kind(&file.path, file.is_part1);
                            let size = format_bytes(file.data.len() as u64);
                            let part = if file.is_part1 {
                                "Part 1 texture"
                            } else {
                                "Part 0 resource"
                            };
                            let target = RowSelection::File(file_index);
                            let check = choices.checkbox(
                                palette,
                                &name,
                                "rsb-file-check",
                                position,
                                &target,
                            );
                            let row =
                                physical_row(choices, position, palette, target.clone(), columns)
                                    .label(name.clone())
                                    .test_id("rsb-packet-file-row")
                                    .child(physical_entry(
                                        palette,
                                        name,
                                        part,
                                        if file.is_part1 {
                                            FileBadge::Texture
                                        } else {
                                            FileBadge::File
                                        },
                                        check,
                                        columns == PhysicalColumns::Phone,
                                    ));
                            let row = columns.entry_cells(row, palette, kind, size, "—", "—");
                            context::row(tab, palette, target, row)
                        }
                        None => view(),
                    },
                ),
                browser::ROW_HEIGHT,
                focused_position(choices),
            )
            .test_id("rsb-packet-files"),
            move || items.with(|items| items.len()) as f32 * browser::ROW_HEIGHT,
        ),
    )
}

fn file_table_header(choices: PhysicalList, palette: Palette, columns: PhysicalColumns) -> View {
    let tab = choices.selection;
    let sort_header = |title, key| {
        browser::sort_button(
            palette,
            tab.packet_sort,
            title,
            key,
            key == BrowserSortKey::Size,
            move || tab.reset_file_scroll(),
        )
    };
    browser::table_header(columns.grid(), palette, "rsb-file-table-header")
        .child(
            view()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(if columns == PhysicalColumns::Phone {
                    6.0
                } else {
                    10.0
                }))
                .child(choices.master(palette))
                .child(sort_header(nsh_core::t!("archive-name"), BrowserSortKey::Name).flex_1()),
        )
        .child(sort_header(
            nsh_core::t!("archive-type"),
            BrowserSortKey::Type,
        ))
        .child(
            (columns != PhysicalColumns::Phone)
                .then(|| sort_header(nsh_core::t!("archive-raw-size"), BrowserSortKey::Size)),
        )
        .child(
            (columns == PhysicalColumns::Desktop)
                .then(|| physical_number(palette.muted, nsh_core::t!("archive-packed-size"), 600)),
        )
        .child(physical_number(
            palette.muted,
            nsh_core::t!("archive-ratio"),
            600,
        ))
}

fn physical_row(
    choices: PhysicalList,
    position: usize,
    palette: Palette,
    target: RowSelection,
    columns: PhysicalColumns,
) -> View {
    let tab = choices.selection;
    let focused = stored(false);
    let control = element_ref();
    let down = target.clone();
    let press = target.clone();
    let select = target.clone();
    let selected = move || {
        tab.file_selection
            .with(|current| current.targets.contains(&select))
    };
    let a11y = selected.clone();
    browser::row(columns.grid(), palette, selected, false)
        .element_ref(&control)
        .h(px(browser::ROW_HEIGHT))
        .role(AccessibilityRole::Row)
        .accessibility_state(move || AccessibilityState {
            selected: a11y(),
            ..Default::default()
        })
        .on_press_down(move |event: &PressEvent| tab.start_file_press(down.clone(), event))
        .on_press(move |event: &PressEvent| {
            if event.clicks > 0 {
                control.focus_in_place();
            }
            choices
                .items
                .with_untracked(|keys| tab.press_file_row(keys, position, &press, event))
        })
        .on_focus(move || {
            focused.replace(true);
        })
        .on_blur(move || {
            focused.replace(false);
        })
        .on_key_down(move |event: &KeyEvent| {
            if event.key.as_str() == "Enter"
                && !event.repeat
                && focused.get()
                && choices
                    .items
                    .with_untracked(|keys| keys.get(position) == Some(&target))
            {
                tab.activate_file_row(target.clone());
            }
        })
}

fn restore_file_list(tab: RsbTab, list: List, height: f32, located: Option<usize>) -> List {
    let offset = tab
        .file_scroll_y
        .get_untracked()
        .unwrap_or_else(|| located.unwrap_or_default() as f32 * height);
    let revision = tab.file_route_revision.get_untracked();
    let restore = stored(Some(offset));
    list.initial_scroll_index((offset / height) as usize)
        .element_ref(&tab.file_list)
        .on_layout(move |bounds: &Bounds<Points>| {
            if bounds.size.height.0 > 0.0
                && tab.file_route_revision.get_untracked() == revision
                && let Some(offset) = restore.replace(None)
            {
                // The initial virtual cell is already close to the desired position;
                // once mounted, restore the remaining offset within that cell.
                tab.file_scroll_y.set(Some(offset));
                tab.file_list.scroll_to_offset(Points(offset), false);
            }
        })
        .on_scroll(move |event: &ScrollEvent| {
            let offset = event.offset.y.0;
            if offset.is_finite()
                && restore.with(|offset| offset.is_none())
                && tab.file_route_revision.get_untracked() == revision
            {
                tab.file_scroll_y.set(Some(offset.max(0.0)));
            }
        })
}

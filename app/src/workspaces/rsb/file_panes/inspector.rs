use super::*;

pub(in crate::workspaces::rsb) fn inspector(tab: RsbTab, palette: Palette) -> View {
    studio::surface(palette)
        .p(px(14.0))
        .gap(px(12.0))
        .test_id("rsb-file-inspector")
        .role(AccessibilityRole::Region)
        .label(nsh_core::t!("desk-details"))
        .child(studio::heading(
            palette,
            DETAILS,
            nsh_core::t!("desk-details"),
        ))
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .gap(px(14.0))
                    .child(dynamic(move || selected_inspector(tab, palette)))
                    .child(when(
                        move || tab.data.with(|data| data.document.profile_ambiguous),
                        move || profile_choice(tab, palette),
                    ))
                    .child(channel_order(tab, palette)),
            ),
        )
}

pub(in crate::workspaces::rsb) fn properties_dialog(tab: RsbTab, palette: Palette) -> Dialog {
    dialog::dialog_layer(nsh_core::t!("archive.properties"), move || {
        tab.show_file_properties.set(false)
    })
    .child(
        dialog::panel(palette)
            .w_full()
            .max_w(px(460.0))
            .h(percentage(0.75))
            .overflow_hidden()
            .test_id("rsb-file-properties")
            .child(inspector(tab, palette).flex_1())
            .child(
                view()
                    .p(px(8.0))
                    .gap(px(7.0))
                    .flex_row()
                    .justify_end()
                    .child(when(
                        move || tab.selected_packet().is_some() || tab.can_edit_packet_file(),
                        move || {
                            dialog::action(
                                palette,
                                nsh_core::t!("rsb.edit-properties"),
                                Action::Confirm,
                                move || {
                                    if tab.selected_packet().is_some() {
                                        tab.open_rsg_dialog(RsgEditMode::Properties);
                                    } else {
                                        tab.open_file_attributes();
                                    }
                                },
                            )
                            .disabled(move || tab.busy())
                            .test_id("rsb-edit-compact-properties")
                        },
                    ))
                    .child(dialog::action(
                        palette,
                        nsh_core::t!("studio-close"),
                        Action::Cancel,
                        move || tab.show_file_properties.set(false),
                    )),
            ),
    )
}

fn profile_choice(tab: RsbTab, palette: Palette) -> View {
    use rsb_archive::RsgProfile;
    let title = t!("rsb-profile-name");
    studio::surface(palette)
        .p(px(12.0))
        .gap(px(9.0))
        .bg(rgb(palette.control))
        .test_id("rsb-file-profile")
        .child(label(title.clone(), 13.0, 650, palette.ink))
        .child(
            expressive::connected()
                .role(AccessibilityRole::Group)
                .label(title)
                .children(
                    [
                        (
                            RsgProfile::Standard,
                            t!("rsb-profile-standard"),
                            Edge::First,
                        ),
                        (RsgProfile::China, t!("rsb-profile-china"), Edge::Last),
                    ]
                    .into_iter()
                    .map(|(choice, name, edge)| {
                        expressive::choice(
                            palette,
                            name,
                            edge,
                            move || tab.data.with(|data| data.document.rsg_profile == choice),
                            move || tab.choose_profile(choice),
                        )
                        .flex_1()
                        .disabled(move || tab.busy() || tab.data.with(|data| data.dirty()))
                    }),
                ),
        )
        .child(label(t!("rsb-profile-hint"), 11.0, 450, palette.muted).line_height(px(16.0)))
}

fn channel_order(tab: RsbTab, palette: Palette) -> View {
    let detection = computed(move || {
        tab.data
            .with(|data| archive_channel_order_detection(&data.document, &data.ptx))
    });
    let mode = computed(move || tab.data.with(|data| data.document.channel_order_mode));
    let title = t!("rsb-channels-name");
    studio::surface(palette)
        .p(px(12.0))
        .gap(px(9.0))
        .bg(rgb(palette.control))
        .test_id("rsb-file-channel-order")
        .child(label(title.clone(), 13.0, 650, palette.ink))
        .child(
            expressive::connected()
                .role(AccessibilityRole::Group)
                .label(title)
                .children(
                    [
                        (Mode::Auto, t!("rsb-channels-auto"), Edge::First),
                        (Mode::Rgba, "RGBA".into(), Edge::Middle),
                        (Mode::Apple, "Apple".into(), Edge::Last),
                    ]
                    .into_iter()
                    .map(|(choice, name, edge)| {
                        expressive::choice(
                            palette,
                            name,
                            edge,
                            move || mode.get() == choice,
                            move || tab.set_file_channel_order(choice),
                        )
                        .flex_1()
                        .px(px(4.0))
                        .disabled(move || tab.busy())
                    }),
                ),
        )
        .child(dynamic(move || {
            let info = detection.get();
            let (result, detail, color) = match info.inference {
                Inference::IosBundle => (
                    t!("rsb-channels-ios"),
                    t!("rsb-channels-apple-hint"),
                    palette.accent_text,
                ),
                Inference::Apple => (
                    t!("rsb-channels-apple", count = info.apple_evidence),
                    t!("rsb-channels-apple-hint"),
                    palette.accent_text,
                ),
                Inference::Rgba => {
                    let mut detail = t!("rsb-channels-rgba-hint");
                    if info.disambiguated_palettes > 0 {
                        detail.push(' ');
                        detail.push_str(&t!(
                            "rsb-channels-palette",
                            count = info.disambiguated_palettes
                        ));
                    }
                    (
                        t!("rsb-channels-rgba", count = info.rgba_evidence),
                        detail,
                        palette.accent_text,
                    )
                }
                Inference::Conflicting => (
                    t!("rsb-channels-mixed"),
                    t!(
                        "rsb-channels-mixed-hint",
                        apple = info.apple_evidence,
                        etc = info.rgba_evidence
                    ),
                    palette.warning,
                ),
                Inference::Unknown => (
                    t!("rsb-channels-unknown"),
                    t!("rsb-channels-unknown-hint"),
                    palette.warning,
                ),
            };
            view()
                .gap(px(4.0))
                .child(label(result, 12.0, 550, color))
                .child(label(detail, 11.0, 450, palette.muted).line_height(px(16.0)))
        }))
}

fn multiple_inspector(tab: RsbTab, palette: Palette) -> View {
    let packet = tab.packet.get();
    tab.file_selection
        .with(|selection| {
            tab.data.with(|data| {
                let record = |index| packet_record_ref(&data.document, &data.edits, index);
                // Every selected row belongs to this directory. Folder totals are
                // disjoint and need no recursive traversal or unpacking.
                let mut entries = 0;
                let mut bytes = 0;
                for target in &selection.targets {
                    let (count, size) = match target {
                        RowSelection::Packet(index) => {
                            record(*index).map(|r| (1, u64::from(r.info.rsg_length)))
                        }
                        RowSelection::Directory(path) => packet
                            .as_ref()
                            .map(|p| p.directory_index.directory_summary(path)),
                        RowSelection::File(index) => packet
                            .as_ref()
                            .and_then(|p| p.files.get(*index))
                            .map(|f| (1, f.data.len() as u64)),
                    }
                    .unwrap_or_default();
                    entries += count;
                    bytes += size;
                }
                let paths = selection.targets.iter().filter_map(|target| {
                    Some(match target {
                        RowSelection::Packet(index) => (record(*index)?.info.name.clone(), false),
                        RowSelection::Directory(path) => (path.join("/"), true),
                        RowSelection::File(index) => {
                            (packet.as_ref()?.files.get(*index)?.path.clone(), false)
                        }
                    })
                });
                browser::selection_summary(
                    palette,
                    selection.targets.len(),
                    entries,
                    Some(bytes),
                    paths,
                )
            })
        })
        .child(
            studio::action(
                palette,
                t!("archive-delete-selected"),
                file_menu::DELETE,
                false,
                move || tab.ask_delete_selection(),
            )
            .test_id("archive-delete-selected")
            .disabled(move || tab.busy()),
        )
}

fn selected_inspector(tab: RsbTab, palette: Palette) -> View {
    if tab.multiple_file_targets() {
        return multiple_inspector(tab, palette);
    }
    let packet = tab.packet.get();
    match tab.single_file_target() {
        Some(RowSelection::Packet(index)) => {
            if let Some(record) = tab
                .data
                .with(|data| packet_record(&data.document, &data.edits, index))
            {
                return packet_details(palette, &record).child(
                    studio::action(
                        palette,
                        nsh_core::t!("studio-rsb-packet"),
                        RIGHT,
                        true,
                        move || tab.activate_file_row(RowSelection::Packet(index)),
                    )
                    .test_id("rsb-enter-packet")
                    .disabled(move || tab.busy()),
                );
            }
        }
        Some(RowSelection::Directory(path)) => {
            if let Some(packet) = &packet {
                let (count, size) = packet.directory_index.directory_summary(&path);
                return view()
                    .gap(px(10.0))
                    .child(title(
                        palette,
                        FOLDER,
                        path.last()
                            .cloned()
                            .unwrap_or_else(|| packet.record.info.name.clone()),
                        nsh_core::t!("rsb.folder"),
                    ))
                    .child(properties(
                        palette,
                        [
                            (nsh_core::t!("rsb.files"), count.to_string()),
                            (nsh_core::t!("rsb.total"), format_bytes(size)),
                            (nsh_core::t!("common.path"), path.join("/")),
                        ],
                    ));
            }
        }
        Some(RowSelection::File(index)) => {
            if let Some(packet) = &packet
                && let Some(file) = packet.files.get(index)
            {
                let path = &file.path;
                let kind = if file.is_part1 {
                    "PTX"
                } else {
                    file_kind(path, false)
                };
                let mut rows = vec![
                    (
                        nsh_core::t!("archive-size"),
                        format_bytes(file.data.len() as u64),
                    ),
                    (
                        nsh_core::t!("rsb.part"),
                        if file.is_part1 {
                            "Part 1".into()
                        } else {
                            "Part 0".into()
                        },
                    ),
                    (nsh_core::t!("common.path"), path.clone()),
                ];
                let metadata = file.part1_info.as_ref().and_then(|part| {
                    tab.data.with(|data| {
                        let global =
                            packet.record.info.ptx_before_number.checked_add(part.id)? as usize;
                        data.ptx
                            .get(global)
                            .map(|info| (global, info.format, info.pitch))
                    })
                });
                if let Some(info) = &file.part1_info {
                    rows.extend([
                        (nsh_core::t!("rsb.texture-id"), info.id.to_string()),
                        (
                            nsh_core::t!("rsb.dimensions"),
                            format!("{} × {}", info.width, info.height),
                        ),
                    ]);
                }
                if let Some((global, code, pitch)) = metadata {
                    rows.extend([
                        (nsh_core::t!("rsb.global-ptx"), format!("#{global}")),
                        (nsh_core::t!("rsb.format-code"), code.to_string()),
                        ("Pitch".into(), pitch.to_string()),
                    ]);
                }
                let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned();
                return view()
                    .gap(px(10.0))
                    .child(title(
                        palette,
                        if file.is_part1 {
                            crate::workspaces::archive_browser::preview::IMAGE
                        } else {
                            FILE
                        },
                        name,
                        kind,
                    ))
                    .child(dynamic(move || {
                        tab.file_preview
                            .get()
                            .filter(|state| state.file_index() == index)
                            .map(|state| thumbnail::inspector(tab, palette, state))
                    }))
                    .child(properties(palette, rows));
            }
        }
        None => {}
    }
    if let Some(packet) = packet {
        return packet_details(palette, &packet.record);
    }
    tab.data.with(|data| {
        let archive = &data.document;
        view()
            .gap(px(10.0))
            .child(title(
                palette,
                ARCHIVE,
                archive.display_name.clone(),
                nsh_core::t!("rsb.archive"),
            ))
            .child(properties(
                palette,
                [
                    (
                        nsh_core::t!("settings-version"),
                        format!("v{}", archive.header.version),
                    ),
                    (nsh_core::t!("rsb.size"), format_bytes(archive.byte_len)),
                    (
                        nsh_core::t!("rsb.packet"),
                        visible_packet_count(archive, &data.edits, &data.removed).to_string(),
                    ),
                    (
                        nsh_core::t!("rsb.index"),
                        archive.resource_count.to_string(),
                    ),
                    (nsh_core::t!("rsb.textures"), data.ptx.len().to_string()),
                ],
            ))
            .child((!archive.warnings.is_empty()).then(|| {
                card(palette, 16.0)
                    .p(px(12.0))
                    .gap(px(5.0))
                    .bg(rgba(0xd29b4514))
                    .border_color(rgba(0xd29b454d))
                    .child(label(nsh_core::t!("rsb.warnings"), 11.0, 700, palette.ink))
                    .children(archive.warnings.iter().take(20).cloned().map(|warning| {
                        label(warning, 11.0, 450, palette.warning).line_height(px(16.0))
                    }))
            }))
    })
}

fn packet_details(palette: Palette, record: &PacketRecord) -> View {
    let mut rows = vec![
        (
            nsh_core::t!("rsb.packet-index"),
            format!("#{}", record.index),
        ),
        (
            nsh_core::t!("rsb.compression"),
            record.compression_label().into(),
        ),
        (
            nsh_core::t!("archive-raw-size"),
            format_bytes(record.unpacked_data_size()),
        ),
        (
            nsh_core::t!("archive-packed-size"),
            format_bytes(record.stored_data_size()),
        ),
        (nsh_core::t!("archive-ratio"), record.ratio_label()),
        (
            nsh_core::t!("rsb.offset"),
            format!("0x{:08X}", record.info.rsg_offset),
        ),
        (
            nsh_core::t!("rsb.ptx-count"),
            record.info.ptx_number.to_string(),
        ),
    ];
    if let Some(error) = &record.error {
        rows.push((nsh_core::t!("rsb.invalid-header"), error.to_string()));
    }
    view()
        .gap(px(10.0))
        .child(title(
            palette,
            PACKAGE,
            record.info.name.clone(),
            nsh_core::t!("rsb.packet"),
        ))
        .child({
            let raw = record.unpacked_data_size();
            let packed = record.stored_data_size();
            view()
                .gap(px(6.0))
                .child(studio::meter(palette, raw, raw.max(packed), palette.muted))
                .child(studio::meter(
                    palette,
                    packed,
                    raw.max(packed),
                    palette.accent,
                ))
        })
        .child(properties(palette, rows))
}

fn title(
    palette: Palette,
    glyph: &'static str,
    name: String,
    kind: impl Into<SharedString>,
) -> View {
    view()
        .rounded(px(16.0))
        .p(px(12.0))
        .flex_row()
        .items_center()
        .gap(px(11.0))
        .bg(rgb(palette.control))
        .child(
            view()
                .w(px(40.0))
                .h(px(40.0))
                .flex_shrink_0()
                .rounded(px(13.0))
                .bg(rgb(palette.accent_soft))
                .items_center()
                .justify_center()
                .child(icon(glyph, palette.on_soft, 19.0)),
        )
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(
                    label(name, 14.0, 650, palette.ink)
                        .line_height(px(18.0))
                        .number_of_lines(1),
                )
                .child(label(kind, 12.0, 460, palette.muted).line_height(px(14.0))),
        )
}

fn properties(palette: Palette, rows: impl IntoIterator<Item = (String, String)>) -> View {
    view().children(
        rows.into_iter()
            .map(|(key, value)| studio::fact(palette, key, value)),
    )
}

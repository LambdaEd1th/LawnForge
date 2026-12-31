//! Archive, selection and entry properties.
use super::*;
use crate::ui::expressive::{self, Edge};
use lawnforge_handoff::EntryAction;

fn open_action(
    state: Workspace,
    tab: Tab,
    target: &Target,
    path: &str,
    p: Palette,
) -> Option<View> {
    let (label, icon) = browser::entry::command(EntryAction::from_path(path))?;
    let target = target.clone();
    Some(
        studio::action(p, label, icon, true, move || {
            state.open_target(tab, target.clone())
        })
        .disabled(move || state.io.busy.get())
        .test_id("archive-open-entry"),
    )
}

pub(super) fn inspector(state: Workspace, tab: Tab, palette: Palette) -> View {
    studio::surface(palette)
        .overflow_hidden()
        .test_id("archive-inspector")
        .child(browser::panel_title(
            palette,
            nsh_core::t!("desk-properties"),
            PANELS,
        ))
        .child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
            tab.selection.with(|selection| {
                tab.doc.with(|doc| {
                    if selection.targets.len() > 1 {
                        multi_inspector(state, tab, palette, doc, selection)
                    } else {
                        inspector_body(state, tab, doc, selection.only().cloned(), palette)
                    }
                })
            })
        })))
}

fn multi_inspector(
    state: Workspace,
    tab: Tab,
    p: Palette,
    doc: &Document,
    selection: &Selection,
) -> View {
    let indices = doc.catalog.selected_indices(selection);
    let total = indices.iter().fold(0_u64, |size, &index| {
        size.saturating_add(doc.catalog.entries[index].size)
    });
    let paths = selection.targets.iter().filter_map(|target| {
        Some((
            doc.catalog.path(target)?,
            matches!(target, Target::Directory(_)),
        ))
    });
    browser::selection_summary(
        p,
        selection.targets.len(),
        indices.len(),
        Some(total),
        paths,
    )
    .p(px(14.0))
    .child(
        studio::action(
            p,
            nsh_core::t!("archive-delete-selected"),
            DELETE,
            false,
            move || state.ask_delete(tab),
        )
        .test_id("archive-delete-selected")
        .disabled(move || state.io.busy.get()),
    )
}

fn inspector_body(
    state: Workspace,
    tab: Tab,
    doc: &Document,
    selection: Option<Target>,
    palette: Palette,
) -> View {
    if let Data::Dzip(draft) = &doc.data {
        return dzip_inspector_body(state, tab, palette, doc, draft, selection);
    }
    let body = view().p(px(10.0)).gap(px(7.0));
    if let Some(target) = selection {
        match &target {
            Target::Directory(dir) => {
                return body
                    .child(browser::hero(
                        palette,
                        FOLDER,
                        leaf(dir),
                        nsh_core::t!("studio-folders"),
                    ))
                    .child(ui::fact(palette, nsh_core::t!("common.path"), dir.clone()))
                    .child(ui::fact(
                        palette,
                        nsh_core::t!("common.entries"),
                        doc.catalog.entries_in(dir).to_string(),
                    ))
                    .child(edit_actions(state, tab, target, palette, false));
            }
            Target::Entry(id) => {
                let id = *id;
                match &doc.data {
                    Data::Pak(archive) => {
                        if let Some(entry) = archive.entry_at(id as usize) {
                            let path = model::normalized(&entry.path().to_string_lossy());
                            let open = open_action(state, tab, &target, &path, palette);
                            let mut details = body
                                .child(browser::hero(
                                    palette,
                                    FILE,
                                    leaf(&path),
                                    nsh_core::t!("archive.entry", id = id),
                                ))
                                .child(ui::fact(palette, nsh_core::t!("common.path"), path))
                                .child(ui::fact(
                                    palette,
                                    nsh_core::t!("archive-type"),
                                    nsh_core::t!("desk-file"),
                                ))
                                .child(ui::fact(
                                    palette,
                                    nsh_core::t!("archive-size"),
                                    pak::format_bytes(entry.data().len() as u64),
                                ))
                                .child(ui::fact(
                                    palette,
                                    nsh_core::t!("archive.time"),
                                    pak::timestamp_label(entry.timestamp()),
                                ));
                            if pak::ps3_default(archive.options().format).is_some()
                                && let Some(method) = archive.entry_flat_compression(id as usize)
                            {
                                details = details.child(ps3_storage(
                                    state,
                                    tab,
                                    palette,
                                    id as usize,
                                    method,
                                    entry.data().is_empty(),
                                ));
                            }
                            return details
                                .child(open)
                                .child(edit_actions(state, tab, target, palette, true));
                        }
                    }
                    Data::Dzip(_) => unreachable!("DZip uses its own inspector layout"),
                }
            }
        }
    }
    match &doc.data {
        Data::Pak(archive) => body.child(pak_overview(palette, &doc.name, archive)),
        Data::Dzip(_) => unreachable!("DZip uses its own inspector layout"),
    }
}

fn dzip_facts<const N: usize>(palette: Palette, rows: [(String, String); N]) -> View {
    let height = 34.0;
    view().pb(px(10.0)).children(rows.map(|(key, value)| {
        view()
            .h(px(height))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .border_b_1()
            .border_color(rgba((palette.border << 8) | 0xb3))
            .child(
                label(key, 11.0, 400, palette.muted)
                    .w(px(68.0))
                    .flex_shrink_0(),
            )
            .child(
                label(value, 11.0, 400, palette.muted)
                    .flex_1()
                    .min_w(px(0.0))
                    .text_right()
                    .number_of_lines(1),
            )
    }))
}

fn dzip_inspector_body(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    doc: &Document,
    draft: &model::DzipDraft,
    selection: Option<Target>,
) -> View {
    let selected_hero = |glyph, title: &str, detail: String| {
        view()
            .h(px(62.0))
            .px(px(13.0))
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(ui::badge(palette, glyph, 36.0))
            .child(
                view()
                    .min_w(px(0.0))
                    .gap(px(3.0))
                    .child(label(title.to_owned(), 15.0, 640, palette.ink).number_of_lines(1))
                    .child(label(detail, 11.0, 400, palette.muted).number_of_lines(1)),
            )
    };
    let actions = |target: &Target, is_file| {
        edit_actions(state, tab, target.clone(), palette, is_file)
            .px(px(13.0))
            .pt(px(3.0))
            .pb(px(13.0))
    };
    match selection.as_ref() {
        Some(target @ Target::Directory(path)) => {
            return view()
                .child(selected_hero(
                    FOLDER,
                    leaf(path),
                    nsh_core::t!("studio-folders"),
                ))
                .child(
                    dzip_facts(
                        palette,
                        [
                            (nsh_core::t!("common.path"), path.clone()),
                            (
                                nsh_core::t!("desk-file"),
                                doc.catalog.entries_in(path).to_string(),
                            ),
                        ],
                    )
                    .px(px(13.0)),
                )
                .child(actions(target, false));
        }
        Some(target @ Target::Entry(id)) => {
            let id = *id;
            if let Some(entry) = draft.entry(id) {
                let codec = entry.compression.name().to_owned();
                let volume = entry.volume.to_string();
                return view()
                    .child(selected_hero(
                        FILE,
                        leaf(&entry.path),
                        nsh_core::t!(
                            "archive.entry",
                            id = entry.source_id.map_or(id as usize, |id| id + 1)
                        ),
                    ))
                    .child(
                        dzip_facts(
                            palette,
                            [
                                (nsh_core::t!("common.path"), entry.path.clone()),
                                (nsh_core::t!("archive-raw-size"), ui::units(entry.size)),
                                (
                                    nsh_core::t!("archive.packed-size"),
                                    entry.packed_size.map_or_else(|| "—".into(), ui::units),
                                ),
                                (
                                    nsh_core::t!("common.chunks"),
                                    entry.segments.as_ref().map_or(1, Vec::len).to_string(),
                                ),
                            ],
                        )
                        .px(px(13.0)),
                    )
                    .child(
                        select_field(
                            palette,
                            nsh_core::t!("archive.algorithm"),
                            move || codec.clone(),
                            forms::compression_options(),
                            move |value| state.dzip_entry(tab, id, parse_compression(&value), None),
                        )
                        .px(px(13.0))
                        .pb(px(10.0)),
                    )
                    .child(
                        select_field(
                            palette,
                            nsh_core::t!("studio-volumes"),
                            move || volume.clone(),
                            (0..draft.options.volumes)
                                .map(|v| SelectItem::new(v.to_string(), format!("Volume {v}")))
                                .collect(),
                            move |value| state.dzip_entry(tab, id, None, value.parse().ok()),
                        )
                        .px(px(13.0))
                        .pb(px(10.0)),
                    )
                    .child(
                        open_action(state, tab, target, &entry.path, palette)
                            .map(|button| view().px(px(13.0)).pb(px(6.0)).child(button)),
                    )
                    .child(actions(target, true));
            }
        }
        None => {}
    }
    view()
        .pt(px(18.0))
        .pb(px(26.0))
        .px(px(26.0))
        .child(
            view()
                .items_center()
                .child(ui::badge(palette, ARCHIVE, 36.0).mb(px(12.0)))
                .child(
                    label(doc.name.clone(), 15.0, 650, palette.ink)
                        .line_height(px(15.0))
                        .number_of_lines(1),
                )
                .child(
                    label(
                        if draft.opened() {
                            nsh_core::t!("archive.opened-dzip")
                        } else {
                            nsh_core::t!("archive.new-dzip")
                        },
                        12.0,
                        440,
                        palette.muted,
                    )
                    .line_height(px(16.0))
                    .mt(px(3.0))
                    .number_of_lines(1),
                ),
        )
        .child(toolbar::volumes(tab, doc, palette))
        .child(dzip_facts(
            palette,
            [
                (nsh_core::t!("desk-file"), draft.entries.len().to_string()),
                (nsh_core::t!("common.chunks"), draft.chunks.to_string()),
                (
                    nsh_core::t!("archive.source-size"),
                    ui::units(draft.source_size),
                ),
                (
                    nsh_core::t!("archive.default-algorithm"),
                    compression_label(draft.options.compression).into(),
                ),
                (
                    nsh_core::t!("archive.align"),
                    if draft.options.alignment == 0 {
                        nsh_core::t!("common.none")
                    } else {
                        format!("{} B", draft.options.alignment)
                    },
                ),
            ],
        ))
}

fn ps3_storage(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    id: usize,
    method: PakCompression,
    empty: bool,
) -> View {
    let title = nsh_core::t!("archive-packed");
    if empty {
        return ui::fact(palette, title, pak::storage_label(method).into());
    }
    let modes = [PakCompression::None, PakCompression::Zlib];
    view()
        .test_id("pak-ps3-storage")
        .gap(px(6.0))
        .child(label(title.clone(), 12.0, 550, palette.muted))
        .child(
            expressive::connected()
                .role(AccessibilityRole::Group)
                .label(title)
                .children(modes.into_iter().enumerate().map(move |(index, value)| {
                    expressive::choice(
                        palette,
                        pak::storage_label(value),
                        Edge::at(index, modes.len()),
                        move || method == value,
                        move || {
                            if method != value {
                                state.pak_storage(tab, id, value);
                            }
                        },
                    )
                    .flex_1()
                    .disabled(move || state.io.busy.get())
                })),
        )
}

fn pak_overview(palette: Palette, title: &str, archive: &PakArchive) -> View {
    let options = archive.options();
    let separator = match options.path_separator {
        PathSeparator::Preserve => nsh_core::t!("archive.preserve"),
        PathSeparator::ForwardSlash => "/".into(),
        PathSeparator::Backslash => "\\".into(),
    };
    let ps3_default = pak::ps3_default(options.format);
    let compressed = matches!(
        options.format,
        PakFormat::Xbox360Xctd
            | PakFormat::Flat {
                compression: PakCompression::Zlib,
                ..
            }
    ) || (ps3_default.is_some()
        && archive
            .entries()
            .iter()
            .any(|e| e.ps3_compression() == Some(PakCompression::Zlib)));
    let header = view()
        .items_center()
        .gap(px(5.0))
        .py(px(8.0))
        .child(ui::badge(palette, ARCHIVE, 38.0).mb(px(4.0)))
        .child(label(title.to_owned(), 15.0, 640, palette.ink).number_of_lines(1));
    view()
        .test_id("pak-archive-properties")
        .gap(px(7.0))
        .child(header)
        .child(ui::fact(
            palette,
            nsh_core::t!("archive.source-format"),
            pak::source_format_label(archive)
                .map_or_else(|| nsh_core::t!("launch.new-archive"), str::to_owned),
        ))
        .child(
            (archive
                .source_info()
                .map(|info| pak::format_code(info.format))
                != Some(pak::format_code(options.format)))
            .then(|| {
                ui::fact(
                    palette,
                    nsh_core::t!("common.output-format"),
                    pak::format_label(options.format).into(),
                )
            }),
        )
        .child(ui::fact(
            palette,
            nsh_core::t!("archive.separator"),
            separator,
        ))
        .child(ps3_default.map(|method| {
            ui::fact(
                palette,
                nsh_core::t!("archive.default-compression"),
                pak::storage_label(method).into(),
            )
        }))
        .child(compressed.then(|| {
            let level = match options.compression_level {
                CompressionLevel::Fast => nsh_core::t!("common.fast"),
                CompressionLevel::Default => nsh_core::t!("common.default"),
                CompressionLevel::Best => nsh_core::t!("archive.best"),
            };
            ui::fact(palette, nsh_core::t!("archive.output-level"), level)
        }))
}

fn edit_actions(
    state: Workspace,
    tab: Tab,
    target: Target,
    palette: Palette,
    replace: bool,
) -> View {
    let id = match &target {
        Target::Entry(id) if replace => Some(*id),
        _ => None,
    };
    let busy = move || state.io.busy.get();
    let rename = ui::action(
        palette,
        nsh_core::t!("archive-rename"),
        Some(PENCIL),
        false,
        move || state.ask_rename(tab, target.clone()),
    )
    .h(px(40.0))
    .flex_1()
    .min_w(px(0.0))
    .disabled(busy);
    let delete = ui::action(
        palette,
        nsh_core::t!("archive-delete"),
        Some(DELETE),
        false,
        move || state.ask_delete(tab),
    )
    .h(px(40.0))
    .flex_1()
    .min_w(px(0.0))
    .disabled(busy);
    let edits = view().flex_row().gap(px(6.0)).child(rename).child(delete);
    if let Some(id) = id {
        let replace = ui::action(
            palette,
            nsh_core::t!("archive.replace"),
            Some(REPLACE),
            false,
            move || state.replace(tab, id),
        )
        .h(px(40.0))
        .flex_1()
        .min_w(px(0.0))
        .disabled(busy);
        view()
            .gap(px(6.0))
            .child(view().flex_row().child(replace))
            .child(edits)
    } else {
        edits
    }
}

use super::*;

pub(super) fn inspector(state: Workspace, tab: Tab, palette: Palette, compact: bool) -> View {
    panel(palette)
        .test_id("bnk-inspector")
        .flex_shrink_0()
        .child(dynamic(move || {
            let (glyph, title) = match tab.selection.get() {
                BankSelection::Overview => (BANK, "SoundBank".to_owned()),
                BankSelection::Chunk(_) => (CHUNKS, nsh_core::t!("common.chunks")),
                BankSelection::Hierarchy { .. } => (TREE, nsh_core::t!("bnk.objects")),
                BankSelection::Media { .. } => (AUDIO, nsh_core::t!("bnk.media")),
            };
            studio::heading(palette, glyph, title)
                .mx(px(16.0))
                .mt(px(16.0))
                .mb(px(5.0))
        }))
        .child(if compact {
            view().child(dynamic(move || inspector_content(state, tab, palette)))
        } else {
            view().flex_1().min_h(px(0.0)).child(
                scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(dynamic(move || inspector_content(state, tab, palette))),
            )
        })
}

fn inspector_content(state: Workspace, tab: Tab, palette: Palette) -> View {
    let content = view().p(px(9.0)).gap(px(9.0));
    match tab.selection.get() {
        BankSelection::Overview => content
            // Keep the form mounted when a submission updates the bank.
            .child(dynamic(move || {
                let doc = tab.doc.get();
                studio::fact(
                    palette,
                    nsh_core::t!("bnk.header-extra"),
                    format_bytes(doc.bank.header.header_expand.len()),
                )
                .mx(px(8.0))
            }))
            .child(header_editor(state, tab, palette))
            .child(
                card(palette, 13.0)
                    .test_id("bnk-header-note")
                    .px(px(10.0))
                    .py(px(9.0))
                    .bg(rgb(palette.accent_soft))
                    .border_color(rgb(mix(palette.border, palette.accent, 18)))
                    .child(
                        label(nsh_core::t!("bnk.header-note"), 11.0, 400, palette.muted)
                            .line_height(px(14.0)),
                    ),
            ),
        BankSelection::Chunk(index) => {
            let doc = tab.doc.get();
            let browser = tab.index.get();
            let Some(summary) = browser.chunks.get(index) else {
                return content.child(missing(palette));
            };
            content
                .child(properties(
                    palette,
                    nsh_core::t!("bnk.chunk-properties"),
                    [
                        (nsh_core::t!("bnk.identifier"), summary.title.clone()),
                        (nsh_core::t!("bnk.order"), format!("#{}", index + 1)),
                        (nsh_core::t!("bnk.contents"), summary.detail.clone()),
                    ],
                ))
                .child(chunk_content(&doc.bank.chunks[index], palette))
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
                .child(
                    properties(
                        palette,
                        nsh_core::t!("bnk.hirc-object"),
                        [
                            (nsh_core::t!("bnk.object-id"), object.id.to_string()),
                            (
                                nsh_core::t!("archive-type"),
                                hierarchy_kind_label(object.kind).into(),
                            ),
                            (
                                nsh_core::t!("bnk.type-code"),
                                format!("0x{:02X}", object.type_code),
                            ),
                            (
                                nsh_core::t!("bnk.summary"),
                                hierarchy_object_detail(object, doc.bank.version()),
                            ),
                        ],
                    )
                    .test_id("bnk-hirc-properties"),
                )
                .child(hirc_editor(
                    state,
                    tab,
                    palette,
                    (chunk_index, object_index),
                    hierarchy_json(object),
                ))
        }
        BankSelection::Media {
            index_chunk,
            entry_index,
        } => {
            let index = tab.index.get();
            let Some(media) = index
                .media
                .iter()
                .find(|media| media.index_chunk == index_chunk && media.entry_index == entry_index)
            else {
                return content.child(missing(palette));
            };
            content
                .child(
                    properties(
                        palette,
                        nsh_core::t!("bnk.embedded-wem"),
                        [
                            (nsh_core::t!("bnk.media-id"), media.id.to_string()),
                            (nsh_core::t!("bnk.offset"), media.offset.to_string()),
                            (
                                nsh_core::t!("archive-size"),
                                format_bytes(media.size as usize),
                            ),
                            (
                                nsh_core::t!("bnk.data-status"),
                                if media.data_chunk.is_some() {
                                    nsh_core::t!("bnk.readable")
                                } else {
                                    nsh_core::t!("bnk.missing-data")
                                },
                            ),
                        ],
                    )
                    .test_id("bnk-media-properties"),
                )
                .child(media_actions(state, tab, palette, media))
                .child(media_note(palette).mb(px(9.0)))
        }
    }
}

fn chunk_content(chunk: &BankChunk, palette: Palette) -> View {
    match chunk {
        BankChunk::MediaIndex(entries) => properties(
            palette,
            nsh_core::t!("bnk.media-index"),
            [
                (nsh_core::t!("common.entries"), entries.len().to_string()),
                (
                    nsh_core::t!("bnk.payload-size"),
                    ui::units(entries.iter().map(|entry| u64::from(entry.size)).sum()),
                ),
            ],
        ),
        BankChunk::MediaData(data) => properties(
            palette,
            nsh_core::t!("bnk.media-data"),
            [(nsh_core::t!("bnk.raw"), format_bytes(data.len()))],
        ),
        BankChunk::Plugins(plugins) => properties(
            palette,
            nsh_core::t!("bnk.plugin-refs"),
            std::iter::once((nsh_core::t!("bnk.plugins"), plugins.len().to_string())).chain(
                plugins.iter().take(8).map(|plugin| {
                    (
                        "ID".to_owned(),
                        format!("{} · {}", plugin.id, plugin.library),
                    )
                }),
            ),
        ),
        BankChunk::GameSynchronization(settings) => properties(
            palette,
            nsh_core::t!("bnk.sync"),
            [
                (
                    nsh_core::t!("bnk.state-groups"),
                    settings.state_groups.len().to_string(),
                ),
                (
                    nsh_core::t!("bnk.switch-groups"),
                    settings.switch_groups.len().to_string(),
                ),
                (
                    nsh_core::t!("bnk.game-parameters"),
                    settings.game_parameters.len().to_string(),
                ),
                (
                    nsh_core::t!("bnk.voices"),
                    settings.maximum_voice_instances.to_string(),
                ),
            ],
        ),
        BankChunk::Hierarchy(objects) => properties(
            palette,
            nsh_core::t!("bnk.hierarchy-objects"),
            [
                (nsh_core::t!("bnk.object-count"), objects.len().to_string()),
                (
                    nsh_core::t!("bnk.unknown-types"),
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
            nsh_core::t!("bnk.bank-refs"),
            [
                (nsh_core::t!("desk-records"), refs.entries.len().to_string()),
                (nsh_core::t!("bnk.flags"), refs.marker.to_string()),
            ],
        ),
        BankChunk::Environments(_) => note(palette, nsh_core::t!("bnk.env")),
        BankChunk::Platform(platform) => properties(
            palette,
            nsh_core::t!("bnk.platform-settings"),
            [(nsh_core::t!("bnk.platform"), platform.name.clone())],
        ),
        BankChunk::Unknown(raw) => view()
            .gap(px(6.0))
            .child(properties(
                palette,
                nsh_core::t!("bnk.unknown"),
                [(nsh_core::t!("bnk.raw-bytes"), format_bytes(raw.data.len()))],
            ))
            .child(note(palette, nsh_core::t!("bnk.unknown-chunk"))),
    }
}

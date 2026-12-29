use super::*;
use lawnforge_handoff::ToolKind;

pub(super) fn overview(tab: Tab, doc: &BankDocument, palette: Palette) -> View {
    let mut kinds = BTreeMap::new();
    let index = tab.index.get();
    for summary in &index.hierarchy {
        *kinds
            .entry(hierarchy_kind_label(summary.kind))
            .or_insert(0_u32) += 1;
    }
    let mut chunks = index.chunks.iter().collect::<Vec<_>>();
    chunks.sort_by_key(|chunk| std::cmp::Reverse(chunk.size));
    let scale = chunks.first().map_or(0, |chunk| chunk.size);
    let short = || window().width.0 <= 560.0;
    view()
        .p(move || px(if short() { 13.0 } else { 18.0 }))
        .min_w(px(0.0))
        .gap(px(16.0))
        .child(studio::identity(
            palette,
            ToolKind::Bnk,
            "bnk-bank-identity",
            doc.name.clone(),
            format!(
                "Wwise {}  ·  {}  ·  {}",
                doc.bank.version().number(),
                format_bytes(doc.source_bytes.len()),
                nsh_core::t!(doc.parse_mode.label_key())
            ),
        ))
        .child(
            view()
                .test_id("bnk-overview-header")
                .grid()
                .grid_cols(2)
                .gap(px(6.0))
                .children(
                    [
                        ("Bank ID".to_owned(), doc.bank.header.id),
                        (nsh_core::t!("common.language"), doc.bank.header.language),
                    ]
                    .map(|(key, value)| {
                        view()
                            .rounded(px(14.0))
                            .bg(rgb(palette.surface))
                            .px(px(13.0))
                            .py(px(10.0))
                            .gap(px(3.0))
                            .child(label(key, 12.0, 520, palette.muted))
                            .child(label(value.to_string(), 17.0, 650, palette.ink).truncate())
                    }),
                ),
        )
        .child(studio::heading(
            palette,
            CHUNKS,
            nsh_core::t!("studio-chunk-size"),
        ))
        .child(view().test_id("bnk-overview-chunks").gap(px(4.0)).children(
            chunks.into_iter().take(8).map(|chunk| {
                let index = chunk.index;
                let title = chunk.title.clone();
                button(title.clone(), move || {
                    batch(|| {
                        tab.select_section(BrowserSection::Chunks);
                        tab.selection.set(BankSelection::Chunk(index));
                        tab.query.set(title.clone());
                    })
                })
                .test_id("bnk-overview-chunk")
                .focusable(true)
                .gap(px(10.0))
                .rounded(px(13.0))
                .px(px(10.0))
                .h(px(43.0))
                .bg(rgb(palette.surface))
                .hover(move |s| s.bg(rgb(palette.control_hover)))
                .child(
                    label(chunk.title.clone(), 13.0, 650, palette.ink)
                        .w(px(62.0))
                        .truncate(),
                )
                .child(view().flex_1().min_w(px(0.0)).child(studio::meter(
                    palette,
                    chunk.size,
                    scale,
                    palette.accent,
                )))
                .child(
                    label(ui::units(chunk.size), 12.0, 550, palette.muted)
                        .text_right()
                        .w(px(79.0))
                        .truncate(),
                )
                .child(glyph(NEXT, palette.muted, 15.0))
            }),
        ))
        .child(studio::heading(palette, TREE, "HIRC"))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .child(
                    kinds
                        .is_empty()
                        .then(|| label(nsh_core::t!("bnk.no-hierarchy"), 13.0, 440, palette.muted)),
                )
                .children(kinds.into_iter().map(|(kind, count)| {
                    studio::action(
                        palette,
                        format!("{kind}  {count}"),
                        studio::FILTER,
                        false,
                        move || {
                            batch(|| {
                                tab.select_section(BrowserSection::Hierarchy);
                                tab.query.set(kind.to_string());
                                if let Some(first) = visible_rows(
                                    &tab.index.get_untracked(),
                                    BrowserSection::Hierarchy,
                                    kind,
                                    tab.sort.get_untracked(),
                                    0,
                                )
                                .0
                                .first()
                                {
                                    tab.selection.set(first.selection);
                                }
                            })
                        },
                    )
                    .test_id("bnk-overview-kind")
                })),
        )
        .child(doc.strict_error.as_ref().map(|error| {
            section_card(palette, nsh_core::t!("bnk.strict-failed"))
                .test_id("bnk-fallback")
                .child(label(error.clone(), 11.0, 520, palette.warning))
                .child(label(
                    nsh_core::t!("bnk.fallback-notice"),
                    11.0,
                    525,
                    palette.muted,
                ))
        }))
}

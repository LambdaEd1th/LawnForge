use super::*;

pub(super) fn group_panel(state: Workspace, tab: Tab, palette: Palette) -> View {
    let found = computed(move || {
        let query = tab.group_query.get().trim().to_ascii_lowercase();
        let page = tab.group_page.get();
        let filter = tab.composite_filter.get();
        tab.observe(|doc| {
            let indices = doc
                .groups
                .iter()
                .enumerate()
                .filter(|(_, group)| {
                    filter.is_none_or(|composite| {
                        composite == matches!(group, ResourceGroup::Composite(_))
                    }) && contains(group.id(), &query)
                })
                .map(|(index, _)| index)
                .collect();
            Page::of(indices, doc.groups.len(), page, GROUP_PAGE_SIZE, |index| {
                let group = &doc.groups[index];
                let (count, composite) = match group {
                    ResourceGroup::Composite(group) => (group.subgroups.len(), true),
                    ResourceGroup::Simple(group) => (group.resources.len(), false),
                };
                (
                    ManifestRow {
                        index,
                        name: group.id().to_owned(),
                        detail: nsh_core::t!(
                            match (composite, count) {
                                (true, 1) => "newton.one-subgroup",
                                (true, _) => "newton.subgroups",
                                (false, 1) => "newton.one-resource",
                                (false, _) => "newton.resources",
                            },
                            count = count
                        ),
                        kind: if composite { "C" } else { "S" },
                        meta: None,
                    },
                    composite,
                )
            })
        })
    });
    pane(palette)
        .test_id("newton-groups")
        .child(pane_heading(
            palette,
            MANIFEST_GROUP,
            nsh_core::t!("desk-groups"),
            dynamic(move || {
                studio::badge(
                    palette,
                    found.with(|page| format!("{} / {}", page.total, page.all)),
                )
            }),
        ))
        .child(
            view()
                .pb(px(10.0))
                .px(px(10.0))
                .gap(px(9.0))
                .flex_shrink_0()
                .child(
                    studio::rail(palette).children(
                        [
                            (None, "tools-all", "newton-filter-all"),
                            (Some(false), "studio-simple", "newton-filter-simple"),
                            (Some(true), "studio-composite", "newton-filter-composite"),
                        ]
                        .map(|(value, key, id)| {
                            studio::secondary_segment(
                                palette,
                                nsh_core::t!(key),
                                move || tab.composite_filter.get() == value,
                                move || {
                                    batch(|| {
                                        tab.composite_filter.set(value);
                                        tab.group_page.set(0);
                                    })
                                },
                            )
                            .test_id(id)
                            .flex_1()
                            .px(px(3.0))
                        }),
                    ),
                )
                .child(search(
                    palette,
                    nsh_core::t!("newton.search-groups"),
                    tab.group_query,
                    "newton-group-search",
                    move || tab.group_page.set(0),
                )),
        )
        .child(when(
            move || found.with(|page| page.rows.is_empty()),
            move || list_empty(palette, nsh_core::t!("newton.no-groups")),
        ))
        .child(when(
            move || found.with(|page| !page.rows.is_empty()),
            move || {
                live_rows(
                    move || found.with(|page| page.rows.len()),
                    60.0,
                    move |position| {
                        let row = found.with(|page| page.rows.get(position).cloned());
                        let Some((row, composite)) = row else {
                            return view();
                        };
                        let index = row.index;
                        manifest_tile(
                            palette,
                            row,
                            composite,
                            move || {
                                tab.select_group(index);
                                advance(state, Pane::Content);
                            },
                            move || tab.group.get() == index,
                        )
                    },
                )
            },
        ))
        .child(group_pagination(
            palette,
            move || found.with(Page::steps),
            move |page| tab.group_page.set(page),
        ))
        .child(
            view()
                .gap(px(6.0))
                .py(px(8.0))
                .px(px(10.0))
                .border_t_1()
                .border_color(rgb(palette.border))
                .flex_shrink_0()
                .flex_row()
                .children(
                    [
                        (nsh_core::t!("newton.add-composite"), COMPOSITE, true),
                        (nsh_core::t!("newton.add-simple"), MANIFEST_GROUP, false),
                    ]
                    .map(|(title, glyph, composite)| {
                        studio::action(palette, title, glyph, false, move || {
                            state.add_group(tab, composite);
                            state.show_details.set(true);
                            advance(state, Pane::Content);
                        })
                        .test_id("newton-add-group")
                        .flex_1()
                        .px(px(5.0))
                        .disabled(move || state.io.busy.get())
                    }),
                ),
        )
}

fn group_pagination(
    palette: Palette,
    status: impl Fn() -> (usize, usize, usize, usize, usize) + Copy + 'static,
    change: impl Fn(usize) + Copy + 'static,
) -> View {
    view()
        .test_id("newton-group-pagination")
        .h(px(42.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .px(px(10.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(dynamic(move || {
            let (_, _, first, last, total) = status();
            label(
                format!("{first}–{last} / {total}"),
                11.0,
                450,
                palette.muted,
            )
            .number_of_lines(1)
        }))
        .child(
            pager()
                .compact(true)
                .page(move || u32::try_from(status().0 + 1).unwrap_or(u32::MAX))
                .total_pages(move || u32::try_from(status().1).unwrap_or(u32::MAX))
                .accessibility_label(nsh_core::t!("desk-groups"))
                .previous_accessibility_label(nsh_core::t!("newton.prev-groups"))
                .next_accessibility_label(nsh_core::t!("newton.next-groups"))
                .item_class("disabled:opacity-[0.3]")
                .item_style(move |style| {
                    style
                        .w(px(25.0))
                        .h(px(25.0))
                        .rounded(px(8.0))
                        .bg(rgb(palette.control))
                        .items_center()
                        .justify_center()
                        .cursor(Cursor::Pointer)
                })
                .render_item(move |item: &PaginationItemState| {
                    icon(
                        if item.kind == PaginationItemKind::Previous {
                            PREVIOUS
                        } else {
                            NEXT
                        },
                        palette.muted,
                        12.0,
                    )
                })
                .on_change(move |&page: &u32| change(page.saturating_sub(1) as usize))
                .gap(px(6.0))
                .items_center()
                .child(dynamic(move || {
                    let (page, total, ..) = status();
                    label(format!("{} / {total}", page + 1), 11.0, 450, palette.muted)
                })),
        )
}

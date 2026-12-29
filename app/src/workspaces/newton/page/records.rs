use super::*;

pub(super) fn record_panel(state: Workspace, tab: Tab, palette: Palette, wide: bool) -> View {
    let group = computed(move || {
        let index = tab.group.get();
        tab.observe(|doc| {
            doc.groups
                .get(index)
                .map(|group| (index, matches!(group, ResourceGroup::Composite(_))))
        })
    });
    pane(palette)
        .test_id("newton-records")
        .child(dynamic(move || match group.get() {
            Some((index, composite)) => records(state, tab, palette, index, composite, wide),
            None => view()
                .test_id("newton-no-group")
                .flex_1()
                .items_center()
                .justify_center()
                .p(px(30.0))
                .child(wide.then(|| panel_switches(state, palette).mb(px(16.0))))
                .child(
                    crate::ui::icon_with_stroke(MANIFEST_GROUP, palette.accent, 38.0, 2.0)
                        .test_id("newton-no-group-icon"),
                )
                .child(
                    label(nsh_core::t!("newton.empty"), 15.0, 600, palette.ink)
                        .line_height(px(21.0))
                        .mt(px(12.0))
                        .mb(px(5.0))
                        .text_center(),
                )
                .child(
                    label(nsh_core::t!("newton.create"), 11.0, 400, palette.muted)
                        .line_height(px(16.5))
                        .max_w(px(340.0))
                        .text_center(),
                ),
        }))
}

fn records(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    group_index: usize,
    composite: bool,
    wide: bool,
) -> View {
    let found = computed(move || {
        let query = tab.record_query.get().trim().to_ascii_lowercase();
        let page = tab.record_page.get();
        tab.observe(|doc| match doc.groups.get(group_index) {
            Some(ResourceGroup::Composite(group)) => {
                let visible = group
                    .subgroups
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| contains(&item.id, &query))
                    .map(|(index, _)| index)
                    .collect();
                Page::of(
                    visible,
                    group.subgroups.len(),
                    page,
                    RECORD_PAGE_SIZE,
                    |index| {
                        let item = &group.subgroups[index];
                        ManifestRow {
                            index,
                            name: item.id.clone(),
                            detail: nsh_core::t!("newton.subgroup"),
                            kind: "SG",
                            meta: Some(item.resolution.map_or_else(
                                || nsh_core::t!("newton.default-res"),
                                |res| format!("{res}p"),
                            )),
                        }
                    },
                )
            }
            Some(ResourceGroup::Simple(group)) => {
                let visible = group
                    .resources
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| {
                        contains(&item.id, &query)
                            || contains(&item.path, &query)
                            || contains(model::resource_type_label(item.resource_type), &query)
                    })
                    .map(|(index, _)| index)
                    .collect();
                Page::of(
                    visible,
                    group.resources.len(),
                    page,
                    RECORD_PAGE_SIZE,
                    |index| {
                        let item = &group.resources[index];
                        ManifestRow {
                            index,
                            name: item.id.clone(),
                            detail: item.path.clone(),
                            kind: model::resource_type_short(item.resource_type),
                            meta: Some(format!("Slot {}", item.slot)),
                        }
                    },
                )
            }
            None => Page::of(Vec::new(), 0, page, RECORD_PAGE_SIZE, |_| unreachable!()),
        })
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(dynamic(move || {
            let title = tab.observe(|doc| {
                doc.groups
                    .get(group_index)
                    .map(|g| g.id().to_owned())
                    .unwrap_or_default()
            });
            pane_heading(
                palette,
                if composite {
                    COMPOSITE
                } else {
                    MANIFEST_RECORDS
                },
                title,
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        studio::icon_action(
                            palette,
                            nsh_core::t!("studio-group-edit"),
                            crate::ui::icons::EDIT,
                            move || {
                                tab.selection.set(ManifestSelection::Group);
                                state.show_details.set(true);
                                advance(state, Pane::Inspector);
                            },
                        )
                        .test_id("newton-edit-group"),
                    )
                    .child(wide.then(|| panel_switches(state, palette))),
            )
            .test_id("newton-record-heading")
        }))
        .child(
            view()
                .test_id("newton-record-toolbar")
                .gap(px(8.0))
                .pl(px(10.0))
                .pr(px(9.0))
                .h(px(50.0))
                .pb(px(10.0))
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .child(
                    search(
                        palette,
                        nsh_core::t!("newton.search"),
                        tab.record_query,
                        "newton-record-search",
                        move || tab.record_page.set(0),
                    )
                    .flex_1(),
                )
                .child(record_action(state, tab, palette, group_index, composite)),
        )
        .child(when(
            move || found.with(|page| page.rows.is_empty()),
            move || {
                dynamic(move || {
                    view().flex_1().min_h(px(0.0)).child(
                        view()
                            .test_id("newton-record-empty")
                            .h(px(110.0))
                            .p(px(20.0))
                            .items_center()
                            .justify_around()
                            .child(icon(MANIFEST_RECORDS, palette.faint, 17.0))
                            .child(label(
                                if found.with(|page| page.all == 0) {
                                    nsh_core::t!("newton.empty-group")
                                } else {
                                    nsh_core::t!("newton.no-records")
                                },
                                10.0,
                                700,
                                palette.faint,
                            )),
                    )
                })
            },
        ))
        .child(when(
            move || found.with(|page| !page.rows.is_empty()),
            move || {
                live_rows(
                    move || found.with(|page| page.rows.len()),
                    64.0,
                    move |position| {
                        let Some(row) = found.with(|page| page.rows.get(position).cloned()) else {
                            return view();
                        };
                        let selected = ManifestSelection::Record(row.index);
                        manifest_tile(
                            palette,
                            row,
                            composite,
                            move || {
                                tab.selection.set(selected);
                                advance(state, Pane::Inspector);
                            },
                            move || tab.selection.get() == selected,
                        )
                    },
                )
                .mt(px(1.0))
            },
        ))
        .child(record_pagination(
            palette,
            move || found.with(Page::steps),
            move |page| tab.record_page.set(page),
        ))
}

fn record_action(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    group: usize,
    composite: bool,
) -> View {
    let title = if composite {
        nsh_core::t!("newton.add-link")
    } else {
        nsh_core::t!("newton.add-resource")
    };
    studio::action(palette, title, PLUS, true, move || {
        state.add_record(tab, group);
        state.show_details.set(true);
        advance(state, Pane::Inspector);
    })
    .test_id("newton-add-record")
    .flex_shrink_0()
    .px(px(11.0))
    .disabled(move || state.io.busy.get())
}

fn record_pagination(
    palette: Palette,
    status: impl Fn() -> (usize, usize, usize, usize, usize) + Copy + 'static,
    change: impl Fn(usize) + Copy + 'static,
) -> View {
    view()
        .test_id("newton-record-footer")
        .flex_row()
        .h(px(54.0))
        .flex_shrink_0()
        .justify_between()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(dynamic(move || {
            let (_, _, first, last, count) = status();
            label(
                nsh_core::t!("newton.page", first = first, last = last, count = count),
                12.0,
                450,
                palette.muted,
            )
        }))
        .child(
            pager()
                .compact(true)
                .page(move || u32::try_from(status().0 + 1).unwrap_or(u32::MAX))
                .total_pages(move || u32::try_from(status().1).unwrap_or(u32::MAX))
                .accessibility_label(nsh_core::t!("newton.records"))
                .previous_accessibility_label(nsh_core::t!("newton.prev-records"))
                .next_accessibility_label(nsh_core::t!("newton.next-records"))
                .item_class("disabled:opacity-[0.3]")
                .item_style(move |style| {
                    style
                        .w(px(27.0))
                        .h(px(27.0))
                        .rounded(px(9.0))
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
                        13.0,
                    )
                })
                .on_change(move |&page: &u32| change(page.saturating_sub(1) as usize))
                .gap(px(6.0))
                .items_center()
                .child(dynamic(move || {
                    let (page, pages, ..) = status();
                    label(format!("{} / {pages}", page + 1), 11.0, 450, palette.muted)
                        .line_height(px(14.0))
                })),
        )
}

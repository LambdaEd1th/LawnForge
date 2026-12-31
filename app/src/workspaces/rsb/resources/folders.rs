//! Logical resource addresses, breadcrumbs and directory navigation.
use super::*;

pub(super) fn address_bar(
    tab: RsbTab,
    palette: Palette,
    host_width: Memo<f32>,
    stacked: Memo<bool>,
) -> View {
    let tiny = computed(move || host_width.get() <= 460.0);
    studio::surface(palette)
        .test_id("rsb-resource-address")
        .h(move || px(if stacked.get() { 96.0 } else { 56.0 }))
        .flex_shrink_0()
        .px(px(14.0))
        .py(px(8.0))
        .gap(move || px(if stacked.get() { 6.0 } else { 10.0 }))
        .style_when(move || !stacked.get(), |s| s.flex_row().items_center())
        .child(
            view()
                .min_w(px(0.0))
                .h(px(34.0))
                .style_when(move || !stacked.get(), |s| s.flex_1())
                .child(dynamic(move || {
                    let Scan::Ready(ready) = tab.scan.get() else {
                        return view();
                    };
                    breadcrumbs(tab, palette, ready, stacked.get(), tiny.get())
                })),
        )
        .child(
            browser::search(
                palette,
                nsh_core::t!("archive-search-resources"),
                tab.query,
                move || reset_selection(tab),
                element_ref(),
                |field| {
                    field
                        .placeholder(move || {
                            tab.history.with(|history| {
                                tab.scan.with(|scan| {
                                    let directory = match scan {
                                        Scan::Ready(ready) => {
                                            ready.tree.directories.get(history.current())
                                        }
                                        _ => None,
                                    };
                                    let name = directory
                                        .map(|folder| folder_name(history.current(), &folder.name))
                                        .unwrap_or_else(|| {
                                            nsh_core::t!("archive-resources").into()
                                        });
                                    nsh_core::t!("archive-search-folder", folder = name)
                                })
                            })
                        })
                        .test_id("rsb-resource-search")
                },
            )
            .style_when(
                move || !stacked.get(),
                move |s| {
                    s.w(move || {
                        px(if tiny.get() {
                            112.0
                        } else if host_width.get() > 1100.0 {
                            290.0
                        } else {
                            200.0
                        })
                    })
                },
            )
            .flex_shrink_0(),
        )
}

fn breadcrumbs(
    tab: RsbTab,
    palette: Palette,
    ready: Arc<CatalogView>,
    stacked: bool,
    tiny: bool,
) -> View {
    let path = tab.history.with(|history| history.current().to_owned());
    let parent = parent_path(&path).to_owned();
    let up = ready.clone();
    let button_width = px(if tiny { 26.0 } else { 30.0 });
    view()
        .flex_row()
        .items_center()
        .h_full()
        .gap(px(if stacked { 6.0 } else { 10.0 }))
        .min_w(px(0.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(if tiny { 0.0 } else { 3.0 }))
                .flex_shrink_0()
                .child(
                    icon_action(palette, nsh_core::t!("rsb.back"), LEFT, move || {
                        tab.go(false)
                    })
                    .w(button_width)
                    .disabled(move || !tab.history.with(|history| history.can_back())),
                )
                .child(
                    icon_action(palette, nsh_core::t!("rsb.forward"), RIGHT, move || {
                        tab.go(true)
                    })
                    .w(button_width)
                    .disabled(move || !tab.history.with(|history| history.can_forward())),
                )
                .child(
                    icon_action(palette, nsh_core::t!("rsb.up"), UP, move || {
                        tab.navigate(parent.clone(), &up)
                    })
                    .w(button_width)
                    .disabled(path.is_empty()),
                ),
        )
        .child(
            scroll()
                .horizontal()
                .flex_1()
                .h(px(34.0))
                .min_w(px(0.0))
                .rounded(px(12.0))
                .bg(rgb(palette.control))
                .label(nsh_core::t!("common.resource-path"))
                .role(AccessibilityRole::Navigation)
                .test_id("rsb-resource-path")
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .px(px(5.0))
                        .h_full()
                        .children(ready.tree.breadcrumbs(&path).into_iter().enumerate().map(
                            |(i, path)| {
                                let name = folder_name(&path, &ready.tree.directories[&path].name)
                                    .into_owned();
                                let ready = ready.clone();
                                let current = tab.history.with(|history| history.current() == path);
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(3.0))
                                    .flex_shrink_0()
                                    .child((i != 0).then(|| icon(RIGHT, palette.faint, 11.0)))
                                    .child(
                                        button(name.clone(), move || {
                                            tab.navigate(path.clone(), &ready)
                                        })
                                        .px(px(7.0))
                                        .gap(px(7.0))
                                        .h(px(29.0))
                                        .rounded(px(4.0))
                                        .focusable(true)
                                        .hover(move |s| s.bg(rgb(palette.accent_soft)))
                                        .child((i == 0).then(|| icon(ARCHIVE, palette.ink, 15.0)))
                                        .child(
                                            label(
                                                name,
                                                11.0,
                                                400,
                                                if current { palette.ink } else { palette.muted },
                                            )
                                            .number_of_lines(1),
                                        ),
                                    )
                            },
                        )),
                ),
        )
}

pub(super) fn folder_tree(tab: RsbTab, palette: Palette, ready: Arc<CatalogView>) -> View {
    let items = bounded_items("", ready.tree.directories.len(), |path| {
        let folder = ready.tree.directories.get(path)?;
        Some((
            folder_name(path, &folder.name),
            folder.children.iter().map(String::as_str),
        ))
    });
    let native = items.is_some();
    let contents = if let Some(items) = items {
        let for_navigation = ready.clone();
        tree()
            .items(items)
            .item_class(FOCUS_CLASS)
            .test_id("rsb-resource-native-tree")
            .flex_1()
            .min_h(px(0.0))
            .accessibility_label(nsh_core::t!("manifest.tree"))
            .expanded(move || {
                Some(tab.expanded.with(|opened| {
                    opened
                        .iter()
                        .cloned()
                        .map(SharedString::from)
                        .collect::<Vec<_>>()
                }))
            })
            .on_expanded_change(move |opened: &Vec<SharedString>| {
                tab.expanded
                    .set(opened.iter().map(ToString::to_string).collect());
            })
            .selected(move || {
                SelectValue::from(tab.history.with(|history| history.current().to_owned()))
            })
            .on_selected_change(move |path: &SharedString| {
                tab.navigate(path.to_string(), &for_navigation);
            })
            .render_item(move |entry: &TreeEntry| {
                folder_row(
                    tab,
                    palette,
                    ready.clone(),
                    entry.id.as_ref(),
                    entry.depth as usize,
                    true,
                )
            })
            .into_element()
    } else {
        let folders = computed({
            let ready = ready.clone();
            move || tab.expanded.with(|opened| ready.tree.visible_tree(opened))
        });
        live_rows(
            move || folders.with(Vec::len),
            browser::tree::ROW_HEIGHT,
            move |position| {
                folders.with(|folders| {
                    folders.get(position).map_or_else(view, |(path, depth)| {
                        folder_row(tab, palette, ready.clone(), path, *depth, false)
                    })
                })
            },
        )
        .into_element()
    };
    studio::surface(palette)
        .overflow_hidden()
        .test_id("rsb-resource-tree")
        .min_h(px(0.0))
        .flex_shrink_0()
        .px(px(7.0))
        .when(!native, |v| {
            v.role(AccessibilityRole::Tree)
                .label(nsh_core::t!("manifest.tree"))
        })
        .child(
            browser::panel_title(palette, nsh_core::t!("studio-folders"), RESOURCE_FOLDER)
                .px(px(7.0)),
        )
        .child(contents)
}

fn folder_row(
    tab: RsbTab,
    palette: Palette,
    ready: Arc<CatalogView>,
    path: &str,
    depth: usize,
    native: bool,
) -> View {
    let Some(folder) = ready.tree.directories.get(path) else {
        return view();
    };
    let path = path.to_owned();
    let current = path.clone();
    let toggle = (!folder.children.is_empty()).then(|| {
        let expanded = path.clone();
        let key = path.clone();
        browser::tree::disclosure(
            palette,
            "rsb-resource-directory-toggle",
            move || tab.expanded.with(|opened| opened.contains(&expanded)),
            move || {
                tab.expanded.update(|opened| {
                    if !opened.remove(&key) {
                        opened.insert(key.clone());
                    }
                });
            },
        )
    });
    browser::tree::DirectoryRow {
        name: folder_name(&path, &folder.name).into_owned(),
        glyph: RESOURCE_FOLDER,
        depth,
        count: Some(folder.resources),
        native,
    }
    .render(
        palette,
        move || tab.history.with(|history| history.current() == current),
        move || tab.navigate(path.clone(), &ready),
        toggle,
    )
}

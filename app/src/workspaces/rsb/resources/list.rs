//! Logical resource rows and tiles.
use super::*;
use crate::ui::file_menu;
use browser::entry;
use nsh_base::ContextMenuEvents;

fn resource_columns(narrow: bool) -> View {
    let tracks = if narrow {
        "minmax(0px, 1.95fr) minmax(56px, 1fr) 62px 54px"
    } else {
        "minmax(0px, 1.9fr) minmax(90px, 1fr) 92px 76px"
    };
    browser::columns(tracks).gap(px(if narrow { 6.0 } else { 12.0 }))
}

fn resource_list_header(
    tab: RsbTab,
    palette: Palette,
    narrow: bool,
    choices: SelectionList<BrowserItem>,
) -> View {
    let field = |title, key| {
        browser::sort_button(
            palette,
            tab.sort,
            title,
            key,
            key == BrowserSortKey::Size,
            move || tab.clicks.set(Default::default()),
        )
    };
    browser::table_header(
        resource_columns(narrow),
        palette,
        "rsb-resource-table-header",
    )
    .pr(px(17.0))
    .pl(px(if is_desktop() { 17.0 } else { 8.0 }))
    .child(
        view()
            .flex_row()
            .items_center()
            .gap(px(if narrow { 6.0 } else { 10.0 }))
            .h_full()
            .min_w(px(0.0))
            .child(choices.master(palette))
            .child(field(nsh_core::t!("archive-name"), BrowserSortKey::Name).flex_1()),
    )
    .child(field(
        if narrow && !is_desktop() {
            nsh_core::t!("archive-type")
        } else {
            nsh_core::t!("archive-type-group")
        },
        BrowserSortKey::Type,
    ))
    .child(field(
        nsh_core::t!("archive-file-size"),
        BrowserSortKey::Size,
    ))
    .child(label(nsh_core::t!("archive-mapping"), 11.0, 600, palette.muted).number_of_lines(1))
}

pub(super) fn resource_list(
    tab: RsbTab,
    palette: Palette,
    ready: Arc<CatalogView>,
    items: Items,
    narrow: Memo<bool>,
) -> View {
    let columns = signal(1_usize);
    let choices = SelectionList {
        items,
        selection: tab.selection,
        clicks: tab.clicks,
    };
    choices
        .region(browser::table(palette, "rsb-resource-list"))
        .label(nsh_core::t!("manifest.list"))
        .child(dynamic(move || {
            if tab.grid.get() {
                choices.grid_header(palette, tab.sort, "rsb-resource-grid-header")
            } else {
                resource_list_header(tab, palette, narrow.get(), choices)
            }
        }))
        .child(when(
            move || items.with(|items| items.is_empty()),
            move || center_message(palette, nsh_core::t!("manifest.empty")),
        ))
        .child(
            browser::entries()
                .on_layout(move |bounds: &Bounds<Points>| {
                    let next = browser::tile_columns(bounds.size.width.0 - 14.0);
                    if next == columns.get_untracked() {
                        return;
                    }
                    #[cfg(target_arch = "wasm32")]
                    drop(request_animation_frame(move |_| columns.set(next)));
                    #[cfg(not(target_arch = "wasm32"))]
                    columns.set(next);
                })
                .child(dynamic(move || {
                    let ready = ready.clone();
                    let narrow = narrow.get();
                    let grid = tab.grid.get();
                    browser::entry_rows(
                        move || items.with(|items| items.len()),
                        if grid { columns.get() } else { 1 },
                        grid,
                        move |index| {
                            resource_item(tab, palette, &ready, items, index, grid, narrow)
                        },
                    )
                    .test_id(if grid {
                        "rsb-resource-grid"
                    } else {
                        "rsb-resource-table"
                    })
                })),
        )
}

fn resource_item(
    tab: RsbTab,
    palette: Palette,
    ready: &Arc<CatalogView>,
    items: Items,
    index: usize,
    grid: bool,
    narrow: bool,
) -> View {
    let Some(item) = items.with(|items| items.get(index).cloned()) else {
        return view();
    };
    let (name, accessibility, sub, kind, subgroup, size, mapping, glyph, id) = match &item.target {
        BrowserTarget::Folder(path) => {
            let dir = &ready.tree.directories[path];
            let name = folder_name(path, &dir.name).into_owned();
            (
                name.clone(),
                name,
                nsh_core::t!("manifest.resources", count = item.count),
                nsh_core::t!("archive-folder"),
                nsh_core::t!("manifest.folders", count = dir.children.len()),
                dir.size,
                None,
                (RESOURCE_FOLDER, FOLDER_INK),
                "rsb-resource-folder",
            )
        }
        BrowserTarget::Resource(i) => {
            let row = &ready.catalog.rows[*i];
            let name = ready.tree.paths[*i].name.clone();
            let aria = if row.entry.id.is_empty() {
                name.clone()
            } else {
                row.entry.id.clone()
            };
            let sub = if tab.query.with(|query| query.trim().is_empty()) {
                row.entry.id.clone()
            } else {
                row.entry.path.clone()
            };
            (
                name,
                aria,
                sub,
                row.entry.kind.clone(),
                row.entry.subgroup.clone(),
                row.size,
                Some(row.state),
                resource_glyph(palette, row),
                "rsb-resource-row",
            )
        }
    };
    let target = item.target;
    let selected = {
        let target = target.clone();
        move || {
            tab.selection
                .with(|selection| selection.targets.contains(&target))
        }
    };
    let opened = target.clone();
    let entered = ready.clone();
    let enter = move || match &opened {
        BrowserTarget::Folder(path) => tab.navigate(path.clone(), &entered),
        BrowserTarget::Resource(i) => {
            tab.open_resource(entered.catalog.rows[*i].clone(), entry::Open::Auto)
        }
    };
    let choices = SelectionList {
        items,
        selection: tab.selection,
        clicks: tab.clicks,
    };
    let checkbox = choices.checkbox(palette, &name, "rsb-resource-check", index, &target);
    let subtitle = (!sub.is_empty()).then(|| {
        label(sub, 11.0, 450, palette.muted)
            .line_height(px(14.0))
            .number_of_lines(1)
            .when(grid, |view| view.text_center())
    });
    let title = label(name, 13.0, 620, palette.ink)
        .number_of_lines(1)
        .when(grid, |view| view.text_center());
    let badge = || mapping.map(|state| mapping_badge(palette, Some(state), grid));
    let symbol = resource_row_symbol(palette, glyph);
    let row = if grid {
        view()
            .h_full()
            .px(px(8.0))
            .py(px(4.0))
            .gap(px(4.0))
            .justify_center()
            .items_center()
            .child(browser::tile_check(checkbox))
            .child(symbol)
            .child(
                view()
                    .w_full()
                    .min_w(px(0.0))
                    .gap(px(3.0))
                    .child(title)
                    .child(subtitle),
            )
            .child(badge())
    } else {
        resource_columns(narrow)
            .pr(px(9.0))
            .pl(px(if is_desktop() { 9.0 } else { 0.0 }))
            .h(px(browser::ROW_HEIGHT))
            .child(browser::name_cell(
                Some(checkbox),
                symbol,
                title,
                subtitle,
                narrow,
            ))
            .child(
                view()
                    .min_w(px(0.0))
                    .gap(px(4.0))
                    .child(label(kind, 11.0, 400, palette.muted).number_of_lines(1))
                    .child(label(subgroup, 11.0, 400, palette.muted).number_of_lines(1)),
            )
            .child(
                label(
                    size.map_or_else(|| "—".into(), format_bytes),
                    11.0,
                    400,
                    palette.muted,
                )
                .test_id("rsb-resource-size")
                .tabular_nums()
                .number_of_lines(1)
                .text_right(),
            )
            .child(
                view()
                    .items_start()
                    .child(badge())
                    .child(mapping.is_none().then(|| icon(RIGHT, palette.faint, 13.0))),
            )
    };
    let row = browser::row(
        row.test_id(id).label(accessibility),
        palette,
        selected,
        grid,
    );
    let row = choices.bind(row, index, target.clone(), enter);
    let BrowserTarget::Resource(i) = target else {
        return row;
    };
    let resource = &ready.catalog.rows[i];
    if !can_extract(resource) {
        return row;
    }
    let hint = rsb_tool::resources::actions::entry_action(resource);
    if hint == lawnforge_handoff::EntryAction::Archive {
        return row;
    }
    let menu = file_menu::context(palette)
        .trigger(row)
        .disabled(move || tab.busy())
        .on_open_change(move |event: &ContextMenuEvents| {
            if matches!(event, ContextMenuEvents::OpenChange(true, _)) {
                tab.clicks.set(Default::default());
                if !tab
                    .selection
                    .with_untracked(|s| s.targets.contains(&target))
                {
                    tab.selection.set(BrowserSelection::one(target.clone()));
                }
            }
        });
    let catalog = ready.catalog.clone();
    let menu = entry::menu(
        menu,
        palette,
        hint,
        move || tab.selection.with(|s| s.targets.len() > 1),
        move |mode| {
            tab.open_resource(catalog.rows[i].clone(), mode);
        },
    );
    view().h_full().min_w(px(0.0)).child(menu)
}

fn resource_row_symbol(palette: Palette, (glyph, _): (&'static str, u32)) -> View {
    let (ink, tint) = match glyph {
        RESOURCE_FOLDER => (palette.warning, rgb(palette.warning).alpha(0.12)),
        PICTURE => (0x568b74, rgba(0x7aaf9726)),
        ANIMATION => (0x7d6bbb, rgba(0xa696d926)),
        AUDIO => (0xad7350, rgba(0xcd9a7526)),
        _ => (palette.on_soft, rgb(palette.accent_soft)),
    };
    browser::file_badge(glyph, ink, tint).test_id("rsb-resource-symbol")
}

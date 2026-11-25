use std::sync::Arc;

use nsh_base::{
    SelectElement, SelectItem, SelectValue, TreeEntry, checkbox as nsh_checkbox, input, select,
    tree,
};
use nsh_core::{keymap::Keystroke, prelude::*};
use rsb_tool::{
    domain::format_bytes,
    resource_actions::{can_extract, can_preview, tool_kind},
    resource_browser::{
        BrowserFilter, BrowserItem, BrowserSelection, BrowserTarget, item_window, parent_path,
    },
    resource_edit::{ResourceDraft, ResourceEditMode as Mode},
    resources::{MappedResource, MappingState, ResourceEntry},
};

use crate::{
    open_in_tool::OpenInTool,
    rsb_file_panes::directory_tree::{FOCUS_CLASS, bounded_items},
    rsb_page::{
        ARCHIVE, FILE, LEFT, RIGHT, UP, action, column, dialog_layer, heading, icon_action,
        input_field, live_rows, primary, row_layout, table_header,
    },
    rsb_workspace::{CatalogView, RsbTab, RsbWorkspace, Scan},
    ui::{Palette, button, card, icon, label},
};

const PANEL: &str = "M4 4h16v16H4V4Zm10 0v16";
const COLLAPSE: &str = "m6 10 6 6 6-6";
const PICTURE: &str = "M4 4h16v16H4V4Zm0 12 5-5 4 4 2-2 5 5M15.5 8.5h.01";
const RESOURCE_FOLDER: &str = "M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v10H3Z M3 10h18";
const FOLDER_INK: u32 = 0xd4a64d;
const ANIMATION: &str = "M4 3h16v18H4z M9 8l7 4-7 4z";
const AUDIO: &str = "M9 18V5l11-2v13 M9 5v4l11-2 M9 18a3 2 0 1 1-3-2h3 M20 16a3 2 0 1 1-3-2h3";
const LIST: &str = "M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01";
const GRID: &str = "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z";
const RESOURCE_ROW_HEIGHT: f32 = 50.0;
const RESOURCE_TILE_HEIGHT: f32 = 116.0;
const MAPPING_WIDTH: f32 = 94.0;

type Items = Memo<Arc<Vec<BrowserItem>>>;

pub(super) fn explorer(state: RsbWorkspace, tab: RsbTab, palette: Palette, width: f32) -> View {
    let narrow = width < 700.0;
    let version = tab.data.with_untracked(|data| data.document.header.version);
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-resources")
        .role(AccessibilityRole::Region)
        .label("资源管理器")
        .child(heading(
            palette,
            "资源管理器",
            format!("RSB v{version} · 逻辑资源路径"),
            narrow,
            view()
                .flex_row()
                .gap(px(6.0))
                .flex_shrink_0()
                .child(
                    action(palette, "导入清单", move || tab.import_manifest())
                        .test_id("rsb-import-manifest")
                        .disabled(move || !tab.can_import()),
                )
                .child(
                    action(palette, "文件浏览", move || state.show_resources(false))
                        .test_id("rsb-show-files"),
                ),
        ))
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .px(px(10.0))
                .py(px(8.0))
                .gap(px(8.0))
                .child(view().flex_1().min_w(px(0.0)).child(dynamic(move || {
                    let Scan::Ready(ready) = tab.scan.get() else {
                        return view();
                    };
                    address_bar(tab, palette, ready, narrow)
                })))
                .child(
                    input_field(palette, "搜索资源", tab.query, move || {
                        reset_selection(tab)
                    })
                    .w(px(if narrow { 140.0 } else { 245.0 }))
                    .test_id("rsb-resource-search")
                    .role(AccessibilityRole::Search),
                ),
        )
        .child(dynamic(move || match tab.scan.get() {
            Scan::Idle | Scan::Loading => {
                center_message(palette, "正在扫描资源清单…").test_id("rsb-scan-pending")
            }
            Scan::Failed(error) => {
                center_message(palette, error)
                    .child(action(palette, "重新扫描", move || tab.rescan()))
            }
            Scan::Ready(ready) => catalog_browser(state, tab, palette, ready, width),
        }))
}

fn address_bar(tab: RsbTab, palette: Palette, ready: Arc<CatalogView>, narrow: bool) -> View {
    let path = tab.history.with(|history| history.current().to_owned());
    let parent = parent_path(&path).to_owned();
    let up = ready.clone();
    view()
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .min_w(px(0.0))
        .child((!narrow).then(|| {
            icon_action(palette, "后退", LEFT, move || tab.go(false))
                .disabled(move || !tab.history.with(|history| history.can_back()))
        }))
        .child((!narrow).then(|| {
            icon_action(palette, "前进", RIGHT, move || tab.go(true))
                .disabled(move || !tab.history.with(|history| history.can_forward()))
        }))
        .child(
            icon_action(palette, "上一级", UP, move || {
                tab.navigate(parent.clone(), &up)
            })
            .disabled(path.is_empty()),
        )
        .child(
            scroll()
                .horizontal()
                .flex_1()
                .h(px(34.0))
                .min_w(px(0.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.surface))
                .label("资源路径")
                .role(AccessibilityRole::Navigation)
                .test_id("rsb-resource-path")
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(3.0))
                        .px(px(5.0))
                        .h_full()
                        .children(ready.tree.breadcrumbs(&path).into_iter().enumerate().map(
                            |(i, path)| {
                                let name = ready.tree.directories[&path].name.clone();
                                let ready = ready.clone();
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
                                        .px(px(5.0))
                                        .h(px(29.0))
                                        .focusable(true)
                                        .child((i == 0).then(|| icon(ARCHIVE, palette.faint, 15.0)))
                                        .child(
                                            label(name, 11.0, 560, palette.ink).number_of_lines(1),
                                        ),
                                    )
                            },
                        )),
                ),
        )
}

fn catalog_browser(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    ready: Arc<CatalogView>,
    width: f32,
) -> View {
    let items = computed({
        let ready = ready.clone();
        move || {
            tab.history.with(|history| {
                Arc::new(ready.tree.items(
                    &ready.catalog,
                    history.current(),
                    BrowserFilter {
                        query: &tab.query.get(),
                        group: &tab.group.get(),
                        kind: &tab.kind.get(),
                        state: &tab.mapping.get(),
                        sort: tab.sort.get(),
                    },
                ))
            })
        }
    });
    let current = computed(move || tab.selected_resource());
    let compact = width < 930.0;
    let narrow = width < 665.0;
    let inspector = {
        let ready = ready.clone();
        move || details(state, tab, palette, current, ready.clone(), compact)
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-catalog-ready")
        .child(filters(tab, palette, &ready))
        .child(operations(tab, palette, current, items, ready.clone()))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .flex_row()
                .border_t_1()
                .border_color(rgb(palette.border))
                .child((!narrow).then(|| folder_tree(tab, palette, ready.clone(), compact)))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .child(resource_list(tab, palette, ready.clone(), items, compact))
                        .child(when(move || compact && tab.details.get(), {
                            let inspector = inspector.clone();
                            move || {
                                inspector()
                                    .h(px(128.0))
                                    .border_t_1()
                                    .border_color(rgb(palette.border))
                            }
                        })),
                )
                .child(when(
                    move || !compact && tab.details.get(),
                    move || {
                        inspector()
                            .w(px(270.0))
                            .border_l_1()
                            .border_color(rgb(palette.border))
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .h(px(30.0))
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .px(px(10.0))
                .border_t_1()
                .border_color(rgb(palette.border))
                .test_id("rsb-resource-status")
                .child(dynamic(move || {
                    label(
                        format!(
                            "{} 个项目 · {} 个资源 · {} 已映射",
                            items.with(|rows| rows.len()),
                            ready.catalog.rows.len(),
                            ready.catalog.mapped
                        ),
                        11.0,
                        560,
                        palette.muted,
                    )
                    .number_of_lines(1)
                }))
                .child(dynamic(move || {
                    let _ = tab.scan.get();
                    tab.scan.with_untracked(|result| match result {
                        Scan::Ready(view) => Some(
                            label(
                                format!(
                                    "{} 个清单 · {} 条提示",
                                    view.sources.len(),
                                    view.warnings.len()
                                ),
                                10.0,
                                500,
                                palette.faint,
                            )
                            .number_of_lines(1),
                        ),
                        _ => None,
                    })
                })),
        )
}

fn filters(tab: RsbTab, palette: Palette, ready: &CatalogView) -> View {
    let catalog = &ready.catalog;
    let groups = std::iter::once(SelectItem::new("", "全部资源组"))
        .chain(
            catalog
                .groups
                .iter()
                .map(|(group, count)| SelectItem::new(group.clone(), format!("{group} ({count})"))),
        )
        .collect();
    let kinds = std::iter::once(SelectItem::new("", "全部类型"))
        .chain(
            catalog
                .kinds
                .iter()
                .cloned()
                .map(|kind| SelectItem::new(kind.clone(), kind)),
        )
        .collect();
    let states = [
        ("", "全部状态", catalog.rows.len()),
        ("mapped", "已映射", catalog.mapped),
        ("missing", "未找到", catalog.missing),
        ("ambiguous", "多重匹配", catalog.ambiguous),
        ("unlisted", "未列入清单", catalog.unlisted),
        ("program", "程序资源", catalog.program),
    ]
    .into_iter()
    .map(|(value, title, count)| SelectItem::new(value, format!("{title} ({count})")))
    .collect();
    view()
        .flex_row()
        .flex_wrap()
        .flex_shrink_0()
        .gap(px(6.0))
        .px(px(10.0))
        .pb(px(6.0))
        .items_center()
        .child(filter(tab, palette, "资源组", tab.group, groups))
        .child(filter(tab, palette, "资源类型", tab.kind, kinds))
        .child(filter(tab, palette, "映射状态", tab.mapping, states))
        .child(when(
            move || {
                [tab.group, tab.kind, tab.mapping, tab.query]
                    .into_iter()
                    .any(|field| !field.with(String::is_empty))
            },
            move || {
                action(palette, "清除筛选", move || {
                    batch(|| {
                        for field in [tab.group, tab.kind, tab.mapping, tab.query] {
                            field.set(String::new());
                        }
                        reset_selection(tab);
                    })
                })
            },
        ))
        .child(view().flex_1())
        .children(
            [
                (false, "列表视图", LIST, "rsb-view-list"),
                (true, "图标视图", GRID, "rsb-view-grid"),
            ]
            .into_iter()
            .map(|(grid, title, glyph, test_id)| {
                icon_action(palette, title, glyph, move || {
                    tab.selection.update(BrowserSelection::clear_press);
                    tab.grid.set(grid);
                })
                .bg(move || {
                    rgb(if tab.grid.get() == grid {
                        palette.accent_soft
                    } else {
                        palette.surface
                    })
                })
                .test_id(test_id)
            }),
        )
        .child(
            icon_action(palette, "详情窗格", PANEL, move || {
                tab.details.update(|show| *show = !*show)
            })
            .bg(move || {
                rgb(if tab.details.get() {
                    palette.accent_soft
                } else {
                    palette.surface
                })
            }),
        )
}

fn filter(
    tab: RsbTab,
    palette: Palette,
    title: &'static str,
    value: Signal<String>,
    options: Vec<SelectItem>,
) -> SelectElement {
    resource_select(palette, title, value, options, move || reset_selection(tab))
}

pub(super) fn resource_select(
    palette: Palette,
    title: &'static str,
    value: Signal<String>,
    options: Vec<SelectItem>,
    changed: impl Fn() + 'static,
) -> SelectElement {
    select_with_items(palette, title, value, options.into(), changed)
}

fn select_with_items(
    palette: Palette,
    title: &'static str,
    value: Signal<String>,
    options: Prop<Vec<SelectItem>>,
    changed: impl Fn() + 'static,
) -> SelectElement {
    select()
        .accessibility_label(Some(SharedString::from(title)))
        .items(options)
        .value(move || SelectValue::from(value.get()))
        .searchable(true)
        .search_placeholder(Some(SharedString::from("查找选项")))
        .trigger(
            card(palette, 6.0)
                .h(px(30.0))
                .px(px(8.0))
                .min_w(px(90.0))
                .bg(rgb(palette.surface))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .cursor(Cursor::Pointer)
                .disabled_style(|style| style.opacity(0.5))
                .child(dynamic(move || {
                    let active = value.get();
                    let caption = options.with(|items| {
                        items
                            .iter()
                            .find(|item| item.value.as_ref() == active)
                            .map_or_else(|| SharedString::from(title), |item| item.title.clone())
                    });
                    label(caption, 11.0, 590, palette.ink).number_of_lines(1)
                }))
                .child(icon(COLLAPSE, palette.muted, 12.0)),
        )
        .on_change(move |next: &Option<SharedString>| {
            batch(|| {
                value.set(next.as_ref().map_or_else(String::new, ToString::to_string));
                changed();
            });
        })
}

fn operations(
    tab: RsbTab,
    palette: Palette,
    current: Memo<Option<MappedResource>>,
    items: Items,
    ready: Arc<CatalogView>,
) -> View {
    let indices = computed({
        let ready = ready.clone();
        move || {
            Arc::new(
                tab.selection
                    .with(|selection| selection.resource_indices(&ready.tree)),
            )
        }
    });
    let define = move || {
        !tab.busy()
            && current.with(|row| {
                row.as_ref()
                    .is_some_and(|row| row.state != MappingState::Unlisted)
            })
    };
    let extract = move || !tab.busy() && current.with(|row| row.as_ref().is_some_and(can_extract));
    let preview = move || !tab.busy() && current.with(|row| row.as_ref().is_some_and(can_preview));
    let destinations = computed(move || {
        let automatic = current.with(|row| match row.as_ref().filter(|row| can_extract(row)) {
            Some(row) if can_preview(row) => "自动 · 预览图片".to_owned(),
            Some(row) => tool_kind(row)
                .filter(|kind| OpenInTool::DESTINATIONS.contains(kind))
                .map_or_else(
                    || "自动识别".to_owned(),
                    |kind| format!("自动 · {}", kind.label()),
                ),
            None => "打开方式…".to_owned(),
        });
        std::iter::once(SelectItem::new("", automatic))
            .chain(
                OpenInTool::DESTINATIONS
                    .iter()
                    .map(|tool| SelectItem::new(tool.label(), tool.label())),
            )
            .collect::<Vec<_>>()
    });
    view()
        .flex_shrink_0()
        .px(px(10.0))
        .pb(px(8.0))
        .gap(px(6.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .child(
            action(palette, "全选", move || {
                tab.selection
                    .set(items.with(|rows| BrowserSelection::all(rows)))
            })
            .disabled(move || items.with(|rows| rows.is_empty())),
        )
        .child(
            action(palette, "取消选择", move || reset_selection(tab))
                .disabled(move || tab.selection.with(|selection| selection.targets.is_empty())),
        )
        .child(dynamic(move || {
            let ready = ready.clone();
            let indices = indices.get();
            let count = indices.len();
            action(palette, format!("导出所选 ({count})"), move || {
                tab.export_selected(&ready, indices.clone());
            })
            .test_id("rsb-export-selected")
            .disabled(move || tab.busy() || count == 0)
        }))
        .child(when(
            move || tab.export_cancel.with(Option::is_some),
            move || {
                action(palette, "取消任务", move || tab.cancel_export())
                    .test_id("rsb-cancel-export")
            },
        ))
        .child(
            select_with_items(palette, "打开方式", tab.open_as, destinations.into(), || {})
                .disabled(move || !extract()),
        )
        .child(
            action(palette, "打开", move || {
                if let Some(row) = current.get() {
                    tab.open_resource(row);
                }
            })
            .test_id("rsb-open-resource")
            .disabled(move || !extract()),
        )
        .child(
            action(palette, "预览", move || {
                if let Some(row) = current.get() {
                    tab.preview_row(row);
                }
            })
            .disabled(move || !preview()),
        )
        .child(
            action(palette, "替换内容", move || {
                tab.open_draft(Mode::Replace)
            })
            .disabled(move || !extract()),
        )
        .child(
            action(palette, "编辑定义", move || tab.open_draft(Mode::Edit))
                .disabled(move || !define()),
        )
        .child(
            action(palette, "新增定义", move || tab.open_draft(Mode::Add))
                .disabled(move || tab.busy()),
        )
        .child(
            action(palette, "删除定义", move || {
                tab.open_draft(Mode::Delete)
            })
            .disabled(move || !define()),
        )
        .child(action(palette, "重新扫描", move || tab.rescan()).disabled(move || tab.busy()))
}

fn folder_tree(tab: RsbTab, palette: Palette, ready: Arc<CatalogView>, compact: bool) -> View {
    let items = bounded_items("", ready.tree.directories.len(), |path| {
        let folder = ready.tree.directories.get(path)?;
        Some((
            folder.name.as_str(),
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
            .accessibility_label("资源目录树")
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
            27.0,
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
    view()
        .w(px(if compact { 168.0 } else { 220.0 }))
        .min_h(px(0.0))
        .flex_shrink_0()
        .bg(rgb(palette.surface))
        .border_r_1()
        .border_color(rgb(palette.border))
        .when(!native, |v| {
            v.role(AccessibilityRole::Tree).label("资源目录树")
        })
        .child(
            view()
                .px(px(10.0))
                .py(px(7.0))
                .child(label("目录", 11.0, 680, palette.muted)),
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
    let name = folder.name.clone();
    let count = folder.resources;
    let expandable = !folder.children.is_empty();
    let path = path.to_owned();
    let toggle_path = path.clone();
    let expanded = path.clone();
    let selected = path.clone();
    view()
        .h(px(27.0))
        .w_full()
        .px(px(4.0))
        .pl(px(4.0 + depth.min(10) as f32 * 10.0))
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .bg(move || {
            rgb(
                if tab.history.with(|history| history.current() == selected) {
                    palette.accent_soft
                } else {
                    palette.surface
                },
            )
        })
        .child(if expandable {
            button("切换目录展开", move || {
                tab.expanded.update(|opened| {
                    if !opened.remove(&toggle_path) {
                        opened.insert(toggle_path.clone());
                    }
                });
            })
            .test_id("rsb-resource-directory-toggle")
            .w(px(20.0))
            .h(px(25.0))
            .flex_shrink_0()
            .focusable(true)
            .child(dynamic(move || {
                icon(
                    if tab.expanded.with(|opened| opened.contains(&expanded)) {
                        COLLAPSE
                    } else {
                        RIGHT
                    },
                    palette.muted,
                    12.0,
                )
            }))
        } else {
            view().w(px(20.0)).flex_shrink_0()
        })
        .child(
            button(name.clone(), move || tab.navigate(path.clone(), &ready))
                .when(!native, |v| v.role(AccessibilityRole::TreeItem))
                .flex_1()
                .h_full()
                .min_w(px(0.0))
                .justify_start()
                .focusable(true)
                .child(icon(
                    RESOURCE_FOLDER,
                    if depth == 0 {
                        palette.accent_text
                    } else {
                        FOLDER_INK
                    },
                    15.0,
                ))
                .child(label(name, 11.0, 570, palette.ink).number_of_lines(1))
                .child(view().flex_1())
                .child(label(count.to_string(), 9.0, 500, palette.faint)),
        )
}

fn resource_list(
    tab: RsbTab,
    palette: Palette,
    ready: Arc<CatalogView>,
    items: Items,
    narrow: bool,
) -> View {
    let columns = signal(1_usize);
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .test_id("rsb-resource-list")
        .role(AccessibilityRole::Region)
        .label("资源列表")
        .focusable(true)
        .capture_keys(KeyCapture::keys(
            ["ctrl+a", "cmd+a", "escape"]
                .into_iter()
                .filter_map(|key| Keystroke::parse_with(key, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if !event.modifiers.alt
                && (event.modifiers.ctrl || event.modifiers.cmd)
                && event.key.as_str().eq_ignore_ascii_case("a")
            {
                tab.selection
                    .set(items.with(|rows| BrowserSelection::all(rows)));
            } else if event.key.as_str() == "Escape" {
                reset_selection(tab);
            }
        })
        .on_layout(move |bounds: &Bounds<Points>| {
            let next = item_window(0, 0.0, 0, bounds.size.width.0 as usize, true).columns;
            if next == columns.get_untracked() {
                return;
            }
            #[cfg(target_arch = "wasm32")]
            drop(request_animation_frame(move |_| columns.set(next)));
            #[cfg(not(target_arch = "wasm32"))]
            columns.set(next);
        })
        .child(dynamic({
            let ready = ready.clone();
            move || {
                if tab.grid.get() {
                    let caption = if tab.query.with(|query| query.trim().is_empty()) {
                        tab.history
                            .with(|history| ready.tree.directories[history.current()].name.clone())
                    } else {
                        "搜索结果 · 包含子目录".into()
                    };
                    view()
                        .h(px(32.0))
                        .flex_shrink_0()
                        .justify_center()
                        .px(px(12.0))
                        .bg(rgb(palette.surface))
                        .border_t_1()
                        .border_b_1()
                        .border_color(rgb(palette.border))
                        .child(label(caption, 11.0, 620, palette.muted).number_of_lines(1))
                } else {
                    table_header(
                        palette,
                        tab.sort,
                        ["名称", "类型 / 子组", "文件大小"],
                        narrow,
                        || {},
                    )
                    .child((!narrow).then(|| column(palette, "映射状态", MAPPING_WIDTH)))
                }
            }
        }))
        .child(when(
            move || items.with(|items| items.is_empty()),
            move || center_message(palette, "当前目录没有符合条件的资源"),
        ))
        .child(dynamic(move || {
            let ready = ready.clone();
            if tab.grid.get() {
                live_rows(
                    move || items.with(|items| items.len().div_ceil(columns.get())),
                    RESOURCE_TILE_HEIGHT,
                    move |row| {
                        let count = columns.get();
                        view()
                            .h(px(RESOURCE_TILE_HEIGHT))
                            .px(px(3.0))
                            .flex_row()
                            .children((row * count..(row + 1) * count).map(|index| {
                                view()
                                    .flex_1()
                                    .basis(px(0.0))
                                    .min_w(px(0.0))
                                    .h_full()
                                    .p(px(3.0))
                                    .child(resource_item(
                                        tab, palette, &ready, items, index, true, narrow,
                                    ))
                            }))
                    },
                )
                .test_id("rsb-resource-grid")
            } else {
                live_rows(
                    move || items.with(|items| items.len()),
                    RESOURCE_ROW_HEIGHT,
                    move |index| resource_item(tab, palette, &ready, items, index, false, narrow),
                )
                .test_id("rsb-resource-table")
            }
        }))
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
            (
                dir.name.clone(),
                dir.name.clone(),
                format!("{} 个资源", item.count),
                "文件夹".into(),
                format!("{} 个子目录", dir.children.len()),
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
        BrowserTarget::Resource(i) => tab.open_resource(entered.catalog.rows[*i].clone()),
    };
    let pressed = enter.clone();
    let checkbox = {
        let target = target.clone();
        let marked = selected.clone();
        nsh_checkbox()
            .accessibility_label(SharedString::from(format!("选择 {name}")))
            .checked(selected.clone())
            .on_change(move |_: &bool| {
                items.with(|rows| {
                    if rows.get(index).is_some_and(|item| item.target == target) {
                        tab.selection
                            .update(|selection| selection.select(rows, index, true, false));
                    }
                });
            })
            .test_id("rsb-resource-check")
            .items_center()
            .justify_center()
            .w(px(17.0))
            .h(px(17.0))
            .flex_shrink_0()
            .rounded(px(4.0))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(move || {
                rgb(if marked() {
                    palette.accent_soft
                } else {
                    palette.surface
                })
            })
            .indicator(when(selected.clone(), move || {
                label("✓", 12.0, 690, palette.accent_text)
            }))
    };
    let subtitle = (!sub.is_empty()).then(|| {
        label(sub, 10.0, 500, palette.muted)
            .number_of_lines(1)
            .when(grid, |view| view.text_center())
    });
    let title = label(name, 12.0, 620, palette.ink)
        .number_of_lines(1)
        .when(grid, |view| view.text_center());
    let badge = || mapping.map(|state| mapping_badge(palette, state));
    let row = if grid {
        view()
            .h_full()
            .px(px(6.0))
            .gap(px(4.0))
            .justify_center()
            .items_center()
            .rounded(px(6.0))
            .border_1()
            .border_color(rgb(palette.border))
            .hover(move |style| style.bg(rgb(palette.surface)))
            .child(checkbox.absolute().top(px(5.0)).left(px(5.0)))
            .child(
                view()
                    .w(px(34.0))
                    .h(px(34.0))
                    .rounded(px(7.0))
                    .items_center()
                    .justify_center()
                    .bg(rgba((glyph.1 << 8) | 0x26))
                    .child(icon(glyph.0, glyph.1, 25.0)),
            )
            .child(view().w_full().min_w(px(0.0)).child(title).child(subtitle))
            .child(badge())
    } else {
        row_layout(palette, RESOURCE_ROW_HEIGHT)
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .flex_1()
                    .min_w(px(0.0))
                    .child(checkbox)
                    .child(icon(glyph.0, glyph.1, 23.0))
                    .child(view().min_w(px(0.0)).child(title).child(subtitle)),
            )
            .child((!narrow).then(|| {
                view()
                    .w(px(116.0))
                    .flex_shrink_0()
                    .child(label(kind, 11.0, 530, palette.muted).number_of_lines(1))
                    .child(label(subgroup, 10.0, 500, palette.faint).number_of_lines(1))
            }))
            .child((!narrow).then(|| {
                column(palette, size.map_or_else(|| "—".into(), format_bytes), 92.0)
                    .test_id("rsb-resource-size")
            }))
            .child((!narrow).then(|| {
                view()
                    .w(px(MAPPING_WIDTH))
                    .flex_shrink_0()
                    .items_start()
                    .child(badge())
            }))
    };
    let active_bg = selected.clone();
    row.test_id(id)
        .role(AccessibilityRole::Button)
        .label(accessibility)
        .accessibility_state(move || AccessibilityState {
            pressed: Some(checked_state(selected())),
            ..Default::default()
        })
        .focusable(true)
        .cursor(Cursor::Pointer)
        .bg(move || {
            rgb(if active_bg() {
                palette.accent_soft
            } else {
                palette.card
            })
        })
        .on_press(move |event: &PressEvent| {
            let mut activate = false;
            items.with(|rows| {
                // Rendering reuses the same visual slot while scrolling or
                // filtering. An old handler must not act on its replacement.
                if rows.get(index).is_some_and(|item| item.target == target) {
                    tab.selection.update(|selection| {
                        activate = selection.press(
                            rows,
                            index,
                            event.clicks,
                            event.modifiers.cmd || event.modifiers.ctrl,
                            event.modifiers.shift,
                        );
                    });
                }
            });
            if activate {
                pressed();
            }
        })
        .on_key_down(move |event: &KeyEvent| {
            if event.key.as_str() == "Enter" && !event.repeat {
                tab.selection.update(BrowserSelection::clear_press);
                enter();
            }
        })
}

fn checked_state(selected: bool) -> nsh_core::Checked {
    if selected {
        nsh_core::Checked::True
    } else {
        nsh_core::Checked::False
    }
}

fn mapping_badge(palette: Palette, state: MappingState) -> View {
    let (background, ink) = match state.class() {
        "mapped" => (palette.accent_soft, palette.accent_text),
        "warning" => (palette.surface, palette.warning),
        _ => (palette.surface, palette.muted),
    };
    view()
        .px(px(5.0))
        .py(px(2.0))
        .rounded(px(4.0))
        .bg(rgb(background))
        .child(label(state.label(), 9.0, 550, ink).number_of_lines(1))
}

fn resource_glyph(palette: Palette, row: &MappedResource) -> (&'static str, u32) {
    match row.entry.kind.as_str() {
        "PopAnim" => (ANIMATION, 0xa696d9),
        "SoundBank" | "DecodedSoundBank" => (AUDIO, 0xcd9a75),
        "Image" => (PICTURE, 0x7aaf97),
        _ if can_preview(row) => (PICTURE, 0x7aaf97),
        _ => (FILE, palette.muted),
    }
}

fn detail_symbol(palette: Palette, (glyph, ink): (&'static str, u32)) -> View {
    view()
        .h(px(84.0))
        .flex_shrink_0()
        .rounded(px(7.0))
        .bg(rgb(palette.control))
        .items_center()
        .justify_center()
        .child(icon(glyph, ink, 43.0))
}

fn details(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    current: Memo<Option<MappedResource>>,
    ready: Arc<CatalogView>,
    compact: bool,
) -> View {
    view()
        .min_h(px(0.0))
        .flex_shrink_0()
        .bg(rgb(palette.surface))
        .role(AccessibilityRole::Region)
        .label("资源详情")
        .test_id("rsb-resource-details")
        .child(scroll().flex_1().min_h(px(0.0)).w_full().child(
            view().p(px(12.0)).gap(px(7.0)).child(dynamic(move || {
                let Some(row) = current.get() else {
                    if let Some(BrowserTarget::Folder(path)) =
                        tab.selection.with(|selection| selection.focused.clone())
                        && let Some(folder) = ready.tree.directories.get(&path)
                    {
                        let location = ready.clone();
                        return view()
                            .gap(px(7.0))
                            .child(
                                (!compact)
                                    .then(|| detail_symbol(palette, (RESOURCE_FOLDER, FOLDER_INK))),
                            )
                            .child(label(folder.name.clone(), 13.0, 720, palette.ink))
                            .child(label("文件夹", 10.0, 520, palette.muted))
                            .child(label(
                                "按清单中的逻辑路径组织，资源仍保存在各自的 RSG 中。",
                                11.0,
                                520,
                                palette.muted,
                            ))
                            .child(detail_line(
                                palette,
                                "包含资源（含子目录）",
                                folder.resources.to_string(),
                            ))
                            .child(
                                folder.size.map(|size| {
                                    detail_line(palette, "包含大小", format_bytes(size))
                                }),
                            )
                            .child(detail_line(
                                palette,
                                "直接子目录",
                                folder.children.len().to_string(),
                            ))
                            .child(action(palette, "打开文件夹", move || {
                                tab.navigate(path.clone(), &location)
                            }));
                    }
                    return view()
                        .gap(px(7.0))
                        .child(
                            (!compact)
                                .then(|| detail_symbol(palette, (RESOURCE_FOLDER, palette.faint))),
                        )
                        .child(label("选择文件或文件夹", 13.0, 700, palette.ink))
                        .child(label(
                            "双击文件夹进入，双击资源打开工具或预览图片。",
                            11.0,
                            520,
                            palette.muted,
                        ))
                        .child(label(
                            "勾选或 Ctrl / ⌘ 多选，Shift 连选。图集子图可预览、导出为 PNG。",
                            11.0,
                            520,
                            palette.muted,
                        ));
                };
                let symbol =
                    (!compact).then(|| detail_symbol(palette, resource_glyph(palette, &row)));
                let entry = row.entry;
                view()
                    .gap(px(7.0))
                    .child(symbol)
                    .child(label(
                        if entry.id.is_empty() {
                            entry.path.clone()
                        } else {
                            entry.id.clone()
                        },
                        13.0,
                        720,
                        palette.ink,
                    ))
                    .child(
                        view()
                            .items_start()
                            .child(mapping_badge(palette, row.state)),
                    )
                    .child(label(row.explanation, 11.0, 520, palette.muted))
                    .children(
                        [
                            ("逻辑路径", entry.path),
                            ("类型", entry.kind),
                            ("资源组", entry.group),
                            ("子组 / RSG", entry.subgroup),
                            ("分辨率", entry.resolution),
                            ("语言", entry.language),
                            ("父图集 ID", entry.parent),
                            ("清单来源", entry.source),
                        ]
                        .into_iter()
                        .filter(|(_, value)| !value.is_empty())
                        .map(|(title, value)| detail_line(palette, title, value)),
                    )
                    .child(
                        entry
                            .atlas
                            .then(|| detail_line(palette, "图集", "是".into())),
                    )
                    .child(entry.region.map(|region| {
                        detail_line(
                            palette,
                            "图集裁剪区域",
                            format!(
                                "({}, {}) · {} × {}",
                                region.x, region.y, region.width, region.height,
                            ),
                        )
                    }))
                    .child(
                        row.size
                            .map(|size| detail_line(palette, "文件大小", format_bytes(size))),
                    )
                    .children(row.locations.into_iter().map(|location| {
                        view()
                            .gap(px(5.0))
                            .pt(px(6.0))
                            .border_t_1()
                            .border_color(rgb(palette.border))
                            .child(label(
                                location.packet_name.clone(),
                                10.0,
                                560,
                                palette.muted,
                            ))
                            .child(label(location.path.clone(), 11.0, 520, palette.ink))
                            .child(
                                action(palette, "定位包内文件", move || {
                                    state.locate_resource(tab, location.clone())
                                })
                                .test_id("rsb-locate-file")
                                .disabled(move || tab.busy()),
                            )
                    }))
            })),
        ))
}

fn detail_line(palette: Palette, title: &'static str, value: String) -> View {
    view()
        .gap(px(3.0))
        .child(label(title, 10.0, 660, palette.faint))
        .child(label(value, 11.0, 540, palette.ink))
}

fn center_message(palette: Palette, text: impl Into<SharedString>) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .p(px(8.0))
        .child(label(text, 12.0, 550, palette.muted).text_center())
}

fn reset_selection(tab: RsbTab) {
    tab.selection.set(BrowserSelection::default());
}

pub(super) fn editor(tab: RsbTab, palette: Palette, mode: Mode) -> Modal {
    let defining = matches!(mode, Mode::Edit | Mode::Add);
    let replacing = matches!(mode, Mode::Replace | Mode::Add);
    dialog_layer(mode.title(), move || tab.cancel_draft())
        .child(
            card(palette, 18.0).w_full().max_w(px(620.0)).max_h(percentage(0.86)).gap(px(12.0)).p(px(15.0))
                .test_id("rsb-resource-editor")
                .child(label(mode.title(), 16.0, 720, palette.ink))
                .child(
                    scroll().w_full().min_h(px(0.0)).child(
                        view().gap(px(9.0)).pr(px(5.0))
                            .child(defining.then(|| definition_fields(tab, palette)))
                            .child(replacing.then(|| {
                                view().gap(px(6.0))
                                    .child(action(palette, "选择内容文件", move || tab.choose_replacement())
                                        .test_id("rsb-pick-replacement").label("选择资源内容文件")
                                        .justify_start().disabled(move || tab.busy()))
                                    .child(dynamic(move || tab.replacement.with(|file| file.as_ref().map(|file| {
                                        label(format!("已选择：{}（{}）", file.name, format_bytes(file.data.len() as u64)),
                                            11.0, 550, palette.muted)
                                    }))))
                                    .child((mode == Mode::Replace).then(|| label(
                                        "普通资源按原始字节替换。PTX / 图集子图请选择同尺寸图片，将按原纹理格式重新编码；有损格式可能影响整个图集画质。",
                                        11.0, 520, palette.muted,
                                    )))
                            }))
                            .child((mode == Mode::Delete).then(|| label(
                                "仅从包内清单删除定义，保留实际文件。仍被子图引用的图集不能删除。PAM、关卡和脚本中的引用不会自动改写。",
                                12.0, 520, palette.muted,
                            )))
                            .child(dynamic(move || tab.draft_error.get().map(|error| {
                                label(error, 12.0, 580, palette.error).role(AccessibilityRole::Alert)
                            })))
                            .child(dynamic(move || tab.operation.get().map(|title| label(title, 11.0, 530, palette.muted)))),
                    ),
                )
                .child(
                    view().flex_row().justify_end().gap(px(7.0)).flex_shrink_0()
                        .child(action(palette, "取消", move || tab.cancel_draft()).disabled(move || tab.busy()))
                        .child(primary(palette, if mode == Mode::Delete { "确认删除定义" } else { "应用修改" },
                            move || tab.apply_draft()).disabled(move || tab.busy())),
                ),
        )
}

type Field = (
    &'static str,
    fn(&ResourceEntry) -> &String,
    fn(&mut ResourceEntry) -> &mut String,
);

fn definition_fields(tab: RsbTab, palette: Palette) -> View {
    let fields: [Field; 8] = [
        ("资源 ID", |e| &e.id, |e| &mut e.id),
        ("逻辑路径", |e| &e.path, |e| &mut e.path),
        ("资源类型", |e| &e.kind, |e| &mut e.kind),
        ("资源组", |e| &e.group, |e| &mut e.group),
        ("RSG 子组", |e| &e.subgroup, |e| &mut e.subgroup),
        ("分辨率（可留空）", |e| &e.resolution, |e| &mut e.resolution),
        ("语言（可留空）", |e| &e.language, |e| &mut e.language),
        ("父图集 ID（可留空）", |e| &e.parent, |e| &mut e.parent),
    ];
    let atlas = move || {
        tab.draft
            .with(|draft| draft.as_ref().is_some_and(|d| d.entry.atlas))
    };
    view()
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(7.0))
                .children(fields.map(|(title, get, set)| {
                    draft_field(
                        tab,
                        palette,
                        title,
                        move |draft| get(&draft.entry),
                        move |draft| set(&mut draft.entry),
                    )
                })),
        )
        .child(
            nsh_checkbox()
                .accessibility_label("这是父图集")
                .checked(atlas)
                .on_change(move |checked: &bool| {
                    tab.draft.update(|draft| {
                        if let Some(draft) = draft {
                            draft.entry.atlas = *checked;
                        }
                    })
                })
                .h(px(29.0))
                .flex_row()
                .items_center()
                .justify_start()
                .gap(px(6.0))
                .disabled(move || tab.busy())
                .indicator(dynamic(move || {
                    label(if atlas() { "☑" } else { "☐" }, 12.0, 580, palette.ink)
                }))
                .child(label("这是父图集", 12.0, 580, palette.ink)),
        )
        .child(when(
            move || {
                tab.draft
                    .with(|draft| draft.as_ref().is_some_and(|d| !d.entry.parent.is_empty()))
            },
            move || {
                view().flex_row().flex_wrap().gap(px(7.0)).children(
                    ["裁剪 X", "裁剪 Y", "裁剪宽度", "裁剪高度"]
                        .into_iter()
                        .enumerate()
                        .map(|(i, title)| {
                            draft_field(
                                tab,
                                palette,
                                title,
                                move |d| &d.coordinates[i],
                                move |d| &mut d.coordinates[i],
                            )
                        }),
                )
            },
        ))
        .child(label(
            "路径和分组只修改清单，不移动包内文件。重命名图集会同步子图的父图集 ID。",
            11.0,
            530,
            palette.muted,
        ))
        .child(dynamic(move || {
            tab.draft.with(|draft| {
                draft
                    .as_ref()
                    .filter(|d| !d.entry.source.is_empty())
                    .map(|d| detail_line(palette, "写入清单来源", d.entry.source.clone()))
            })
        }))
}

fn draft_field(
    tab: RsbTab,
    palette: Palette,
    title: &'static str,
    get: impl Fn(&ResourceDraft) -> &String + 'static,
    set: impl Fn(&mut ResourceDraft) -> &mut String + 'static,
) -> View {
    view()
        .basis(px(215.0))
        .min_w(px(145.0))
        .flex_1()
        .gap(px(3.0))
        .child(label(title, 11.0, 620, palette.muted))
        .child(
            input()
                .label(title)
                .value(move || {
                    tab.draft
                        .with(|draft| draft.as_ref().map(&get).cloned().unwrap_or_default())
                })
                .on_change(move |text: &str| {
                    tab.draft.update(|draft| {
                        if let Some(draft) = draft {
                            *set(draft) = text.to_owned();
                        }
                    })
                })
                .w_full()
                .h(px(33.0))
                .px(px(9.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.surface))
                .text_color(rgb(palette.ink))
                .text_size(px(13.0))
                .disabled(move || tab.busy()),
        )
}

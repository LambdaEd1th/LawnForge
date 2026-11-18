use std::sync::Arc;

use nsh_base::{SelectElement, SelectItem, SelectValue, input, select};
use nsh_core::prelude::*;
use rsb_tool::{
    domain::format_bytes,
    resource_actions::{can_extract, can_preview},
    resource_browser::{BrowserFilter, BrowserItem, BrowserSelection, BrowserTarget, parent_path},
    resource_edit::{ResourceDraft, ResourceEditMode as Mode},
    resources::{MappedResource, MappingState, ResourceEntry},
};

use crate::{
    open_in_tool::OpenInTool,
    rsb_page::{
        ARCHIVE, FILE, FOLDER, LEFT, RIGHT, UP, action, column, dialog_layer, heading, icon_action,
        input_field, live_rows, primary, row_layout, table_header,
    },
    rsb_workspace::{CatalogView, RsbTab, RsbWorkspace, Scan},
    ui::{Palette, button, card, icon, label},
};

const PANEL: &str = "M4 4h16v16H4V4Zm10 0v16";
const COLLAPSE: &str = "m6 10 6 6 6-6";
const PICTURE: &str = "M4 4h16v16H4V4Zm0 12 5-5 4 4 2-2 5 5M15.5 8.5h.01";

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
            action(palette, "文件浏览", move || state.show_resources(false))
                .test_id("rsb-show-files"),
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
            Scan::Ready(ready) => catalog_browser(tab, palette, ready, width),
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

fn catalog_browser(tab: RsbTab, palette: Palette, ready: Arc<CatalogView>, width: f32) -> View {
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
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-catalog-ready")
        .child(filters(tab, palette, &ready))
        .child(operations(tab, palette, current, items))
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
                        .child(when(
                            move || compact && tab.details.get(),
                            move || {
                                details(tab, palette, current)
                                    .h(px(128.0))
                                    .border_t_1()
                                    .border_color(rgb(palette.border))
                            },
                        )),
                )
                .child(when(
                    move || !compact && tab.details.get(),
                    move || {
                        details(tab, palette, current)
                            .w(px(255.0))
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

fn resource_select(
    palette: Palette,
    title: &'static str,
    value: Signal<String>,
    options: Vec<SelectItem>,
    changed: impl Fn() + 'static,
) -> SelectElement {
    let titles = options
        .iter()
        .map(|item| (item.value.clone(), item.title.clone()))
        .collect::<Vec<_>>();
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
                .child(dynamic(move || {
                    let active = value.get();
                    let caption = titles
                        .iter()
                        .find(|(key, _)| key.as_ref() == active)
                        .map_or_else(|| SharedString::from(title), |(_, label)| label.clone());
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
) -> View {
    let define = move || {
        !tab.busy()
            && current.with(|row| {
                row.as_ref()
                    .is_some_and(|row| row.state != MappingState::Unlisted)
            })
    };
    let extract = move || !tab.busy() && current.with(|row| row.as_ref().is_some_and(can_extract));
    let preview = move || !tab.busy() && current.with(|row| row.as_ref().is_some_and(can_preview));
    let destinations = std::iter::once(SelectItem::new("", "自动识别"))
        .chain(
            OpenInTool::DESTINATIONS
                .iter()
                .map(|tool| SelectItem::new(tool.label(), tool.label())),
        )
        .collect();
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
        .child(resource_select(
            palette,
            "打开方式",
            tab.open_as,
            destinations,
            || {},
        ))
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
            action(palette, "导出资源", move || {
                if let Some(row) = current.get() {
                    tab.export_resource(row);
                }
            })
            .disabled(move || !extract()),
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
    let folders = computed({
        let ready = ready.clone();
        move || {
            tab.expanded
                .with(|expanded| ready.tree.visible_tree(expanded))
        }
    });
    view()
        .w(px(if compact { 168.0 } else { 210.0 }))
        .min_h(px(0.0))
        .flex_shrink_0()
        .bg(rgb(palette.surface))
        .border_r_1()
        .border_color(rgb(palette.border))
        .role(AccessibilityRole::Tree)
        .label("资源目录树")
        .child(
            view()
                .px(px(10.0))
                .py(px(7.0))
                .child(label("目录", 11.0, 680, palette.muted)),
        )
        .child(live_rows(
            move || folders.with(Vec::len),
            27.0,
            move |position| {
                let Some((path, depth)) = folders.with(|folders| folders.get(position).cloned())
                else {
                    return view();
                };
                let folder = &ready.tree.directories[&path];
                let name = folder.name.clone();
                let expandable = !folder.children.is_empty();
                let toggle_path = path.clone();
                let expanded = path.clone();
                let selected = path.clone();
                let ready = ready.clone();
                view()
                    .h(px(27.0))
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
                    .child(
                        button("切换目录展开", move || {
                            tab.expanded.update(|opened| {
                                if !opened.remove(&toggle_path) {
                                    opened.insert(toggle_path.clone());
                                }
                            })
                        })
                        .w(px(20.0))
                        .h(px(25.0))
                        .flex_shrink_0()
                        .disabled(!expandable)
                        .child(when(
                            move || expandable,
                            move || {
                                dynamic({
                                    let expanded = expanded.clone();
                                    move || {
                                        icon(
                                            if tab
                                                .expanded
                                                .with(|opened| opened.contains(&expanded))
                                            {
                                                COLLAPSE
                                            } else {
                                                RIGHT
                                            },
                                            palette.muted,
                                            12.0,
                                        )
                                    }
                                })
                            },
                        )),
                    )
                    .child(
                        button(name.clone(), move || tab.navigate(path.clone(), &ready))
                            .role(AccessibilityRole::TreeItem)
                            .flex_1()
                            .h_full()
                            .min_w(px(0.0))
                            .justify_start()
                            .focusable(true)
                            .child(icon(FOLDER, palette.accent_text, 13.0))
                            .child(label(name, 11.0, 580, palette.ink).number_of_lines(1)),
                    )
            },
        ))
}

fn resource_list(
    tab: RsbTab,
    palette: Palette,
    ready: Arc<CatalogView>,
    items: Items,
    narrow: bool,
) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(table_header(
            palette,
            tab.sort,
            ["名称", "类型", "大小"],
            narrow,
        ))
        .child(when(
            move || items.with(|items| items.is_empty()),
            move || center_message(palette, "当前目录没有符合条件的资源"),
        ))
        .child(
            live_rows(
                move || items.with(|items| items.len()),
                39.0,
                move |index| {
                    let Some(item) = items.with(|items| items.get(index).cloned()) else {
                        return view();
                    };
                    let selected = item.target.clone();
                    let open = item.target.clone();
                    let (name, accessibility, kind, size, sub, glyph, id) = match &item.target {
                        BrowserTarget::Folder(path) => {
                            let dir = &ready.tree.directories[path];
                            (
                                dir.name.clone(),
                                dir.name.clone(),
                                "文件夹".into(),
                                dir.size,
                                format!("{} 个资源", item.count),
                                FOLDER,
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
                            (
                                name,
                                aria,
                                row.entry.kind.clone(),
                                row.size,
                                row.entry.id.clone(),
                                if can_preview(row) { PICTURE } else { FILE },
                                "rsb-resource-row",
                            )
                        }
                    };
                    let entered = ready.clone();
                    let enter = move || match &open {
                        BrowserTarget::Folder(path) => tab.navigate(path.clone(), &entered),
                        BrowserTarget::Resource(i) => {
                            tab.open_resource(entered.catalog.rows[*i].clone())
                        }
                    };
                    let pressed = enter.clone();
                    row_layout(palette, 39.0)
                        .test_id(id)
                        .role(AccessibilityRole::Button)
                        .label(accessibility)
                        .focusable(true)
                        .cursor(Cursor::Pointer)
                        .bg(move || {
                            rgb(
                                if tab
                                    .selection
                                    .with(|selection| selection.targets.contains(&selected))
                                {
                                    palette.accent_soft
                                } else {
                                    palette.card
                                },
                            )
                        })
                        .on_press(move |event: &PressEvent| {
                            items.with(|rows| {
                                tab.selection.update(|selection| {
                                    selection.select(
                                        rows,
                                        index,
                                        event.modifiers.cmd || event.modifiers.ctrl,
                                        event.modifiers.shift,
                                    )
                                })
                            });
                            if event.clicks > 1 {
                                pressed();
                            }
                        })
                        .on_key_down(move |event: &KeyEvent| {
                            if event.key.as_str() == "Enter" {
                                enter();
                            }
                        })
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .flex_1()
                                .min_w(px(0.0))
                                .child(icon(glyph, palette.accent_text, 16.0))
                                .child(
                                    view()
                                        .min_w(px(0.0))
                                        .child(
                                            label(name, 12.0, 620, palette.ink).number_of_lines(1),
                                        )
                                        .child((!sub.is_empty()).then(|| {
                                            label(sub, 10.0, 500, palette.muted).number_of_lines(1)
                                        })),
                                ),
                        )
                        .child((!narrow).then(|| column(palette, kind, 116.0)))
                        .child((!narrow).then(|| {
                            column(palette, size.map_or_else(|| "—".into(), format_bytes), 92.0)
                        }))
                },
            )
            .test_id("rsb-resource-list"),
        )
}

fn details(tab: RsbTab, palette: Palette, current: Memo<Option<MappedResource>>) -> View {
    view()
        .min_h(px(0.0))
        .flex_shrink_0()
        .bg(rgb(palette.surface))
        .test_id("rsb-resource-details")
        .child(scroll().flex_1().min_h(px(0.0)).w_full().child(
            view().p(px(12.0)).gap(px(7.0)).child(dynamic(move || {
                let Some(row) = current.get() else {
                    return view()
                        .child(label("资源详情", 13.0, 700, palette.ink))
                        .child(label(
                            if tab.selection.with(|selection| selection.targets.is_empty()) {
                                "选择资源查看详细信息"
                            } else {
                                "双击文件夹以打开"
                            },
                            11.0,
                            520,
                            palette.muted,
                        ));
                };
                let entry = row.entry;
                view()
                    .gap(px(7.0))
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
                    .child(label(row.state.label(), 11.0, 670, palette.accent_text))
                    .child(label(row.explanation, 11.0, 520, palette.muted))
                    .children(
                        [
                            ("逻辑路径", entry.path),
                            ("类型", entry.kind),
                            ("资源组", entry.group),
                            ("子组", entry.subgroup),
                            ("分辨率", entry.resolution),
                            ("语言", entry.language),
                            ("父图集", entry.parent),
                            ("清单来源", entry.source),
                        ]
                        .into_iter()
                        .filter(|(_, value)| !value.is_empty())
                        .map(|(title, value)| detail_line(palette, title, value)),
                    )
                    .child(entry.region.map(|region| {
                        detail_line(
                            palette,
                            "裁剪区域",
                            format!(
                                "({}, {}) · {} × {}",
                                region.x, region.y, region.width, region.height,
                            ),
                        )
                    }))
                    .children(row.locations.into_iter().map(|location| {
                        detail_line(
                            palette,
                            "物理位置",
                            format!("{} / {}", location.packet_name, location.path),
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
            button("这是父图集", move || {
                tab.draft.update(|draft| {
                    if let Some(draft) = draft {
                        draft.entry.atlas = !draft.entry.atlas;
                    }
                })
            })
            .role(AccessibilityRole::Checkbox)
            .accessibility_state(move || AccessibilityState {
                checked: Some(
                    if tab
                        .draft
                        .with(|draft| draft.as_ref().is_some_and(|d| d.entry.atlas))
                    {
                        nsh_core::Checked::True
                    } else {
                        nsh_core::Checked::False
                    },
                ),
                disabled: tab.busy(),
                ..Default::default()
            })
            .h(px(29.0))
            .justify_start()
            .focusable(true)
            .disabled(move || tab.busy())
            .child(dynamic(move || {
                label(
                    if tab
                        .draft
                        .with(|draft| draft.as_ref().is_some_and(|d| d.entry.atlas))
                    {
                        "☑  这是父图集"
                    } else {
                        "☐  这是父图集"
                    },
                    12.0,
                    580,
                    palette.ink,
                )
            })),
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

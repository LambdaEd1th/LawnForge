use std::sync::Arc;

use crate::workspaces::archive_browser::{self as browser, SelectionList};
use nsh_base::{
    SelectElement, SelectItem, SelectValue, TreeEntry, checkbox as nsh_checkbox, input, tree,
};
use nsh_core::{LiveRegion, prelude::*};
use rsb_tool::{
    domain::format_bytes,
    resource_actions::{can_extract, can_preview, tool_kind},
    resource_browser::{BrowserFilter, BrowserItem, BrowserSelection, BrowserTarget, parent_path},
    resource_edit::{ResourceDraft, ResourceEditMode as Mode},
    resources::{MappedResource, MappingState, ResourceEntry},
    view_model::BrowserSortKey,
};

use super::{
    page::{ARCHIVE, FILE, LEFT, RIGHT, workspace_notice},
    session::{ArchiveSnapshot, CatalogView, RsbTab, RsbWorkspace, Scan},
};
use crate::{
    open_in_tool::OpenInTool,
    ui::{
        CHEVRON_UP as UP, Palette, button, card,
        controls::icon_action,
        icon, label,
        list::live_rows,
        select::{SelectAppearance, select_control, select_trigger},
        studio,
        tree::{FOCUS_CLASS, bounded_items},
        workspace::document_shadow,
    },
};

const PANEL: &str = "M4 4h16v16H4V4Zm10 0v16";
const COLLAPSE: &str = "m6 10 6 6 6-6";
const PICTURE: &str = "M4 4h16v16H4V4Zm0 12 5-5 4 4 2-2 5 5M15.5 8.5h.01";
const RESOURCE_FOLDER: &str = "M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v10H3Z M3 10h18";
const FOLDER_INK: u32 = 0xd4a64d;
const ANIMATION: &str = "M4 3h16v18H4z M9 8l7 4-7 4z";
const AUDIO: &str = "M9 18V5l11-2v13 M9 5v4l11-2 M9 18a3 2 0 1 1-3-2h3 M20 16a3 2 0 1 1-3-2h3";

type Items = Memo<Arc<Vec<BrowserItem>>>;

pub(super) fn explorer(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    width: f32,
    height: Memo<f32>,
) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-resources")
        .gap(px(8.0))
        .role(AccessibilityRole::Region)
        .label("资源管理器")
        .child(super::page::browser_heading(state, tab, palette, width))
        .child(address_bar(tab, palette, width, height))
        .child(dynamic(move || match tab.scan.get() {
            Scan::Idle | Scan::Loading => {
                center_message(palette, "正在扫描资源清单…").test_id("rsb-scan-pending")
            }
            Scan::Failed(error) => center_message(palette, error),
            Scan::Ready(ready) => catalog_browser(state, tab, palette, ready, width, height),
        }))
}

pub(super) fn stacked_address(width: f32, height: f32) -> bool {
    width <= 700.0 && height > 570.0
}

fn address_bar(tab: RsbTab, palette: Palette, host_width: f32, height: Memo<f32>) -> View {
    let stacked = move || stacked_address(host_width, height.get());
    let tiny = host_width <= 460.0;
    studio::surface(palette)
        .test_id("rsb-resource-address")
        .h(move || px(if stacked() { 96.0 } else { 56.0 }))
        .flex_shrink_0()
        .px(px(14.0))
        .py(px(8.0))
        .gap(move || px(if stacked() { 6.0 } else { 10.0 }))
        .style_when(move || !stacked(), |s| s.flex_row().items_center())
        .child(
            view()
                .min_w(px(0.0))
                .h(px(34.0))
                .style_when(move || !stacked(), |s| s.flex_1())
                .child(dynamic(move || {
                    let Scan::Ready(ready) = tab.scan.get() else {
                        return view();
                    };
                    breadcrumbs(tab, palette, ready, stacked(), tiny)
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
                                    let root = nsh_core::t!("archive-resources");
                                    nsh_core::t!(
                                        "archive-search-folder",
                                        folder = directory
                                            .map_or(root.as_str(), |folder| folder.name.as_str())
                                    )
                                })
                            })
                        })
                        .test_id("rsb-resource-search")
                },
            )
            .style_when(
                move || !stacked(),
                move |s| {
                    s.w(px(if tiny {
                        112.0
                    } else if host_width > 1100.0 {
                        290.0
                    } else {
                        200.0
                    }))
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
                    icon_action(palette, "后退", LEFT, move || tab.go(false))
                        .w(button_width)
                        .disabled(move || !tab.history.with(|history| history.can_back())),
                )
                .child(
                    icon_action(palette, "前进", RIGHT, move || tab.go(true))
                        .w(button_width)
                        .disabled(move || !tab.history.with(|history| history.can_forward())),
                )
                .child(
                    icon_action(palette, "上一级", UP, move || {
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
                .label("资源路径")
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
                                let name = ready.tree.directories[&path].name.clone();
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

#[derive(Clone, Copy)]
struct SelectedResources {
    current: Memo<Option<MappedResource>>,
    indices: Memo<Arc<Vec<usize>>>,
}

fn catalog_browser(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    ready: Arc<CatalogView>,
    width: f32,
    height: Memo<f32>,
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
    let indices = computed({
        let ready = ready.clone();
        move || {
            Arc::new(
                tab.selection
                    .with(|selection| selection.resource_indices(&ready.tree)),
            )
        }
    });
    let selected = SelectedResources {
        current: computed(move || tab.selected_resource()),
        indices,
    };
    let compact = width <= 920.0;
    let narrow = width <= 700.0;
    let panes = super::page::browser_panes(state, tab.details, width);
    let narrow_list = computed(move || width - panes.left.space() - panes.right.space() < 570.0);
    let editing = signal(false);
    let sheet = DetailSheet {
        open: signal(false),
        enabled: computed(move || compact && height.get() < 716.0),
    };
    let inspector = {
        let ready = ready.clone();
        move || details(state, tab, palette, selected, ready.clone(), compact)
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-catalog-ready")
        .gap(px(8.0))
        .child(resource_toolbar(
            tab,
            palette,
            items,
            ready.clone(),
            width,
            editing,
            sheet,
        ))
        .child(
            panes
                .body(
                    palette,
                    ["rsb-folders-splitter", "rsb-inspector-splitter"],
                    (!narrow).then(|| {
                        panes
                            .left
                            .dock(folder_tree(tab, palette, ready.clone()).flex_1())
                    }),
                    resource_list(tab, palette, ready.clone(), items, narrow_list),
                    when(move || !compact && tab.details.get(), {
                        let inspector = inspector.clone();
                        move || panes.right.dock(inspector().flex_1())
                    }),
                )
                .test_id("rsb-resource-body"),
        )
        .child(when(
            move || compact && tab.details.get() && !sheet.enabled.get(),
            {
                let inspector = inspector.clone();
                move || inspector().h(move || px((height.get() * 0.16).clamp(96.0, 138.0)))
            },
        ))
        .child(when(
            move || sheet.open.get() && sheet.enabled.get(),
            move || {
                crate::ui::dialog::dialog_layer("资源详情", move || sheet.open.set(false)).child(
                    crate::ui::dialog::panel(palette)
                        .p(px(18.0))
                        .test_id("rsb-details-sheet")
                        .w_full()
                        .max_w(px(480.0))
                        .h(percentage(0.8))
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(studio::heading(palette, PANEL, "资源详情"))
                                .child(
                                    studio::icon_action(
                                        palette,
                                        "关闭",
                                        "M5 5l14 14M5 19 19 5",
                                        move || sheet.open.set(false),
                                    )
                                    .test_id("rsb-close-details"),
                                ),
                        )
                        .child(inspector().flex_1()),
                )
            },
        ))
        .child(operations(
            tab,
            palette,
            selected,
            ready.clone(),
            width < 1070.0,
            editing,
        ))
        .child(resource_footer(state, tab, palette, &ready, items))
}

fn resource_footer(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    ready: &Arc<CatalogView>,
    items: Items,
) -> View {
    let counts = computed(move || {
        items.with(|rows| {
            let folders = rows
                .iter()
                .filter(|item| matches!(item.target, BrowserTarget::Folder(_)))
                .count();
            (folders, rows.len() - folders)
        })
    });
    view().rounded(px(14.0))
        .test_id("rsb-status")
        .flex_shrink_0()
        .min_h(px(42.0)).py(px(5.0)).px(px(12.0)).bg(rgb(crate::ui::mix(palette.tool_surface(),palette.accent_text,7)))
        .child(
            view()
                .test_id("rsb-resource-status")
                .flex_row()
                .flex_wrap()
                .justify_between()
                .items_center()
                .child(dynamic(move || {
                    let (folders, files) = counts.get();
                    label(
                        format!("{folders} 个文件夹 · {files} 个资源"),
                        11.0, 400, palette.muted,
                    )
                    .line_height(px(16.0))
                }))
                .child(label(
                    format!(
                        "{} 已映射 · {} 未找到 · {} 个包内文件",
                        ready.catalog.mapped, ready.catalog.missing, ready.file_count,
                    ),
                    11.0, 400, palette.muted,
                ).line_height(px(16.0))),
        )
        .child(dynamic(move || {
            workspace_notice(state, Some(tab)).map(|(text, error)| {
                view()
                    .when(error, |message| message.role(AccessibilityRole::Alert))
                    .child(label(text, 11.0, 400, if error { palette.error } else { palette.muted }))
            })
        }))
        .child(if ready.sources.is_empty() {
            label(
                "未发现资源清单，当前显示包内文件索引。可导入 RESOURCES.RTON、RESOURCES.NEWTON 或 JSON 资源描述。",
                11.0, 400, palette.muted,
            )
            .line_height(px(16.0))
            .into_element()
        } else {
            let summary = format!(
                "已合并 {} 份清单 · {} 个逻辑资源",
                ready.sources.len(), ready.catalog.rows.len() - ready.catalog.unlisted,
            );
            footer_disclosure(palette, ready.clone(), false, move || {
                if tab.data.with(ArchiveSnapshot::dirty) {
                    format!("{summary} · 修改尚未保存").into()
                } else {
                    summary.clone().into()
                }
            }).into_element()
        })
        .child((!ready.warnings.is_empty()).then(|| {
            let summary: SharedString =
                format!("{} 条清单读取提示", ready.warnings.len()).into();
            footer_disclosure(palette, ready.clone(), true, move || summary.clone())
        }))
}

fn footer_disclosure(
    palette: Palette,
    ready: Arc<CatalogView>,
    warnings: bool,
    summary: impl Fn() -> SharedString + Clone + 'static,
) -> View {
    let open = signal(false);
    let ink = if palette.dark { 0xd39a48 } else { 0xb87a20 };
    view()
        .child(
            button("", move || open.update(|value| *value = !*value))
                .label(summary.clone())
                .focusable(true)
                .accessibility_state(move || AccessibilityState {
                    expanded: Some(open.get()),
                    ..Default::default()
                })
                .h(px(16.0))
                .justify_start()
                .gap(px(4.0))
                .child(dynamic(move || {
                    icon(if open.get() { COLLAPSE } else { RIGHT }, ink, 10.0)
                }))
                .child(
                    text(summary)
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .text_color(rgb(ink))
                        .number_of_lines(1),
                ),
        )
        .child(when(
            move || open.get(),
            move || {
                let len = if warnings {
                    ready.warnings.len()
                } else {
                    ready.sources.len()
                };
                let height = px(len.min(3) as f32 * 18.0);
                let ready = ready.clone();
                live_rows(len, 18.0, move |i| {
                    let lines = if warnings {
                        &ready.warnings
                    } else {
                        &ready.sources
                    };
                    view().child(
                        label(lines[i].clone(), 10.0, 400, palette.muted)
                            .line_height(px(18.0))
                            .number_of_lines(1),
                    )
                })
                // live_rows uses a zero flex basis for viewport-filling
                // lists. In this auto-sized footer it needs a fixed basis.
                .h(height)
                .basis(height)
                .flex_grow(0.0)
                .flex_shrink_0()
            },
        ))
}

#[derive(Clone, Copy)]
struct DetailSheet {
    open: Signal<bool>,
    enabled: Memo<bool>,
}

fn resource_toolbar(
    tab: RsbTab,
    palette: Palette,
    items: Items,
    ready: Arc<CatalogView>,
    host_width: f32,
    editing: Signal<bool>,
    sheet: DetailSheet,
) -> View {
    let compact = host_width < 1070.0;
    let filter_open = signal(false);

    let filtered = move || {
        [tab.group, tab.kind, tab.mapping]
            .iter()
            .any(|field| !field.with(String::is_empty))
    };
    let layout = view()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .flex_shrink_0()
        .child(browser::view_switch(
            palette,
            tab.grid,
            ["rsb-view-list", "rsb-view-grid"],
            move || tab.selection.update(BrowserSelection::clear_press),
        ))
        .child((host_width <= 920.0).then(|| {
            view_switch_button(
                palette,
                "详情窗格",
                PANEL,
                move || {
                    if sheet.enabled.get() {
                        sheet.open.get()
                    } else {
                        tab.details.get()
                    }
                },
                move || {
                    if sheet.enabled.get() {
                        sheet.open.set(true)
                    } else {
                        tab.details.update(|show| *show = !*show)
                    }
                },
            )
            .test_id("rsb-toggle-details")
        }));

    let settings =
        studio::surface(palette)
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .py(px(6.0))
            .px(px(9.0))
            .child(compact.then(|| {
                view_switch_button(
                    palette,
                    "筛选",
                    studio::FILTER,
                    move || filter_open.get() || filtered(),
                    move || filter_open.update(|show| *show = !*show),
                )
                .test_id("rsb-toggle-filters")
            }))
            .child((!compact).then(|| {
                label(nsh_core::t!("studio-rsb-filters"), 13.0, 620, palette.ink).pl(px(5.0))
            }))
            .child((!compact).then(|| filters(tab, palette, &ready, false)))
            .child(view().flex_1().min_w(px(0.0)))
            .child(
                SelectionList {
                    items,
                    selection: tab.selection,
                }
                .counter(palette, move || compact),
            )
            .child(layout)
            .child(compact.then(|| {
                view_switch_button(
                    palette,
                    "编辑资源",
                    "M4 20l1-5L16 4l4 4L9 19l-5 1Zm10-14 4 4",
                    move || editing.get(),
                    move || editing.update(|edit| *edit = !*edit),
                )
                .test_id("rsb-toggle-editor-actions")
                .tooltip(crate::ui::tooltip(nsh_core::t!("studio-rsb-edit")))
            }));
    view()
        .test_id("rsb-resource-toolbar")
        .flex_shrink_0()
        .gap(px(5.0))
        .child(settings)
        .child(compact.then(|| {
            when(move || filter_open.get(), {
                let catalog = ready.clone();
                move || {
                    studio::surface(palette)
                        .p(px(9.0))
                        .child(filters(tab, palette, &catalog, true))
                }
            })
        }))
}

fn filters(tab: RsbTab, palette: Palette, ready: &CatalogView, narrow: bool) -> View {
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
    let select_width = if narrow {
        ((untracked(window).width.0 - 68.0) / 3.0).clamp(82.0, 166.0)
    } else {
        172.0
    };
    view()
        .flex_row()
        .flex_shrink_0()
        .min_h(px(34.0))
        .flex_wrap()
        .gap(px(6.0))
        .items_center()
        .child(filter(
            tab,
            palette,
            "资源组",
            tab.group,
            groups,
            select_width,
        ))
        .child(filter(
            tab,
            palette,
            "资源类型",
            tab.kind,
            kinds,
            select_width,
        ))
        .child(filter(
            tab,
            palette,
            "映射状态",
            tab.mapping,
            states,
            select_width,
        ))
        .child(when(
            move || {
                [tab.group, tab.kind, tab.mapping, tab.query]
                    .into_iter()
                    .any(|field| !field.with(String::is_empty))
            },
            move || {
                resource_action(palette, "清除筛选", palette.accent_text, move || {
                    batch(|| {
                        for field in [tab.group, tab.kind, tab.mapping, tab.query] {
                            field.set(String::new());
                        }
                        reset_selection(tab);
                    })
                })
                .px(px(5.0))
                .h(px(30.0))
            },
        ))
}

fn view_switch_button(
    palette: Palette,
    title: &'static str,
    glyph: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    run: impl Fn() + 'static,
) -> View {
    button(title, run)
        .size(|| px(if window().width.0 < 380.0 { 30.0 } else { 36.0 }))
        .rounded(px(12.0))
        .flex_shrink_0()
        .focusable(true)
        .border_1()
        .bg(move || {
            rgba(if selected() {
                palette.accent_soft << 8 | 0xff
            } else {
                0
            })
        })
        .border_color(move || {
            rgba(if selected() {
                palette.border << 8 | 0xff
            } else {
                0
            })
        })
        .hover(move |s| s.bg(rgb(palette.accent_soft)))
        .accessibility_state(move || AccessibilityState {
            pressed: Some(checked_state(selected())),
            ..Default::default()
        })
        .child(dynamic(move || {
            icon(
                glyph,
                if selected() {
                    palette.accent_text
                } else {
                    palette.muted
                },
                16.0,
            )
        }))
}

fn filter(
    tab: RsbTab,
    palette: Palette,
    title: &'static str,
    value: Signal<String>,
    options: Vec<SelectItem>,
    max_w: f32,
) -> SelectElement {
    logical_select(palette, title, value, options.into(), max_w, move || {
        reset_selection(tab)
    })
}

fn logical_select(
    palette: Palette,
    title: &'static str,
    value: Signal<String>,
    options: Prop<Vec<SelectItem>>,
    max_w: f32,
    changed: impl Fn() + 'static,
) -> SelectElement {
    select_with_items(palette, title, value, options, changed).trigger(
        select_trigger(palette, SelectAppearance::Form, move || {
            let active = value.get();
            options.with(|items| {
                items
                    .iter()
                    .find(|item| item.value.as_ref() == active)
                    .map_or_else(|| SharedString::from(title), |item| item.title.clone())
            })
        })
        .h(px(34.0))
        .max_w(px(max_w))
        .flex_shrink_0(),
    )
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
    select_control(palette)
        .accessibility_label(Some(SharedString::from(title)))
        .items(options)
        .value(move || SelectValue::from(value.get()))
        .searchable(true)
        .search_placeholder(Some(SharedString::from("查找选项")))
        .trigger(
            select_trigger(palette, SelectAppearance::Compact, move || {
                let active = value.get();
                options.with(|items| {
                    items
                        .iter()
                        .find(|item| item.value.as_ref() == active)
                        .map_or_else(|| SharedString::from(title), |item| item.title.clone())
                })
            })
            .min_w(px(90.0)),
        )
        .on_change(move |next: &Option<SharedString>| {
            batch(|| {
                value.set(next.as_ref().map_or_else(String::new, ToString::to_string));
                changed();
            });
        })
}

fn resource_action(
    palette: Palette,
    title: impl Into<SharedString>,
    ink: u32,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), run)
        .h(px(36.0))
        .px(|| px(if window().width.0 < 380.0 { 6.0 } else { 11.0 }))
        .rounded(px(13.0))
        .bg(rgb(palette.control))
        .flex_shrink_0()
        .focusable(true)
        .hover(move |s| s.bg(rgb(palette.accent_soft)))
        .disabled_style(|s| s.opacity(0.36))
        .child(label(title, 12.0, 600, ink).number_of_lines(1))
}

fn operations(
    tab: RsbTab,
    palette: Palette,
    selected: SelectedResources,
    ready: Arc<CatalogView>,
    compact: bool,
    editing: Signal<bool>,
) -> View {
    let SelectedResources { current, indices } = selected;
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
            Some(row) => tool_kind(row).map_or_else(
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
    let transfer = view()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .style_when(move || compact && editing.get(), |s| s.hidden())
        .when(compact, |s| s.flex_1())
        .child(
            logical_select(
                palette,
                "打开方式",
                tab.open_as,
                destinations.into(),
                if compact {
                    (untracked(window).width.0 - 207.0).clamp(90.0, 184.0)
                } else {
                    190.0
                },
                || {},
            )
            .disabled(move || !extract()),
        )
        .child(
            resource_action(palette, "打开", palette.ink, move || {
                if let Some(row) = current.get() {
                    tab.open_resource(row)
                }
            })
            .test_id("rsb-open-resource")
            .disabled(move || !extract()),
        )
        .child(
            studio::icon_action(palette, "预览", studio::PREVIEW, move || {
                if let Some(row) = current.get() {
                    tab.preview_row(row)
                }
            })
            .test_id("rsb-preview-selected")
            .disabled(move || !preview()),
        )
        .child(compact.then(|| view().flex_1().min_w(px(0.0))))
        .child(dynamic(move || {
            let ready = ready.clone();
            let indices = indices.get();
            let count = indices.len();
            let cancel = tab.export_cancel.with(Option::is_some);
            let text = if cancel {
                "取消任务".to_string()
            } else {
                format!("导出所选 ({count})")
            };
            let caption = if compact && !cancel {
                format!("导出 {count}")
            } else {
                text.clone()
            };
            studio::action(
                palette,
                caption,
                if cancel {
                    "M6 6l12 12M6 18 18 6"
                } else {
                    crate::ui::workspace::DOWNLOAD
                },
                !cancel,
                move || {
                    if cancel {
                        tab.cancel_export()
                    } else {
                        tab.export_selected(&ready, indices.clone());
                    }
                },
            )
            .label(text)
            .px(px(if compact { 8.0 } else { 14.0 }))
            .test_id(if cancel {
                "rsb-cancel-export"
            } else {
                "rsb-export-selected"
            })
            .disabled(move || !cancel && (tab.busy() || count == 0))
        }));
    let edits = view()
        .flex_row()
        .gap(px(6.0))
        .items_center()
        .flex_wrap()
        .test_id("rsb-definition-actions")
        .style_when(move || compact && !editing.get(), |s| s.hidden())
        .child(
            resource_action(palette, "替换内容", palette.muted, move || {
                tab.open_draft(Mode::Replace)
            })
            .disabled(move || !extract()),
        )
        .child(
            resource_action(palette, "编辑定义", palette.muted, move || {
                tab.open_draft(Mode::Edit)
            })
            .disabled(move || !define()),
        )
        .child(
            resource_action(palette, "新增定义", palette.muted, move || {
                tab.open_draft(Mode::Add)
            })
            .disabled(move || tab.busy()),
        )
        .child(
            resource_action(palette, "删除定义", palette.muted, move || {
                tab.open_draft(Mode::Delete)
            })
            .disabled(move || !define()),
        );
    studio::surface(palette)
        .test_id("rsb-resource-operations")
        .py(px(6.0))
        .px(px(9.0))
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .child(transfer)
        .child(edits)
}

fn folder_tree(tab: RsbTab, palette: Palette, ready: Arc<CatalogView>) -> View {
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
            v.role(AccessibilityRole::Tree).label("资源目录树")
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
        name: folder.name.clone(),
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
            move || tab.selection.update(BrowserSelection::clear_press),
        )
    };
    browser::table_header(
        resource_columns(narrow),
        palette,
        "rsb-resource-table-header",
    )
    .px(px(17.0))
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
        nsh_core::t!("archive-type-group"),
        BrowserSortKey::Type,
    ))
    .child(field(
        nsh_core::t!("archive-file-size"),
        BrowserSortKey::Size,
    ))
    .child(label(nsh_core::t!("archive-mapping"), 11.0, 600, palette.muted).number_of_lines(1))
}

fn resource_list(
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
    };
    choices
        .region(browser::table(palette, "rsb-resource-list"))
        .label("资源列表")
        .child(dynamic(move || {
            if tab.grid.get() {
                choices.grid_header(palette, tab.sort, "rsb-resource-grid-header")
            } else {
                resource_list_header(tab, palette, narrow.get(), choices)
            }
        }))
        .child(when(
            move || items.with(|items| items.is_empty()),
            move || center_message(palette, "当前目录没有符合条件的资源"),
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
    let choices = SelectionList {
        items,
        selection: tab.selection,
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
    let badge = || mapping.map(|state| row_mapping(palette, state, grid));
    let symbol = resource_row_symbol(palette, glyph);
    let row = if grid {
        view()
            .h_full()
            .px(px(8.0))
            .py(px(4.0))
            .gap(px(4.0))
            .justify_center()
            .items_center()
            .child(checkbox.absolute().top(px(9.0)).left(px(9.0)))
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
            .px(px(9.0))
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
    choices.bind(row, index, target, enter)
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

fn row_mapping(palette: Palette, state: MappingState, grid: bool) -> View {
    let (tint, ink) = match state.class() {
        "mapped" => (rgb(palette.accent_soft), palette.accent_text),
        "warning" => (rgba(0xde9a3721), 0xb87a20),
        _ => (rgb(palette.control), palette.muted),
    };
    view()
        .px(px(if grid { 4.0 } else { 5.0 }))
        .py(px(if grid { 2.0 } else { 3.0 }))
        .rounded(px(4.0))
        .max_w(relative(1.0))
        .bg(tint)
        .child(label(state.label(), if grid { 8.0 } else { 10.0 }, 400, ink).number_of_lines(1))
}

fn checked_state(selected: bool) -> nsh_core::Checked {
    if selected {
        nsh_core::Checked::True
    } else {
        nsh_core::Checked::False
    }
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
        .h(px(90.0))
        .mt(px(-4.0))
        .mb(px(14.0))
        .flex_shrink_0()
        .rounded(px(7.0))
        .bg(rgb(palette.control))
        .items_center()
        .justify_center()
        .child(crate::ui::icon_with_stroke(glyph, ink, 43.0, 1.6))
}

fn detail_heading(
    palette: Palette,
    name: impl Into<SharedString>,
    mapping: Option<MappingState>,
    explanation: impl Into<SharedString>,
) -> View {
    let (background, ink) = match mapping.map(MappingState::class) {
        Some("mapped") => (rgb(palette.accent_soft), palette.accent_text),
        Some("warning") => (rgba(0xde9a3721), 0xb87a20),
        _ => (rgb(palette.control), palette.muted),
    };
    view()
        .child(
            view()
                .items_start()
                .gap(px(9.0))
                .child(label(name, 12.0, 700, palette.ink).line_height(px(15.0)))
                .child(
                    label(
                        mapping.map_or("文件夹", MappingState::label),
                        10.0,
                        400,
                        ink,
                    )
                    .line_height(px(14.0))
                    .px(px(5.0))
                    .py(px(3.0))
                    .rounded(px(4.0))
                    .bg(background)
                    .number_of_lines(1),
                ),
        )
        .child(
            label(explanation, 11.0, 400, palette.muted)
                .line_height(px(18.7))
                .my(px(12.0)),
        )
}

fn detail_facts(palette: Palette, facts: impl IntoIterator<Item = (&'static str, String)>) -> View {
    view()
        .gap(px(5.0))
        .children(facts.into_iter().map(|(key, value)| {
            let empty = value.is_empty();
            view()
                .pt(px(8.0))
                .gap(px(5.0))
                .child(label(key, 12.0, 460, palette.muted).line_height(px(16.0)))
                .child(
                    label(value, 13.0, 560, palette.ink)
                        .line_height(px(18.0))
                        .when(empty, |text| text.h(px(0.0))),
                )
        }))
}

fn detail_action(palette: Palette, name: &'static str, run: impl Fn() + 'static) -> View {
    button(name, run)
        .h(px(36.0))
        .px(px(12.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(rgba(0))
        .focusable(true)
        .hover(move |style| {
            style
                .bg(rgb(palette.accent_soft))
                .border_color(rgba((palette.accent << 8) | 0x47))
        })
        .focus_visible(move |style| style.border_color(rgb(palette.accent)))
        .disabled_style(|style| style.opacity(0.35))
        .child(label(name, 11.0, 720, palette.muted).number_of_lines(1))
}

fn mapping_summary(tab: RsbTab, ready: &Arc<CatalogView>, p: Palette, compact: bool) -> View {
    let catalog = &ready.catalog;
    let total = catalog.rows.len() as u64;
    let rows = [
        ("mapped", nsh_core::t!("studio-rsb-mapped"), catalog.mapped),
        (
            "unlisted",
            nsh_core::t!("studio-rsb-unlisted"),
            catalog.unlisted,
        ),
        (
            "missing",
            nsh_core::t!("studio-rsb-missing"),
            catalog.missing,
        ),
        (
            "ambiguous",
            nsh_core::t!("studio-rsb-ambiguous"),
            catalog.ambiguous,
        ),
        (
            "program",
            nsh_core::t!("studio-rsb-program"),
            catalog.program,
        ),
    ];
    view()
        .gap(px(8.0))
        .test_id("rsb-mapping-summary")
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(studio::heading(
                    p,
                    studio::STATS,
                    nsh_core::t!("studio-rsb-mapping"),
                ))
                .child(studio::badge(p, total.to_string())),
        )
        .children(
            rows.into_iter()
                .filter(|(_, _, count)| !compact || *count > 0)
                .map(|(key, title, count)| {
                    let root = ready.clone();
                    button(title.clone(), move || {
                        batch(|| {
                            tab.navigate(String::new(), &root);
                            tab.kind.set(String::new());
                            tab.group.set(String::new());
                            tab.mapping.update(|v| {
                                *v = if v == key {
                                    String::new()
                                } else {
                                    key.to_string()
                                }
                            });
                        });
                    })
                    .test_id(&format!("rsb-map-{key}"))
                    .flex_col()
                    .items_stretch()
                    .focusable(true)
                    .disabled(count == 0)
                    .disabled_style(|s| s.opacity(0.55))
                    .accessibility_state(move || AccessibilityState {
                        pressed: Some(checked_state(tab.mapping.with(|value| value == key))),
                        ..Default::default()
                    })
                    .p(px(8.0))
                    .gap(px(0.0))
                    .rounded(px(12.0))
                    .bg(move || {
                        if tab.mapping.with(|value| value == key) {
                            rgb(p.accent_soft)
                        } else {
                            rgba(0)
                        }
                    })
                    .hover(move |s| s.bg(rgb(p.control)))
                    .child(studio::fact(p, title, count.to_string()).py(px(4.0)))
                    .child(studio::meter(
                        p,
                        count as u64,
                        total,
                        if matches!(key, "missing" | "ambiguous") {
                            p.warning
                        } else {
                            p.accent
                        },
                    ))
                }),
        )
        .child((!compact).then(|| {
            label(
                "双击文件夹进入，双击资源打开工具或预览图片。按住 Ctrl / ⌘ 多选，Shift 连选。",
                12.0,
                450,
                p.muted,
            )
            .line_height(px(20.0))
        }))
}

fn selection_summary(
    palette: Palette,
    ready: &CatalogView,
    selection: &BrowserSelection,
    indices: &[usize],
) -> View {
    let paths = selection.targets.iter().map(|target| match target {
        BrowserTarget::Folder(path) => (ready.tree.directories[path].name.clone(), true),
        BrowserTarget::Resource(index) => {
            let entry = &ready.catalog.rows[*index].entry;
            let name = if entry.path.is_empty() {
                &entry.id
            } else {
                &entry.path
            };
            (name.clone(), false)
        }
    });
    let size = indices.iter().try_fold(0_u64, |bytes, &index| {
        bytes.checked_add(ready.catalog.rows[index].size?)
    });
    browser::selection_summary(palette, selection.targets.len(), indices.len(), size, paths)
}

fn details(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    selected: SelectedResources,
    ready: Arc<CatalogView>,
    compact: bool,
) -> View {
    studio::surface(palette)
        .overflow_hidden()
        .flex_shrink_0()
        .role(AccessibilityRole::Region)
        .label("资源详情")
        .test_id("rsb-resource-details")
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .p(px(if compact { 12.0 } else { 18.0 }))
                    .child(dynamic(move || {
                        if let Some(summary) = tab.selection.with(|selection| {
                            (selection.targets.len() > 1).then(|| {
                                selection_summary(
                                    palette,
                                    &ready,
                                    selection,
                                    &selected.indices.get(),
                                )
                            })
                        }) {
                            return summary;
                        }
                        let Some(row) = selected.current.get() else {
                            if let Some(BrowserTarget::Folder(path)) =
                                tab.selection.with(|selection| selection.only().cloned())
                                && let Some(folder) = ready.tree.directories.get(&path)
                            {
                                let location = ready.clone();
                                let mut facts =
                                    vec![("包含资源（含子目录）", folder.resources.to_string())];
                                if let Some(size) = folder.size {
                                    facts.push(("包含大小", format_bytes(size)));
                                }
                                facts.push(("直接子目录", folder.children.len().to_string()));
                                return view()
                                    .child((!compact).then(|| {
                                        detail_symbol(palette, (RESOURCE_FOLDER, FOLDER_INK))
                                    }))
                                    .child(detail_heading(
                                        palette,
                                        folder.name.clone(),
                                        None,
                                        "按清单中的逻辑路径组织，资源仍保存在各自的 RSG 中。",
                                    ))
                                    .child(detail_facts(palette, facts))
                                    .child(view().items_start().mt(px(18.0)).child(
                                        detail_action(palette, "打开文件夹", move || {
                                            tab.navigate(path.clone(), &location)
                                        }),
                                    ));
                            }
                            return mapping_summary(tab, &ready, palette, compact);
                        };
                        let symbol = (!compact)
                            .then(|| detail_symbol(palette, resource_glyph(palette, &row)));
                        let entry = row.entry;
                        let mut facts = vec![
                            ("逻辑路径", entry.path),
                            ("类型", entry.kind),
                            ("资源组", entry.group),
                            ("子组 / RSG", entry.subgroup),
                        ];
                        facts.extend(
                            [("分辨率", entry.resolution), ("语言", entry.language)]
                                .into_iter()
                                .filter(|(_, value)| !value.is_empty()),
                        );
                        if entry.atlas {
                            facts.push(("图集", "是".into()));
                        }
                        if !entry.parent.is_empty() {
                            facts.push(("父图集 ID", entry.parent));
                        }
                        if let Some(region) = entry.region {
                            facts.push((
                                "图集裁剪区域",
                                format!(
                                    "x={}, y={}\n{} × {}",
                                    region.x, region.y, region.width, region.height
                                ),
                            ));
                        }
                        if let Some(size) = row.size {
                            facts.push(("文件大小", format_bytes(size)));
                        }
                        facts.push(("清单来源", entry.source));
                        view()
                            .child(symbol)
                            .child(detail_heading(
                                palette,
                                if entry.id.is_empty() {
                                    "包内文件".into()
                                } else {
                                    entry.id
                                },
                                Some(row.state),
                                row.explanation,
                            ))
                            .child(detail_facts(palette, facts))
                            .children(row.locations.into_iter().map(|location| {
                                view()
                                    .items_start()
                                    .gap(px(9.0))
                                    .mt(px(16.0))
                                    .pt(px(12.0))
                                    .border_t_1()
                                    .border_color(rgb(palette.border))
                                    .child(
                                        label(
                                            location.packet_name.clone(),
                                            10.0,
                                            400,
                                            palette.muted,
                                        )
                                        .line_height(px(14.0)),
                                    )
                                    .child(
                                        label(location.path.clone(), 12.0, 480, palette.ink)
                                            .font_family("monospace")
                                            .line_height(px(14.0)),
                                    )
                                    .child(
                                        detail_action(palette, "定位包内文件", move || {
                                            state.locate_resource(tab, location.clone())
                                        })
                                        .test_id("rsb-locate-file")
                                        .disabled(move || tab.busy()),
                                    )
                            }))
                    })),
            ),
        )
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

#[derive(Clone, Copy)]
struct EditorTypography {
    field: f32,
    heading: f32,
    prose: f32,
    check_height: f32,
    check_size: f32,
    check_left: f32,
    check_right: f32,
}

fn editor_typography() -> EditorTypography {
    const NATIVE: EditorTypography = EditorTypography {
        field: 17.0,
        heading: 18.0,
        prose: 22.0,
        check_height: 19.0,
        check_size: 13.0,
        check_left: 4.0,
        check_right: 3.0,
    };
    #[cfg(target_arch = "wasm32")]
    {
        thread_local! {
            static METRICS: std::cell::OnceCell<EditorTypography> = const { std::cell::OnceCell::new() };
        }
        METRICS.with(|cache| {
            if let Some(measured) = cache.get() {
                return *measured;
            }
            if let Some(measured) = measure_editor_typography() {
                let _ = cache.set(measured);
                return measured;
            }
            NATIVE
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    NATIVE
}

#[cfg(target_arch = "wasm32")]
fn measure_editor_typography() -> Option<EditorTypography> {
    use wasm_bindgen::JsCast;
    use web_sys::HtmlElement;

    // The old editor used the browser's normal line boxes and native checkbox.
    // Those metrics are not part of NSH's Rust text shaping, and in particular
    // CJK fallback leading differs across hosts. Sample the old font stack once
    // without depending on the user agent or putting browser controls in the UI.
    const FONT: &str = "\"Roboto Flex\", -apple-system, BlinkMacSystemFont, \"Segoe UI\", Roboto, \"Helvetica Neue\", \"PingFang SC\", \"Hiragino Sans GB\", \"Microsoft YaHei\", \"Noto Sans\", \"Liberation Sans\", Arial, sans-serif";
    const OFFSCREEN: &str = "position:fixed;top:0;left:0;visibility:hidden;pointer-events:none;width:max-content;white-space:nowrap";

    let document = web_sys::window()?.document()?;
    let probe = document
        .create_element("span")
        .ok()?
        .dyn_into::<HtmlElement>()
        .ok()?;
    probe.set_attribute("aria-hidden", "true").ok()?;
    probe.set_attribute("style", OFFSCREEN).ok()?;
    document.body()?.append_child(&probe).ok()?;
    let measured = (|| {
        let natural_line = |sample: &str, size: u8, weight: u16| {
            probe
                .set_attribute(
                    "style",
                    &format!("{OFFSCREEN};display:block;font:{weight} {size}px/normal {FONT}"),
                )
                .ok()?;
            probe.set_text_content(Some(sample));
            let height = probe.offset_height() as f32;
            (height > 0.0).then_some(height)
        };
        let field = natural_line("资源 ID", 12, 400)?;
        let heading = natural_line("编辑资源定义", 13, 700)?;
        let prose = natural_line("写入清单来源", 16, 400)?;

        // A flex line includes the checkbox's UA margins, just like the
        // original wrapping label. Reuse its intrinsic spacing with NSH.
        probe.set_text_content(None);
        probe
            .set_attribute(
                "style",
                &format!("{OFFSCREEN};display:flex;align-items:center;font:400 12px/normal {FONT}"),
            )
            .ok()?;
        let checkbox = document
            .create_element("input")
            .ok()?
            .dyn_into::<HtmlElement>()
            .ok()?;
        checkbox.set_attribute("type", "checkbox").ok()?;
        checkbox.set_attribute("style", "font:inherit").ok()?;
        probe.append_child(&checkbox).ok()?;
        let check_size = checkbox.offset_width() as f32;
        let check_height = probe.offset_height() as f32;
        let check_left = checkbox.offset_left() as f32;
        let check_right = probe.offset_width() as f32 - check_left - check_size;
        (check_height > 0.0 && check_size > 0.0 && check_left >= 0.0 && check_right >= 0.0)
            .then_some(EditorTypography {
                field,
                heading,
                prose,
                check_height,
                check_size,
                check_left,
                check_right,
            })
    })();
    probe.remove();
    measured
}

pub(super) fn editor(tab: RsbTab, palette: Palette, mode: Mode) -> Dialog {
    let typography = editor_typography();
    let defining = matches!(mode, Mode::Edit | Mode::Add);
    let replacing = matches!(mode, Mode::Replace | Mode::Add);
    let context = computed(move || {
        tab.draft.with(|draft| {
            draft.as_ref().map_or_else(String::new, |d| {
                if d.entry.id.is_empty() {
                    d.entry.path.clone()
                } else {
                    d.entry.id.clone()
                }
            })
        })
    });
    let submit = if mode == Mode::Delete {
        "确认删除定义"
    } else {
        "应用修改"
    };
    crate::ui::dialog::workspace_modal()
        .animation(ModalAnimation::None)
        .label(mode.title())
        .close_on_backdrop_press(false)
        .close_on_escape(move || !tab.busy())
        .on_cancel(move || tab.cancel_draft())
        .bg(rgba(0))
        .items_center()
        .justify_center()
        .child(
            view()
                .test_id("rsb-resource-editor-shade")
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None)
                .bg(crate::ui::dialog::scrim()),
        )
        .child(
            card(palette, 28.0)
                .test_id("rsb-resource-editor")
                .w(move || px((window().width.0 - 24.0).clamp(0.0, 700.0)))
                .shadow(document_shadow(palette.dark))
                .overflow_hidden()
                .child(
                    view()
                        .test_id("rsb-resource-editor-header")
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .h(px(62.0))
                        .px(px(18.0))
                        .flex_shrink_0()
                        .border_b_1()
                        .border_color(rgb(palette.border))
                        .child(
                            view()
                                .min_w(px(0.0))
                                .gap(px(3.0))
                                .child(label(mode.title(), 16.0, 650, palette.ink).line_height(px(typography.heading)))
                                .child(when(
                                    move || context.with(|value| !value.is_empty()),
                                    move || {
                                        text(move || SharedString::from(context.get()))
                                            .test_id("rsb-resource-editor-context")
                                            .text_size(px(12.0))
                                            .line_height(px(15.0))
                                            .text_color(rgb(palette.faint))
                                            .number_of_lines(1)
                                            .min_w(px(0.0))
                                    },
                                ))
                                .child(when(move || context.with(String::is_empty), || view().h(px(0.0)))),
                        )
                        .child(
                            editor_button(palette, "关闭资源编辑", "×", false, move || tab.cancel_draft())
                                .test_id("rsb-resource-editor-close")
                                .w(px(30.0))
                                .px(px(0.0))
                                .focus(move |style| {
                                    style.outline(px(2.0)).outline_offset(px(-2.0)).outline_color(rgb(palette.accent))
                                })
                                .disabled(move || tab.busy()),
                        ),
                )
                .child(
                    scroll()
                        .test_id("rsb-resource-editor-body")
                        .w_full()
                        .min_h(px(0.0))
                        // 32px viewport inset + 62px header + 60px footer + 2px border.
                        .max_h(move || px((window().height.0 - 156.0).max(0.0)))
                        .child(
                        view().w_full().gap(px(14.0)).p(px(18.0))
                            .child(defining.then(|| definition_fields(tab, palette, typography)))
                            .child(defining.then(|| editor_copy(palette,
                                "路径和分组只修改清单，不移动包内文件；未匹配的定义会显示“未找到”。重命名图集会同步子图的父图集 ID，但不会改写 PAM、关卡或脚本中的其他引用。",
                            )))
                            .child(defining.then(|| editor_source(tab, palette, typography.prose)))
                            .child(replacing.then(|| {
                                button("选择资源内容文件", move || tab.choose_replacement())
                                    .test_id("rsb-pick-replacement")
                                    .h(px(36.0))
                                    .rounded_full()
                                    .focusable(true)
                                    .hover(move |style| style.bg(rgb(palette.control)))
                                    .disabled(move || tab.busy())
                                    .child(label("选择内容文件", 11.0, 550, palette.muted).line_height(px(15.0)))
                            }))
                            .child(dynamic(move || tab.replacement.with(|file| file.as_ref().filter(|_| replacing).map(|file| {
                                label(format!("已选择：{}（{} 字节）", file.name, file.data.len()), 16.0, 400, palette.ink)
                                    .line_height(px(typography.prose)).my(px(16.0))
                            }))))
                            .child(replacing.then(|| editor_copy(palette, if mode == Mode::Replace {
                                "普通资源按原始字节替换。PTX / 图集子图请选择同尺寸图片，将按原纹理格式重新编码；有损格式可能影响整个图集画质。修改尚未写入原文件。"
                            } else {
                                "可选：同时添加普通文件，需要已存在的 RSG 子组和带扩展名的路径。子图只新增定义，再单独替换图片；新增 PTX 请使用文件浏览视图。"
                            })))
                            .child((mode == Mode::Delete).then(|| {
                                text(move || SharedString::from(format!("确定删除 {} 的资源定义吗？", context.get())))
                                    .text_size(px(16.0)).text_color(rgb(palette.ink))
                                    .line_height(px(typography.prose)).my(px(16.0))
                            }))
                            .child((mode == Mode::Delete).then(|| editor_copy(palette,
                                "仅从包内清单删除定义，保留实际文件。仍被子图引用的图集不能删除。PAM、关卡和脚本中的引用不会自动改写。",
                            )))
                            .child(dynamic(move || tab.draft_error.get().map(|error| {
                                label(error, 12.0, 580, palette.error).role(AccessibilityRole::Alert)
                            })))
                            .child(dynamic(move || tab.operation.get().map(|title| {
                                label(title, 11.0, 530, palette.muted).accessibility_live_region(|| LiveRegion::Polite)
                            }))),
                    ),
                )
                .child(
                    view()
                        .test_id("rsb-resource-editor-footer")
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .h(px(60.0))
                        .px(px(18.0))
                        .flex_shrink_0()
                        .border_t_1()
                        .border_color(rgb(palette.border))
                        .child(
                            editor_button(palette, "取消", "取消", false, move || tab.cancel_draft())
                                .test_id("rsb-resource-editor-cancel")
                                .min_w(px(76.0))
                                .disabled(move || tab.busy()),
                        )
                        .child(
                            editor_button(palette, submit, submit, true, move || tab.apply_draft())
                                .test_id("rsb-resource-editor-apply")
                                .min_w(px(if mode == Mode::Delete { 106.0 } else { 82.0 }))
                                .disabled(move || tab.busy()),
                        ),
                ),
        )
}

fn editor_button(
    palette: Palette,
    name: &'static str,
    caption: &'static str,
    primary: bool,
    run: impl Fn() + 'static,
) -> View {
    button(name, run)
        .h(px(40.0))
        .px(px(14.0))
        .rounded_full()
        .border_1()
        .border_color(rgb(if primary {
            palette.accent
        } else {
            palette.border
        }))
        .bg(rgb(if primary {
            palette.accent
        } else {
            palette.control
        }))
        .focusable(true)
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(-2.0))
                .outline_color(rgb(palette.accent))
        })
        .disabled_style(|style| style.opacity(0.45))
        .child(
            label(
                caption,
                12.0,
                600,
                if primary {
                    Palette::ON_ACCENT
                } else {
                    palette.ink
                },
            )
            .number_of_lines(1),
        )
}

fn editor_copy(palette: Palette, caption: &'static str) -> nsh_core::element::Text {
    label(caption, 12.0, 470, palette.muted)
        .line_height(px(16.5))
        .test_id("rsb-resource-editor-copy")
}

fn editor_source(tab: RsbTab, palette: Palette, line_height: f32) -> View {
    let open = signal(false);
    view()
        .child(
            button("写入清单来源", move || {
                open.update(|expanded| *expanded = !*expanded)
            })
            .test_id("rsb-resource-editor-source")
            .focusable(true)
            .accessibility_state(move || AccessibilityState {
                expanded: Some(open.get()),
                ..Default::default()
            })
            .h(px(line_height))
            .justify_start()
            .gap(px(4.0))
            .child(dynamic(move || {
                label(if open.get() { "▼" } else { "▶" }, 12.0, 400, palette.ink)
            }))
            .child(label("写入清单来源", 16.0, 400, palette.ink).line_height(px(line_height))),
        )
        .child(when(
            move || open.get(),
            move || {
                text(move || {
                    tab.draft.with(|draft| {
                        draft.as_ref().map_or_else(SharedString::default, |draft| {
                            SharedString::from(draft.entry.source.clone())
                        })
                    })
                })
                .test_id("rsb-resource-editor-source-path")
                .font_family("monospace")
                .text_color(rgb(palette.ink))
                .text_size(px(11.0))
                .line_height(px(15.0))
                .my(px(11.0))
            },
        ))
}

type Field = (
    &'static str,
    fn(&ResourceEntry) -> &String,
    fn(&mut ResourceEntry) -> &mut String,
);

fn definition_fields(tab: RsbTab, palette: Palette, typography: EditorTypography) -> View {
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
    let has_parent = move || {
        tab.draft
            .with(|draft| draft.as_ref().is_some_and(|d| !d.entry.parent.is_empty()))
    };
    view()
        .test_id("rsb-resource-editor-fields")
        .grid()
        .grid_template_columns(move || {
            SharedString::from(if window().width.0 <= 540.0 {
                "minmax(0, 1fr)"
            } else {
                "repeat(2, minmax(0, 1fr))"
            })
        })
        .gap(px(12.0))
        .children(fields.map(|(title, get, set)| {
            draft_field(
                tab,
                palette,
                title,
                false,
                typography.field,
                move |draft| get(&draft.entry),
                move |draft| set(&mut draft.entry),
            )
        }))
        .child(
            nsh_checkbox()
                .accessibility_label("这是父图集")
                .test_id("rsb-resource-editor-field")
                .checked(atlas)
                .on_change(move |checked: &bool| {
                    tab.draft.update(|draft| {
                        if let Some(draft) = draft {
                            draft.entry.atlas = *checked;
                        }
                    })
                })
                .flex_row()
                .items_center()
                .justify_start()
                .min_h(px(typography.check_height))
                .pl(px(typography.check_left))
                .gap(px(5.0 + typography.check_right))
                .disabled(move || tab.busy())
                .indicator(dynamic(move || {
                    view()
                        .size(px(typography.check_size))
                        .rounded(px(3.0))
                        .border_1()
                        .border_color(rgb(if atlas() {
                            palette.accent
                        } else {
                            palette.faint
                        }))
                        .bg(rgb(if atlas() {
                            palette.accent
                        } else {
                            palette.control
                        }))
                        .items_center()
                        .justify_center()
                        .child(
                            atlas().then(|| label("✓", 10.0, 800, 0xffffff).line_height(px(12.0))),
                        )
                }))
                .child(
                    label("这是父图集", 12.0, 400, palette.ink).line_height(px(typography.field)),
                ),
        )
        .children(
            ["裁剪 X", "裁剪 Y", "裁剪宽度", "裁剪高度"]
                .into_iter()
                .enumerate()
                .map(|(i, title)| {
                    when(has_parent, move || {
                        draft_field(
                            tab,
                            palette,
                            title,
                            true,
                            typography.field,
                            move |d| &d.coordinates[i],
                            move |d| &mut d.coordinates[i],
                        )
                    })
                }),
        )
}

fn draft_field(
    tab: RsbTab,
    palette: Palette,
    title: &'static str,
    numeric: bool,
    line_height: f32,
    get: impl Fn(&ResourceDraft) -> &String + 'static,
    set: impl Fn(&mut ResourceDraft) -> &mut String + 'static,
) -> View {
    view()
        .min_w(px(0.0))
        .test_id("rsb-resource-editor-field")
        .gap(px(5.0))
        .child(label(title, 12.0, 400, palette.ink).line_height(px(line_height)))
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
                .h(px(40.0))
                .px(px(9.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(rgb(palette.faint))
                .bg(rgb(palette.card))
                .text_color(rgb(palette.ink))
                .text_size(px(12.0))
                .when(numeric, |field| field.keyboard_type(KeyboardType::Number))
                .disabled(move || tab.busy()),
        )
}

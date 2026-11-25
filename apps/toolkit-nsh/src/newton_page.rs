use newton_manifest::ResourceGroup;
use newton_tool::model::{
    self, GROUP_PAGE_SIZE, ManifestFormat, ManifestSelection, RECORD_PAGE_SIZE,
};
use nsh_base::{
    MenuEvent, PaginationItemKind, PaginationItemState, menu, menu_item, pagination as pager,
    tooltip,
};
use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    file_io::{Tone, with_drop},
    newton_inspector,
    newton_workspace::{Tab, Workspace},
    ui::workspace::{self as ui, CODE, DOWNLOAD, FILE, FOLDER, SHIELD},
    ui::{
        Palette, button, card, dialog::dialog_layer, form::input_field, icon, label,
        list::live_rows,
    },
};

pub(super) const GROUP: &str = "M3 8 12 3l9 5-9 5-9-5Zm0 4 9 5 9-5M3 16l9 5 9-5";
const COMPOSITE: &str = "M10 3h4v4h-4zM12 7v6m-7 3v-3h14v3M3 16h4v4H3zm14 0h4v4h-4z";
const SLOTS: &str = "M4 4h16v16H4V4Zm8 0v16M4 12h16";
const PLUS: &str = "M12 5v14M5 12h14";
const PREVIOUS: &str = "m15 6-6 6 6 6";
const NEXT: &str = "m9 6 6 6-6 6";
const SEARCH: &str = "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0Zm-2 4 6 6";
pub(super) const WARNING: &str = "M12 4 3 20h18L12 4Zm0 6v4m0 3h.01";
pub(super) const TRASH: &str = "M4 6h16m-13 0 1 14h8l1-14m-8 0V3h6v3";

pub(super) fn page(state: Workspace, palette: Palette, width: f32) -> View {
    let compact = width <= 540.0;
    effect(move || {
        if !state.drawer.open.get() {
            state.export_menu.set(false);
        }
    });
    let frame = ui::drawer_frame(width, 10.0, state.drawer)
        .pt(px(4.0))
        .capture_keys(KeyCapture::keys(
            ["ctrl+s", "cmd+s", "ctrl+o", "cmd+o"]
                .into_iter()
                .filter_map(|binding| Keystroke::parse_with(binding, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if state.discard.get_untracked().is_some()
                || !(event.modifiers.cmd || event.modifiers.ctrl)
                || event.modifiers.alt
            {
                return;
            }
            match event.key.as_str() {
                "o" | "O" => state.choose(),
                "s" | "S" => {
                    if let Some(tab) = state.active.get_untracked() {
                        state.export(tab, ManifestFormat::Newton);
                    }
                }
                _ => {}
            }
        })
        .child(tabs(state, palette, compact))
        .child(
            ui::workspace_card(palette, state.io, "拖放 NEWTON / JSON / YAML / TOML 以打开")
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => document(state, tab, palette, width),
                    None => empty(state, palette),
                }))
                .child(status(state, palette, compact)),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .left(px(if width > 720.0 { -12.0 } else { 0.0 }))
                .pointer_events(PointerEvents::None)
                .child(
                    state
                        .drawer
                        .overlay(palette, width, move || toolbar(state, palette)),
                ),
        )
        .child(dynamic(move || {
            state.discard.get().map(|tab| discard(state, tab, palette))
        }));
    with_drop(frame, "newton-workspace", state.io, move |files| {
        state.drop_files(files)
    })
}

fn status(state: Workspace, palette: Palette, compact: bool) -> View {
    view()
        .absolute()
        .left(px(10.0))
        .right(px(10.0))
        .bottom(px(9.0))
        .items_end()
        .pointer_events(PointerEvents::None)
        .z_index(5)
        .child(dynamic(move || {
            state.io.status.get().map(|(message, tone)| {
                let (color, role) = match tone {
                    Tone::Normal => (palette.muted, AccessibilityRole::Summary),
                    Tone::Warning => (palette.warning, AccessibilityRole::Summary),
                    Tone::Error => (palette.error, AccessibilityRole::Alert),
                };
                card(palette, 10.0)
                    .when(compact, |v| v.w_full())
                    .max_w(px(520.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .child(
                        label(message, 10.0, 565, color)
                            .number_of_lines(2)
                            .role(role)
                            .test_id("newton-status"),
                    )
            })
        }))
}

fn toolbar(state: Workspace, palette: Palette) -> View {
    let inactive = move || state.io.busy.get() || state.active.get().is_none();
    let export_width = signal(250.0_f32);
    view()
        .gap(px(7.0))
        .child(ui::panel_heading(
            palette,
            "RESOURCE MANIFEST",
            "NEWTON Manifest",
            FILE,
        ))
        .child(
            ui::action(palette, "打开清单", Some(FOLDER), true, move || {
                state.choose()
            })
            .disabled(move || state.io.busy.get()),
        )
        .child(
            ui::action(palette, "新建清单", Some(PLUS), false, move || {
                state.blank()
            })
            .disabled(move || state.io.busy.get()),
        )
        .child(divider(palette))
        .child(
            ui::action(
                palette,
                "添加复合资源组",
                Some(COMPOSITE),
                false,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.add_group(tab, true);
                    }
                },
            )
            .disabled(inactive),
        )
        .child(
            ui::action(
                palette,
                "添加简单资源组",
                Some(GROUP),
                false,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.add_group(tab, false);
                    }
                },
            )
            .disabled(inactive),
        )
        .child(divider(palette))
        .child(
            ui::action(palette, "重新校验", Some(SHIELD), false, move || {
                if let Some(tab) = state.active.get_untracked() {
                    state.validate(tab);
                }
            })
            .disabled(inactive)
            .test_id("newton-validate"),
        )
        .child(
            menu()
                .open(move || Some(state.export_menu.get()))
                .on_open_change(move |event: &MenuEvent| {
                    if let MenuEvent::OpenChange(open, _) = *event {
                        state.export_menu.set(open);
                    }
                })
                .trigger(
                    ui::action(palette, "导出清单", Some(DOWNLOAD), true, || {})
                        .disabled(inactive)
                        .test_id("newton-export")
                        .on_layout(move |bounds: &Bounds<Points>| {
                            if bounds.size.width.0 > 0.0 {
                                export_width.set(bounds.size.width.0);
                            }
                        }),
                )
                .offset(px(7.0))
                .popup_class(move || {
                    Some(SharedString::from(format!("w-[{}px]", export_width.get())))
                })
                .popup_style(move |style| {
                    style
                        .p(px(5.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                })
                .child(
                    view()
                        .gap(px(3.0))
                        .role(AccessibilityRole::Group)
                        .label("导出格式")
                        .test_id("newton-export-menu")
                        .children(
                            ManifestFormat::ALL.map(|format| export_item(state, palette, format)),
                        ),
                ),
        )
}

fn export_item(state: Workspace, palette: Palette, format: ManifestFormat) -> impl IntoElement {
    menu_item()
        .accessibility_label(format.label())
        .accessibility_description(format.description())
        .on_select(move || {
            if let Some(tab) = state.active.get_untracked() {
                state.export(tab, format);
            }
        })
        .flex_row()
        .items_center()
        .cursor(Cursor::Pointer)
        .active(|style| style.opacity(0.75))
        .h(px(41.0))
        .px(px(6.0))
        .gap(px(8.0))
        .justify_start()
        .rounded(px(8.0))
        .hover(move |style| style.bg(rgb(palette.control)))
        .focus(move |style| style.bg(rgb(palette.control)))
        .child(ui::badge(
            palette,
            if format == ManifestFormat::Newton {
                FILE
            } else {
                CODE
            },
            28.0,
        ))
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(label(format.label(), 11.0, 700, palette.ink))
                .child(label(format.description(), 10.0, 530, palette.muted).number_of_lines(1)),
        )
}

fn divider(palette: Palette) -> View {
    view()
        .h(px(1.0))
        .w_full()
        .bg(rgb(palette.border))
        .my(px(2.0))
}

fn tabs(state: Workspace, palette: Palette, compact: bool) -> View {
    ui::tab_row(palette).child(
        scroll().horizontal().h_full().w_full().child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .child(each(
                    state.tabs,
                    |tab| tab.id,
                    move |entry, _| {
                        let tab = entry.get_untracked();
                        let name = tab.name.with(|name| name.to_string());
                        dynamic(move || {
                            ui::file_tab(
                                palette,
                                name.clone(),
                                state.active.get() == Some(tab),
                                tab.modified(),
                                move || state.activate(tab),
                                move || state.close_request(tab),
                            )
                            .w(px(if compact { 150.0 } else { 260.0 }))
                        })
                    },
                ))
                .child(
                    ui::add_tab(palette, move || state.choose())
                        .test_id("newton-open-tab")
                        .disabled(move || state.io.busy.get()),
                ),
        ),
    )
}

fn empty(state: Workspace, palette: Palette) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .justify_center()
        .items_center()
        .p(px(13.0))
        .child(
            scroll().max_h(percentage(1.0)).w_full().child(
                view()
                    .w_full()
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .p(px(12.0))
                    .child(ui::badge(palette, FILE, 67.0))
                    .child(ui::kicker(palette, "RESOURCE MANIFEST"))
                    .child(label("打开 NEWTON 资源清单", 22.0, 730, palette.ink).text_center())
                    .child(
                        label(
                            "支持 NEWTON、JSON、YAML 与 TOML；每个清单独立保存在一个标签页中。",
                            12.0,
                            525,
                            palette.muted,
                        )
                        .max_w(px(520.0))
                        .text_center(),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .justify_center()
                            .gap(px(7.0))
                            .child(
                                ui::action(
                                    palette,
                                    "选择清单",
                                    Some(FOLDER),
                                    true,
                                    move || state.choose(),
                                )
                                .test_id("newton-open")
                                .disabled(move || state.io.busy.get()),
                            )
                            .child(
                                ui::action(palette, "新建清单", Some(PLUS), false, move || {
                                    state.blank()
                                })
                                .test_id("newton-new")
                                .disabled(move || state.io.busy.get()),
                            ),
                    )
                    .child(
                        label(
                            "也可以直接拖入文本清单，或从 RSB Archive 中打开 NEWTON",
                            10.0,
                            530,
                            palette.faint,
                        )
                        .text_center(),
                    ),
            ),
        )
}

fn document(state: Workspace, tab: Tab, palette: Palette, width: f32) -> View {
    let wide = width > 1006.0;
    let compact = width <= 540.0;
    let contents = view()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .p(px(if width <= 720.0 { 8.0 } else { 12.0 }))
        .gap(px(9.0))
        .when(wide, |panel| panel.flex_1())
        .child((!compact).then(|| dynamic(move || metrics(tab, palette, width <= 720.0))))
        .child(if wide {
            view()
                .flex_row()
                .gap(px(10.0))
                .flex_1()
                .min_h(px(0.0))
                .child(
                    group_panel(state, tab, palette, false)
                        .w(px((width * 0.20).clamp(192.0, 300.0)))
                        .flex_shrink_0(),
                )
                .child(record_panel(state, tab, palette, false).flex_1())
                .child(
                    newton_inspector::panel(state, tab, palette, false)
                        .w(px((width * 0.268).clamp(255.0, 390.0)))
                        .flex_shrink_0(),
                )
        } else {
            view()
                .gap(px(8.0))
                .min_w(px(0.0))
                .child(
                    view()
                        .flex_row()
                        .gap(px(7.0))
                        .h(px(420.0))
                        .flex_shrink_0()
                        .child(
                            group_panel(state, tab, palette, compact)
                                .w(px(if compact {
                                    (width * 0.33).max(104.0)
                                } else {
                                    180.0
                                }))
                                .flex_shrink_0(),
                        )
                        .child(record_panel(state, tab, palette, compact).flex_1()),
                )
                .child(newton_inspector::panel(state, tab, palette, true).min_h(px(300.0)))
                .child(view().h(px(30.0)).flex_shrink_0())
        });
    if wide {
        contents
    } else {
        view()
            .flex_1()
            .min_h(px(0.0))
            .child(scroll().flex_1().min_h(px(0.0)).w_full().child(contents))
    }
}

fn metrics(tab: Tab, palette: Palette, compact: bool) -> View {
    let stats = tab.observe(|doc| {
        let (mut resources, mut subgroups) = (0usize, 0usize);
        for group in &doc.groups {
            match group {
                ResourceGroup::Simple(group) => resources += group.resources.len(),
                ResourceGroup::Composite(group) => subgroups += group.subgroups.len(),
            }
        }
        (doc.slot_count, doc.groups.len(), resources, subgroups)
    });
    let report = tab.validation.get();
    let errors = report.errors().count();
    let warnings = report.warnings().count();
    let stale = tab.validation_stale.get() || tab.invalid.with(|fields| !fields.is_empty());
    let stats = [
        ("槽位", stats.0.to_string(), SLOTS),
        ("资源组", stats.1.to_string(), GROUP),
        ("资源 / 子组", format!("{} / {}", stats.2, stats.3), FILE),
        (
            if stale {
                "校验（待刷新）"
            } else {
                "校验"
            },
            format!("{errors} / {warnings}"),
            if errors > 0 { WARNING } else { SHIELD },
        ),
    ];
    let row =
        |start: usize, end: usize| {
            view()
                .flex_row()
                .gap(px(8.0))
                .children(stats[start..end].iter().map(|(title, value, glyph)| {
                    ui::metric(palette, title, value.clone(), Some(glyph), false)
                        .h(px(if compact { 50.0 } else { 62.0 }))
                }))
        };
    if compact {
        view()
            .gap(px(7.0))
            .flex_shrink_0()
            .child(row(0, 2))
            .child(row(2, 4))
    } else {
        row(0, 4).flex_shrink_0()
    }
}

pub(super) fn pane(palette: Palette) -> View {
    card(palette, 19.0)
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .bg(rgb(palette.surface))
}

pub(super) fn pane_heading(
    palette: Palette,
    eyebrow: &'static str,
    title: impl Into<SharedString>,
    badge: impl IntoElement,
) -> View {
    view()
        .flex_row()
        .justify_between()
        .items_center()
        .gap(px(7.0))
        .min_w(px(0.0))
        .h(px(57.0))
        .flex_shrink_0()
        .px(px(10.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(3.0))
                .child(ui::kicker(palette, eyebrow))
                .child(label(title, 14.0, 710, palette.ink).number_of_lines(1)),
        )
        .child(badge)
}

pub(super) fn chip(palette: Palette, title: impl Into<SharedString>, accent: bool) -> View {
    view()
        .flex_shrink_0()
        .rounded(px(7.0))
        .px(px(5.0))
        .py(px(4.0))
        .bg(rgb(if accent {
            palette.accent_soft
        } else {
            palette.control
        }))
        .child(
            label(
                title,
                9.0,
                650,
                if accent {
                    palette.accent_text
                } else {
                    palette.muted
                },
            )
            .number_of_lines(1),
        )
}

#[derive(Clone, PartialEq)]
struct Page<Row> {
    rows: Vec<Row>,
    page: usize,
    size: usize,
    total: usize,
    all: usize,
}

impl<Row> Page<Row> {
    fn of(
        visible: Vec<usize>,
        all: usize,
        page: usize,
        size: usize,
        row: impl Fn(usize) -> Row,
    ) -> Self {
        let total = visible.len();
        let page = page.min(total.div_ceil(size).saturating_sub(1));
        let rows = visible
            .into_iter()
            .skip(page * size)
            .take(size)
            .map(row)
            .collect();
        Self {
            rows,
            page,
            size,
            total,
            all,
        }
    }

    fn steps(&self) -> (usize, usize, usize, usize, usize) {
        let first = self.page * self.size;
        (
            self.page,
            self.total.div_ceil(self.size).max(1),
            (first + 1).min(self.total),
            (first + self.size).min(self.total),
            self.total,
        )
    }
}

fn group_panel(state: Workspace, tab: Tab, palette: Palette, compact: bool) -> View {
    let found = computed(move || {
        let query = tab.group_query.get().trim().to_ascii_lowercase();
        let page = tab.group_page.get();
        tab.observe(|doc| {
            let indices = doc
                .groups
                .iter()
                .enumerate()
                .filter(|(_, group)| contains(group.id(), &query))
                .map(|(index, _)| index)
                .collect();
            Page::of(indices, doc.groups.len(), page, GROUP_PAGE_SIZE, |index| {
                let group = &doc.groups[index];
                let (count, composite) = match group {
                    ResourceGroup::Composite(group) => (group.subgroups.len(), true),
                    ResourceGroup::Simple(group) => (group.resources.len(), false),
                };
                (index, group.id().to_owned(), count, composite)
            })
        })
    });
    pane(palette)
        .test_id("newton-groups")
        .child(pane_heading(
            palette,
            "GROUPS",
            "资源组",
            dynamic(move || chip(palette, found.with(|page| page.all.to_string()), false)),
        ))
        .child(view().p(px(7.0)).flex_shrink_0().child(search(
            palette,
            "搜索资源组",
            tab.group_query,
            "newton-group-search",
            move || tab.group_page.set(0),
        )))
        .child(when(
            move || found.with(|page| page.rows.is_empty()),
            move || list_empty(palette, "没有匹配的资源组"),
        ))
        .child(when(
            move || found.with(|page| !page.rows.is_empty()),
            move || {
                live_rows(
                    move || found.with(|page| page.rows.len()),
                    46.0,
                    move |position| {
                        let row = found.with(|page| page.rows.get(position).cloned());
                        let Some((index, name, count, composite)) = row else {
                            return view();
                        };
                        let count =
                            format!("{count} {}", if composite { "个子组" } else { "个资源" });
                        tile(
                            palette,
                            "newton-group-row",
                            name,
                            count,
                            if composite { "C" } else { "S" },
                            "",
                            false,
                            compact,
                            move || tab.select_group(index),
                            move || tab.group.get() == index,
                        )
                    },
                )
            },
        ))
        .child(pagination(
            palette,
            "资源组",
            compact,
            move || found.with(Page::steps),
            move |page| tab.group_page.set(page),
        ))
        .child(
            view()
                .gap(px(4.0))
                .p(px(6.0))
                .flex_shrink_0()
                .when(!compact, |v| v.flex_row())
                .child(
                    ui::action(palette, "复合组", Some(COMPOSITE), false, move || {
                        state.add_group(tab, true)
                    })
                    .when(!compact, |v| v.flex_1())
                    .disabled(move || state.io.busy.get()),
                )
                .child(
                    ui::action(palette, "简单组", Some(GROUP), false, move || {
                        state.add_group(tab, false)
                    })
                    .when(!compact, |v| v.flex_1())
                    .disabled(move || state.io.busy.get()),
                ),
        )
}

fn contains(value: &str, query: &str) -> bool {
    query.is_empty() || value.to_ascii_lowercase().contains(query)
}

#[derive(Clone, PartialEq, Eq)]
struct RecordRow {
    index: usize,
    name: String,
    detail: String,
    kind: &'static str,
    meta: String,
}

fn record_panel(state: Workspace, tab: Tab, palette: Palette, compact: bool) -> View {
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
            Some((index, composite)) => records(state, tab, palette, index, composite, compact),
            None => view()
                .flex_1()
                .min_h(px(0.0))
                .items_center()
                .justify_center()
                .gap(px(7.0))
                .p(px(9.0))
                .child(ui::badge(palette, GROUP, 41.0))
                .child(label("还没有资源组", 14.0, 700, palette.ink).text_center())
                .child(
                    label(
                        "创建复合组以引用子组，或创建简单组以保存资源记录。",
                        11.0,
                        525,
                        palette.muted,
                    )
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
    compact: bool,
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
                        RecordRow {
                            index,
                            name: item.id.clone(),
                            detail: "子组引用".into(),
                            kind: "SG",
                            meta: item
                                .resolution
                                .map_or_else(|| "默认分辨率".into(), |res| format!("{res}p")),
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
                        RecordRow {
                            index,
                            name: item.id.clone(),
                            detail: item.path.clone(),
                            kind: model::resource_type_short(item.resource_type),
                            meta: format!("Slot {}", item.slot),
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
                "MANIFEST",
                title,
                if compact {
                    view().hidden()
                } else {
                    chip(
                        palette,
                        if composite {
                            "复合资源组"
                        } else {
                            "简单资源组"
                        },
                        true,
                    )
                },
            )
        }))
        .child(
            view()
                .gap(px(6.0))
                .p(px(7.0))
                .flex_shrink_0()
                .when(!compact, |v| v.flex_row().items_center())
                .child(
                    search(
                        palette,
                        "搜索 ID、路径或类型",
                        tab.record_query,
                        "newton-record-search",
                        move || tab.record_page.set(0),
                    )
                    .when(!compact, |v| v.flex_1()),
                )
                .child(
                    ui::action(
                        palette,
                        if composite {
                            "添加子组"
                        } else {
                            "添加资源"
                        },
                        Some(PLUS),
                        false,
                        move || state.add_record(tab, group_index),
                    )
                    .disabled(move || state.io.busy.get())
                    .test_id("newton-add-record"),
                ),
        )
        .child(when(
            move || found.with(|page| page.rows.is_empty()),
            move || {
                dynamic(move || {
                    list_empty(
                        palette,
                        if found.with(|page| page.all == 0) {
                            "该资源组还是空的"
                        } else {
                            "没有匹配的记录"
                        },
                    )
                })
            },
        ))
        .child(when(
            move || found.with(|page| !page.rows.is_empty()),
            move || {
                live_rows(
                    move || found.with(|page| page.rows.len()),
                    49.0,
                    move |position| {
                        let Some(row) = found.with(|page| page.rows.get(position).cloned()) else {
                            return view();
                        };
                        let selected = ManifestSelection::Record(row.index);
                        tile(
                            palette,
                            "newton-record-row",
                            row.name,
                            row.detail,
                            row.kind,
                            &row.meta,
                            !composite,
                            compact,
                            move || tab.selection.set(selected),
                            move || tab.selection.get() == selected,
                        )
                    },
                )
            },
        ))
        .child(pagination(
            palette,
            "资源记录",
            compact,
            move || found.with(Page::steps),
            move |page| tab.record_page.set(page),
        ))
}

#[allow(clippy::too_many_arguments)]
fn tile(
    palette: Palette,
    test: &'static str,
    name: String,
    detail: String,
    mark: &'static str,
    meta: &str,
    expose_path: bool,
    compact: bool,
    selected: impl Fn() + 'static,
    is_selected: impl Fn() -> bool + Copy + 'static,
) -> View {
    let mut trigger = button(name.clone(), selected);
    if expose_path && !detail.is_empty() {
        // Keep the path on the existing row's keyboard stop, rather than
        // adding another focus target to the truncated text.
        trigger = trigger.accessibility_description(detail.clone()).tooltip(
            tooltip().child(
                card(palette, 8.0)
                    .max_w(px(360.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .test_id("newton-resource-path-tooltip")
                    .child(label(detail.clone(), 11.0, 550, palette.ink)),
            ),
        );
    }
    view().p(px(2.0)).px(px(6.0)).h_full().w_full().child(
        trigger
            .h_full()
            .test_id(test)
            .focusable(true)
            .min_w(px(0.0))
            .justify_start()
            .gap(px(6.0))
            .px(px(6.0))
            .rounded(px(10.0))
            .bg(move || {
                rgb(if is_selected() {
                    palette.accent_soft
                } else {
                    palette.surface
                })
            })
            .hover(move |style| style.bg(rgb(palette.control_hover)))
            .accessibility_state(move || AccessibilityState {
                selected: is_selected(),
                ..Default::default()
            })
            .child(chip(palette, mark, true))
            .child(
                view()
                    .min_w(px(0.0))
                    .flex_1()
                    .gap(px(2.0))
                    .child(label(name, 11.0, 670, palette.ink).number_of_lines(1))
                    .child(label(detail, 10.0, 525, palette.muted).number_of_lines(1)),
            )
            .child(
                (!compact && !meta.is_empty())
                    .then(|| label(meta.to_owned(), 10.0, 560, palette.muted).flex_shrink_0()),
            )
            .child((!compact).then(|| icon(NEXT, palette.faint, 10.0))),
    )
}

fn pagination(
    palette: Palette,
    scope: &'static str,
    compact: bool,
    status: impl Fn() -> (usize, usize, usize, usize, usize) + Copy + 'static,
    change: impl Fn(usize) + Copy + 'static,
) -> View {
    view()
        .h(px(40.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(4.0))
        .px(px(6.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child((!compact).then(|| {
            dynamic(move || {
                let (_, _, first, last, total) = status();
                label(
                    format!("{first}–{last} / {total}"),
                    10.0,
                    555,
                    palette.muted,
                )
                .number_of_lines(1)
            })
        }))
        .child(
            pager()
                // Keep the same compact previous/current/next shape at
                // both widths; only the separate range summary is desktop.
                .compact(true)
                .page(move || u32::try_from(status().0 + 1).unwrap_or(u32::MAX))
                .total_pages(move || u32::try_from(status().1).unwrap_or(u32::MAX))
                .accessibility_label(scope)
                .previous_accessibility_label(format!("{scope}上一页"))
                .next_accessibility_label(format!("{scope}下一页"))
                .item_class("disabled:opacity-[0.38]")
                .item_style(move |style| {
                    style
                        .w(px(25.0))
                        .h(px(25.0))
                        .rounded(px(7.0))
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
                .gap(px(5.0))
                .items_center()
                .child(dynamic(move || {
                    let (page, total, ..) = status();
                    label(format!("{} / {total}", page + 1), 10.0, 580, palette.muted)
                })),
        )
}

fn list_empty(palette: Palette, message: &'static str) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .p(px(9.0))
        .child(label(message, 11.0, 610, palette.faint).text_center())
}

fn search(
    palette: Palette,
    title: &'static str,
    value: Signal<String>,
    test: &'static str,
    changed: impl Fn() + 'static,
) -> View {
    card(palette, 10.0)
        .test_id(test)
        .h(px(34.0))
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .px(px(7.0))
        .gap(px(6.0))
        .bg(rgb(palette.control))
        .child(icon(SEARCH, palette.faint, 13.0).flex_shrink_0())
        .child(
            input_field(palette, title, value, changed)
                .flex_1()
                .px(px(0.0))
                .bg(rgba(0))
                .border_color(rgba(0))
                .text_size(px(11.0)),
        )
}

fn discard(state: Workspace, tab: Tab, palette: Palette) -> Modal {
    dialog_layer("关闭已修改的清单？", move || {
        state.discard.set(None)
    })
    .child(
        card(palette, 18.0)
            .w_full()
            .max_w(px(440.0))
            .p(px(16.0))
            .gap(px(9.0))
            .test_id("newton-discard")
            .child(icon(WARNING, palette.warning, 23.0))
            .child(label("关闭已修改的清单？", 16.0, 700, palette.ink))
            .child(label("尚未导出的修改将会丢失。", 12.0, 530, palette.muted))
            .child(
                view()
                    .flex_row()
                    .gap(px(7.0))
                    .justify_end()
                    .child(ui::action(palette, "取消", None, false, move || {
                        state.discard.set(None)
                    }))
                    .child(ui::action(palette, "放弃修改", None, true, move || {
                        state.close(tab)
                    })),
            ),
    )
}

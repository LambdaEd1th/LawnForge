use newton_manifest::ResourceGroup;
use newton_tool::model::{
    self, GROUP_PAGE_SIZE, ManifestFormat, ManifestSelection, RECORD_PAGE_SIZE,
};
use nsh_base::{PaginationItemKind, PaginationItemState, pagination as pager, tooltip};
use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    file_io::with_drop,
    newton_inspector,
    newton_workspace::{Tab, Workspace},
    ui::panels,
    ui::sections::{Pane, pane_selector},
    ui::{Palette, button, card, form::input_field, icon, label, list::live_rows, mix},
    ui::{studio, workspace as ui},
};

mod discard;
mod export;

const COMPOSITE: &str = "M4 5h7v6H4V5Zm9 8h7v6h-7v-6Zm-2-5h4v5m-6-2v5h4";
const PLUS: &str = "M12 5v14M5 12h14";
const PREVIOUS: &str = "m15 6-6 6 6 6";
const NEXT: &str = "m9 6 6 6-6 6";
const SEARCH: &str = "m21 21-4.35-4.35M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0Z";
const MANIFEST_GROUP: &str = "M4 5h16v14H4V5Zm0 4h16";
const MANIFEST_RECORDS: &str = "M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01";
const WARNING: &str = "M12 3 2 21h20L12 3Zm0 6v5m0 3h.01";
pub(super) const TRASH: &str = "M4 6h16m-13 0 1 14h8l1-14m-8 0V3h6v3";

pub(super) fn page(state: Workspace, palette: Palette, width: f32) -> View {
    let viewport = untracked(window).width.0;
    let phone = viewport <= 720.0;
    let layout = BoardLayout::new(width);
    let loaded = computed(move || state.active.get().is_some());
    let frame = ui::frame()
        .pt(px(4.0))
        .pb(px(if phone { 6.0 } else { 10.0 }))
        .px(px(if phone { 6.0 } else { 10.0 }))
        .gap(px(if phone { 5.0 } else { 10.0 }))
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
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
        .child(when(
            move || state.active.get().is_some(),
            move || tabs(state, palette, width),
        ))
        .child(
            ui::workspace_card(palette, state.io, "拖放 NEWTON / JSON / YAML / TOML 以打开")
                .bg(rgb(palette.background))
                .border(px(0.0))
                .rounded(px(0.0))
                .child(dynamic(move || {
                    if loaded.get() {
                        document(state, palette, layout, width - 20.0)
                    } else {
                        empty(state, palette)
                    }
                }))
                .child(ui::board_status(state.io, palette, "newton-status")),
        )
        .child(dynamic(move || {
            state
                .discard
                .get()
                .map(|tab| discard::dialog(state, tab, palette))
        }));
    with_drop(frame, "newton-workspace", state.io, move |files| {
        state.drop_files(files)
    })
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    use crate::ui::commands as bar;
    ui::tab_row(
        palette,
        each(
            state.tabs,
            |tab| tab.id,
            move |entry, _| {
                let tab = entry.get_untracked();
                let name = tab.name.with(|name| name.to_string());
                dynamic(move || {
                    ui::file_tab(
                        palette,
                        width,
                        name.clone(),
                        state.active.get() == Some(tab),
                        tab.modified().then_some(ui::TabChange::Edited),
                        move || state.activate(tab),
                        move || state.close_request(tab),
                    )
                })
            },
        ),
        ui::add_tab(palette, move || state.choose())
            .test_id("newton-open-tab")
            .disabled(move || state.io.busy.get()),
    )
    .mx(px(2.0))
    .child(bar::group(state.active, move |tab, row| {
        row.child(
            bar::command(
                palette,
                "newton-quick-check",
                nsh_core::t!("desk-validate"),
                bar::CHECK,
                bar::Action::First,
                move || state.validate(tab),
            )
            .disabled(move || state.io.busy.get()),
        )
        .child(export::formats(state, palette))
    }))
}

fn empty(state: Workspace, palette: Palette) -> View {
    use crate::ui::launch::{self, AppRoute};
    const NEW: &str = "M14 2H6a2 2 0 0 0-2 2v16h16V8l-6-6Zm0 0v6h6M12 12v6m-3-3h6";
    let busy = move || state.io.busy.get();
    launch::landing(
        palette,
        AppRoute::Newton,
        "newton-hero-icon",
        view()
            .child(launch::title(palette, "打开 NEWTON 资源清单").test_id("newton-hero-title"))
            .child(launch::description(
                palette,
                "支持 NEWTON、JSON、YAML 与 TOML。每个清单独立保存在一个标签页中。",
            ))
            .child(
                launch::actions()
                    .test_id("newton-hero-actions")
                    .child(
                        launch::action(
                            palette,
                            "选择清单",
                            Some(ui::OPEN_FOLDER),
                            true,
                            move || state.choose(),
                        )
                        .disabled(busy)
                        .test_id("newton-open"),
                    )
                    .child(
                        launch::action(palette, "新建清单", Some(NEW), false, move || {
                            state.blank()
                        })
                        .disabled(busy)
                        .test_id("newton-new"),
                    ),
            )
            .child(launch::note(
                palette,
                "也可以直接拖入文本清单，或从 RSB Archive 中打开 NEWTON",
            )),
    )
}

#[derive(Clone, Copy, PartialEq)]
enum BoardLayout {
    Wide,
    Split,
    Phone,
}

impl BoardLayout {
    fn new(width: f32) -> Self {
        if width >= 930.0 {
            Self::Wide
        } else if width >= 620.0 {
            Self::Split
        } else {
            Self::Phone
        }
    }
}

fn document(state: Workspace, p: Palette, layout: BoardLayout, available: f32) -> View {
    let wide = layout == BoardLayout::Wide;
    let groups = dynamic(move || state.active.get().map(|tab| group_panel(state, tab, p)));
    let records = dynamic(move || {
        state
            .active
            .get()
            .map(|tab| record_panel(state, tab, p, wide))
    });
    let inspector = newton_inspector::panel(state, p);
    let body = view().flex_1().min_h(px(0.0)).min_w(px(0.0));
    let split = layout == BoardLayout::Split;
    let mode = move || state.phone_pane.get();
    let nav = panels::Panel::new("panels/newton-groups-width", 234.0, 480.0);
    let info = panels::Panel::new("panels/newton-details-width", 298.0, 580.0);
    let panes = panels::Layout::new(
        move || available,
        if wide { 330.0 } else { 290.0 },
        move || {
            let shown = (wide && state.show_groups.get()) || (split && mode() == Pane::Navigation);
            shown.then(|| {
                nav.request(if wide {
                    (available * 0.24).min(360.0)
                } else {
                    available * 0.38
                })
            })
        },
        move || {
            let shown = (wide && state.show_details.get()) || (split && mode() == Pane::Inspector);
            shown.then(|| {
                info.request(if wide {
                    (available * 0.29).min(410.0)
                } else {
                    available * 0.45
                })
            })
        },
    );
    let left = panes.left(nav);
    let right = panes.right(info);
    if wide {
        return body
            .test_id("newton-board")
            .flex_row()
            .child(left.dock(groups))
            .child(left.divider(p, "newton-groups-splitter"))
            .child(records)
            .child(right.divider(p, "newton-inspector-splitter"))
            .child(right.dock(inspector));
    }

    // A phone shows a single step. At tablet widths, retain the records
    // while moving between the group browser and the inspector.
    let all = move || mode() == Pane::All;
    let area = signal(Size::new(px(0.0), px(0.0)));
    let lane = move |role: Pane| {
        view()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .style_when(
                move || !mode().shows(role) && !(split && role == Pane::Content),
                |v| v.hidden(),
            )
            .h(move || {
                let height = area.get().height.0;
                if all() {
                    px((height * 0.76).clamp(380.0, 720.0))
                } else {
                    px(height.max(354.0))
                }
            })
    };
    body.gap(px(9.0))
        .child(pane_selector(
            p,
            state.phone_pane,
            [
                (Pane::Navigation, "newton-view-groups", "desk-groups"),
                (Pane::Content, "newton-view-records", "desk-records"),
                (Pane::Inspector, "newton-view-properties", "desk-details"),
                (Pane::All, "newton-view-all", "tools-all"),
            ],
        ))
        .child(
            scroll()
                .test_id("newton-board-scroll")
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .on_layout(move |bounds: &Bounds<Points>| area.set(bounds.size))
                .child(
                    view()
                        .test_id("newton-board")
                        .w_full()
                        .gap(px(9.0))
                        .style_when(move || split && !all(), |s| s.flex_row().gap(px(0.0)))
                        .child(
                            lane(Pane::Navigation)
                                .w(move || px(left.width()))
                                .style_when(move || !split || all(), |s| s.w_full())
                                .child(groups),
                        )
                        .child(split.then(|| left.divider(p, "newton-groups-splitter")))
                        .child(
                            lane(Pane::Content)
                                .style_when(move || split && !all(), |s| s.flex_1())
                                .child(records),
                        )
                        .child(split.then(|| right.divider(p, "newton-inspector-splitter")))
                        .child(
                            lane(Pane::Inspector)
                                .w(move || px(right.width()))
                                .style_when(move || !split || all(), |s| s.w_full())
                                .child(inspector),
                        ),
                ),
        )
}

pub(super) fn pane(p: Palette) -> View {
    studio::surface(p).overflow_hidden().flex_1()
}

pub(super) fn pane_heading(
    p: Palette,
    glyph: &'static str,
    title: impl Into<SharedString>,
    badge: impl IntoElement,
) -> View {
    let title = title.into();
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .min_w(px(0.0))
        .h(px(56.0))
        .flex_shrink_0()
        .px(px(15.0))
        .child(
            studio::heading(p, glyph, title.clone())
                .flex_1()
                .tooltip(crate::ui::tooltip(title)),
        )
        .child(badge)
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

/// Advance only on an explicit activation. Resizing, changing tabs and
/// restoring a selection must not displace the pane chosen by the user.
pub(super) fn advance(state: Workspace, next: Pane) {
    let width = untracked(window).width.0;
    if (width < 620.0 || (width < 930.0 && next == Pane::Inspector))
        && state.phone_pane.get_untracked() != Pane::All
    {
        state.phone_pane.set(next);
    }
}

fn group_panel(state: Workspace, tab: Tab, palette: Palette) -> View {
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
                        detail: format!("{count} {}", if composite { "个子组" } else { "个资源" }),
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
                            studio::segment(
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
                    "搜索资源组",
                    tab.group_query,
                    "newton-group-search",
                    move || tab.group_page.set(0),
                )),
        )
        .child(when(
            move || found.with(|page| page.rows.is_empty()),
            move || list_empty(palette, "没有匹配的资源组"),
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
                        ("复合组", COMPOSITE, true),
                        ("简单组", MANIFEST_GROUP, false),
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

fn contains(value: &str, query: &str) -> bool {
    query.is_empty() || value.to_ascii_lowercase().contains(query)
}

#[derive(Clone, PartialEq, Eq)]
struct ManifestRow {
    index: usize,
    name: String,
    detail: String,
    kind: &'static str,
    // Only resources and subgroup references have a trailing value.
    meta: Option<String>,
}

fn panel_switches(state: Workspace, p: Palette) -> View {
    crate::ui::expressive::pair(
        panels::toggle(
            p,
            "newton-toggle-groups",
            nsh_core::t!("desk-groups"),
            crate::ui::commands::LIST,
            state.show_groups,
        ),
        panels::toggle(
            p,
            "newton-toggle-details",
            nsh_core::t!("desk-details"),
            panels::DETAILS,
            state.show_details,
        ),
        36.0,
    )
}

fn record_panel(state: Workspace, tab: Tab, palette: Palette, wide: bool) -> View {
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
                    label("还没有资源组", 15.0, 600, palette.ink)
                        .line_height(px(21.0))
                        .mt(px(12.0))
                        .mb(px(5.0))
                        .text_center(),
                )
                .child(
                    label(
                        "创建复合组以引用子组，或创建简单组以保存资源记录。",
                        11.0,
                        400,
                        palette.muted,
                    )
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
                            detail: "子组引用".into(),
                            kind: "SG",
                            meta: Some(
                                item.resolution
                                    .map_or_else(|| "默认分辨率".into(), |res| format!("{res}p")),
                            ),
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
                        "搜索 ID、路径或类型",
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
                                    "该资源组还是空的"
                                } else {
                                    "没有匹配的记录"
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
        "添加子组"
    } else {
        "添加资源"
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

fn manifest_tile(
    palette: Palette,
    row: ManifestRow,
    composite: bool,
    press: impl Fn() + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
) -> View {
    let (type_fill, type_ink) = if composite {
        let ink = if palette.dark { 0x6dbeff } else { 0x0075b1 };
        (rgb(ink).alpha(0.14), ink)
    } else {
        (rgb(palette.accent_soft), palette.accent_text)
    };
    let selection_border = mix(palette.border, palette.accent, 27);
    let group = row.meta.is_none();
    let inset = if group { 8.0 } else { 9.0 };
    view().px(px(inset)).py(px(2.0)).h_full().child(
        row_trigger(row.name.clone(), &row.detail, !group && !composite, press)
            .test_id(if group {
                "newton-group-row"
            } else {
                "newton-record-row"
            })
            .h_full()
            .focusable(true)
            .group()
            .min_w(px(0.0))
            .justify_start()
            .gap(px(inset + 1.0))
            .px(px(inset))
            .rounded(px(13.0))
            .border_1()
            .border_color(move || {
                if selected() {
                    rgb(selection_border)
                } else {
                    rgba(0)
                }
            })
            .bg(move || {
                if selected() {
                    rgb(palette.accent_soft)
                } else {
                    rgba(0)
                }
            })
            .hover(move |style| style.bg(rgb(palette.control)))
            .focus_visible(move |style| {
                style
                    .outline(px(2.0))
                    .outline_offset(px(-2.0))
                    .outline_color(rgb(palette.faint))
            })
            .accessibility_state(move || AccessibilityState {
                selected: selected(),
                ..Default::default()
            })
            .child(
                view()
                    .w(px(if group { 34.0 } else { 46.0 }))
                    .h(px(36.0))
                    .flex_shrink_0()
                    .rounded(px(12.0))
                    .bg(type_fill)
                    .items_center()
                    .justify_center()
                    .child(if group {
                        icon(
                            if composite { COMPOSITE } else { MANIFEST_GROUP },
                            type_ink,
                            19.0,
                        )
                        .into_element()
                    } else {
                        label(row.kind, 12.0, 650, type_ink)
                            .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                            .into_element()
                    }),
            )
            .child(
                view()
                    .min_w(px(0.0))
                    .flex_1()
                    .gap(px(3.0))
                    .child(
                        label(row.name, 13.0, 620, palette.ink)
                            .text_color(move || {
                                rgb(if selected() {
                                    palette.ink
                                } else {
                                    palette.muted
                                })
                            })
                            .group_hover(move |style| style.text_color(rgb(palette.ink)))
                            .number_of_lines(1),
                    )
                    .child(label(row.detail, 12.0, 420, palette.muted).number_of_lines(1)),
            )
            .child(
                row.meta
                    .map(|meta| label(meta, 12.0, 580, palette.muted).flex_shrink_0()),
            )
            .child(icon(NEXT, palette.faint, 13.0)),
    )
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
                format!("显示 {first}–{last} / {count}"),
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
                .accessibility_label("资源记录")
                .previous_accessibility_label("资源记录上一页")
                .next_accessibility_label("资源记录下一页")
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

fn row_trigger(
    name: String,
    detail: &str,
    expose_path: bool,
    selected: impl Fn() + 'static,
) -> View {
    let mut trigger = button(name, selected);
    if expose_path && !detail.is_empty() {
        // NSH 0.11 no longer dismisses a focused tooltip on Escape. Leave
        // focus with the row and only bind Escape while its hint is visible.
        let shown = signal(false);
        effect(move || {
            if shown.get() {
                on_key("escape", move |_| shown.set(false));
            }
        });
        // Keep the path on the existing row's keyboard stop rather than
        // adding another focus target to the truncated text.
        trigger = trigger
            .accessibility_description(detail.to_owned())
            .tooltip(
                tooltip()
                    .open(move || Some(shown.get()))
                    .on_open_change(move |event: &nsh_base::TooltipEvent| {
                        if let nsh_base::TooltipEvent::OpenChange(next, _) = event {
                            shown.set(*next);
                        }
                    })
                    .child(
                        crate::ui::tooltip_bubble(text(detail.to_owned()))
                            .test_id("newton-resource-path-tooltip"),
                    ),
            );
    }
    trigger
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
                .accessibility_label("资源组")
                .previous_accessibility_label("资源组上一页")
                .next_accessibility_label("资源组下一页")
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
    card(palette, 12.0)
        .test_id(test)
        .h(px(40.0))
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .px(px(10.0))
        .gap(px(7.0))
        .bg(rgb(palette.control))
        .child(icon(SEARCH, palette.muted, 14.0).flex_shrink_0())
        .child(
            input_field(palette, title, value, changed)
                .flex_1()
                .px(px(0.0))
                .bg(rgba(0))
                .border_color(rgba(0))
                .text_size(px(13.0)),
        )
}

use newton_manifest::ResourceGroup;
use newton_tool::model::{
    self, GROUP_PAGE_SIZE, ManifestFormat, ManifestSelection, RECORD_PAGE_SIZE,
};
use nsh_base::{PaginationItemKind, PaginationItemState, pagination as pager, tooltip};
use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    file_io::{Tone, with_drop},
    newton_inspector,
    newton_workspace::{Tab, Workspace},
    ui::workspace as ui,
    ui::{Palette, button, card, form::input_field, icon, label, list::live_rows, mix},
};

mod discard;
mod drawer;

const COMPOSITE: &str = "M4 5h7v6H4V5Zm9 8h7v6h-7v-6Zm-2-5h4v5m-6-2v5h4";
const SLOTS: &str = "M5 4h14v16H5V4Zm4 0v16m6-16v16";
const VALIDATE: &str = "m5 12 4 4L19 6";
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
    let drawer_origin = ui::drawer_margin(viewport);
    let layout = BoardLayout::new(width);
    let loaded = computed(move || state.active.get().is_some());
    let frame = ui::drawer_frame(width, 10.0, state.drawer)
        .pt(px(4.0))
        .pb(px(if phone { 6.0 } else { 10.0 }))
        .pr(px(if phone { 6.0 } else { 10.0 }))
        .pl(move || {
            state
                .drawer
                .content_padding(width, if phone { 6.0 } else { 10.0 }, drawer_origin)
        })
        .gap(px(if phone { 5.0 } else { 10.0 }))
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
        .child(tabs(state, palette, width))
        .child(
            ui::workspace_card(palette, state.io, "拖放 NEWTON / JSON / YAML / TOML 以打开")
                .child(dynamic(move || {
                    if loaded.get() {
                        document(state, palette, layout)
                    } else {
                        empty(state, palette)
                    }
                }))
                .child(status(state, palette, layout.compact())),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .left(px(drawer_origin))
                .pointer_events(PointerEvents::None)
                .child(
                    state
                        .drawer
                        .overlay(palette, width, move || drawer::toolbar(state, palette)),
                ),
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

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    ui::tab_row(palette, |row| {
        row.child(each(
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
        ))
        .child(
            ui::add_tab(palette, move || state.choose())
                .test_id("newton-open-tab")
                .disabled(move || state.io.busy.get()),
        )
    })
    // NEWTON's legacy rail is inset independently of its workspace card.
    .mx(px(2.0))
}

fn empty(state: Workspace, palette: Palette) -> View {
    const MANIFEST: &str = "M14 2H6a2 2 0 0 0-2 2v16h16V8l-6-6Zm0 0v6h6M8 13h8M8 17h6";
    const NEW: &str = "M14 2H6a2 2 0 0 0-2 2v16h16V8l-6-6Zm0 0v6h6M12 12v6m-3-3h6";
    const OPEN: &str = "M3 7h5l2 2h11v10H3V7Zm0 0V5h6l2 2";
    let shadow = |offset, blur, alpha| BoxShadow {
        offset_y: px(offset),
        blur: px(blur),
        color: rgb(palette.accent).alpha(alpha).into(),
        ..Default::default()
    };
    let action = |name, glyph, primary| {
        let ink = if primary { 0x17181a } else { palette.muted };
        ui::landing_action(name, Some(glyph), ink, (11.0, 760), move || {
            if primary {
                state.choose()
            } else {
                state.blank()
            }
        })
        .bg(rgb(if primary {
            palette.accent
        } else {
            palette.strong_surface()
        }))
        .when(primary, |v| {
            v.shadow([shadow(8.0, 22.0, 0.2)])
                .hover(move |s| s.bg(rgb(palette.accent_text)))
        })
        .active(|s| s.scale(0.965).opacity(1.0))
        .transition()
        .duration(150.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .disabled(move || state.io.busy.get())
    };
    ui::centered_landing(
        view()
            .p(px(32.0))
            .child(
                card(palette, 22.0)
                    .test_id("newton-hero-icon")
                    .size(px(64.0))
                    .mb(px(14.0))
                    .items_center()
                    .justify_center()
                    .border_color(rgb(mix(palette.border, palette.accent, 26)))
                    .bg(rgb(palette.accent_soft))
                    .shadow([shadow(16.0, 44.0, 0.13)])
                    .child(icon(MANIFEST, palette.accent_text, 28.0)),
            )
            .child(
                label("RESOURCE MANIFEST", 8.0, 850, palette.accent_text)
                    .line_height(px(10.0))
                    .letter_spacing(px(1.28)),
            )
            .child(
                label("打开 NEWTON 资源清单", 20.0, 600, palette.ink)
                    .test_id("newton-hero-title")
                    .mt(px(8.0))
                    .mb(px(5.0))
                    .line_height(px(28.0))
                    .text_center(),
            )
            .child(
                label(
                    "支持 NEWTON、JSON、YAML 与 TOML；每个清单独立保存在一个标签页中。",
                    11.0,
                    400,
                    palette.muted,
                )
                .line_height(px(18.7))
                .max_w(px(500.0))
                .text_center(),
            )
            .child(
                view()
                    .test_id("newton-hero-actions")
                    .flex_row()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(8.0))
                    .mt(px(18.0))
                    .child(action("选择清单", OPEN, true).test_id("newton-open"))
                    .child(action("新建清单", NEW, false).test_id("newton-new")),
            )
            .child(
                label(
                    "也可以直接拖入文本清单，或从 RSB Archive 中打开 NEWTON",
                    9.0,
                    400,
                    palette.faint,
                )
                .mt(px(14.0))
                .line_height(px(13.0))
                .text_center(),
            ),
    )
}

#[derive(Clone, Copy)]
enum BoardLayout {
    Wide,
    TwoPanels,
    Compact,
    Phone,
}

impl BoardLayout {
    fn new(host_width: f32) -> Self {
        if host_width > 980.0 {
            Self::Wide
        } else if host_width > 700.0 {
            Self::TwoPanels
        } else if host_width > 520.0 {
            Self::Compact
        } else {
            Self::Phone
        }
    }

    fn compact(self) -> bool {
        matches!(self, Self::Phone)
    }

    fn columns(self) -> &'static str {
        match self {
            Self::Wide => "minmax(190px, 0.72fr) minmax(320px, 1.75fr) minmax(250px, 0.95fr)",
            Self::TwoPanels => "minmax(175px, 0.7fr) minmax(300px, 1.55fr)",
            Self::Compact => "minmax(150px, 0.62fr) minmax(250px, 1.38fr)",
            Self::Phone => "150px minmax(250px, 1fr)",
        }
    }

    fn gap(self) -> f32 {
        if matches!(self, Self::Wide | Self::TwoPanels) {
            10.0
        } else {
            7.0
        }
    }

    fn minimum_width(self) -> f32 {
        match self {
            Self::TwoPanels => 485.0,
            Self::Compact | Self::Phone => 407.0,
            Self::Wide => 780.0,
        }
    }
}

fn document(state: Workspace, palette: Palette, layout: BoardLayout) -> View {
    let padding = if matches!(layout, BoardLayout::Wide | BoardLayout::TwoPanels) {
        12.0
    } else {
        8.0
    };
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .p(px(padding))
        .gap(px(10.0))
        .child((!layout.compact()).then(|| {
            dynamic(move || {
                state
                    .active
                    .get()
                    .map(|tab| metrics(tab, palette, matches!(layout, BoardLayout::Compact)))
            })
        }))
        .child(if matches!(layout, BoardLayout::Wide) {
            view()
                .grid()
                .test_id("newton-board")
                .grid_template_columns(layout.columns())
                .grid_template_rows("minmax(0px, 1fr)")
                .gap(px(layout.gap()))
                .flex_1()
                .min_h(px(0.0))
                .child(dynamic(move || {
                    state
                        .active
                        .get()
                        .map(|tab| group_panel(state, tab, palette, false))
                }))
                .child(dynamic(move || {
                    state
                        .active
                        .get()
                        .map(|tab| record_panel(state, tab, palette))
                }))
                .child(newton_inspector::panel(state, palette))
                .into_element()
        } else {
            let available = signal(Size::new(px(0.0), px(0.0)));
            let gap = layout.gap();
            // The split board pans independently of the application shell.
            // Its vertical scroll includes the spanning inspector, while the
            // record and group lists continue virtualizing in their own panes.
            // Keep both scroll hosts mounted across tab switches, as in the
            // original board; replace document bindings inside the panes only.
            scroll()
                .horizontal()
                .test_id("newton-board-pan")
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .on_layout(move |bounds: &Bounds<Points>| available.set(bounds.size))
                .child(
                    scroll()
                        .test_id("newton-board-scroll")
                        .w(move || px(available.get().width.0.max(layout.minimum_width())))
                        .h(move || available.get().height)
                        .child(
                            view()
                                .test_id("newton-board")
                                .gap(px(gap))
                                .child(
                                    view()
                                        .grid()
                                        .grid_template_columns(layout.columns())
                                        .grid_template_rows("minmax(0px, 1fr)")
                                        .gap(px(gap))
                                        .h(move || {
                                            px((available.get().height.0 - gap - 300.0).max(420.0))
                                        })
                                        .child(dynamic(move || {
                                            state.active.get().map(|tab| {
                                                group_panel(state, tab, palette, layout.compact())
                                            })
                                        }))
                                        .child(dynamic(move || {
                                            state
                                                .active
                                                .get()
                                                .map(|tab| record_panel(state, tab, palette))
                                        })),
                                )
                                .child(newton_inspector::panel(state, palette).h(px(300.0))),
                        ),
                )
                .into_element()
        })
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
        ("资源组", stats.1.to_string(), MANIFEST_GROUP),
        (
            "资源 / 子组",
            format!("{} / {}", stats.2, stats.3),
            MANIFEST_RECORDS,
        ),
        (
            if stale {
                "校验（待刷新）"
            } else {
                "校验"
            },
            format!("{errors} / {warnings}"),
            if errors > 0 { WARNING } else { VALIDATE },
        ),
    ];
    let row = |start: usize, end: usize| {
        view()
            .flex_row()
            .gap(px(8.0))
            .children(stats[start..end].iter().map(|(title, value, glyph)| {
                let [edge, contact, _] = ui::document_shadow(palette.dark);
                card(palette, 18.0)
                    .test_id("newton-summary-card")
                    .flex_1()
                    .min_w(px(0.0))
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(if compact { 9.0 } else { 12.0 }))
                    .h(px(if compact { 50.0 } else { 62.0 }))
                    .bg(rgb(palette.tool_surface()).alpha(0.88))
                    .shadow([edge, contact])
                    .child(
                        view()
                            .test_id("newton-summary-icon")
                            .size(px(if compact { 29.0 } else { 34.0 }))
                            .flex_shrink_0()
                            .rounded(px(11.0))
                            .items_center()
                            .justify_center()
                            .bg(rgb(palette.accent_soft))
                            .child(icon(glyph, palette.accent_text, 17.0)),
                    )
                    .child(
                        view()
                            .min_w(px(0.0))
                            .gap(px(3.0))
                            .child(
                                label(*title, 9.0, 720, palette.muted)
                                    .letter_spacing(px(0.45))
                                    .line_height(px(13.0))
                                    .number_of_lines(1),
                            )
                            .child(
                                label(value.clone(), 15.0, 790, palette.ink)
                                    .line_height(px(18.0))
                                    .number_of_lines(1),
                            ),
                    )
            }))
    };
    if compact {
        view()
            .gap(px(8.0))
            .flex_shrink_0()
            .child(row(0, 2))
            .child(row(2, 4))
    } else {
        row(0, 4).flex_shrink_0()
    }
}

pub(super) fn pane(palette: Palette) -> View {
    card(palette, 21.0)
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .bg(rgb(palette.tool_surface()).alpha(0.91))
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
        .gap(px(10.0))
        .min_w(px(0.0))
        .h(px(58.0))
        .flex_shrink_0()
        .px(px(13.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(3.0))
                .child(label(eyebrow, 8.0, 850, palette.accent_text).letter_spacing(px(1.28)))
                .child(label(title, 13.0, 600, palette.ink).number_of_lines(1)),
        )
        .child(badge)
}

fn kind_badge(palette: Palette, title: impl Into<SharedString>) -> View {
    view()
        .flex_shrink_0()
        .rounded_full()
        .px(px(8.0))
        .py(px(5.0))
        .bg(rgb(palette.accent_soft))
        .child(
            label(title, 8.0, 800, palette.accent_text)
                .line_height(px(10.0))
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
            "GROUPS",
            "资源组",
            dynamic(move || kind_badge(palette, found.with(|page| page.all.to_string()))),
        ))
        .child(
            view()
                .py(px(9.0))
                .px(px(10.0))
                .flex_shrink_0()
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
                    50.0,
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
                            move || tab.select_group(index),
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
                .when(!compact, |v| v.flex_row())
                .children(
                    [
                        ("复合组", COMPOSITE, true),
                        ("简单组", MANIFEST_GROUP, false),
                    ]
                    .map(|(title, glyph, composite)| {
                        button(title, move || state.add_group(tab, composite))
                            .test_id("newton-add-group")
                            .when(!compact, |v| v.flex_1())
                            .h(px(32.0))
                            .rounded(px(11.0))
                            .px(px(8.0))
                            .gap(px(7.0))
                            .bg(rgb(palette.control))
                            .focusable(true)
                            .hover(move |v| v.bg(rgb(palette.accent_soft)))
                            .disabled(move || state.io.busy.get())
                            .disabled_style(|s| s.opacity(0.36))
                            .child(icon(glyph, palette.muted, 17.0))
                            .child(label(title, 11.0, 760, palette.muted))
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

fn record_panel(state: Workspace, tab: Tab, palette: Palette) -> View {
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
            Some((index, composite)) => records(state, tab, palette, index, composite),
            None => view()
                .test_id("newton-no-group")
                .items_center()
                .p(px(30.0))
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
                        10.0,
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
                "MANIFEST",
                title,
                kind_badge(
                    palette,
                    if composite {
                        "复合资源组"
                    } else {
                        "简单资源组"
                    },
                ),
            )
            .test_id("newton-record-heading")
        }))
        .child(
            view()
                .test_id("newton-record-toolbar")
                .gap(px(14.0))
                .pl(px(10.0))
                .pr(px(9.0))
                .h(px(52.0))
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
                    47.0,
                    move |position| {
                        let Some(row) = found.with(|page| page.rows.get(position).cloned()) else {
                            return view();
                        };
                        let selected = ManifestSelection::Record(row.index);
                        manifest_tile(
                            palette,
                            row,
                            composite,
                            move || tab.selection.set(selected),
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
    button(title, move || state.add_record(tab, group))
        .test_id("newton-add-record")
        .h(px(32.0))
        .w(px(89.0))
        .gap(px(7.0))
        .flex_shrink_0()
        .focusable(true)
        .rounded(px(11.0))
        .bg(rgb(palette.control))
        .hover(move |style| style.bg(rgb(palette.accent_soft)))
        .disabled(move || state.io.busy.get())
        .disabled_style(|style| style.opacity(0.36))
        .child(icon(PLUS, palette.muted, 17.0))
        .child(label(title, 11.0, 760, palette.muted))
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
    view().px(px(inset)).h_full().child(
        row_trigger(
            palette,
            row.name.clone(),
            &row.detail,
            !group && !composite,
            press,
        )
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
                .w(px(if group { 29.0 } else { 34.0 }))
                .h(px(if group { 29.0 } else { 28.0 }))
                .flex_shrink_0()
                .rounded(px(9.0))
                .bg(type_fill)
                .items_center()
                .justify_center()
                .child(
                    label(row.kind, 8.0, 850, type_ink)
                        .font_family("ui-monospace, SFMono-Regular, Menlo, monospace"),
                ),
        )
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(3.0))
                .child(
                    label(row.name, 10.0, 780, palette.muted)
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
                .child(label(row.detail, 8.0, 400, palette.faint).number_of_lines(1)),
        )
        .child(
            row.meta
                .map(|meta| label(meta, 8.0, 700, palette.faint).flex_shrink_0()),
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
        .h(px(82.0))
        .flex_shrink_0()
        .justify_end()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(dynamic(move || {
            let (_, _, first, last, count) = status();
            label(
                format!("显示 {first}–{last} / {count}"),
                9.0,
                400,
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
                .flex_col()
                .items_center()
                .child(dynamic(move || {
                    let (page, pages, ..) = status();
                    label(format!("{} / {pages}", page + 1), 9.0, 400, palette.muted)
                        .line_height(px(11.0))
                })),
        )
}

fn row_trigger(
    palette: Palette,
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
                        card(palette, 8.0)
                            .max_w(px(360.0))
                            .px(px(8.0))
                            .py(px(6.0))
                            .test_id("newton-resource-path-tooltip")
                            .child(label(detail.to_owned(), 11.0, 550, palette.ink)),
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
            label(format!("{first}–{last} / {total}"), 8.0, 400, palette.muted).number_of_lines(1)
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
                    label(format!("{} / {total}", page + 1), 8.0, 400, palette.muted)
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
        .h(px(34.0))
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
                .text_size(px(10.0)),
        )
}

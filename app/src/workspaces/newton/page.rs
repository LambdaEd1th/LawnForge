use lawnforge_handoff::ToolKind;
mod groups;
mod records;
mod tiles;

use groups::group_panel;
use records::record_panel;
use tiles::manifest_tile;

use super::inspector;
use super::workspace::{Tab, Workspace};
use newton_manifest::ResourceGroup;
use newton_tool::model::{
    self, GROUP_PAGE_SIZE, ManifestFormat, ManifestSelection, RECORD_PAGE_SIZE,
};
use nsh_base::{PaginationItemKind, PaginationItemState, pagination as pager, tooltip};
use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    file_io::with_drop,
    ui::panels,
    ui::sections::{Pane, pane_selector},
    ui::{Palette, button, form, icon, label, list::live_rows, mix},
    ui::{studio, workspace as ui},
};

mod discard;
mod export;

const COMPOSITE: &str = "M4 5h7v6H4V5Zm9 8h7v6h-7v-6Zm-2-5h4v5m-6-2v5h4";
const PLUS: &str = "M12 5v14M5 12h14";
const PREVIOUS: &str = "m15 6-6 6 6 6";
const NEXT: &str = "m9 6 6 6-6 6";

const MANIFEST_GROUP: &str = "M4 5h16v14H4V5Zm0 4h16";
const MANIFEST_RECORDS: &str = "M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01";
const WARNING: &str = "M12 3 2 21h20L12 3Zm0 6v5m0 3h.01";
pub(super) const TRASH: &str = "M4 6h16m-13 0 1 14h8l1-14m-8 0V3h6v3";

pub(crate) fn page(state: Workspace, palette: Palette, area: panels::Frame) -> View {
    let width = area.width;
    let inset = move || px(if width.get() <= 720.0 { 6.0 } else { 10.0 });
    let layout = computed(move || BoardLayout::new(area.widest()));
    let loaded = computed(move || state.active.get().is_some());
    let frame = ui::frame()
        .pt(px(4.0))
        .pb(inset)
        .px(inset)
        .gap(move || px(if width.get() <= 720.0 { 5.0 } else { 10.0 }))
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
            ui::workspace_card(palette, state.io, "launch.newton-drop")
                .bg(rgb(palette.background))
                .border(px(0.0))
                .rounded(px(0.0))
                .child(dynamic(move || {
                    if loaded.get() {
                        document(state, palette, layout.get(), area)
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

fn tabs(state: Workspace, palette: Palette, width: Memo<f32>) -> View {
    let tab_layout = crate::ui::document_tabs::Layout::new(width);
    use crate::ui::commands as bar;
    ui::tab_row(
        palette,
        tab_layout,
        each(
            state.tabs,
            |tab| tab.id,
            move |entry, _| {
                let tab = entry.get_untracked();
                let name = tab.name.with(|name| name.to_string());
                dynamic(move || {
                    ui::file_tab(
                        palette,
                        tab_layout,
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
    use crate::ui::launch;
    const NEW: &str = "M14 2H6a2 2 0 0 0-2 2v16h16V8l-6-6Zm0 0v6h6M12 12v6m-3-3h6";
    let busy = move || state.io.busy.get();
    launch::landing(
        palette,
        ToolKind::Newton,
        "newton-hero-icon",
        view()
            .child(
                launch::title(palette, nsh_core::t!("launch.newton-title"))
                    .test_id("newton-hero-title"),
            )
            .child(launch::description(
                palette,
                nsh_core::t!("launch.newton-intro"),
            ))
            .child(
                launch::actions()
                    .test_id("newton-hero-actions")
                    .child(
                        launch::action(
                            palette,
                            nsh_core::t!("launch.newton-open"),
                            Some(ui::OPEN_FOLDER),
                            true,
                            move || state.choose(),
                        )
                        .disabled(busy)
                        .test_id("newton-open"),
                    )
                    .child(
                        launch::action(
                            palette,
                            nsh_core::t!("launch.newton-new"),
                            Some(NEW),
                            false,
                            move || state.blank(),
                        )
                        .disabled(busy)
                        .test_id("newton-new"),
                    ),
            )
            .child(launch::note(palette, nsh_core::t!("launch.newton-hint"))),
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

fn document(state: Workspace, p: Palette, layout: BoardLayout, area: panels::Frame) -> View {
    let inset = || 10.0;
    let board = move |w| BoardLayout::new(w + 2.0 * inset());
    let wide = layout == BoardLayout::Wide;
    let groups = dynamic(move || state.active.get().map(|tab| group_panel(state, tab, p)));
    let records = dynamic(move || {
        state
            .active
            .get()
            .map(|tab| record_panel(state, tab, p, wide))
    });
    let inspector = inspector::panel(state, p);
    let body = view().flex_1().min_h(px(0.0)).min_w(px(0.0));
    let split = layout == BoardLayout::Split;
    let mode = move || state.phone_pane.get();
    let nav = panels::Panel::new("panels/newton-groups-width", 234.0, 480.0);
    let info = panels::Panel::new("panels/newton-details-width", 298.0, 580.0);
    let panes = area.padded(inset).layout(
        move |w| {
            if board(w) == BoardLayout::Wide {
                330.0
            } else {
                290.0
            }
        },
        move |w| match board(w) {
            BoardLayout::Wide if state.show_groups.get() => {
                Some(nav.request((w * 0.24).min(360.0)))
            }
            BoardLayout::Split if mode() == Pane::Navigation => Some(nav.request(w * 0.38)),
            _ => None,
        },
        move |w| match board(w) {
            BoardLayout::Wide if state.show_details.get() => {
                Some(info.request((w * 0.29).min(410.0)))
            }
            BoardLayout::Split if mode() == Pane::Inspector => Some(info.request(w * 0.45)),
            _ => None,
        },
    );
    let left = panes.left(nav);
    let right = panes.right(info);
    let selector = move || {
        pane_selector(
            p,
            state.phone_pane,
            [
                (Pane::Navigation, "newton-view-groups", "desk-groups"),
                (Pane::Content, "newton-view-records", "desk-records"),
                (Pane::Inspector, "newton-view-properties", "desk-details"),
                (Pane::All, "newton-view-all", "tools-all"),
            ],
        )
    };
    if wide {
        // Make room for the split selector (42px rail plus 9px gap).
        const SELECTOR_SPACE: f32 = 42.0 + 9.0;
        let reveal = area.reveal(|w| BoardLayout::new(w) == BoardLayout::Split);
        return body
            .child(when(
                move || reveal.get() > 0.0,
                move || {
                    view()
                        .h(move || px((SELECTOR_SPACE * reveal.get()).round()))
                        .overflow_hidden()
                        .flex_shrink_0()
                        .child(selector())
                },
            ))
            .child(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .min_w(px(0.0))
                    .test_id("newton-board")
                    .flex_row()
                    .child(left.dock(groups))
                    .child(left.divider(p, "newton-groups-splitter"))
                    .child(records)
                    .child(right.divider(p, "newton-inspector-splitter"))
                    .child(right.dock(inspector)),
            );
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
    body.gap(px(9.0)).child(selector()).child(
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

fn list_empty(palette: Palette, message: impl Into<SharedString>) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .p(px(9.0))
        .child(label(message, 11.0, 610, palette.muted).text_center())
}

fn search(
    palette: Palette,
    title: String,
    value: Signal<String>,
    test: &'static str,
    changed: impl Fn() + 'static,
) -> View {
    form::search_box(
        palette,
        element_ref(),
        form::bound_input(palette, title, value, changed),
    )
    .test_id(test)
}

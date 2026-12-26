use nsh_base::{TabElement, tab, tabs};
use nsh_core::{
    element::{LinkedSignal, linked_signal},
    prelude::*,
};

use super::{
    CLOSE, I18n, Palette, RtonTab, RtonWorkspace, button, card, icon, label,
    sheet_header_card as header_card,
};
use crate::workspaces::rton::workspace::InspectorSearch;

mod index_header;
mod properties;
mod results;
mod shell;
mod tree_projection;
mod tree_view;

const FILE_ARCHIVE: &str = "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z M14 2v6h6 M10 12v-1 M10 15v-1 M10 18h2";
const LIST_TREE: &str = "M9 6h11M12 12h8M12 18h8M4 6v12h4m-4-6h4";
const INDEX_ROW_HEIGHT: f32 = 28.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Properties,
    Index,
}

#[derive(Clone, Copy)]
struct TabFocus {
    tab: Signal<Option<Section>>,
    elsewhere: Signal<u64>,
}

pub(super) fn panel(
    state: RtonWorkspace,
    width: Memo<f32>,
    locale: Signal<&'static str>,
) -> impl IntoElement {
    // A locate request belongs to this opening of the Inspector, not to a
    // virtual row or the reactive layout that happened to launch it.
    let panel_owner = Owner::current();
    #[cfg(target_arch = "wasm32")]
    shell::keep_web_focus_inside();
    let motion = crate::sheet_motion::SheetMotion::open(if width.get_untracked() <= 720.0 {
        crate::sheet_motion::Edge::Bottom
    } else {
        crate::sheet_motion::Edge::Right
    });
    let section = linked_signal(move || {
        state.active.get();
        Section::Properties
    });
    effect(move || {
        if section.get() == Section::Properties
            && let Some(tab) = state.active.get()
        {
            state.request_inspector_output_size(tab);
        }
    });
    dynamic(move || {
        let tab = state.active.get();
        let palette = Palette::current();
        let i18n = I18n::new(locale.get());
        let properties_ref = element_ref();
        let index_ref = element_ref();
        let section_ref = element_ref();
        let close_ref = element_ref();
        let focused = TabFocus {
            tab: signal(None),
            elsewhere: signal(0),
        };
        let focus_control = move || {
            focused
                .elsewhere
                .update(|epoch| *epoch = epoch.wrapping_add(1))
        };
        section_ref.on_focus_in(focus_control);
        close_ref.on_focus_in(focus_control);
        let body = view()
            .flex_1()
            .min_h(px(0.0))
            .relative()
            .p(px(17.0))
            .gap(px(10.0))
            .child(
                tabs()
                    .test_id("rton-inspector-tabs")
                    .min_w(px(0.0))
                    .flex_row()
                    .items_center()
                    .h(px(44.0))
                    .gap(px(3.0))
                    .p(px(3.0))
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.control))
                    .flex_shrink_0()
                    .accessibility_label(i18n.t("panel-inspector-tabs"))
                    .child(section_tab(
                        section,
                        focused,
                        Section::Properties,
                        properties_ref,
                        index_ref,
                        palette,
                        i18n,
                    ))
                    .child(section_tab(
                        section,
                        focused,
                        Section::Index,
                        index_ref,
                        properties_ref,
                        palette,
                        i18n,
                    )),
            )
            .child(
                // The old sheet closes from its backdrop or Escape. Keep a
                // focusable close action inside the modal as well, without
                // reserving a third slot in the two-tab rail.
                button(i18n.t("toolbar-close-menu"), move || {
                    state.index_open.set(false)
                })
                .test_id("rton-close-index")
                .element_ref(&close_ref)
                .absolute()
                .top_0()
                .right(px(4.0))
                .w(px(28.0))
                .h(px(17.0))
                .focusable(true)
                .rounded(px(6.0))
                .group()
                .hover(move |style| style.bg(rgb(palette.control_hover)))
                .focus_visible(move |style| {
                    style
                        .inset_ring(px(2.0))
                        .inset_ring_color(rgb(palette.accent))
                })
                .child(
                    icon(CLOSE, palette.muted, 14.0)
                        .opacity(0.0)
                        .group_hover(|style| style.opacity(1.0))
                        .group_focus_visible(|style| style.opacity(1.0)),
                ),
            )
            .child(dynamic(move || match section.get() {
                Section::Properties => properties::panel(state, tab, palette, i18n)
                    .element_ref(&section_ref)
                    .into_element(),
                Section::Index => index_panel(state, tab, palette, i18n, panel_owner)
                    .element_ref(&section_ref)
                    .into_element(),
            }));
        shell::overlay(
            palette,
            (width.get(), motion),
            (i18n.t("panel-inspector-tabs"), i18n.t("toolbar-close-menu")),
            state.index_open,
            move || compact_height(section.get(), tab),
            body,
        )
    })
}

/// The original compact context sheet sizes to its active section, up to
/// the workspace cap. A virtual list does not give the panel its natural
/// height, so use the projected row count plus the original header space.
fn compact_height(section: Section, tab: Option<RtonTab>) -> f32 {
    let index = tab.and_then(|tab| tab.index.get());
    if section == Section::Properties {
        return if index.is_some() { 492.0 } else { 293.0 };
    }
    let Some(index) = index else {
        return 312.0;
    };
    let search = tab.map(|tab| tab.inspector.result.get());
    match search {
        Some(InspectorSearch::Results(result)) if !result.matches.is_empty() => {
            293.0 + results::ROW_HEIGHT * result.matches.len() as f32
        }
        Some(InspectorSearch::Results(_) | InspectorSearch::Error(_)) => 315.0,
        _ => 247.0 + INDEX_ROW_HEIGHT * index.rows.rows.len() as f32,
    }
}

fn section_tab(
    section: LinkedSignal<Section>,
    focused: TabFocus,
    target: Section,
    reference: ElementRef,
    other_ref: ElementRef,
    palette: Palette,
    i18n: I18n,
) -> TabElement {
    let (id, key, glyph) = match target {
        Section::Properties => (
            "rton-inspector-properties-tab",
            "panel-file-properties",
            FILE_ARCHIVE,
        ),
        Section::Index => ("rton-inspector-index-tab", "panel-inspector", LIST_TREE),
    };
    let title = i18n.t(key);
    let selected = move || section.get() == target;
    reference.on_focus_in(move || focused.tab.set(Some(target)));
    reference.on_focus_out(move || {
        if focused.tab.get_untracked() == Some(target) {
            focused.tab.set(None);
        }
    });
    tab()
        .selected(selected)
        .on_press(move || {
            let epoch = focused.elsewhere.get_untracked();
            section.set(target);
            reference.focus();
            spawn(async move {
                let still_requested = || {
                    section.get_untracked() == target
                        && focused.tab.get_untracked() != Some(target)
                        && focused.elsewhere.get_untracked() == epoch
                };
                // Arrow navigation already moves the focus. If a pointer
                // left it on the old tab, release that roving stop and wait
                // for the selected tab to take its place before moving focus.
                // Never retake focus from a control entered in the meantime.
                next_frame().await;
                if !still_requested() {
                    return;
                }
                if focused.tab.get_untracked().is_some() {
                    other_ref.blur();
                    next_frame().await;
                }
                if still_requested() {
                    reference.focus();
                }
            });
        })
        .accessibility_label(title.clone())
        .test_id(id)
        .element_ref(&reference)
        .cursor(Cursor::Pointer)
        .active(|style| style.opacity(0.75))
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .gap(px(7.0))
        .px(px(12.0))
        .rounded(px(12.0))
        .group()
        .transition_colors()
        .duration(160.0)
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(palette.accent))
        })
        .bg(move || {
            if selected() {
                rgb(palette.accent)
            } else {
                rgba(0)
            }
        })
        .child(icon(glyph, palette.accent_text, 16.0))
        .child(
            label(title, 11.0, 750, palette.muted)
                .truncate()
                .transition_colors()
                .duration(160.0)
                .text_color(move || rgb(if selected() { 0x17181a } else { palette.muted }))
                .group_hover(move |style| {
                    style.text_color(move || rgb(if selected() { 0x17181a } else { palette.ink }))
                }),
        )
}

fn index_panel(
    state: RtonWorkspace,
    tab: Option<RtonTab>,
    palette: Palette,
    i18n: I18n,
    panel_owner: Owner,
) -> View {
    let target = tab.map(|tab| Target {
        state,
        tab,
        palette,
        i18n,
        panel_owner,
    });
    // Applied branch updates replace the indexed rows but do not change
    // availability. Keep the native Tree mounted for its focus and scroll.
    let has_index = computed(move || tab.is_some_and(|tab| tab.index.with(Option::is_some)));
    view()
        .test_id("rton-index-panel")
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(10.0))
        .child(index_header::header(tab, palette, i18n))
        .child(tab.map(|tab| {
            dynamic(move || {
                tab.inspector.jump_error.get().map(|error| {
                    label(error, 11.0, 550, palette.error).test_id("rton-index-jump-error")
                })
            })
        }))
        .child(dynamic(move || {
            let Some(target) = target.filter(|_| has_index.get()) else {
                return empty(palette, i18n);
            };
            match target.tab.inspector.result.get() {
                InspectorSearch::Idle => tree_view::rows(target),
                InspectorSearch::Searching => index_notice(
                    palette,
                    i18n.t_args("inspector-searching-scanned", &[("count", "0".into())]),
                    false,
                ),
                InspectorSearch::Error(error) => index_notice(palette, error, true),
                InspectorSearch::Results(result) => results::panel(target, result),
            }
        }))
}

fn empty(palette: Palette, i18n: I18n) -> View {
    card(palette, 4.0)
        .test_id("rton-index-empty")
        .bg(rgb(palette.control))
        .m(px(10.0))
        .p(px(12.0))
        .gap(px(5.0))
        .flex_shrink_0()
        .child(label(i18n.t("inspector-empty-title"), 12.0, 700, palette.ink).line_height(px(18.0)))
        .child(
            label(i18n.t("inspector-empty-body"), 12.0, 400, palette.muted).line_height(px(18.0)),
        )
}

fn index_notice(palette: Palette, message: String, error: bool) -> View {
    card(palette, 16.0)
        .bg(rgb(palette.control).alpha(0.62))
        .p(px(12.0))
        .child(
            card(palette, 4.0)
                .bg(rgb(palette.control))
                .p(px(8.0))
                .child(
                    label(
                        message,
                        12.0,
                        400,
                        if error { palette.error } else { palette.muted },
                    )
                    .font_family(crate::workspaces::rton::MONO_FONT_FAMILY)
                    .line_height(px(18.0))
                    .test_id("rton-index-search-summary"),
                ),
        )
}

#[derive(Clone, Copy)]
struct Target {
    state: RtonWorkspace,
    tab: RtonTab,
    palette: Palette,
    i18n: I18n,
    panel_owner: Owner,
}

impl Target {
    fn jump(self, path: String, action: ElementRef) {
        action.focus();
        self.locate(path);
    }

    fn locate(self, path: String) {
        self.state
            .jump_from_inspector(self.tab, path, self.i18n, self.panel_owner);
    }

    fn set_expanded(self, id: &str, expanded: bool) {
        let requested = self
            .tab
            .inspector
            .expanded
            .with_untracked(|ids| ids.contains(id));
        // The component sees applied worker rows, so a repeated Right key
        // while an expansion is pending must not undo the first request.
        if expanded != requested {
            self.tab.toggle_inspector_path(id.to_owned());
        }
    }
}

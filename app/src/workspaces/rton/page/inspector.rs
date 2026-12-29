//! The same document inspector is either a non-modal editor pane or a sheet.
use nsh_base::{TabElement, tab, tabs};
use nsh_core::prelude::*;

use super::{CLOSE, I18n, Palette, RtonTab, RtonWorkspace, button, icon, label, studio};
use crate::{
    ui::commands,
    workspaces::rton::workspace::{InspectorSearch, InspectorSection as Section},
};

mod index_header;
mod properties;
mod results;
mod shell;
mod tree_projection;
mod tree_view;

const FILE_ARCHIVE: &str = "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z M14 2v6h6 M10 12v-1 M10 15v-1 M10 18h2";
const LIST_TREE: &str = "M9 6h11M12 12h8M12 18h8M4 6v12h4m-4-6h4";
const INDEX_ROW_HEIGHT: f32 = 36.0;

pub(super) fn toggle_button(panel: super::dock::Dock, palette: Palette) -> View {
    studio::toggle(
        palette,
        nsh_core::t!("desk-inspect"),
        LIST_TREE,
        move || panel.docked() || panel.sheet_open(),
        move || panel.toggle(),
    )
    .test_id("rton-toggle-outline")
}

pub(super) fn dock(
    state: RtonWorkspace,
    tab: RtonTab,
    palette: Palette,
    i18n: I18n,
    open: Signal<bool>,
) -> View {
    studio::surface(palette)
        .test_id("rton-inspector-dock")
        .role(AccessibilityRole::Group)
        .label(nsh_core::t!("desk-inspect"))
        .flex_shrink_0()
        .child(body(state, tab, palette, i18n, open, true))
}

pub(super) fn sheet(
    state: RtonWorkspace,
    width: Memo<f32>,
    locale: Signal<&'static str>,
) -> impl IntoElement {
    #[cfg(target_arch = "wasm32")]
    crate::ui::dialog::web_focus::scoped_tabs("[data-testid='rton-inspector-sheet']");
    let motion = crate::sheet_motion::SheetMotion::open(if width.get_untracked() <= 720.0 {
        crate::sheet_motion::Edge::Bottom
    } else {
        crate::sheet_motion::Edge::Right
    });
    dynamic(move || {
        let tab = state.active.get()?;
        let palette = Palette::current();
        let i18n = I18n::new(locale.get());
        Some(shell::overlay(
            palette,
            (width.get(), motion),
            (
                nsh_core::t!("desk-inspect"),
                nsh_core::t!("studio-close-inspector"),
            ),
            state.inspector_sheet_open,
            move || compact_height(tab),
            body(state, tab, palette, i18n, state.inspector_sheet_open, false),
        ))
    })
}

#[derive(Clone, Copy)]
struct TabFocus {
    tab: Signal<Option<Section>>,
    elsewhere: Signal<u64>,
}

fn body(
    state: RtonWorkspace,
    tab: RtonTab,
    palette: Palette,
    i18n: I18n,
    open: Signal<bool>,
    docked: bool,
) -> View {
    // A locate request belongs to the panel, not to a recycled tree row.
    let target = Target {
        state,
        tab,
        palette,
        i18n,
        panel_owner: Owner::current(),
        docked,
    };
    let section = tab.inspector.section;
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
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .p(px(14.0))
        .gap(px(12.0))
        .child(
            view()
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    tabs()
                        .flex_1()
                        .test_id("rton-inspector-tabs")
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .h(px(40.0))
                        .gap(px(2.0))
                        .accessibility_label(i18n.t("panel-inspector-tabs"))
                        .child(section_tab(
                            section,
                            focused,
                            Section::Structure,
                            index_ref,
                            properties_ref,
                            palette,
                            i18n,
                        ))
                        .child(section_tab(
                            section,
                            focused,
                            Section::Properties,
                            properties_ref,
                            index_ref,
                            palette,
                            i18n,
                        )),
                )
                .child(
                    studio::icon_action(
                        palette,
                        nsh_core::t!("studio-close-inspector"),
                        CLOSE,
                        move || open.set(false),
                    )
                    .test_id("rton-close-index")
                    .element_ref(&close_ref)
                    .focus_visible(move |style| {
                        style
                            .inset_ring(px(2.0))
                            .inset_ring_color(rgb(palette.accent_text))
                    }),
                ),
        )
        .child(dynamic(move || match section.get() {
            Section::Structure => index_panel(target).element_ref(&section_ref).into_element(),
            Section::Properties => properties::panel(target)
                .element_ref(&section_ref)
                .into_element(),
        }))
}

// A virtual list has no intrinsic height. Size short sheets to their content
// while leaving the viewport cap and scrolling to the shell.
fn compact_height(tab: RtonTab) -> f32 {
    let index = tab.index.get();
    if tab.inspector.section.get() == Section::Properties {
        return index.map_or(340.0, |index| {
            460.0 + 30.0 * properties::value_kinds(&index.stats).count() as f32
        });
    }
    let Some(index) = index else {
        return 318.0;
    };
    match tab.inspector.result.get() {
        InspectorSearch::Results(result) if !result.matches.is_empty() => {
            194.0 + results::ROW_HEIGHT * result.matches.len() as f32
        }
        InspectorSearch::Results(_) | InspectorSearch::Error(_) => 248.0,
        _ => 166.0 + INDEX_ROW_HEIGHT * index.rows.rows.len() as f32,
    }
}

fn section_tab(
    section: Signal<Section>,
    focused: TabFocus,
    target: Section,
    reference: ElementRef,
    other_ref: ElementRef,
    palette: Palette,
    i18n: I18n,
) -> TabElement {
    let (id, title, glyph) = match target {
        Section::Properties => (
            "rton-inspector-properties-tab",
            i18n.t("panel-file-properties"),
            FILE_ARCHIVE,
        ),
        Section::Structure => (
            "rton-inspector-index-tab",
            nsh_core::t!("studio-outline"),
            LIST_TREE,
        ),
    };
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
        .active(|style| style.opacity(0.82).rounded(px(8.0)))
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .gap(px(6.0))
        .px(px(5.0))
        .rounded_l(move || {
            px(if selected() || target == Section::Structure {
                18.0
            } else {
                8.0
            })
        })
        .rounded_r(move || {
            px(if selected() || target == Section::Properties {
                18.0
            } else {
                8.0
            })
        })
        .group()
        .transition_all()
        .duration(165.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(palette.accent_text))
        })
        .bg(move || {
            if selected() {
                rgb(palette.accent)
            } else {
                rgb(palette.accent_soft)
            }
        })
        .child(when(
            || window().width.0 >= 360.0,
            move || {
                dynamic(move || {
                    icon(
                        glyph,
                        if selected() {
                            Palette::ON_ACCENT
                        } else {
                            palette.accent_text
                        },
                        16.0,
                    )
                })
            },
        ))
        .child(
            label(title, 13.0, 620, palette.on_soft)
                .truncate()
                .transition_colors()
                .duration(165.0)
                .style_when(reduce_motion, |s| s.transition_none())
                .text_color(move || {
                    rgb(if selected() {
                        Palette::ON_ACCENT
                    } else {
                        palette.on_soft
                    })
                })
                .group_hover(move |style| {
                    style.text_color(move || {
                        rgb(if selected() {
                            Palette::ON_ACCENT
                        } else {
                            palette.ink
                        })
                    })
                }),
        )
}

#[derive(Clone, Copy)]
struct Target {
    state: RtonWorkspace,
    tab: RtonTab,
    palette: Palette,
    i18n: I18n,
    panel_owner: Owner,
    docked: bool,
}

impl Target {
    fn jump(self, path: String, action: ElementRef) {
        action.focus();
        self.locate(path);
    }

    fn locate(self, path: String) {
        self.state
            .jump_from_inspector(self.tab, path, self.i18n, self.panel_owner, self.docked);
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

fn index_panel(target: Target) -> View {
    let Target {
        tab, palette, i18n, ..
    } = target;
    // The projection must outlive the final update of any recycled row
    // when editing invalidates the index and unmounts the tree.
    let projection = computed(move || {
        tab.index.with(|index| {
            index.as_ref().map_or_else(Default::default, |index| {
                tree_projection::Projection::from_rows(&index.rows.rows)
            })
        })
    });
    // Updating a branch preserves the mounted tree, scroll and focus.
    let indexed = computed(move || tab.index.with(Option::is_some));
    view()
        .test_id("rton-index-panel")
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(10.0))
        .child(index_header::header(tab, palette, i18n))
        .child(dynamic(move || {
            tab.inspector.jump_error.get().map(|error| {
                label(error, 12.0, 550, palette.error)
                    .test_id("rton-index-jump-error")
                    .number_of_lines(3)
            })
        }))
        .child(dynamic(move || {
            if !indexed.get() {
                return scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(empty(target))
                    .into_element();
            }
            match tab.inspector.result.get() {
                InspectorSearch::Idle => tree_view::rows(target, projection),
                InspectorSearch::Searching => index_notice(
                    palette,
                    i18n.t_args("inspector-searching-scanned", &[("count", "0".into())]),
                    false,
                ),
                InspectorSearch::Error(error) => index_notice(palette, error, true),
                InspectorSearch::Results(result) => results::panel(target, result),
            }
            .into_element()
        }))
}

fn empty(target: Target) -> View {
    let Target {
        state,
        palette,
        i18n,
        ..
    } = target;
    view()
        .test_id("rton-index-empty")
        .rounded(px(18.0))
        .bg(rgb(palette.control))
        .p(px(16.0))
        .gap(px(12.0))
        .flex_shrink_0()
        .child(dynamic(move || {
            if !target.docked
                && let Some(error) = state.validation_error(target.tab)
            {
                return label(error, 13.0, 520, palette.error)
                    .role(AccessibilityRole::Alert)
                    .test_id("rton-inspector-validation-error")
                    .line_height(px(20.0));
            }
            label(
                nsh_core::t!("studio-index-description"),
                13.0,
                470,
                palette.muted,
            )
            .line_height(px(20.0))
        }))
        .child(
            studio::action(
                palette,
                nsh_core::t!("studio-update-index"),
                commands::CHECK,
                true,
                move || state.validate(i18n),
            )
            .self_start()
            .disabled(move || state.busy.get())
            .test_id("rton-refresh-index"),
        )
}

fn index_notice(palette: Palette, message: String, error: bool) -> View {
    view()
        .rounded(px(16.0))
        .bg(rgb(palette.control))
        .p(px(14.0))
        .child(
            label(
                message,
                13.0,
                470,
                if error { palette.error } else { palette.muted },
            )
            .line_height(px(19.0))
            .test_id("rton-index-search-summary"),
        )
}

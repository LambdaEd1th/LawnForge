use std::sync::Arc;

use nsh_base::{SelectValue, TabElement, TreeEntry, input, tab, tabs, tree};
use nsh_core::prelude::*;
use rton_editor_core::{INSPECTOR_QUERY_LIMIT, ValueRow, ValueSearchResult, ValueStats};

use super::{CLOSE, I18n, Palette, RtonTab, RtonWorkspace, button, card, icon, label};
use crate::workspaces::rton::workspace::InspectorSearch;

mod shell;
mod tree_projection;

const FILE_ARCHIVE: &str = "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z M14 2v6h6 M10 12v-1 M10 15v-1 M10 18h2";
const LIST_TREE: &str = "M9 6h11M12 12h8M12 18h8M4 6v12h4m-4-6h4";
const SEARCH: &str = "M21 21l-4.3-4.3M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0Z";
const ACTIVITY: &str = "M3 12h4l3-7 4 14 3-7h4";
const CHEVRON_RIGHT: &str = "m9 6 6 6-6 6";
const CHEVRON_DOWN: &str = "m6 9 6 6 6-6";
const INDEX_ROW_HEIGHT: f32 = 28.0;
const MATCH_ROW_HEIGHT: f32 = 44.0;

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
    let section = signal(Section::Properties);
    effect(move || {
        let _active = state.active.get();
        section.set(Section::Properties);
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
            .p(px(16.0))
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .flex_shrink_0()
                    .child(
                        tabs()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex_row()
                            .gap(px(5.0))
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
                        button(i18n.t("toolbar-close-menu"), move || {
                            state.index_open.set(false)
                        })
                        .test_id("rton-close-index")
                        .element_ref(&close_ref)
                        .w(px(28.0))
                        .h(px(28.0))
                        .flex_shrink_0()
                        .focusable(true)
                        .rounded(px(6.0))
                        .hover(move |style| style.bg(rgb(palette.control_hover)))
                        .child(icon(CLOSE, palette.muted, 14.0)),
                    ),
            )
            .child(dynamic(move || match section.get() {
                Section::Properties => properties(state, tab, palette, i18n)
                    .element_ref(&section_ref)
                    .into_element(),
                Section::Index => index_panel(state, tab, palette, i18n, panel_owner)
                    .element_ref(&section_ref)
                    .into_element(),
            }));
        shell::overlay(
            palette,
            (width.get(), motion),
            i18n.t("panel-inspector-tabs"),
            state.index_open,
            properties_ref,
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
            293.0 + MATCH_ROW_HEIGHT * result.matches.len() as f32
        }
        Some(InspectorSearch::Results(_) | InspectorSearch::Error(_)) => 315.0,
        _ => 247.0 + INDEX_ROW_HEIGHT * index.rows.rows.len() as f32,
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
        .gap(px(5.0))
        .px(px(4.0))
        .border_1()
        .border_color(rgb(palette.border))
        .rounded(px(12.0))
        .bg(move || {
            rgb(if selected() {
                palette.accent_soft
            } else {
                palette.control
            })
        })
        .child(icon(glyph, palette.accent_text, 14.0))
        .child(label(title, 11.0, 700, palette.ink).number_of_lines(1))
}

fn properties(state: RtonWorkspace, tab: Option<RtonTab>, palette: Palette, i18n: I18n) -> Scroll {
    scroll()
        .test_id("rton-inspector-properties")
        .flex_1()
        .min_h(px(0.0))
        .child(
            view()
                .gap(px(10.0))
                .child(section_header(
                    palette,
                    FILE_ARCHIVE,
                    i18n.t("panel-file-properties"),
                    i18n.t("panel-current-file"),
                ))
                .child(dynamic(move || {
                    let absent = || i18n.t("summary-no-output");
                    card(palette, 16.0)
                        .bg(rgb(palette.surface))
                        .p(px(10.0))
                        .gap(px(5.0))
                        .child(property(
                            palette,
                            "rton-inspector-property-name",
                            i18n.t("panel-name"),
                            tab.map_or_else(absent, |tab| tab.name.get().to_string()),
                        ))
                        .child(property(
                            palette,
                            "rton-inspector-property-input",
                            i18n.t("panel-input"),
                            tab.map_or_else(absent, |tab| state.inspector_input(tab, i18n)),
                        ))
                        .child(property(
                            palette,
                            "rton-inspector-property-output",
                            i18n.t("panel-output"),
                            tab.map_or_else(absent, |tab| state.inspector_output(tab, i18n)),
                        ))
                }))
                .child(dynamic(move || {
                    tab.and_then(|tab| tab.index.get())
                        .map(|index| stats_grid(&index.stats, palette, i18n))
                })),
        )
}

fn section_header(palette: Palette, glyph: &str, title: String, subtitle: String) -> View {
    card(palette, 16.0)
        .bg(rgb(palette.control))
        .p(px(12.0))
        .gap(px(3.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(icon(glyph, palette.accent_text, 16.0))
                .child(label(title, 15.0, 700, palette.ink)),
        )
        .child(label(subtitle, 11.0, 500, palette.muted))
}

fn property(palette: Palette, id: &'static str, title: String, value: String) -> View {
    view()
        .flex_row()
        .gap(px(9.0))
        .p(px(7.0))
        .rounded(px(9.0))
        .bg(rgb(palette.control))
        .child(
            label(title, 11.0, 550, palette.muted)
                .w(px(60.0))
                .flex_shrink_0(),
        )
        .child(label(value, 12.0, 600, palette.ink).flex_1().test_id(id))
}

fn stats_grid(stats: &ValueStats, palette: Palette, i18n: I18n) -> View {
    let stat = |id: &'static str, key: &str, count: usize| {
        card(palette, 9.0)
            .bg(rgb(palette.control))
            .flex_1()
            .p(px(8.0))
            .gap(px(2.0))
            .child(label(i18n.t(key), 11.0, 550, palette.muted))
            .child(label(count.to_string(), 14.0, 700, palette.ink).test_id(id))
    };
    card(palette, 16.0)
        .bg(rgb(palette.surface))
        .p(px(10.0))
        .gap(px(7.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .child(icon(ACTIVITY, palette.accent_text, 15.0))
                .child(label(i18n.t("panel-stats"), 13.0, 700, palette.ink)),
        )
        .child(
            view()
                .flex_row()
                .gap(px(6.0))
                .child(stat(
                    "rton-inspector-stat-nodes",
                    "stats-nodes",
                    stats.nodes,
                ))
                .child(stat(
                    "rton-inspector-stat-objects",
                    "stats-objects",
                    stats.objects,
                )),
        )
        .child(
            view()
                .flex_row()
                .gap(px(6.0))
                .child(stat(
                    "rton-inspector-stat-arrays",
                    "stats-arrays",
                    stats.arrays,
                ))
                .child(stat(
                    "rton-inspector-stat-depth",
                    "stats-depth",
                    stats.max_depth,
                )),
        )
}

fn index_panel(
    state: RtonWorkspace,
    tab: Option<RtonTab>,
    palette: Palette,
    i18n: I18n,
    panel_owner: Owner,
) -> View {
    view()
        .test_id("rton-index-panel")
        .flex_1()
        .min_h(px(0.0))
        .gap(px(8.0))
        .child(section_header(
            palette,
            LIST_TREE,
            i18n.t("panel-inspector"),
            "RtonValue".into(),
        ))
        .child(tab.map(|tab| search_box(tab, palette, i18n)))
        .child(tab.map(|tab| {
            dynamic(move || {
                tab.inspector.jump_error.get().map(|error| {
                    label(error, 11.0, 550, palette.error).test_id("rton-index-jump-error")
                })
            })
        }))
        .child(tab.map_or_else(
            || empty(palette, i18n).into_element(),
            |tab| {
                let target = Target {
                    state,
                    tab,
                    palette,
                    i18n,
                    panel_owner,
                };
                let has_index = computed(move || tab.index.with(Option::is_some));
                dynamic(move || {
                    if !has_index.get() {
                        return empty(palette, i18n);
                    }
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .gap(px(6.0))
                        .child(dynamic(move || {
                            tab.index.with(|index| {
                                index.as_ref().map(|index| {
                                    label(
                                        format!("{}: {}", i18n.t("stats-nodes"), index.stats.nodes),
                                        12.0,
                                        700,
                                        palette.ink,
                                    )
                                    .test_id("rton-index-count")
                                })
                            })
                        }))
                        .child(dynamic(move || match tab.inspector.result.get() {
                            InspectorSearch::Idle => index_rows(target).into_element(),
                            InspectorSearch::Searching => label(
                                i18n.t_args(
                                    "inspector-searching-scanned",
                                    &[("count", "0".into())],
                                ),
                                11.0,
                                550,
                                palette.muted,
                            )
                            .test_id("rton-index-search-summary")
                            .into_element(),
                            InspectorSearch::Error(error) => label(error, 11.0, 550, palette.error)
                                .test_id("rton-index-search-summary")
                                .into_element(),
                            InspectorSearch::Results(result) => {
                                matches(target, result).into_element()
                            }
                        }))
                })
                .into_element()
            },
        ))
}

fn empty(palette: Palette, i18n: I18n) -> View {
    view()
        .gap(px(6.0))
        .child(label(
            i18n.t("inspector-empty-title"),
            12.0,
            700,
            palette.ink,
        ))
        .child(label(
            i18n.t("inspector-empty-body"),
            11.0,
            500,
            palette.muted,
        ))
}

fn search_box(tab: RtonTab, palette: Palette, i18n: I18n) -> View {
    let hint = i18n.t("inspector-search-placeholder");
    let inspector = tab.inspector;
    let composing = signal(false);
    card(palette, 14.0)
        .bg(rgb(palette.control))
        .flex_row()
        .items_center()
        .h(px(38.0))
        .flex_shrink_0()
        .pl(px(9.0))
        .pr(px(4.0))
        .child(icon(SEARCH, palette.faint, 15.0))
        // Keep the input mounted while searching so typing and composition are
        // not interrupted by a pending or completed worker result.
        .child(
            input()
                .test_id("rton-index-search")
                .placeholder(hint.clone())
                .label(hint)
                .value(move || inspector.query.get())
                .on_change(move |value: &str| tab.search_inspector(value.to_owned()))
                .on_composition_change(move |event: &Composition| composing.set(event.composing))
                .on_key_press(move |key: &str| {
                    if key == "Escape" && !composing.get_untracked() {
                        tab.search_inspector(String::new());
                    }
                })
                .max_length(INSPECTOR_QUERY_LIMIT as u32)
                .disabled(move || tab.index.with(Option::is_none))
                .flex_1()
                .min_w(px(0.0))
                .h(px(32.0))
                .px(px(8.0))
                .rounded(px(8.0))
                .bg(rgba(0))
                .text_color(rgb(palette.ink))
                .text_size(px(12.0)),
        )
        .child(when(
            move || inspector.query.with(|query| !query.is_empty()),
            move || {
                button(i18n.t("inspector-clear-search"), move || {
                    tab.search_inspector(String::new())
                })
                .test_id("rton-index-clear")
                .focusable(true)
                .w(px(28.0))
                .h(px(28.0))
                .rounded(px(7.0))
                .hover(move |style| style.bg(rgb(palette.control_hover)))
                .child(label("×", 15.0, 650, palette.muted))
            },
        ))
}

#[derive(Clone, Copy)]
struct Target {
    state: RtonWorkspace,
    tab: RtonTab,
    palette: Palette,
    i18n: I18n,
    panel_owner: Owner,
}

fn index_rows(target: Target) -> View {
    let index = target.tab.index;
    let inspector = target.tab.inspector;
    let palette = target.palette;
    let projection = computed(move || {
        index.with(|index| {
            index.as_ref().map_or_else(Default::default, |index| {
                tree_projection::Projection::from_rows(&index.rows.rows)
            })
        })
    });
    card(palette, 16.0)
        .bg(rgb(palette.surface))
        .flex_1()
        .min_h(px(0.0))
        .overflow_hidden()
        .accessibility_state(move || AccessibilityState {
            busy: inspector.tree_pending.get(),
            ..Default::default()
        })
        .child(dynamic(move || {
            inspector.tree_error.get().map(|error| {
                label(error, 11.0, 550, palette.error)
                    .px(px(8.0))
                    .pt(px(6.0))
                    .test_id("rton-index-tree-error")
            })
        }))
        .child(
            tree()
                .items(move || projection.with(|projection| projection.items.clone()))
                .expanded(move || Some(projection.with(|projection| projection.expanded.clone())))
                .selected(move || SelectValue::from(inspector.selected_path.get()))
                .on_expand(move |id: &SharedString| target.set_expanded(id, true))
                .on_collapse(move |id: &SharedString| target.set_expanded(id, false))
                .on_selected_change(move |id: &SharedString| {
                    inspector.selected_path.set(id.to_string());
                })
                .on_action(move |id: &SharedString| target.locate(id.to_string()))
                .render_item(move |entry: &TreeEntry| {
                    let id = entry.id.clone();
                    // The component keeps an equal TreeEntry during branch
                    // updates; a matching row memo keeps the focused controls.
                    let row = computed(move || projection.with(|tree| tree.rows.get(&id).cloned()));
                    dynamic(move || row.get().map_or_else(view, |row| target.tree_row(row)))
                })
                .flex_1()
                .min_h(px(0.0))
                .accessibility_label(target.i18n.t("panel-inspector"))
                .item_class("h-7 shrink-0 focus-visible:outline-2 focus-visible:-outline-offset-2")
                .test_id("rton-index-rows"),
        )
        .child(when(
            move || index.with(|value| value.as_ref().is_some_and(|i| i.rows.truncated)),
            move || {
                label(
                    target.i18n.t("value-tree-truncated"),
                    11.0,
                    550,
                    palette.muted,
                )
                .px(px(8.0))
                .py(px(6.0))
                .test_id("rton-index-truncated")
            },
        ))
}

fn matches(target: Target, result: Arc<ValueSearchResult>) -> View {
    let count = result.matches.len().to_string();
    let scanned = result.scanned.to_string();
    let i18n = target.i18n;
    let summary = if result.capped {
        i18n.t_args("inspector-capped", &[("limit", count)])
    } else if !result.done {
        i18n.t("inspector-scan-limited")
    } else if result.matches.is_empty() {
        i18n.t("inspector-no-matches")
    } else {
        i18n.t_args(
            "inspector-done-summary",
            &[("matches", count), ("scanned", scanned)],
        )
    };
    let keys = result
        .matches
        .iter()
        .map(|hit| hit.path.clone())
        .collect::<Vec<_>>();
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(5.0))
        .child(label(summary, 11.0, 600, target.palette.muted).test_id("rton-index-search-summary"))
        .child(
            virtual_list(result.matches.len(), move |position| {
                let result = result.clone();
                let hit = computed(move || result.matches.get(position.index()).cloned());
                dynamic(move || {
                    hit.get().map_or_else(view, |hit| {
                        target.match_row(hit.path, hit.display_path, hit.preview)
                    })
                })
            })
            .keys(move || keys.clone())
            .estimated_item_size(px(MATCH_ROW_HEIGHT))
            .flex_1()
            .min_h(px(0.0))
            .test_id("rton-index-matches"),
        )
}

impl Target {
    fn tree_row(self, row: ValueRow) -> View {
        let palette = self.palette;
        let inspector = self.tab.inspector;
        let container = row.child_count > 0;
        let depth = row.depth;
        let path = SharedString::from(row.path);
        let selection_path = path.clone();
        let disclosure_path = path.clone();
        let selected = computed(move || {
            inspector
                .selected_path
                .with(|s| s.as_str() == selection_path.as_str())
        });
        let expanded = computed(move || {
            inspector
                .expanded
                .with(|ids| ids.contains(disclosure_path.as_str()))
        });
        let title = if path.as_str() == "$" {
            "$".to_owned()
        } else {
            row.label
        };
        let description = if container {
            row.child_count.to_string()
        } else {
            row.preview
        };
        let action = element_ref();
        view()
            .test_id("rton-index-row")
            // NSH's default row press selects AND toggles a folder. Consume
            // presses in the gap without exposing a second button.
            .role(AccessibilityRole::Group)
            .focusable(false)
            .on_press(|| {})
            .flex_row()
            .items_center()
            .h(px(INDEX_ROW_HEIGHT))
            .mx(px(5.0))
            .pl(px(4.0 + depth.min(10) as f32 * 13.0))
            .pr(px(5.0))
            .gap(px(5.0))
            .rounded(px(7.0))
            .bg(move || {
                rgb(if selected.get() {
                    palette.accent_soft
                } else {
                    palette.surface
                })
            })
            .child(if container {
                let toggle = path.clone();
                let disclosure = element_ref();
                button(path.clone(), move || {
                    disclosure.focus();
                    self.tab.toggle_inspector_path(toggle.to_string());
                })
                .test_id("rton-index-disclosure")
                .element_ref(&disclosure)
                .accessibility_state(move || AccessibilityState {
                    expanded: Some(expanded.get()),
                    ..Default::default()
                })
                .focusable(true)
                .h(px(24.0))
                .w(px(22.0))
                .flex_shrink_0()
                .rounded(px(5.0))
                .hover(move |style| style.bg(rgb(palette.control_hover)))
                .child(dynamic(move || {
                    icon(
                        if expanded.get() {
                            CHEVRON_DOWN
                        } else {
                            CHEVRON_RIGHT
                        },
                        palette.muted,
                        12.0,
                    )
                }))
            } else {
                view().w(px(22.0)).flex_shrink_0()
            })
            .child(
                button(title.clone(), move || {
                    self.jump(path.to_string(), action);
                })
                .test_id("rton-index-select-path")
                .element_ref(&action)
                .focusable(true)
                .flex_1()
                .min_w(px(0.0))
                .h(px(24.0))
                .gap(px(6.0))
                .px(px(4.0))
                .rounded(px(6.0))
                .justify_start()
                .hover(move |style| style.bg(rgb(palette.control_hover)))
                .focus_visible(move |style| {
                    style
                        .outline(px(2.0))
                        .outline_offset(px(-2.0))
                        .outline_color(rgb(palette.accent_text))
                })
                .child(
                    label(title, 12.0, 650, palette.ink)
                        .flex_shrink_0()
                        .max_w(percentage(0.45))
                        .number_of_lines(1),
                )
                .child(
                    label(row.kind, 10.0, 600, palette.accent_text)
                        .flex_shrink_0()
                        .max_w(percentage(0.33))
                        .number_of_lines(1),
                )
                .child(
                    label(description, 11.0, 500, palette.muted)
                        .flex_1()
                        .text_right()
                        .number_of_lines(1),
                ),
            )
    }

    fn match_row(self, path: String, title: String, preview: String) -> View {
        let palette = self.palette;
        let action = element_ref();
        button(title.clone(), move || {
            self.jump(path.clone(), action);
        })
        .element_ref(&action)
        .focusable(true)
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(-2.0))
                .outline_color(rgb(palette.accent_text))
        })
        .test_id("rton-index-match")
        .h(px(MATCH_ROW_HEIGHT))
        .px(px(6.0))
        .rounded(px(7.0))
        .flex_col()
        .items_stretch()
        .justify_center()
        .gap(px(1.0))
        .child(label(title, 12.0, 650, palette.ink).number_of_lines(1))
        .child(label(preview, 10.0, 550, palette.muted).number_of_lines(1))
    }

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

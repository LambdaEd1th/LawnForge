use std::sync::Arc;

use nsh_base::input;
use nsh_core::prelude::*;
use rton_editor_core::{INSPECTOR_QUERY_LIMIT, ValueSearchResult};

use super::{I18n, Palette, RtonTab, RtonWorkspace, Surface, button, label, sheet};
use crate::rton_workspace::{Index, InspectorSearch};

pub(super) fn panel(
    state: RtonWorkspace,
    width: Memo<f32>,
    locale: Signal<&'static str>,
) -> impl IntoElement {
    dynamic(move || {
        let tab = state.active.get();
        let palette = Palette::current();
        let i18n = I18n::new(locale.get());
        let body = view()
            .test_id("rton-index-panel")
            .flex_1()
            .min_h(px(0.0))
            .gap(px(8.0))
            .child(tab.map(|tab| search_box(tab, palette, i18n)))
            .child(tab.map(|tab| {
                dynamic(move || {
                    tab.inspector.jump_error.get().map(|error| {
                        label(error, 11.0, 550, palette.error).test_id("rton-index-jump-error")
                    })
                })
            }))
            .child(dynamic(move || {
                let Some(tab) = tab else {
                    return empty(palette, i18n);
                };
                let Some(index) = tab.index.get() else {
                    return empty(palette, i18n);
                };
                let target = Target {
                    state,
                    tab,
                    palette,
                    i18n,
                };
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .gap(px(8.0))
                    .child(
                        label(
                            format!("{}: {}", i18n.t("stats-nodes"), index.stats.nodes),
                            12.0,
                            700,
                            palette.ink,
                        )
                        .test_id("rton-index-count"),
                    )
                    .child(match tab.inspector.result.get() {
                        InspectorSearch::Idle => index_rows(target, index).into_element(),
                        InspectorSearch::Searching => label(
                            i18n.t_args("inspector-searching-scanned", &[("count", "0".into())]),
                            11.0,
                            550,
                            palette.muted,
                        )
                        .test_id("rton-index-search-summary")
                        .into_element(),
                        InspectorSearch::Error(error) => label(error, 11.0, 550, palette.error)
                            .test_id("rton-index-search-summary")
                            .into_element(),
                        InspectorSearch::Results(result) => matches(target, result).into_element(),
                    })
            }));
        sheet(
            palette,
            width.get(),
            false,
            i18n.t("panel-inspector"),
            state.index_open,
            i18n,
            body,
        )
    })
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
    view()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        // Keep the input mounted while searching so typing and composition are
        // not interrupted by a pending or completed worker result.
        .child(
            input()
                .test_id("rton-index-search")
                .placeholder(hint.clone())
                .label(hint)
                .value(move || inspector.query.get())
                .on_change(move |value: &str| tab.search_inspector(value.to_owned()))
                .max_length(INSPECTOR_QUERY_LIMIT as u32)
                .disabled(move || tab.index.with(Option::is_none))
                .flex_1()
                .min_w(px(0.0))
                .h(px(32.0))
                .px(px(8.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.control))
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
}

fn index_rows(target: Target, index: Arc<Index>) -> impl IntoElement {
    virtual_list(index.rows.rows.len(), move |position| {
        index
            .rows
            .rows
            .get(position.index())
            .map_or_else(view, |row| {
                target.row(
                    row.path.clone(),
                    row.label.clone(),
                    row.preview.clone(),
                    row.depth,
                    false,
                )
            })
    })
    .estimated_item_size(px(35.0))
    .flex_1()
    .min_h(px(0.0))
    .test_id("rton-index-rows")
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
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(5.0))
        .child(label(summary, 11.0, 600, target.palette.muted).test_id("rton-index-search-summary"))
        .child(
            virtual_list(result.matches.len(), move |position| {
                result
                    .matches
                    .get(position.index())
                    .map_or_else(view, |hit| {
                        target.row(
                            hit.path.clone(),
                            hit.display_path.clone(),
                            hit.preview.clone(),
                            0,
                            true,
                        )
                    })
            })
            .estimated_item_size(px(44.0))
            .flex_1()
            .min_h(px(0.0))
            .test_id("rton-index-matches"),
        )
}

impl Target {
    fn row(
        self,
        path: String,
        title: String,
        preview: String,
        depth: usize,
        matched: bool,
    ) -> View {
        let palette = self.palette;
        let row = if self
            .tab
            .surface
            .with_untracked(Surface::mode)
            .text_format()
            .is_some()
        {
            button(title.clone(), move || {
                self.state
                    .jump_from_inspector(self.tab, path.clone(), self.i18n)
            })
            .focusable(true)
            .hover(move |style| style.bg(rgb(palette.control_hover)))
            .focus_visible(move |style| {
                style
                    .outline(px(2.0))
                    .outline_offset(px(-2.0))
                    .outline_color(rgb(palette.accent_text))
            })
        } else {
            view()
        };
        row.test_id(if matched {
            "rton-index-match"
        } else {
            "rton-index-row"
        })
        .h(px(if matched { 44.0 } else { 35.0 }))
        .px(px(6.0))
        .pl(px(6.0 + (depth.min(8) * 8) as f32))
        .rounded(px(7.0))
        .flex_col()
        .items_stretch()
        .justify_center()
        .gap(px(1.0))
        .child(label(title, 12.0, 650, palette.ink).number_of_lines(1))
        .child(label(preview, 10.0, 550, palette.muted).number_of_lines(1))
    }
}

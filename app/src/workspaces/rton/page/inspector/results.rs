//! A virtual results list with a full-width path above each value preview.

use std::sync::Arc;

use nsh_core::prelude::*;
use rton_editor_core::{ValueSearchMatch, ValueSearchResult};

use super::{Target, button, index_notice, label};
use crate::workspaces::rton::MONO_FONT_FAMILY;

pub(super) const ROW_HEIGHT: f32 = 56.0;

pub(super) fn panel(target: Target, result: Arc<ValueSearchResult>) -> View {
    let palette = target.palette;
    let i18n = target.i18n;
    if result.matches.is_empty() {
        let message = if result.done {
            i18n.t("inspector-no-matches")
        } else {
            i18n.t("inspector-scan-limited")
        };
        return index_notice(palette, message, false);
    }

    let count = result.matches.len().to_string();
    let summary = if result.capped {
        i18n.t_args("inspector-capped", &[("limit", count)])
    } else if result.done {
        i18n.t_args(
            "inspector-done-summary",
            &[("matches", count), ("scanned", result.scanned.to_string())],
        )
    } else {
        // A result from the bounded worker is terminal even if its scan was
        // cut short. Only the pending search state can say it is searching.
        i18n.t("inspector-scan-limited")
    };
    let keys = result
        .matches
        .iter()
        .map(|hit| hit.path.clone())
        .collect::<Vec<_>>();
    view()
        .test_id("rton-index-results-card")
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(
            label(summary, 12.0, 560, palette.muted)
                .test_id("rton-index-search-summary")
                .px(px(8.0))
                .line_height(px(18.0))
                .flex_shrink_0(),
        )
        .child(
            list(result.matches.len(), move |position| {
                let result = result.clone();
                let hit = computed(move || result.matches.get(position.index()).cloned());
                dynamic(move || hit.get().map_or_else(view, |hit| row(target, hit)))
            })
            .keys(move || keys.clone())
            .estimated_item_size(px(ROW_HEIGHT))
            .flex_1()
            .min_h(px(0.0))
            .test_id("rton-index-matches"),
        )
}

fn row(target: Target, hit: ValueSearchMatch) -> View {
    let palette = target.palette;
    let ValueSearchMatch {
        path,
        display_path,
        preview,
    } = hit;
    let action = element_ref();
    view()
        .test_id("rton-index-match-row")
        .h(px(ROW_HEIGHT))
        .py(px(2.0))
        .child(
            button(display_path.clone(), move || {
                target.jump(path.clone(), action)
            })
            .test_id("rton-index-match")
            .element_ref(&action)
            .focusable(true)
            .h_full()
            .min_w(px(0.0))
            .flex_col()
            .items_start()
            .justify_center()
            .gap(px(2.0))
            .px(px(12.0))
            .rounded(px(14.0))
            .bg(rgb(palette.control))
            .hover(move |style| style.bg(rgb(palette.accent_soft)))
            .focus_visible(move |style| {
                style
                    .inset_ring(px(2.0))
                    .inset_ring_color(rgb(palette.accent_text))
            })
            .child(
                mono(display_path.clone(), palette.accent_text)
                    .test_id("rton-index-match-path")
                    .font_weight(FontWeight(600))
                    .tooltip(crate::ui::tooltip(display_path)),
            )
            .child(
                mono(preview.clone(), palette.ink)
                    .test_id("rton-index-match-preview")
                    .tooltip(crate::ui::tooltip(preview)),
            ),
        )
}

fn mono(value: String, color: u32) -> Text {
    text(SharedString::from(value))
        .font_family(MONO_FONT_FAMILY)
        .text_size(px(12.0))
        .line_height(px(18.0))
        .font_weight(FontWeight(400))
        .text_color(rgb(color))
        .w_full()
        .truncate()
        .min_w(px(0.0))
}

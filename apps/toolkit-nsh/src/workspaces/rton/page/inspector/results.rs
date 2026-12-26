//! Inspector results use the legacy bordered rail and a recycled row list.

use std::sync::Arc;

use nsh_core::prelude::*;
use rton_editor_core::{ValueSearchMatch, ValueSearchResult};

use super::{Target, button, card};
use crate::workspaces::rton::MONO_FONT_FAMILY;

pub(super) const ROW_HEIGHT: f32 = 44.0;

pub(super) fn panel(target: Target, result: Arc<ValueSearchResult>) -> View {
    let palette = target.palette;
    let i18n = target.i18n;
    let rail = card(palette, 16.0)
        .test_id("rton-index-results-card")
        .bg(rgb(palette.control).alpha(0.62))
        .flex_1()
        .min_h(px(0.0))
        .overflow_hidden()
        .p(px(12.0))
        .gap(px(6.0));

    if result.matches.is_empty() {
        let message = if result.done {
            i18n.t("inspector-no-matches")
        } else {
            i18n.t("inspector-scan-limited")
        };
        return rail.child(
            card(palette, 4.0)
                .test_id("rton-index-search-summary")
                .bg(rgb(palette.control))
                .m(px(10.0))
                .p(px(12.0))
                .flex_shrink_0()
                .child(mono(
                    message,
                    if palette.dark { 0xd9a441 } else { 0xa56900 },
                )),
        );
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
    rail.child(
        card(palette, 4.0)
            .test_id("rton-index-search-summary")
            .bg(rgb(if palette.dark {
                palette.control
            } else {
                palette.card
            }))
            .p(px(8.0))
            .flex_shrink_0()
            .child(mono(format!("{summary} · {}", result.query), palette.muted)),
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
    let focus_color = if palette.dark {
        rgb(0x62e0d3).alpha(0.4)
    } else {
        rgb(0x33ccbb).alpha(0.28)
    };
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
            .gap(px(8.0))
            .p(px(4.0))
            .rounded(px(4.0))
            .group()
            .hover(move |style| style.bg(rgb(palette.accent_soft)))
            .child(
                mono(display_path, palette.accent_text)
                    .test_id("rton-index-match-path")
                    .number_of_lines(1)
                    .truncate()
                    .flex_1()
                    .flex_grow(0.45)
                    .min_w(px(80.0))
                    .hover(|style| style.underline())
                    .group_focus_visible(move |style| {
                        style
                            .outline(px(1.0))
                            .outline_offset(px(1.0))
                            .outline_color(focus_color)
                    }),
            )
            .child(
                mono(preview, palette.muted)
                    .test_id("rton-index-match-preview")
                    .number_of_lines(1)
                    .truncate()
                    .flex_1(),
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
        .min_w(px(0.0))
}

//! Document metadata and statistics for the active revision.
use crate::ui::studio;
use nsh_core::prelude::*;
use rton_editor_core::ValueStats;

use super::{FILE_ARCHIVE, I18n, Palette, Target, empty, icon, label};

const ACTIVITY: &str = "M3 12h4l3-7 4 14 3-7h4";

pub(super) fn panel(target: Target) -> Scroll {
    let Target {
        state,
        tab,
        palette,
        i18n,
        ..
    } = target;
    effect(move || state.request_inspector_output_size(tab));
    scroll()
        .test_id("rton-inspector-properties")
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(
            view()
                .gap(px(16.0))
                .child(dynamic(move || metadata(target)))
                .child(dynamic(move || {
                    let Some(index) = tab.index.get() else {
                        return empty(target);
                    };
                    view()
                        .gap(px(16.0))
                        .child(statistics(&index.stats, palette, i18n))
                        .child(distribution(&index.stats, palette, i18n))
                })),
        )
}

fn metadata(target: Target) -> View {
    let Target {
        state,
        tab,
        palette: p,
        i18n,
        ..
    } = target;
    let name = tab.name.get().to_string();
    view()
        .test_id("rton-inspector-properties-metadata")
        .flex_shrink_0()
        .bg(rgb(p.control))
        .rounded(px(18.0))
        .p(px(14.0))
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    view()
                        .size(px(36.0))
                        .flex_shrink_0()
                        .rounded(px(12.0))
                        .bg(rgb(p.accent_soft))
                        .items_center()
                        .justify_center()
                        .child(icon(FILE_ARCHIVE, p.on_soft, 19.0)),
                )
                .child(
                    label(name.clone(), 15.0, 660, p.ink)
                        .test_id("rton-inspector-property-name")
                        .role(AccessibilityRole::Header)
                        .label(name.clone())
                        .tooltip(crate::ui::tooltip(name))
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate(),
                ),
        )
        .child(property(
            p,
            "rton-inspector-property-input",
            i18n.t("panel-input"),
            state.inspector_input(tab, i18n),
        ))
        .child(property(
            p,
            "rton-inspector-property-output",
            i18n.t("panel-output"),
            state.inspector_output(tab, i18n),
        ))
}

fn property(p: Palette, id: &'static str, title: String, value: String) -> View {
    view()
        .flex_row()
        .items_baseline()
        .min_h(px(20.0))
        .gap(px(12.0))
        .child(
            label(title, 12.0, 460, p.muted)
                .line_height(px(18.0))
                .flex_shrink_0(),
        )
        .child(
            label(value.clone(), 13.0, 610, p.ink)
                .test_id(id)
                .tooltip(crate::ui::tooltip(value.clone()))
                .role(AccessibilityRole::Text)
                .accessible(true)
                .label(value)
                .line_height(px(20.0))
                .text_right()
                .min_w(px(0.0))
                .flex_1(),
        )
}

fn statistics(stats: &ValueStats, p: Palette, i18n: I18n) -> View {
    let stat = |id: &'static str, key: &str, count: usize, ratio: bool| {
        view()
            .test_id("rton-inspector-stat-cell")
            .rounded(px(16.0))
            .bg(rgb(if ratio { p.control } else { p.accent_soft }))
            .flex_1()
            .min_w(px(0.0))
            .h(px(if ratio { 76.0 } else { 64.0 }))
            .px(px(12.0))
            .justify_center()
            .gap(px(4.0))
            .child(
                label(
                    i18n.t(key),
                    12.0,
                    520,
                    if ratio { p.muted } else { p.on_soft },
                )
                .line_height(px(16.0))
                .truncate(),
            )
            .child(
                label(
                    count.to_string(),
                    21.0,
                    680,
                    if ratio { p.ink } else { p.on_soft },
                )
                .test_id(id)
                .line_height(px(24.0))
                .tabular_nums()
                .number_of_lines(1),
            )
            .child(ratio.then(|| {
                studio::meter(p, count as u64, stats.nodes as u64, p.accent)
                    .h(px(6.0))
                    .bg(rgb(p.tool_surface()))
            }))
    };
    view()
        .test_id("rton-inspector-properties-stats")
        .flex_shrink_0()
        .gap(px(6.0))
        .child(studio::heading(p, ACTIVITY, i18n.t("panel-stats")).mb(px(4.0)))
        .child(
            view()
                .flex_row()
                .gap(px(6.0))
                .child(stat(
                    "rton-inspector-stat-nodes",
                    "stats-nodes",
                    stats.nodes,
                    false,
                ))
                .child(stat(
                    "rton-inspector-stat-depth",
                    "stats-depth",
                    stats.max_depth,
                    false,
                )),
        )
        .child(
            view()
                .flex_row()
                .gap(px(6.0))
                .child(stat(
                    "rton-inspector-stat-objects",
                    "stats-objects",
                    stats.objects,
                    true,
                ))
                .child(stat(
                    "rton-inspector-stat-arrays",
                    "stats-arrays",
                    stats.arrays,
                    true,
                )),
        )
}
// Empty categories take no space in the panel. Statistics are available
// without walking a document or depending on the currently expanded nodes.
pub(super) fn value_kinds(
    stats: &ValueStats,
) -> impl Iterator<Item = (&'static str, usize)> + use<> {
    [
        ("strings", stats.strings),
        ("numbers", stats.numbers),
        ("bools", stats.bools),
        ("nulls", stats.nulls),
        ("binaries", stats.binaries),
        ("rtids", stats.rtids),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
}

fn distribution(stats: &ValueStats, p: Palette, i18n: I18n) -> View {
    let mut kinds = value_kinds(stats).peekable();
    if kinds.peek().is_none() {
        return view();
    }
    view()
        .test_id("rton-value-distribution")
        .gap(px(5.0))
        .px(px(5.0))
        .child(studio::heading(
            p,
            studio::STATS,
            nsh_core::t!("studio-breakdown"),
        ))
        .children(kinds.map(|(kind, count)| {
            let key = match kind {
                "strings" => i18n.t("stats-strings"),
                "numbers" => i18n.t("stats-numbers"),
                "bools" => nsh_core::t!("studio-bools").to_string(),
                "binaries" => nsh_core::t!("studio-binaries").to_string(),
                "nulls" => "null".to_owned(),
                _ => "RTID".to_owned(),
            };
            view()
                .flex_row()
                .h(px(25.0))
                .items_center()
                .gap(px(8.0))
                .test_id("rton-inspector-value-kind")
                .child(label(key, 12.0, 520, p.muted).w(px(86.0)).truncate())
                .child(view().flex_1().child(studio::meter(
                    p,
                    count as u64,
                    stats.nodes as u64,
                    p.accent,
                )))
                .child(
                    label(count.to_string(), 13.0, 620, p.ink)
                        .tabular_nums()
                        .min_w(px(24.0))
                        .text_right(),
                )
        }))
}

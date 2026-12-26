//! The original RTON inspector's file facts and structural statistics.

use nsh_core::prelude::*;
use rton_editor_core::ValueStats;

use super::{FILE_ARCHIVE, I18n, Palette, RtonTab, RtonWorkspace, card, header_card, icon, label};

const ACTIVITY: &str = "M3 12h4l3-7 4 14 3-7h4";

pub(super) fn panel(
    state: RtonWorkspace,
    tab: Option<RtonTab>,
    palette: Palette,
    i18n: I18n,
) -> Scroll {
    scroll()
        .test_id("rton-inspector-properties")
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(
            view()
                .gap(px(10.0))
                .border_b_1()
                .border_color(rgb(palette.border))
                .child(header(palette, i18n))
                .child(dynamic(move || metadata(state, tab, palette, i18n)))
                .child(dynamic(move || {
                    tab.and_then(|tab| tab.index.get())
                        .map(|index| statistics(&index.stats, palette, i18n))
                })),
        )
}

fn header(palette: Palette, i18n: I18n) -> View {
    // The legacy header's empty lower slot still reserves 18px between
    // its title stack and the bottom padding (grid gap + slot margin).
    header_card(palette)
        .test_id("rton-inspector-properties-header")
        .h(px(76.5))
        .child(
            view()
                .flex_row()
                .items_center()
                .h(px(16.0))
                .gap(px(9.0))
                .child(icon(FILE_ARCHIVE, palette.accent_text, 16.0))
                .child(
                    label(i18n.t("panel-file-properties"), 15.0, 650, palette.ink)
                        .line_height(px(15.0))
                        .letter_spacing(px(-0.3))
                        .number_of_lines(1)
                        .truncate(),
                ),
        )
        .child(
            label(i18n.t("panel-current-file"), 11.0, 400, palette.muted)
                .line_height(px(16.5))
                .number_of_lines(1)
                .truncate(),
        )
}

fn metadata(state: RtonWorkspace, tab: Option<RtonTab>, palette: Palette, i18n: I18n) -> View {
    let absent = || i18n.t("summary-no-output");
    card(palette, 16.0)
        .test_id("rton-inspector-properties-metadata")
        .flex_shrink_0()
        .bg(rgb(palette.control))
        .p(px(12.0))
        .gap(px(8.0))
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
}

fn property(palette: Palette, id: &'static str, title: String, value: String) -> View {
    view()
        .flex_row()
        .items_baseline()
        .h(px(19.5))
        .gap(px(10.0))
        .child(
            label(title, 12.0, 400, palette.muted)
                .line_height(px(18.0))
                .number_of_lines(1)
                .truncate()
                .flex_1()
                .flex_grow(0.7)
                .min_w(px(90.0)),
        )
        .child(
            label(value.clone(), 13.0, 700, palette.ink)
                .test_id(id)
                // Like the legacy <dd>, the painted line may end with an
                // ellipsis, but assistive technology should read its value.
                .role(AccessibilityRole::Text)
                .accessible(true)
                .label(value)
                .line_height(px(19.5))
                .number_of_lines(1)
                .truncate()
                .text_right()
                .flex_1()
                .flex_grow(1.3),
        )
}

fn statistics(stats: &ValueStats, palette: Palette, i18n: I18n) -> View {
    let raised = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    let stat = |id: &'static str, key: &str, count: usize| {
        card(palette, 10.0)
            .test_id("rton-inspector-stat-cell")
            .bg(rgb(raised))
            .flex_1()
            .h(px(66.0))
            .p(px(9.0))
            .gap(px(3.0))
            .child(
                label(i18n.t(key), 12.0, 400, palette.muted)
                    .line_height(px(18.0))
                    .number_of_lines(1)
                    .truncate(),
            )
            .child(
                label(count.to_string(), 20.0, 700, palette.ink)
                    .test_id(id)
                    .line_height(px(20.0))
                    .number_of_lines(1)
                    .mt(px(5.0)),
            )
    };
    card(palette, 16.0)
        .test_id("rton-inspector-properties-stats")
        .flex_shrink_0()
        .bg(rgb(palette.control))
        .p(px(12.0))
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .h(px(16.0))
                .gap(px(8.0))
                .child(icon(ACTIVITY, palette.muted, 16.0))
                .child(
                    label(i18n.t("panel-stats"), 12.0, 600, palette.muted)
                        .line_height(px(12.0))
                        .uppercase(),
                ),
        )
        .child(
            view()
                .gap(px(7.0))
                .child(
                    view()
                        .flex_row()
                        .gap(px(7.0))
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
                        .gap(px(7.0))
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
                ),
        )
}

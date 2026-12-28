use nsh_core::prelude::*;

use crate::ui::{Palette, icon, label};

const FILE_UP: &str = "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z M14 2v6h6 M12 18v-6m-3 3 3-3 3 3";

/// A drag target must neither dim the document nor intercept drop events.
pub(crate) fn drop_indicator(palette: Palette, title: impl Into<SharedString>) -> View {
    let badge = view()
        .test_id("workspace-drop-indicator")
        .max_w(percentage(1.0))
        .min_h(px(42.0))
        .flex_row()
        .items_center()
        .gap(px(9.0))
        .pl(px(10.0))
        .pr(px(14.0))
        .py(px(8.0))
        .rounded(px(18.0))
        .border_1()
        .border_color(rgb(palette.marker()))
        .bg(rgb(palette.accent_soft))
        .shadow(super::document_shadow(palette.dark))
        .child(
            view()
                .w(px(26.0))
                .h(px(26.0))
                .flex_shrink_0()
                .rounded_full()
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent))
                .child(icon(FILE_UP, Palette::ON_ACCENT, 15.0)),
        )
        .child(
            label(title, 13.0, 620, palette.on_soft)
                .min_w(px(0.0))
                .truncate(),
        );
    let badge = if reduce_motion() {
        badge
    } else {
        let entrance = motion().entering(
            MotionSpec::new(
                KeyframeTiming::new(160.0).easing(Easing::Bezier(0.22, 1.0, 0.36, 1.0)),
            )
            .values(MotionChannel::Opacity, [0.0, 1.0])
            .values(MotionChannel::TranslateY, [-6.0, 0.0])
            .values(MotionChannel::Scale, [0.97, 1.0]),
        );
        badge.bind_motion(&entrance)
    };
    view()
        .absolute()
        .top(px(14.0))
        .left(px(14.0))
        .right(px(14.0))
        .z_index(60)
        .items_center()
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .child(badge)
}

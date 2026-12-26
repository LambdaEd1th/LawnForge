use nsh_core::prelude::*;

use crate::ui::{Palette, icon, label};

const FILE_UP: &str = "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z M14 2v6h6 M12 18v-6m-3 3 3-3 3 3";

/// The legacy WorkspaceCard puts a small, non-interactive glass badge over
/// the document. The row below only positions it; it must not dim the stage
/// or become the target of dragleave/drop events itself.
pub(crate) fn drop_indicator(palette: Palette, title: impl Into<SharedString>) -> View {
    let edge = if palette.dark {
        rgba(0xffffff14)
    } else {
        rgba(0x141a260f)
    };
    let contact = if palette.dark {
        rgba(0x0000004d)
    } else {
        rgba(0x141a260f)
    };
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
        .border_color(rgb(if palette.dark { 0x328b83 } else { 0x7ad4cb }))
        .bg(if palette.dark {
            rgba(0x182a2abd)
        } else {
            rgba(0xe9faf8bd)
        })
        .backdrop_blur(px(18.0))
        .backdrop_saturate(1.7)
        .shadow(vec![
            BoxShadow {
                spread: px(1.0),
                color: edge.into(),
                ..Default::default()
            },
            BoxShadow {
                offset_y: px(1.0),
                blur: px(2.0),
                color: contact.into(),
                ..Default::default()
            },
            BoxShadow {
                blur: px(22.0),
                color: rgb(palette.accent).alpha(0.18).into(),
                ..Default::default()
            },
        ])
        .child(
            view()
                .w(px(26.0))
                .h(px(26.0))
                .flex_shrink_0()
                .rounded_full()
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent))
                .child(icon(FILE_UP, 0xffffff, 15.0)),
        )
        .child(
            label(title, 13.0, 700, palette.ink)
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

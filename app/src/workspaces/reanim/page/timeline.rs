//! Frame indices are zero based, matching the transform list and JSON.
use nsh_base::{SliderValue, slider};
use nsh_core::prelude::*;

use super::{FRAMES, FRAMES_PER_PAGE, Palette, ReanimTab, Selection, label, model, studio};

pub(super) fn scrubber(tab: ReanimTab, p: Palette, list: ElementRef) -> View {
    let index = computed(move || tab.selection.get().frame);
    let count = computed(move || {
        tab.doc.with(|doc| {
            doc.animation
                .tracks
                .get(tab.selection.get().main)
                .map_or(0, |t| t.transforms.len())
        })
    });
    let choose = move |next: usize| {
        let n = count.get_untracked();
        if n == 0 {
            return;
        }
        let frame = next.min(n - 1);
        let main = tab.selection.get_untracked().main;
        tab.selection.set(Selection { main, frame });
        after_answer(move || {
            list.scroll_to_index(
                (frame % FRAMES_PER_PAGE) as u32,
                percentage(0.45),
                Points(0.0),
                false,
            )
        });
    };
    let narrow = || window().width.0 <= 675.0;
    studio::surface(p)
        .test_id("reanim-scrubber")
        .flex_shrink_0()
        .px(px(14.0))
        .py(px(10.0))
        .gap(px(7.0))
        .style_when(move || !narrow(), |s| s.flex_row().items_center())
        .child(
            view()
                .flex_row()
                .gap(px(12.0))
                .items_center()
                .style_when(move || !narrow(), |s| s.w(percentage(0.38)))
                .child(dynamic(move || {
                    let selection = tab.selection.get();
                    let doc = tab.doc.get();
                    let name = doc.animation.tracks.get(selection.main).map_or_else(
                        || nsh_core::t!("studio-tracks").to_string(),
                        |t| model::track_name(t, selection.main),
                    );
                    let fps = doc.animation.fps;
                    let clock = if fps.is_finite() && fps > 0.0 && count.get() > 0 {
                        format!("{:.3} s", selection.frame as f64 / f64::from(fps))
                    } else {
                        "—".to_owned()
                    };
                    studio::heading(p, FRAMES, name)
                        .flex_1()
                        .tooltip(crate::ui::tooltip(format!("{fps} fps")))
                        .child(
                            label(clock, 12.0, 520, p.muted)
                                .test_id("reanim-current-time")
                                .flex_shrink_0(),
                        )
                }))
                .child(dynamic(move || {
                    let n = count.get();
                    let value = if n == 0 {
                        "—".to_string()
                    } else {
                        format!("{} / {n}", index.get() + 1)
                    };
                    studio::badge(p, value)
                        .test_id("reanim-playhead")
                        .flex_shrink_0()
                })),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .min_w(px(0.0))
                .style_when(move || !narrow(), |s| s.flex_1())
                .child(
                    studio::icon_action(
                        p,
                        nsh_core::t!("studio-previous-frame"),
                        studio::PREV,
                        move || choose(index.get_untracked().saturating_sub(1)),
                    )
                    .disabled(move || index.get() == 0)
                    .test_id("reanim-step-back"),
                )
                .child(
                    view().h(px(38.0)).min_w(px(0.0)).flex_1().child(
                        slider()
                            .min(0.0)
                            .step(1.0)
                            .max(move || count.get().saturating_sub(1).max(1) as f64)
                            .value(move || SliderValue::Single(index.get() as f64))
                            .disabled(move || count.get() < 2)
                            .accessibility_label(nsh_core::t!("studio-scrub"))
                            .track_style(|s| s.h(px(38.0)).justify_center())
                            .indicator_style(move |s| {
                                s.h(px(12.0)).rounded_full().bg(rgb(p.control))
                            })
                            .range_style(move |s| s.rounded_full().bg(rgb(p.accent)))
                            .thumb_style(move |s| {
                                s.h(px(30.0))
                                    .w(px(10.0))
                                    .rounded_full()
                                    .border(px(2.0))
                                    .border_color(rgb(p.tool_surface()))
                                    .bg(rgb(p.accent_text))
                            })
                            .on_change(move |value: &SliderValue| {
                                if let SliderValue::Single(value) = value {
                                    choose(value.round() as usize)
                                }
                            }),
                    ),
                )
                .child(
                    studio::icon_action(
                        p,
                        nsh_core::t!("studio-next-frame"),
                        studio::NEXT,
                        move || choose(index.get_untracked() + 1),
                    )
                    .disabled(move || index.get() + 1 >= count.get())
                    .test_id("reanim-step-next"),
                ),
        )
}

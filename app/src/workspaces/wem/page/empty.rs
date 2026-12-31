use super::*;
use lawnforge_handoff::ToolKind;

pub(super) fn empty(state: Workspace, palette: Palette) -> View {
    launch::landing_with_art(
        palette,
        ToolKind::Wem,
        "wem-empty-mark",
        empty_visual(palette),
        view()
            .test_id("wem-empty-copy")
            .child(launch::title(palette, nsh_core::t!("launch.wem-title")))
            .child(launch::description(
                palette,
                nsh_core::t!("launch.wem-intro"),
            ))
            .child(ui::formats(
                palette,
                ["WEM", "WAV", "OGG", "OPUS", "M4A / AAC"],
            ))
            .child(
                launch::action(
                    palette,
                    nsh_core::t!("launch.wem-open"),
                    Some(OPEN_AUDIO),
                    true,
                    move || state.choose(),
                )
                .mt(px(10.0))
                .test_id("wem-open")
                .disabled(move || state.io.busy.get()),
            )
            .child(launch::note(palette, nsh_core::t!("launch.wem-hint"))),
    )
    .test_id("wem-empty")
}

fn empty_visual(palette: Palette) -> View {
    let disc = launch::art_height() * 0.91;
    let ink = Palette::ON_ACCENT;
    let groove = crate::ui::mix(ink, palette.accent, 28);
    let wave_inset = percentage(0.14);
    const WAVE: [u8; 17] = [
        24, 42, 68, 36, 76, 52, 88, 45, 64, 30, 74, 56, 92, 48, 70, 34, 24,
    ];
    view()
        .h_full()
        .w_full()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .child(
            view()
                .absolute()
                .size(px(disc * 0.85))
                .rounded(px(disc * 0.27))
                .rotate(deg(-15.0))
                .top(px(disc * 0.065))
                .bg(rgb(palette.accent_soft)),
        )
        .child(record_drift(
            view()
                .size(px(disc))
                .rounded_full()
                .bg(rgb(ink))
                .items_center()
                .justify_center()
                .shadow(ui::document_shadow(palette.dark))
                .test_id("wem-record")
                .children([0.91, 0.83, 0.75, 0.67, 0.59, 0.51].map(|ratio| {
                    view()
                        .absolute()
                        .inset(percentage((1.0 - ratio) * 0.5))
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(groove))
                }))
                .child(
                    view()
                        .size(px(disc * 0.4))
                        .rounded_full()
                        .bg(rgb(palette.accent))
                        .items_center()
                        .justify_center()
                        .child(view().size(px(disc * 0.09)).rounded_full().bg(rgb(ink))),
                ),
        ))
        .child(
            view()
                .absolute()
                .left(wave_inset)
                .right(wave_inset)
                .bottom(percentage(0.09))
                .h(px(disc * 0.31))
                .rounded_full()
                .bg(rgb(palette.accent))
                .shadow(ui::document_shadow(palette.dark))
                .flex_row()
                .justify_center()
                .items_center()
                .gap(px(4.0))
                .test_id("wem-empty-wave")
                .children(WAVE.map(|height| {
                    view()
                        .w(px(4.0))
                        .h(percentage(f32::from(8 + height / 2) / 100.0))
                        .rounded_full()
                        .bg(rgb(ink))
                })),
        )
}

fn record_drift(record: View) -> View {
    let y = animated_value(0.0);
    let angle = animated_value(0.0);
    effect(move || {
        if reduce_motion() {
            y.set(0.0);
            angle.set(0.0);
            return;
        }

        // The old wem-disc-drift keyframes, in points and degrees. They run
        // in NSH's animation graph, without invalidating the layout or player.
        let timing = KeyframeTiming::new(7_000.0)
            .easing(Easing::EaseInOut)
            .infinite();
        let channel = |value: AnimatedValue, start, midpoint| {
            value.set(start);
            Animation::keyframes(&value, [start, midpoint, start].map(Keyframe::new), timing)
        };
        let drift = Animation::parallel([channel(y, -4.0, 7.0), channel(angle, -1.0, 1.0)]);
        let _ = drift.start();
        cleanup(move || drift.stop());
    });
    record.bind_translate_y(&y).bind_rotate(&angle)
}

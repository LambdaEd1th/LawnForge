use super::*;

pub(super) fn waveform(palette: Palette, playback: Playback, sizes: Memo<(f32, f32)>) -> View {
    let width = signal(0.0_f32);
    let levels = playback.waveform_levels();
    let meter = view()
        .test_id("wem-waveform")
        .h(move || px(sizes.get().0))
        .min_w(px(0.0))
        .flex_shrink_0()
        .relative()
        .items_center()
        .justify_center()
        .rounded(px(20.0))
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .on_layout(move |bounds: &Bounds<Points>| {
            let next = bounds.size.width.0;
            if width.get_untracked() != next {
                width.set(next);
            }
        })
        .child(
            view()
                .w(percentage(0.55))
                .h(percentage(0.55))
                .flex_shrink_0()
                .rounded_full()
                .bg(rgb(palette.accent_soft))
                .blur(px(35.0)),
        );
    let bars = move || {
        canvas(move || waveform_bars(palette.accent, width.get(), sizes.get().0, levels.get()))
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w(percentage(1.0))
            .h(percentage(1.0))
    };

    // On macOS individual blurred shadows can blink as their paths change.
    // Blur the whole silhouette once, behind the sharp bars. Both layers
    // read the same levels; neither samples audio or advances the envelope.
    // Half the canvas shadow radius and 92% opacity match the glow in the
    // gaps between bars in the original WebKit player.
    #[cfg(target_os = "macos")]
    let meter = meter.child(
        bars()
            .style_with(move |style| style.blur(px(waveform_blur(sizes.get().0) * 0.5)))
            .opacity(0.92)
            .test_id("wem-waveform-glow"),
    );
    meter.child(bars().test_id("wem-waveform-canvas"))
}

fn waveform_blur(height: f32) -> f32 {
    (height * 0.07).min(14.0)
}

pub(super) fn waveform_bars(accent: u32, width: f32, height: f32, levels: [f32; BARS]) -> Painter {
    if width <= 0.0 || height <= 0.0 {
        return Painter::new();
    }
    let painter = Painter::new().fill_color(rgb(accent));
    #[cfg(not(target_os = "macos"))]
    let painter = painter.shadow(
        rgb(accent),
        px(waveform_blur(height)),
        Point {
            x: px(0.0),
            y: px(0.0),
        },
    );
    let gap = (width / 185.0).clamp(1.5, 8.0);
    let bar = ((width - gap * (BARS - 1) as f32).max(1.0) / BARS as f32).clamp(1.5, 10.0);
    let start = (width - (bar * BARS as f32 + gap * (BARS - 1) as f32)) * 0.5;
    levels
        .into_iter()
        .enumerate()
        .fold(painter, |painter, (index, level)| {
            let amount = level.clamp(0.045, 1.0);
            let bar_height = (amount * height * 0.82).max(4.0);
            painter
                .global_alpha(0.42 + amount * 0.58)
                .begin_path()
                .round_rect(
                    Bounds {
                        origin: Point {
                            x: px(start + index as f32 * (bar + gap)),
                            y: px((height - bar_height) * 0.5),
                        },
                        size: Size {
                            width: px(bar),
                            height: px(bar_height),
                        },
                    },
                    px(bar * 0.5),
                )
                .fill()
        })
}

use super::*;

pub(super) fn controls(
    palette: Palette,
    playback: Playback,
    layout: Memo<WemLayout>,
    viewport: Memo<f32>,
    sizes: Memo<(f32, f32)>,
) -> View {
    let seek = move || {
        playback.state.with(|state| {
            SliderValue::Single(if state.duration > 0.0 {
                state.position / state.duration * 1000.0
            } else {
                0.0
            })
        })
    };
    let volume =
        move || SliderValue::Single((f64::from(playback.volume.get().level) * 100.0).round());
    let timeline = view()
        .h(px(36.0))
        .flex_row()
        .items_center()
        .gap(move || px(if layout.get().tight() { 6.0 } else { 8.0 }))
        .min_w(px(0.0))
        .test_id("wem-player-timeline")
        .col_start(move || if layout.get().stacked() { 1i16 } else { 2 })
        .col_end(move || if layout.get().tight() { 2i16 } else { 3 })
        .row_start(1i16)
        .child(dynamic(move || {
            wem_time_label(palette, playback.state.with(|s| s.position), layout, true)
        }))
        .child(
            bar(
                palette,
                nsh_core::t!("wem.seek"),
                1000.0,
                true,
                seek,
                move || playback.state.with(|s| s.duration == 0.0),
                move |value| {
                    playback.seek(
                        value / 1000.0 * playback.state.with_untracked(|state| state.duration),
                    );
                },
            )
            .test_id("wem-seek"),
        )
        .child(dynamic(move || {
            wem_time_label(palette, playback.state.with(|s| s.duration), layout, false)
        }));
    let focus_ring = wem_shadow(0.0, 0.0, 3.0, palette.accent_soft << 8 | 0xff);
    let play = wem_transport_motion(button("", move || playback.toggle()))
        .label(move || {
            SharedString::from(if playback.desired.get() {
                nsh_core::t!("wem.pause")
            } else {
                nsh_core::t!("wem.play")
            })
        })
        .focusable(true)
        .size(px(52.0))
        .rounded(px(19.0))
        .flex_shrink_0()
        .bg(rgb(palette.accent))
        .hover(move |style| style.bg(rgb(mix(palette.accent, Palette::ON_ACCENT, 8))))
        .active(|style| style.opacity(0.8))
        .focus_visible(move |style| style.shadow([focus_ring]))
        .disabled(move || !playback.active.get())
        .test_id("wem-play")
        .child(dynamic(move || {
            if playback.desired.get() {
                view().child(icon(PAUSE, Palette::ON_ACCENT, 17.0))
            } else {
                view().child(
                    canvas(
                        Painter::new()
                            .scale(17.0 / 24.0, 17.0 / 24.0)
                            .fill_color(rgb(Palette::ON_ACCENT))
                            .fill_svg(PLAY),
                    )
                    .w(px(17.0))
                    .h(px(17.0))
                    .translate_x(px(0.65)),
                )
            }
        }));
    let volume_controls = view()
        .h(px(36.0))
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(4.0))
        .min_w(px(0.0))
        .col_start(move || {
            if layout.get().tight() {
                1i16
            } else if layout.get().stacked() {
                2
            } else {
                3
            }
        })
        .row_start(move || {
            if layout.get().tight() {
                3i16
            } else if layout.get().stacked() {
                2
            } else {
                1
            }
        })
        .style_when(move || layout.get().tight(), |s| s.justify_center())
        .child(
            wem_transport_button(button("", move || playback.toggle_mute()), palette)
                .label(move || {
                    SharedString::from(if playback.volume.get().muted {
                        nsh_core::t!("wem.unmute")
                    } else {
                        nsh_core::t!("wem.mute")
                    })
                })
                .w(px(36.0))
                .test_id("wem-mute")
                .child(dynamic(move || {
                    icon(
                        if playback.volume.get().muted {
                            MUTED
                        } else {
                            VOLUME
                        },
                        palette.muted,
                        16.0,
                    )
                })),
        )
        .child(
            view()
                .w(move || {
                    px(if layout.get().tight() {
                        113.0
                    } else if layout.get().wide() {
                        118.0
                    } else {
                        73.0
                    })
                })
                .h(px(36.0))
                .flex_shrink_0()
                .test_id("wem-volume-control")
                .child(bar(
                    palette,
                    nsh_core::t!("wem.volume"),
                    100.0,
                    false,
                    volume,
                    || false,
                    move |value| playback.set_volume((value / 100.0) as f32),
                )),
        )
        .child(
            wem_transport_button(
                button(nsh_core::t!("wem.change-speed"), move || {
                    playback.cycle_rate()
                }),
                palette,
            )
            .label(move || {
                SharedString::from(nsh_core::t!("wem.speed", speed = playback.rate.get()))
            })
            .min_w(px(42.0))
            .px(px(9.0))
            .test_id("wem-rate")
            .child(dynamic(move || {
                label(format!("{}×", playback.rate.get()), 12.0, 650, palette.ink)
                    .font_family("monospace")
                    .number_of_lines(1)
            })),
        );
    let skip = move |delta: f64, id, caption| {
        let path = if delta < 0.0 {
            "M3 11a9 9 0 1 1 3 8M3 5v6h6M14 9h-4v3h2a2 2 0 1 1-2 3"
        } else {
            "M21 11a9 9 0 1 0-3 8m3-14v6h-6m-1-2h-4v3h2a2 2 0 1 1-2 3"
        };
        studio::icon_action(palette, caption, path, move || {
            playback.relative_seek(delta)
        })
        .test_id(id)
        .disabled(move || playback.state.with(|s| s.duration <= 0.0))
    };
    let transport = view()
        .h(px(52.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .col_start(1i16)
        .row_start(move || if layout.get().stacked() { 2i16 } else { 1 })
        .style_when(move || layout.get().tight(), |s| s.justify_center())
        .child(skip(-5.0, "wem-backward", nsh_core::t!("studio-back5")))
        .child(play)
        .child(skip(5.0, "wem-forward", nsh_core::t!("studio-forward5")));
    let focused = signal(false);
    let shortcuts = KeyCapture::keys(
        [
            "space", "k", "shift+k", "left", "right", "m", "shift+m", "home", "end",
        ]
        .map(|key| Keystroke::parse_with(key, false).expect("WEM playback shortcut")),
    );
    view()
        .min_w(px(0.0))
        .rounded(px(16.0))
        .focus_visible(move |style| style.shadow([focus_ring]))
        .grid()
        .grid_template_columns(move || {
            SharedString::from(if layout.get().tight() {
                "minmax(0px, 1fr)"
            } else if layout.get().stacked() {
                "minmax(0px, 1fr) auto"
            } else {
                "auto minmax(120px, 1fr) auto"
            })
        })
        .grid_template_rows(move || {
            SharedString::from(if layout.get().tight() {
                "36px 52px 36px"
            } else if layout.get().stacked() {
                "36px 52px"
            } else {
                "52px"
            })
        })
        .items_center()
        .gap_y(px(7.0))
        .gap_x(move || px((viewport.get() * 0.014).clamp(9.0, 19.0)))
        .h(move || px(sizes.get().1))
        .flex_shrink_0()
        .test_id("wem-player-controls")
        .focusable(true)
        .role(AccessibilityRole::Group)
        .label(nsh_core::t!("wem.controls"))
        .on_focus(move || focused.set(true))
        .on_blur(move || focused.set(false))
        // Capture only when the group owns focus. The nested sliders
        // and buttons keep their own arrow keys and activation.
        .capture_keys(move || {
            if focused.get() && playback.active.get() {
                shortcuts.clone()
            } else {
                KeyCapture::None
            }
        })
        .on_key_down(move |event: &KeyEvent| {
            if !focused.get_untracked()
                || !playback.active.get_untracked()
                || event.modifiers.ctrl
                || event.modifiers.alt
                || event.modifiers.cmd
            {
                return;
            }
            match event.key.as_str() {
                "Space" | " " | "k" | "K" => playback.toggle(),
                "ArrowLeft" => playback.relative_seek(-5.0),
                "ArrowRight" => playback.relative_seek(5.0),
                "m" | "M" => playback.toggle_mute(),
                "Home" => playback.seek(0.0),
                "End" => playback.seek(playback.state.with_untracked(|state| state.duration)),
                _ => {}
            }
        })
        .child(transport)
        .child(timeline)
        .child(volume_controls)
}

fn wem_transport_button(control: View, palette: Palette) -> View {
    wem_transport_motion(control)
        .h(px(36.0))
        .rounded(px(11.0))
        .flex_shrink_0()
        .focusable(true)
        .hover(move |style| style.bg(rgb(palette.accent_soft)))
        .active(|style| style.opacity(0.8))
        .focus_visible(move |style| {
            style.shadow([wem_shadow(0.0, 0.0, 3.0, palette.accent_soft << 8 | 0xff)])
        })
}

fn wem_transport_motion(control: View) -> View {
    control
        .transition()
        .duration(140.0)
        .ease_bezier(0.25, 0.1, 0.25, 1.0)
        .style_when(reduce_motion, |style| style.transition_none())
}

fn wem_time_label(palette: Palette, seconds: f64, layout: Memo<WemLayout>, current: bool) -> View {
    view()
        .w(move || px(if layout.get().tight() { 44.0 } else { 55.0 }))
        .h(px(24.0))
        .flex_shrink_0()
        .justify_center()
        .when(current, |view| view.items_end())
        .when(!current, |view| view.items_start())
        .overflow_hidden()
        .test_id(if current {
            "wem-position"
        } else {
            "wem-duration"
        })
        .child(
            label(
                time(seconds),
                12.0,
                400,
                if current { palette.ink } else { palette.muted },
            )
            .font_family("monospace")
            .tabular_nums()
            .number_of_lines(1),
        )
}

fn bar(
    palette: Palette,
    name: String,
    max: f64,
    seek: bool,
    value: impl Fn() -> SliderValue + 'static,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(f64) + 'static,
) -> View {
    view()
        .min_w(px(if seek { 54.0 } else { 0.0 }))
        .h(px(36.0))
        .flex_1()
        .child(
            slider()
                .min(0.0)
                .max(max)
                .step(1.0)
                .value(value)
                .disabled(disabled)
                .accessibility_label(name)
                .track_style(|style| style.h(px(36.0)).justify_center())
                .indicator_style(move |style| {
                    style
                        .h(px(if seek { 8.0 } else { 6.0 }))
                        .rounded_full()
                        .bg(rgb(mix(palette.control, palette.muted, 24)))
                })
                .range_style(move |style| style.rounded_full().bg(rgb(palette.accent)))
                .thumb_style(move |style| {
                    style
                        .w(px(6.0))
                        .h(px(if seek { 24.0 } else { 20.0 }))
                        .rounded_full()
                        .bg(rgb(palette.accent_text))
                })
                .on_change(move |value: &SliderValue| {
                    if let SliderValue::Single(value) = value {
                        change(*value);
                    }
                }),
        )
}

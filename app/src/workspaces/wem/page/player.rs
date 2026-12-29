use super::*;

pub(super) fn player(
    playback: Playback,
    doc: &Document,
    palette: Palette,
    layout: Memo<WemLayout>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
) -> View {
    let sizes = computed(move || wem_player_sizes(viewport_height.get(), layout.get()));
    studio::panel(palette)
        .test_id("wem-player")
        .gap(px(13.0))
        .child(
            view()
                .test_id("wem-player-heading")
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(wem_now_playing(doc, palette))
                .child(dynamic(move || {
                    let (value, key) = playback.state.with(|state| {
                        if state.failed.is_some() {
                            (nsh_core::t!("wem.unavailable"), "wem-unavailable")
                        } else if state.buffering {
                            (nsh_core::t!("wem.buffering"), "wem-buffering")
                        } else if state.playing {
                            (nsh_core::t!("wem.playing"), "wem-playing")
                        } else if state.ended {
                            (nsh_core::t!("wem.ended"), "wem-ended")
                        } else if !state.loaded {
                            (nsh_core::t!("wem.loading"), "wem-loading")
                        } else if state.position > 0.0 {
                            (nsh_core::t!("wem.paused"), "wem-paused")
                        } else {
                            (nsh_core::t!("wem.ready"), "wem-ready")
                        }
                    });
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .test_id(key)
                        .child(
                            view()
                                .w(px(6.0))
                                .h(px(6.0))
                                .rounded_full()
                                .bg(rgb(palette.accent)),
                        )
                        .child(label(value, 11.0, 650, palette.muted).line_height(px(14.0)))
                })),
        )
        .child(
            view()
                .test_id("wem-monitor")
                .rounded(px(19.0))
                .overflow_hidden()
                .bg_linear_to_r()
                .gradient_from(rgb(mix(palette.accent_soft, palette.tool_surface(), 56)))
                .gradient_to(rgb(mix(palette.accent_soft, palette.control, 30)))
                .child(waveform(palette, playback, sizes)),
        )
        .child(controls(palette, playback, layout, viewport, sizes))
        .child(
            doc.warning
                .as_ref()
                .map(|warning| wem_player_warning(palette, warning.clone(), false)),
        )
        .child(dynamic(move || {
            playback
                .state
                .with(|state| state.failed.clone())
                .map(|error| wem_player_warning(palette, error, true))
        }))
}

fn wem_now_playing(doc: &Document, p: Palette) -> View {
    let channels = doc
        .info
        .channels
        .map_or_else(|| nsh_core::t!("wem.unknown-channels"), channel_label);
    view()
        .test_id("wem-now-playing")
        .flex_row()
        .flex_1()
        .min_w(px(0.0))
        .items_center()
        .gap(px(12.0))
        .child(
            view()
                .test_id("wem-now-playing-mark")
                .size(px(48.0))
                .rounded_full()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .bg(rgb(Palette::ON_ACCENT))
                .accessibility_elements_hidden(true)
                .children([32.0, 40.0].map(|size| {
                    view()
                        .absolute()
                        .size(px(size))
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(p.accent).alpha(0.32))
                }))
                .child(
                    view()
                        .size(px(20.0))
                        .rounded_full()
                        .bg(rgb(p.accent))
                        .items_center()
                        .justify_center()
                        .child(
                            view()
                                .size(px(5.0))
                                .rounded_full()
                                .bg(rgb(Palette::ON_ACCENT)),
                        ),
                ),
        )
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(3.0))
                .child(
                    label(doc.name.clone(), 20.0, 660, p.ink)
                        .role(AccessibilityRole::Header)
                        .truncate()
                        .tooltip(crate::ui::tooltip(doc.name.clone())),
                )
                .child(
                    label(
                        format!("{}  ·  {channels}", doc.info.codec),
                        13.0,
                        490,
                        p.muted,
                    )
                    .truncate(),
                ),
        )
}

fn wem_player_warning(palette: Palette, warning: String, failed: bool) -> View {
    let color = if failed {
        palette.error
    } else {
        palette.warning
    };
    view()
        .mt(px(12.0))
        .flex_row()
        .items_start()
        .gap(px(8.0))
        .when(failed, |view| view.role(AccessibilityRole::Alert))
        .child(icon("M12 4 3 20h18L12 4Zm0 5v5m0 3h.01", color, 14.0))
        .child(label(warning, 11.0, 400, color).line_height(px(13.5)))
}

fn wem_player_sizes(viewport_height: f32, layout: WemLayout) -> (f32, f32) {
    let wave = if layout.phone() {
        (viewport_height * 0.15).clamp(90.0, 145.0)
    } else if layout.wide() {
        (viewport_height * 0.21).clamp(125.0, 245.0)
    } else {
        (viewport_height * 0.18).clamp(115.0, 195.0)
    };
    let controls = if layout.tight() {
        138.0
    } else if layout.stacked() {
        96.0
    } else {
        54.0
    };
    (wave, controls)
}

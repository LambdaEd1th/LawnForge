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
                .child(playback_status(playback, palette)),
        )
        .child(monitor(palette, playback, sizes))
        .child(controls(palette, playback, layout, viewport, sizes))
        // Conversion-only notices belong under the disabled output selector.
        .child(
            doc.warning
                .as_ref()
                .filter(|_| !model::available_targets(&doc.info).is_empty())
                .map(|warning| {
                    wem_player_warning(
                        palette,
                        crate::i18n::Message::from(warning).resolve(),
                        false,
                    )
                }),
        )
        .child(dynamic(move || {
            playback
                .state
                .with(|state| state.failed.clone())
                .map(|error| wem_player_warning(palette, error, true))
        }))
}

fn playback_status(playback: Playback, palette: Palette) -> impl IntoElement {
    dynamic(move || {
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
    })
}

fn monitor(palette: Palette, playback: Playback, sizes: Memo<(f32, f32)>) -> View {
    view()
        .test_id("wem-monitor")
        .rounded(px(19.0))
        .overflow_hidden()
        .bg_linear_to_r()
        .gradient_from(rgb(mix(palette.accent_soft, palette.tool_surface(), 56)))
        .gradient_to(rgb(mix(palette.accent_soft, palette.control, 30)))
        .child(waveform(palette, playback, sizes))
}

/// The modal owns the player, its event task and any temporary URL or file.
/// Closing the modal drops all three without adding a WEM document.
pub(crate) fn archive_player(
    file: impl AsRef<[u8]> + Send + 'static,
    format: lawnforge_handoff::AudioFormat,
    palette: Palette,
    failed: impl Fn() + Copy + 'static,
) -> View {
    let owner = Owner::current();
    let current =
        nsh_core::element::signal_with(None::<Playback>, nsh_core::element::SignalEquals::Never);
    drop(spawn(async move {
        use super::super::playback::Source;
        use lawnforge_handoff::AudioFormat;
        use wem_tool::processing::{is_ogg_opus, prepare_shared};

        let opus = format == AudioFormat::Ogg && is_ogg_opus(file.as_ref());
        let source = if let Some(mime) = format.playback_mime().filter(|_| !opus) {
            Source::prepare(file, mime.into()).await
        } else {
            let name = if opus { "entry.opus" } else { "entry.wem" };
            match prepare_shared(name.into(), file).await {
                Ok(prepared) => Source::prepare(prepared.playback, prepared.playback_mime).await,
                Err(error) => Err(crate::workspaces::diagnostics::task_error(error)),
            }
        };
        if owner.is_live() {
            current.set(Some(owner.run(|| Playback::new(source))));
        }
    }));
    effect(move || {
        if let Some(playback) = current.get()
            && playback.state.with(|state| state.failed.is_some())
        {
            after_answer(failed);
        }
    });
    let width = signal(0.0_f32);
    let viewport = computed(move || width.get());
    let layout = computed(move || WemLayout::at(viewport.get()));
    let sizes = computed(move || {
        let height = wem_player_sizes(window().height.0, layout.get()).1;
        let wave = (window().height.0 - height - 176.0).clamp(48.0, 164.0);
        (wave, height)
    });
    view()
        .test_id("archive-audio-preview")
        .role(AccessibilityRole::Group)
        .label(nsh_core::t!("wem.controls"))
        .min_w(px(0.0))
        .gap(px(14.0))
        .on_layout(move |bounds: &Bounds<Points>| {
            let value = bounds.size.width.0;
            if width.get_untracked() != value {
                width.set(value);
            }
        })
        .child(dynamic(move || {
            let Some(playback) = current.get() else {
                return view().items_center().child(label(
                    nsh_core::t!("wem.loading"),
                    14.0,
                    550,
                    palette.muted,
                ));
            };
            let focus = element_ref();
            after_answer(move || focus.focus());
            view()
                .gap(px(14.0))
                .child(monitor(palette, playback, sizes))
                .child(controls(palette, playback, layout, viewport, sizes).element_ref(&focus))
                .child(
                    view()
                        .items_center()
                        .child(playback_status(playback, palette)),
                )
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
                    label(doc.file.name.clone(), 20.0, 660, p.ink)
                        .role(AccessibilityRole::Header)
                        .truncate()
                        .tooltip(crate::ui::tooltip(doc.file.name.clone())),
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

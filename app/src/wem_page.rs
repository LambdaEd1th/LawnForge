use crate::ui::{sections::Sections, studio};
use nsh_base::{SelectItem, SliderValue, slider};
use nsh_core::{keymap::Keystroke, prelude::*};
use wem_audio_worker::ExportTarget;
use wem_tool::model::{self, TargetOption};

use crate::{
    file_io::{Tone, with_drop},
    ui::workspace::{self as ui, DOWNLOAD},
    ui::{Palette, button, card, icon, label, launch, mix},
    wem_playback::{BARS, Playback},
    wem_workspace::{Document, Tab, Workspace},
};

const AUDIO: &str =
    "M9 18V5l12-2v13m-12 2a3 3 0 1 0-6 0a3 3 0 0 0 6 0Zm12-2a3 3 0 1 0-6 0a3 3 0 0 0 6 0Z";
const OPEN_AUDIO: &str =
    "M3 7a3 3 0 0 1 3-3h4l2 2h6a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V7Zm0 3h18";
const PLAY: &str = "M8 5v14l11-7L8 5Z";
const PAUSE: &str = "M9 5v14m6-14v14";
const VOLUME: &str =
    "M4 10v4h4l5 4V6l-5 4H4m12-1c1 1 1.5 2 1.5 3S17 14 16 15m2-8c2 1.5 3 3.2 3 5s-1 3.5-3 5";
const MUTED: &str = "M4 10v4h4l5 4V6l-5 4H4m12 0 5 5m0-5-5 5";
const CONVERT: &str = "M3 7h17l-4-4m5 14H4l4 4";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WemLayout {
    Wide,
    Medium,
    Tablet,
    Phone,
    Tight,
}

impl WemLayout {
    fn at(host_width: f32) -> Self {
        if host_width <= 400.0 {
            Self::Tight
        } else if host_width <= 560.0 {
            Self::Phone
        } else if host_width <= 820.0 {
            Self::Tablet
        } else if host_width <= 1060.0 {
            Self::Medium
        } else {
            Self::Wide
        }
    }

    fn wide(self) -> bool {
        self == Self::Wide
    }

    fn stacked(self) -> bool {
        matches!(self, Self::Tablet | Self::Phone | Self::Tight)
    }

    fn phone(self) -> bool {
        matches!(self, Self::Phone | Self::Tight)
    }

    fn tight(self) -> bool {
        self == Self::Tight
    }
}

pub(super) fn page(
    state: Workspace,
    shown: Memo<bool>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
    host_width: Memo<f32>,
) -> View {
    let sections = Sections::new();
    let layout = computed(move || WemLayout::at(host_width.get()));
    let scroll_ref = element_ref();
    effect(move || {
        let selected = state.active.get();
        // A view change can remove the previous scroll position on phones.
        let _ = sections.all();
        if shown.get() && selected.is_some() {
            after_answer(move || scroll_ref.scroll_to(point(px(0.0), px(0.0)), false));
        }
    });
    let page = ui::frame()
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
        .style_with(move |style| {
            if shown.get() {
                style.flex().flex_col()
            } else {
                style.hidden()
            }
        })
        .child(
            ui::workspace_card(Palette::current(), state.io, "松开以打开音频")
                .relative()
                .bg(rgba(0))
                .rounded(px(0.0))
                .border(px(0.0))
                .child(when(
                    move || state.active.get().is_some(),
                    move || {
                        view()
                            .flex_1()
                            .min_h(px(0.0))
                            .gap(px(10.0))
                            .child(dynamic(move || {
                                tabs(state, Palette::current(), viewport.get())
                                    .child(sections.audio(Palette::current()))
                            }))
                            .child(
                                scroll()
                                    .test_id("wem-scroll")
                                    .element_ref(&scroll_ref)
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .w_full()
                                    .child(
                                        view()
                                            .min_w(px(0.0))
                                            .gap(px(10.0))
                                            .child(dynamic(move || {
                                                state.active.get().map(|tab| {
                                                    loaded(
                                                        sections,
                                                        state,
                                                        tab,
                                                        Palette::current(),
                                                        layout,
                                                        viewport,
                                                        viewport_height,
                                                    )
                                                })
                                            }))
                                            .child(dynamic(move || {
                                                status_footer(state, Palette::current())
                                            })),
                                    ),
                            )
                    },
                ))
                .child(when(
                    move || shown.get() && state.active.get().is_none(),
                    move || {
                        view()
                            .flex_1()
                            .min_h(px(0.0))
                            .gap(px(10.0))
                            .child(dynamic(move || empty(state, Palette::current())))
                            .child(dynamic(move || status_footer(state, Palette::current())))
                    },
                )),
        );
    with_drop(page, "wem-workspace", state.io, move |files| {
        if shown.get_untracked() {
            state.drop_files(files);
        }
    })
}

fn status_footer(state: Workspace, palette: Palette) -> Option<View> {
    state.io.status.get().map(|(message, tone)| {
        let tint = match tone {
            Tone::Normal => palette.accent_text,
            Tone::Warning => palette.warning,
            Tone::Error => palette.error,
        };
        card(palette, 12.0)
            .test_id("wem-status")
            .role(if tone == Tone::Error {
                AccessibilityRole::Alert
            } else {
                AccessibilityRole::Summary
            })
            .min_h(px(29.0))
            .flex_shrink_0()
            .px(px(11.0))
            .gap(px(8.0))
            .flex_row()
            .items_center()
            .bg(rgb(palette.strong_surface()))
            .child(
                view()
                    .size(px(6.0))
                    .rounded_full()
                    .bg(rgb(tint))
                    .flex_shrink_0(),
            )
            .child(label(message, 11.0, 400, palette.muted).number_of_lines(2))
    })
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    ui::tab_row(
        palette,
        each(
            state.tabs,
            |tab| tab.id(),
            move |tab, _| {
                let tab = tab.get_untracked();
                let doc = tab.document.get();
                dynamic(move || {
                    ui::file_tab(
                        palette,
                        width,
                        doc.name.clone(),
                        state.active.get() == Some(tab),
                        None,
                        move || {
                            if !state.io.busy.get_untracked()
                                && state.active.get_untracked() != Some(tab)
                            {
                                batch(|| {
                                    state.activate(tab);
                                    state.io.status.set(None);
                                });
                            }
                        },
                        move || state.close(tab),
                    )
                })
            },
        ),
        ui::add_tab(palette, move || state.choose())
            .test_id("wem-open-tab")
            .ml(px(3.0))
            .disabled(move || state.io.busy.get()),
    )
}

fn empty(state: Workspace, palette: Palette) -> View {
    launch::landing_with_art(
        palette,
        launch::AppRoute::Wem,
        "wem-empty-mark",
        empty_visual(palette),
        view()
            .test_id("wem-empty-copy")
            .child(launch::title(palette, "打开音频，立即播放或转换"))
            .child(launch::description(
                palette,
                "WEM 可按内部编码导出为 WAV、Ogg 或 AAC。WAV、Ogg 与 AAC 也可以重新封装为 WEM。",
            ))
            .child(ui::formats(palette, ["WEM", "WAV", "OGG", "M4A / AAC"]))
            .child(
                launch::action(palette, "选择音频", Some(OPEN_AUDIO), true, move || {
                    state.choose()
                })
                .mt(px(10.0))
                .test_id("wem-open")
                .disabled(move || state.io.busy.get()),
            )
            .child(launch::note(palette, "也可以将文件拖到此处")),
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

fn loaded(
    sections: Sections,
    state: Workspace,
    tab: Tab,
    palette: Palette,
    layout: Memo<WemLayout>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
) -> View {
    let doc = tab.document.get();
    view()
        .test_id("wem-loaded")
        .gap(px(10.0))
        .min_w(px(0.0))
        .child(
            player(
                tab.playback,
                &doc,
                palette,
                layout,
                viewport,
                viewport_height,
            )
            .style_when(move || sections.secondary(), |s| s.hidden()),
        )
        .child(
            view()
                .test_id("wem-details")
                .min_w(px(0.0))
                .gap(px(10.0))
                .style_when(move || sections.primary(), |s| s.hidden())
                .style_when(move || !layout.get().phone(), |s| s.flex_row())
                .style_when(
                    move || sections.secondary(),
                    |s| s.w_full().max_w(px(950.0)).self_center(),
                )
                .child(
                    converter(state, tab, &doc, palette)
                        .style_when(move || !layout.get().phone(), |s| s.flex_1()),
                )
                .child(
                    source(tab, &doc, palette)
                        .style_when(
                            move || sections.secondary() && layout.get().phone(),
                            |s| s.hidden(),
                        )
                        .style_when(move || !layout.get().phone(), |s| s.w(percentage(0.42))),
                ),
        )
}

fn source(tab: Tab, doc: &Document, p: Palette) -> View {
    let info = doc.info.clone();
    let channels = doc
        .info
        .channels
        .map_or_else(|| "未知".into(), model::channel_label);
    let rate = doc
        .info
        .sample_rate
        .map_or_else(|| "未知".into(), model::sample_rate_label);
    studio::panel(p)
        .test_id("wem-source")
        .role(AccessibilityRole::Region)
        .label("源音频")
        .gap(px(12.0))
        .child(studio::heading(p, AUDIO, "源音频").test_id("wem-source-heading"))
        .child(
            view()
                .test_id("wem-source-identity")
                .flex_row()
                .items_center()
                .gap(px(11.0))
                .child(
                    wem_file_mark(model::format_short(doc.info.format), 45.0, 14.0, p)
                        .test_id("wem-source-mark"),
                )
                .child(wem_file_labels(
                    doc.name.clone(),
                    model::format_label(doc.info.format).to_owned(),
                    p,
                )),
        )
        .child(
            view().test_id("wem-source-metadata").children(
                [
                    ("编码", doc.info.codec.clone()),
                    ("声道", channels),
                    ("采样率", rate),
                    ("文件大小", wem_display_bytes(doc.info.byte_size)),
                ]
                .map(|(title, value)| studio::fact(p, title, value)),
            ),
        )
        .child(view().flex_1())
        .child(
            view()
                .test_id("wem-source-route")
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(studio::badge(p, model::format_short(doc.info.format)))
                .child(icon(crate::ui::icons::ARROW, p.muted, 17.0))
                .child(dynamic(move || {
                    studio::badge(p, model::target_short(tab.target.get(), &info))
                })),
        )
}

fn wem_display_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

fn wem_file_labels(name: String, detail: String, palette: Palette) -> View {
    view()
        .min_w(px(0.0))
        .flex_1()
        .gap(px(4.0))
        .child(
            label(name, 14.0, 640, palette.ink)
                .line_height(px(19.0))
                .truncate(),
        )
        .child(
            label(detail, 11.0, 400, palette.muted)
                .line_height(px(14.0))
                .truncate(),
        )
}

fn wem_file_mark(mark: &'static str, size: f32, radius: f32, palette: Palette) -> View {
    view()
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .rounded(px(radius))
        .items_center()
        .justify_center()
        .accessibility_elements_hidden(true)
        .bg(rgb(palette.accent_soft))
        .child(
            label(mark, 11.0, 650, palette.muted)
                .font_family("ui-monospace, SFMono-Regular, Menlo, monospace"),
        )
}

fn player(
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
                            ("播放不可用", "wem-unavailable")
                        } else if state.buffering {
                            ("缓冲中", "wem-buffering")
                        } else if state.playing {
                            ("播放中", "wem-playing")
                        } else if state.ended {
                            ("已结束", "wem-ended")
                        } else if !state.loaded {
                            ("正在载入", "wem-loading")
                        } else if state.position > 0.0 {
                            ("已暂停", "wem-paused")
                        } else {
                            ("就绪", "wem-ready")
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
        .map_or_else(|| "未知声道".into(), model::channel_label);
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

fn wem_shadow(y: f32, blur: f32, spread: f32, color: u32) -> BoxShadow {
    BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color: rgba(color).into(),
        ..Default::default()
    }
}

fn waveform(palette: Palette, playback: Playback, sizes: Memo<(f32, f32)>) -> View {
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

fn waveform_bars(accent: u32, width: f32, height: f32, levels: [f32; BARS]) -> Painter {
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

fn controls(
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
                "播放进度",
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
                "暂停"
            } else {
                "播放"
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
                        "取消静音"
                    } else {
                        "静音"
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
                    "音量",
                    100.0,
                    false,
                    volume,
                    || false,
                    move |value| playback.set_volume((value / 100.0) as f32),
                )),
        )
        .child(
            wem_transport_button(
                button("切换播放速度", move || playback.cycle_rate()),
                palette,
            )
            .label(move || SharedString::from(format!("播放速度 {}×", playback.rate.get())))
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
        .label("音频播放控制")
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
    name: &'static str,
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

fn time(seconds: f64) -> String {
    let whole = if seconds.is_finite() && seconds >= 0.0 {
        seconds as u64
    } else {
        0
    };
    if whole >= 3600 {
        format!("{}:{:02}:{:02}", whole / 3600, whole / 60 % 60, whole % 60)
    } else {
        format!("{}:{:02}", whole / 60, whole % 60)
    }
}

fn converter(state: Workspace, tab: Tab, doc: &Document, p: Palette) -> View {
    let choices = model::available_targets(&doc.info);
    let description = choices.clone();
    let busy = move || state.io.busy.get();
    studio::panel(p)
        .test_id("wem-converter")
        .role(AccessibilityRole::Region)
        .label("转换与导出")
        .child(studio::heading(p, CONVERT, "转换与导出").test_id("wem-converter-heading"))
        .child(wem_target_field(state, tab, p, choices))
        .child(dynamic(move || {
            label(
                selected_target(&description, tab.target.get()).detail,
                13.0,
                460,
                p.muted,
            )
            .test_id("wem-target-detail")
            .mt(px(9.0))
            .mb(px(15.0))
            .line_height(px(19.0))
        }))
        .child(dynamic(move || {
            studio::action(
                p,
                wem_conversion_label(busy()),
                CONVERT,
                tab.output.with(Option::is_none),
                move || state.convert(tab),
            )
            .test_id("wem-convert")
            .disabled(busy)
        }))
        .child(dynamic(move || {
            if let Some(output) = tab.output.get() {
                wem_generated_output(state, tab, output, p)
            } else {
                wem_output_placeholder(p)
            }
        }))
}

fn wem_conversion_label(busy: bool) -> &'static str {
    if busy {
        "正在转换…"
    } else {
        "开始转换"
    }
}

fn wem_target_field(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    choices: Vec<TargetOption>,
) -> View {
    use crate::ui::select::field_select;

    const CAPTION: &str = "输出格式";
    let current = choices.clone();
    let caption = choices.clone();
    let values = choices
        .iter()
        .map(|choice| SelectItem::new(target_key(choice.target), choice.label))
        .collect::<Vec<_>>();
    view()
        .test_id("wem-output-format")
        .mt(px(14.0))
        .gap(px(8.0))
        .min_w(px(0.0))
        .flex_shrink_0()
        .child(label(CAPTION, 13.0, 560, palette.muted).line_height(px(14.0)))
        .child(
            field_select(palette, 42.0, move || {
                selected_target(&caption, tab.target.get()).label.into()
            })
            .accessibility_label(CAPTION)
            .items(values)
            .value(move || {
                nsh_base::SelectValue::from(target_key(
                    selected_target(&current, tab.target.get()).target,
                ))
            })
            .disabled(move || state.io.busy.get())
            .on_change(move |value: &Option<SharedString>| {
                if let Some(choice) = choices
                    .iter()
                    .find(|choice| value.as_deref() == Some(target_key(choice.target)))
                {
                    state.select_target(tab, choice.target);
                }
            }),
        )
}

fn wem_output_frame(palette: Palette) -> View {
    card(palette, 16.0)
        .mt(px(13.0))
        .flex_shrink_0()
        .bg(rgb(palette.control))
}

fn wem_output_placeholder(palette: Palette) -> View {
    wem_output_frame(palette)
        .test_id("wem-output-placeholder")
        .min_h(px(72.0))
        .p(px(12.0))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            icon(
                "m12 3 1.4 4.6L18 9l-4.6 1.4L12 15l-1.4-4.6L6 9l4.6-1.4L12 3Z",
                palette.faint,
                20.0,
            )
            .flex_shrink_0(),
        )
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(label("输出将在这里出现", 11.0, 650, palette.muted).line_height(px(14.0)))
                .child(
                    label("转换完成后可直接导出", 11.0, 400, palette.faint).line_height(px(14.0)),
                ),
        )
}

fn wem_generated_output(
    state: Workspace,
    tab: Tab,
    output: crate::wem_workspace::Converted,
    palette: Palette,
) -> View {
    let mark = if output.name.to_ascii_lowercase().ends_with(".wem") {
        "W"
    } else {
        "∿"
    };
    wem_output_frame(palette)
        .test_id("wem-output")
        .p(px(11.0))
        .gap(px(10.0))
        .child(
            view()
                .test_id("wem-output-result")
                .flex_row()
                .items_center()
                .gap(px(9.0))
                .child(wem_file_mark(mark, 34.0, 11.0, palette))
                .child(wem_file_labels(
                    output.name,
                    format!("{} · 已生成", wem_display_bytes(output.bytes.len() as u64)),
                    palette,
                ))
                .child(
                    view()
                        .w(px(20.0))
                        .h(px(20.0))
                        .rounded_full()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .accessibility_elements_hidden(true)
                        .bg(rgb(palette.accent_soft))
                        .child(label("✓", 11.0, 650, palette.accent_text)),
                ),
        )
        .child(
            studio::action(palette, "导出文件", DOWNLOAD, true, move || {
                state.export(tab)
            })
            .test_id("wem-save")
            .disabled(move || state.io.busy.get()),
        )
}

fn selected_target(choices: &[TargetOption], target: ExportTarget) -> TargetOption {
    choices
        .iter()
        .find(|choice| choice.target == target)
        .copied()
        .unwrap_or(choices[0])
}

fn target_key(target: ExportTarget) -> &'static str {
    match target {
        ExportTarget::Automatic => "automatic",
        ExportTarget::Wav => "wav",
        ExportTarget::Ogg => "ogg",
        ExportTarget::Aac => "aac",
        ExportTarget::PcmWem => "pcm-wem",
        ExportTarget::AdpcmWem => "adpcm-wem",
        ExportTarget::VorbisWem => "vorbis-wem",
        ExportTarget::AacWem => "aac-wem",
    }
}

#[cfg(test)]
mod layout_tests {
    use super::{BARS, WemLayout, waveform_bars};

    #[test]
    fn waveform_keeps_its_bars_without_per_bar_shadow_on_macos() {
        use nsh_core::canvas::CanvasOp;

        let levels = std::array::from_fn(|i| i as f32 / (BARS - 1) as f32);
        let drawing = waveform_bars(0x33ccbb, 600.0, 162.0, levels).finish();
        let fills = drawing
            .ops
            .iter()
            .filter(|op| matches!(op, CanvasOp::Fill(..)));
        assert_eq!(fills.count(), BARS);
        let casts_shadow = drawing
            .ops
            .iter()
            .any(|op| matches!(op, CanvasOp::ShadowBlur(radius) if radius.0 > 0.0));
        assert_eq!(casts_shadow, !cfg!(target_os = "macos"));
    }

    #[test]
    fn audio_layout_uses_host_breakpoints() {
        for (width, expected) in [
            (390.0, WemLayout::Tight),
            (400.0, WemLayout::Tight),
            (401.0, WemLayout::Phone),
            (560.0, WemLayout::Phone),
            (561.0, WemLayout::Tablet),
            (820.0, WemLayout::Tablet),
            (821.0, WemLayout::Medium),
            (1060.0, WemLayout::Medium),
            (1061.0, WemLayout::Wide),
        ] {
            assert_eq!(WemLayout::at(width), expected);
        }
    }
}

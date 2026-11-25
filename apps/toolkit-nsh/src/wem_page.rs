use nsh_base::{SelectItem, SliderValue, slider};
use nsh_core::{keymap::Keystroke, prelude::*};
use wem_audio_worker::ExportTarget;
use wem_tool::model::{self, TargetOption};

use crate::{
    file_io::{Tone, with_drop},
    ui::workspace::{self as ui, CODE, DOWNLOAD, FILE},
    ui::{Palette, button, card, form::select_field_with_disabled, icon, label},
    wem_playback::{BARS, Playback},
    wem_workspace::{Document, Tab, Workspace},
};

const AUDIO: &str =
    "M9 18V5l12-2v13m-12 2a3 3 0 1 0-6 0a3 3 0 0 0 6 0Zm12-2a3 3 0 1 0-6 0a3 3 0 0 0 6 0Z";
const OPEN_AUDIO: &str =
    "M3 7a3 3 0 0 1 3-3h4l2 2h6a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V7Zm0 3h18";
const PLAY: &str = "M8 5l12 7-12 7V5Z";
const PAUSE: &str = "M8 5h3v14H8zm7 0h3v14h-3z";
const VOLUME: &str = "M3 9h4l5-4v14l-5-4H3V9Zm12-1a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14";
const MUTED: &str = "M3 9h4l5-4v14l-5-4H3V9Zm12 1 5 5m0-5-5 5";
const CONVERT: &str = "M3 7h17l-4-4m5 14H4l4 4";

pub(super) fn page(state: Workspace, palette: Palette, width: f32) -> View {
    let page = ui::frame(width, 10.0)
        .style_when(
            move || state.active.get().is_none(),
            |style| {
                style
                    .px(px(12.0))
                    .pb(px(if width <= 820.0 { 10.0 } else { 22.0 }))
            },
        )
        .pt(move || {
            px(match (state.active.get().is_none(), width <= 560.0) {
                (true, _) => 12.0,
                (false, true) => 7.0,
                (false, false) => 11.0,
            })
        })
        .child(when(
            move || state.tabs.with(|tabs| !tabs.is_empty()),
            move || tabs(state, palette, width),
        ))
        .child(
            ui::workspace_card(palette, state.io, "松开以打开音频")
                .bg(rgba(0))
                .border_color(rgba(0))
                .style_when(
                    move || state.active.get().is_none(),
                    |style| style.border(px(0.0)),
                )
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => loaded(state, tab, palette, width),
                    None => empty(state, palette, width),
                })),
        )
        .child(dynamic(move || {
            state.io.status.get().map(|(message, tone)| {
                let color = match tone {
                    Tone::Normal => 0x50bd80,
                    Tone::Warning => palette.warning,
                    Tone::Error => palette.error,
                };
                card(palette, 11.0)
                    .min_h(px(29.0))
                    .flex_shrink_0()
                    .px(px(10.0))
                    .gap(px(7.0))
                    .flex_row()
                    .items_center()
                    .bg(rgb(palette.surface))
                    .test_id("wem-status")
                    .role(if tone == Tone::Error {
                        AccessibilityRole::Alert
                    } else {
                        AccessibilityRole::Summary
                    })
                    .child(
                        view()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded(px(3.0))
                            .bg(rgb(color))
                            .flex_shrink_0(),
                    )
                    .child(label(message, 10.0, 545, palette.muted).number_of_lines(2))
            })
        }));
    with_drop(page, "wem-workspace", state.io, move |files| {
        state.drop_files(files)
    })
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    ui::tab_row(palette).child(
        scroll().horizontal().h_full().w_full().child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .child(each(
                    state.tabs,
                    |tab| tab.id(),
                    move |tab, _| {
                        let tab = tab.get_untracked();
                        let doc = tab.document.get();
                        dynamic(move || {
                            ui::file_tab(
                                palette,
                                doc.name.clone(),
                                state.active.get() == Some(tab),
                                false,
                                move || state.activate(tab),
                                move || state.close(tab),
                            )
                            .w(px(if width <= 560.0 {
                                150.0
                            } else {
                                260.0
                            }))
                        })
                    },
                ))
                .child(
                    ui::add_tab(palette, move || state.choose())
                        .test_id("wem-open-tab")
                        .disabled(move || state.io.busy.get()),
                ),
        ),
    )
}

fn empty(state: Workspace, palette: Palette, width: f32) -> View {
    let stacked = width <= 820.0;
    let phone = width <= 560.0;
    let viewport = window().width.0.max(width);
    let padding = (viewport * 0.07).clamp(30.0, 90.0);
    let gap = (viewport * 0.07).clamp(30.0, 100.0);
    let track = ((width - 26.0 - 2.0 * padding - gap) * (8.0 / 17.0)).max(220.0);
    let title_size = if phone {
        25.0
    } else {
        (viewport * 0.03).clamp(22.0, 38.0)
    };
    let panel_color = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    let card = card(palette, 24.0)
        .bg(rgba(panel_color << 8 | 0xde))
        .inline_style(background(if palette.dark {
            "radial-gradient(circle at 27% 50%, #204240, transparent 31%)"
        } else {
            "radial-gradient(circle at 27% 50%, #e2f8f5, transparent 31%)"
        }))
        .test_id("wem-empty");
    let art = empty_visual(palette, stacked, viewport);
    let copy = empty_copy(state, palette, stacked, title_size);

    if stacked {
        view().flex_1().min_h(px(0.0)).child(
            scroll().flex_1().min_h(px(0.0)).child(
                card.min_h(px(if phone {
                    610.0
                } else {
                    (window().height.0 - 122.0).max(540.0)
                }))
                .px(px(if phone { 18.0 } else { 30.0 }))
                .py(px(if phone { 24.0 } else { 30.0 }))
                .gap(px(10.0))
                .child(view().flex_grow(1.0).justify_center().child(art.w_full()))
                .child(
                    view()
                        .flex_grow(1.0)
                        .justify_center()
                        .items_center()
                        .child(copy),
                ),
            ),
        )
    } else {
        card.flex_1()
            .min_h(px(0.0))
            .flex_row()
            .items_center()
            .gap(px(gap))
            .px(px(padding))
            .child(art.w(px(track)).flex_shrink_0())
            .child(copy.flex_1())
    }
}

fn background(css: &str) -> nsh_core::element::Style {
    let key = nsh_core::StyleKey::BackgroundImage;
    nsh_core::element::Style::default().with(
        key,
        key.parse_value(nsh_core::StyleValue::Str(css))
            .expect("valid WEM background gradient"),
    )
}

fn empty_visual(palette: Palette, stacked: bool, viewport: f32) -> View {
    // The legacy artwork is a grooved record and a translucent wave, not a file icon.
    let disc = if stacked {
        190.0
    } else {
        (viewport * 0.23).clamp(180.0, 270.0)
    };
    let panel = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    let shadow = |y, blur, spread, color| BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color,
        ..Default::default()
    };
    let elevation = if palette.dark {
        [
            shadow(0.0, 0.0, 1.0, rgba(0xffffff14).into()),
            shadow(4.0, 8.0, -2.0, rgba(0x00000059).into()),
            shadow(16.0, 32.0, -10.0, rgba(0x00000073).into()),
        ]
    } else {
        [
            shadow(0.0, 0.0, 1.0, rgba(0x141a260f).into()),
            shadow(4.0, 8.0, -2.0, rgba(0x141a261a).into()),
            shadow(16.0, 32.0, -10.0, rgba(0x141a2638).into()),
        ]
    };
    let wave_inset = percentage(if stacked { 0.15 } else { 0.03 });
    let bar_color = rgba(palette.accent << 8 | 0xb8);
    const LEGACY_WAVE: [u8; 17] = [
        24, 42, 68, 36, 76, 52, 88, 45, 64, 30, 74, 56, 92, 48, 70, 34, 24,
    ];
    view().h(px(if stacked { 220.0 } else { 300.0 })).flex_shrink_0()
        .items_center().justify_center().pointer_events(PointerEvents::None)
        .accessibility_elements_hidden(true)
        .child(record_drift(
            view().w(px(disc)).h(px(disc)).rounded_full().border_1()
                .border_color(rgb(if palette.dark { 0x316d68 } else { 0x9ceade }))
                .inline_style(background(if palette.dark {
                    "repeating-radial-gradient(circle, transparent 0px 12px, #33ccbb14 13px 14px), radial-gradient(circle, #204240, transparent 68%)"
                } else {
                    "repeating-radial-gradient(circle, transparent 0px 12px, #33ccbb14 13px 14px), radial-gradient(circle, #e2f8f5, transparent 68%)"
                }))
                .shadow(elevation).items_center().justify_center().test_id("wem-record")
                .child(view().w(percentage(0.28)).h(percentage(0.28)).rounded_full().border_1()
                    .border_color(rgb(if palette.dark { 0x327c73 } else { 0x85d9ce }))
                    .bg(rgb(palette.accent_soft)))
                .child(view().absolute().w(percentage(0.08)).h(percentage(0.08))
                    .left(percentage(0.46)).top(percentage(0.46)).rounded_full()
                    .bg(rgb(palette.accent)).shadow([shadow(0.0, 28.0, 0.0, rgb(palette.accent).into())])),
        ))
        .child(
            view().absolute().left(wave_inset).right(wave_inset)
                .bottom(percentage(if stacked { 0.04 } else { 0.16 }))
                .h(px(82.0)).rounded(px(20.0)).border_1().border_color(rgb(palette.border))
                .bg(rgba(panel << 8 | 0xd4)).backdrop_blur(px(18.0)).shadow(elevation)
                .flex_row().justify_center().items_center().gap(px(6.0))
                .test_id("wem-empty-wave")
                .children(LEGACY_WAVE.map(|height| {
                    view().w(px(4.0)).h(percentage(f32::from(18 + height / 3) / 100.0))
                        .rounded(px(4.0)).bg(bar_color)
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

fn empty_copy(state: Workspace, palette: Palette, stacked: bool, title_size: f32) -> View {
    let format = |name| {
        view()
            .h(px(30.0))
            .px(px(12.0))
            .justify_center()
            .rounded(px(8.0))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.control))
            .child(
                label(name, 11.0, 600, palette.muted)
                    .font_family("monospace")
                    .number_of_lines(1),
            )
    };
    const CHOOSE: &str = "选择音频";
    const BUTTON_INK: u32 = 0x072925;
    view()
        .min_w(px(0.0))
        .max_w(px(470.0))
        .items_start()
        .when(stacked, |view| view.items_center())
        .test_id("wem-empty-copy")
        .child(label("AUDIO WORKSPACE", 8.0, 800, palette.accent_text).letter_spacing(px(1.2)))
        .child(
            label("打开音频，立即播放或转换", title_size, 700, palette.ink)
                .line_height(px(title_size * 1.18))
                .letter_spacing(px(-title_size * 0.035))
                .mt(px(8.0))
                .mb(px(12.0))
                .role(AccessibilityRole::Header)
                .when(stacked, |text| text.text_center()),
        )
        .child(
            label(
                "WEM 可按内部编码导出为 WAV、Ogg 或 AAC；WAV、Ogg 与 AAC 也可以重新封装为 WEM。",
                11.0,
                400,
                palette.muted,
            )
            .line_height(px(19.25))
            .when(stacked, |text| text.text_center()),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(7.0))
                .items_center()
                .my(px(20.0))
                .when(stacked, |view| view.justify_center())
                .child(format("WEM"))
                .child(label("↔", 11.0, 400, palette.faint))
                .children(["WAV", "OGG", "M4A / AAC"].map(format)),
        )
        .child(
            button(CHOOSE, move || state.choose())
                .h(px(42.0))
                .w(px(132.0))
                .rounded(px(14.0))
                .focusable(true)
                .bg_linear(deg(135.0))
                .gradient_from(rgb(palette.accent))
                .gradient_to(rgb(palette.accent_text))
                .shadow([BoxShadow {
                    offset_y: px(10.0),
                    blur: px(24.0),
                    color: rgba(palette.accent << 8 | 0x2b).into(),
                    ..Default::default()
                }])
                .test_id("wem-open")
                .disabled(move || state.io.busy.get())
                .disabled_style(|s| s.opacity(0.48))
                .child(icon(OPEN_AUDIO, BUTTON_INK, 17.0))
                .child(label(CHOOSE, 10.0, 800, BUTTON_INK)),
        )
        .child(label("也可以将文件拖到此处", 8.0, 400, palette.faint).mt(px(9.0)))
}

fn loaded(state: Workspace, tab: Tab, palette: Palette, width: f32) -> View {
    let doc = tab.document.get();
    if width > 820.0 {
        let large = width > 1060.0;
        view()
            .flex_1()
            .min_h(px(0.0))
            .gap(px(10.0))
            .flex_row()
            .child(
                source(tab, &doc, palette)
                    .w(px(if large { 270.0 } else { 210.0 }))
                    .flex_shrink_0(),
            )
            .child(player(tab.playback, &doc, palette, width > 1020.0, true).flex_1())
            .child(
                converter(state, tab, &doc, palette)
                    .w(px(if large { 300.0 } else { 235.0 }))
                    .flex_shrink_0(),
            )
    } else {
        let narrow = width <= 560.0;
        let player = player(tab.playback, &doc, palette, !narrow, false)
            .h(px(if narrow { 350.0 } else { 390.0 }))
            .flex_shrink_0();
        let source = source(tab, &doc, palette).min_h(px(330.0));
        let convert = converter(state, tab, &doc, palette).min_h(px(330.0));
        let panels = if narrow {
            view()
                .gap(px(9.0))
                .child(source)
                .child(player)
                .child(convert)
        } else {
            view().gap(px(9.0)).child(player).child(
                view()
                    .flex_row()
                    .gap(px(9.0))
                    .child(source.flex_1())
                    .child(convert.flex_1()),
            )
        };
        view()
            .flex_1()
            .min_h(px(0.0))
            .child(scroll().flex_1().min_h(px(0.0)).child(panels))
    }
}

fn box_panel(palette: Palette) -> View {
    card(palette, 17.0)
        .bg(rgb(palette.surface))
        .p(px(13.0))
        .gap(px(11.0))
        .min_h(px(0.0))
        .min_w(px(0.0))
}

fn source(tab: Tab, doc: &Document, palette: Palette) -> View {
    let info = doc.info.clone();
    let channels = doc
        .info
        .channels
        .map_or_else(|| "未知".into(), model::channel_label);
    let sample_rate = doc
        .info
        .sample_rate
        .map_or_else(|| "未知".into(), model::sample_rate_label);
    box_panel(palette)
        .test_id("wem-source")
        .p(px(16.0))
        .gap(px(0.0))
        .child(ui::panel_heading(palette, "SOURCE", "源音频", AUDIO))
        .child(
            identity(
                palette,
                &doc.name,
                format!(
                    "{} · {}",
                    model::format_label(doc.info.format),
                    doc.info.codec
                ),
            )
            .mt(px(18.0))
            .mb(px(16.0)),
        )
        .child(ui::fact(palette, "编码", doc.info.codec.clone()).min_h(px(35.0)))
        .child(ui::fact(palette, "声道", channels).min_h(px(35.0)))
        .child(ui::fact(palette, "采样率", sample_rate).min_h(px(35.0)))
        .child(ui::fact(palette, "文件大小", ui::units(doc.info.byte_size)).min_h(px(35.0)))
        .child(view().flex_1().min_h(px(8.0)))
        .child(
            view()
                .mt(px(6.0))
                .flex_row()
                .justify_center()
                .items_center()
                .gap(px(7.0))
                .child(pill(palette, model::format_short(doc.info.format)))
                .child(label("→", 12.0, 580, palette.muted))
                .child(dynamic(move || {
                    pill(palette, model::target_short(tab.target.get(), &info))
                })),
        )
}

fn identity(palette: Palette, name: &str, detail: String) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .min_w(px(0.0))
        .child(ui::badge(palette, AUDIO, 40.0))
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(3.0))
                .child(label(name.to_owned(), 12.0, 680, palette.ink).number_of_lines(1))
                .child(label(detail, 10.0, 530, palette.muted).number_of_lines(1)),
        )
}

fn pill(palette: Palette, name: &'static str) -> View {
    view()
        .p(px(6.0))
        .rounded(px(8.0))
        .bg(rgb(palette.accent_soft))
        .child(label(name, 10.0, 680, palette.accent_text).number_of_lines(1))
}

fn player(playback: Playback, doc: &Document, palette: Palette, wide: bool, desktop: bool) -> View {
    let wave_height = if desktop {
        (window().height.0 * 0.22).clamp(114.0, 210.0)
    } else {
        136.0
    };
    box_panel(palette)
        .test_id("wem-player")
        .p(px(if desktop && wide { 34.0 } else { 18.0 }))
        .child(
            view()
                .absolute()
                .top(px(16.0))
                .left(px(20.0))
                .right(px(20.0))
                .flex_row()
                .justify_between()
                .items_center()
                .gap(px(7.0))
                .child(
                    view()
                        .gap(px(3.0))
                        .child(ui::kicker(palette, "PLAYER"))
                        .child(label("预听", 15.0, 720, palette.ink)),
                )
                .child(dynamic(move || {
                    let (value, key) = playback.state.with(|state| {
                        if state.failed.is_some() {
                            ("播放不可用", "wem-unavailable")
                        } else if state.buffering {
                            ("缓冲中", "wem-buffering")
                        } else if state.playing {
                            ("播放中", "wem-playing")
                        } else if !state.loaded {
                            ("加载中", "wem-loading")
                        } else if state.position > 0.0 {
                            ("已暂停", "wem-paused")
                        } else {
                            ("就绪", "wem-ready")
                        }
                    });
                    pill(palette, value).test_id(key)
                })),
        )
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .justify_center()
                .gap(px(11.0))
                .pt(px(34.0))
                .child(waveform(palette, playback, wave_height, desktop))
                .child(identity(
                    palette,
                    &doc.name,
                    format!(
                        "{} · {}",
                        doc.info.codec,
                        doc.info
                            .channels
                            .map_or_else(|| "未知声道".into(), model::channel_label)
                    ),
                ))
                .child(controls(palette, playback, wide)),
        )
        .child(
            doc.warning
                .as_ref()
                .map(|warning| label(warning.clone(), 10.0, 530, palette.warning)),
        )
        .child(dynamic(move || {
            playback
                .state
                .with(|state| state.failed.clone())
                .map(|error| label(error, 10.0, 600, palette.error).role(AccessibilityRole::Alert))
        }))
}

fn waveform(palette: Palette, playback: Playback, height: f32, desktop: bool) -> View {
    let samples = playback.waveform.get_untracked();
    view()
        .test_id("wem-waveform")
        .h(px(height))
        .min_w(px(0.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(if desktop { 4.0 } else { 1.3 }))
        .px(px(5.0))
        .rounded(px(13.0))
        .bg_radial()
        .gradient_from(rgb(palette.accent_soft))
        .gradient_to(rgb(palette.surface))
        .children((0..BARS).map(|index| {
            let amplitude = samples.map_or_else(
                || 0.08 + ((index as f32 * 0.68).sin() * 0.07).abs(),
                |wave| wave[index],
            );
            view()
                .flex_1()
                .min_w(px(1.0))
                .max_w(px(5.0))
                .rounded(px(3.0))
                .h(px(5.0 + amplitude.sqrt() * 101.0))
                .bg(move || {
                    let current = playback
                        .state
                        .with(|state| state.position / state.duration.max(0.01));
                    let passed = index as f64 / BARS as f64 <= current;
                    rgba((palette.accent << 8) | if passed { 0xf0 } else { 0x95 })
                })
        }))
}

fn controls(palette: Palette, playback: Playback, wide: bool) -> View {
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
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .min_w(px(0.0))
        .child(dynamic(move || {
            label(
                time(playback.state.with(|s| s.position)),
                10.0,
                630,
                palette.muted,
            )
            .test_id("wem-position")
        }))
        .child(
            bar(
                palette,
                "播放进度",
                1000.0,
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
            label(
                time(playback.state.with(|s| s.duration)),
                10.0,
                630,
                palette.muted,
            )
            .test_id("wem-duration")
        }));
    let play = button("", move || playback.toggle())
        .label(move || {
            SharedString::from(if playback.desired.get() {
                "暂停"
            } else {
                "播放"
            })
        })
        .focusable(true)
        .w(px(36.0))
        .h(px(34.0))
        .rounded(px(9.0))
        .flex_shrink_0()
        .bg(rgb(palette.accent))
        .disabled(move || !playback.active.get())
        .test_id("wem-play")
        .child(dynamic(move || {
            icon(
                if playback.desired.get() { PAUSE } else { PLAY },
                0x07342f,
                15.0,
            )
        }));
    let volume_controls = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .min_w(px(0.0))
        .child(
            button("", move || playback.toggle_mute())
                .label(move || {
                    SharedString::from(if playback.volume.get().muted {
                        "取消静音"
                    } else {
                        "静音"
                    })
                })
                .w(px(27.0))
                .h(px(30.0))
                .focusable(true)
                .test_id("wem-mute")
                .child(dynamic(move || {
                    icon(
                        if playback.volume.get().muted {
                            MUTED
                        } else {
                            VOLUME
                        },
                        palette.muted,
                        14.0,
                    )
                })),
        )
        .child(view().w(px(63.0)).child(bar(
            palette,
            "音量",
            100.0,
            volume,
            || false,
            move |value| playback.set_volume((value / 100.0) as f32),
        )))
        .child(
            button("切换播放速度", move || playback.cycle_rate())
                .label(move || SharedString::from(format!("播放速度 {}×", playback.rate.get())))
                .w(px(49.0))
                .h(px(29.0))
                .rounded(px(7.0))
                .bg(rgb(palette.control))
                .focusable(true)
                .test_id("wem-rate")
                .child(dynamic(move || {
                    label(format!("{}×", playback.rate.get()), 10.0, 650, palette.ink)
                })),
        );
    let row = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .justify_between();
    let focused = signal(false);
    let shortcuts = KeyCapture::keys(
        [
            "space", "k", "shift+k", "left", "right", "m", "shift+m", "home", "end",
        ]
        .map(|key| Keystroke::parse_with(key, false).expect("WEM playback shortcut")),
    );
    card(palette, 12.0)
        .p(px(7.0))
        .gap(px(7.0))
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
        .child(if wide {
            view().child(
                row.child(play)
                    .child(timeline.flex_1())
                    .child(volume_controls),
            )
        } else {
            view()
                .gap(px(5.0))
                .child(timeline)
                .child(row.child(play).child(volume_controls))
        })
}

fn bar(
    palette: Palette,
    name: &'static str,
    max: f64,
    value: impl Fn() -> SliderValue + 'static,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(f64) + 'static,
) -> View {
    view().min_w(px(0.0)).flex_1().child(
        slider()
            .min(0.0)
            .max(max)
            .step(1.0)
            .value(value)
            .disabled(disabled)
            .accessibility_label(name)
            .track_style(|style| style.h(px(20.0)).px(px(3.0)).justify_center())
            .indicator_style(move |style| {
                style
                    .h(px(5.0))
                    .rounded(px(3.0))
                    .bg(rgb(palette.control_hover))
            })
            .range_style(move |style| style.rounded(px(3.0)).bg(rgb(palette.accent)))
            .thumb_style(move |style| {
                style
                    .w(px(12.0))
                    .h(px(12.0))
                    .rounded(px(6.0))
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
    let whole = seconds as u64;
    if whole >= 3600 {
        format!("{}:{:02}:{:02}", whole / 3600, whole / 60 % 60, whole % 60)
    } else {
        format!("{}:{:02}", whole / 60, whole % 60)
    }
}

fn converter(state: Workspace, tab: Tab, doc: &Document, palette: Palette) -> View {
    let choices = model::available_targets(&doc.info);
    let current = choices.clone();
    let description = choices.clone();
    let values = choices
        .iter()
        .map(|choice| SelectItem::new(target_key(choice.target), choice.label))
        .collect();
    box_panel(palette)
        .test_id("wem-converter")
        .p(px(16.0))
        .child(ui::panel_heading(palette, "CONVERT", "转换与导出", CONVERT))
        .child(select_field_with_disabled(
            palette,
            "输出格式",
            move || {
                let target = tab.target.get();
                target_key(selected_target(&current, target).target).into()
            },
            values,
            move || state.io.busy.get(),
            move |value| {
                if let Some(choice) = choices
                    .iter()
                    .find(|choice| target_key(choice.target) == value)
                {
                    state.select_target(tab, choice.target);
                }
            },
        ))
        .child(dynamic(move || {
            label(
                selected_target(&description, tab.target.get()).detail,
                11.0,
                530,
                palette.muted,
            )
        }))
        .child(
            button("开始转换", move || state.convert(tab))
                .h(px(40.0))
                .mt(px(14.0))
                .focusable(true)
                .rounded(px(13.0))
                .bg(rgb(palette.accent))
                .hover(|style| style.opacity(0.88))
                .disabled_style(|style| style.opacity(0.50))
                .child(icon(CONVERT, 0x07342f, 14.0))
                .child(label("开始转换", 11.0, 690, 0x07342f))
                .disabled(move || state.io.busy.get())
                .test_id("wem-convert"),
        )
        .child(dynamic(move || {
            if let Some(output) = tab.output.get() {
                card(palette, 12.0)
                    .p(px(8.0))
                    .gap(px(7.0))
                    .test_id("wem-output")
                    .child(identity(
                        palette,
                        &output.name,
                        format!("{} · 已生成", ui::units(output.bytes.len() as u64)),
                    ))
                    .child(
                        ui::action(palette, "导出文件", Some(DOWNLOAD), false, move || {
                            state.export(tab)
                        })
                        .test_id("wem-save")
                        .disabled(move || state.io.busy.get()),
                    )
            } else {
                card(palette, 12.0)
                    .p(px(8.0))
                    .gap(px(4.0))
                    .child(icon(FILE, palette.muted, 14.0))
                    .child(label("输出将在这里出现", 11.0, 635, palette.ink))
                    .child(label("转换完成后可直接导出", 10.0, 525, palette.muted))
            }
        }))
        .child(dynamic(move || {
            state.io.busy.get().then(|| icon(CODE, palette.muted, 12.0))
        }))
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

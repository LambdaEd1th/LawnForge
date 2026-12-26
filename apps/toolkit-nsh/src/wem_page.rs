use nsh_base::{SelectItem, SliderValue, slider};
use nsh_core::{keymap::Keystroke, prelude::*};
use wem_audio_worker::ExportTarget;
use wem_tool::model::{self, TargetOption};

use crate::{
    file_io::{Tone, with_drop},
    ui::workspace::{self as ui, DOWNLOAD},
    ui::{Palette, button, card, icon, label},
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

    fn columns(self) -> &'static str {
        match self {
            Self::Wide => "270px minmax(330px, 1fr) 300px",
            Self::Medium => "210px minmax(280px, 1fr) 235px",
            Self::Tablet => "minmax(0px, 1fr) minmax(230px, 0.65fr)",
            Self::Phone | Self::Tight => "minmax(0px, 1fr)",
        }
    }

    fn rows(self, available: f32) -> SharedString {
        match self {
            Self::Phone | Self::Tight => SharedString::from("330px 350px 330px"),
            Self::Tablet => {
                SharedString::from(format!("390px {}px", (available - 400.0).max(270.0)))
            }
            _ => SharedString::from(format!("{}px", available.max(365.0))),
        }
    }
}

pub(super) fn page(
    state: Workspace,
    shown: Memo<bool>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
    host_width: Memo<f32>,
) -> View {
    let layout = computed(move || WemLayout::at(host_width.get()));
    let scroll_ref = element_ref();
    effect(move || {
        let selected = state.active.get();
        if shown.get() && selected.is_some() {
            // Match the Dioxus page's scroll reset for new source audio.
            after_answer(move || scroll_ref.scroll_to(point(px(0.0), px(0.0)), false));
        }
    });
    let page = ui::drawerless_frame()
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
                .border(px(0.0))
                .child(when(
                    move || state.active.get().is_some(),
                    move || {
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
                                        tabs(state, Palette::current(), viewport.get())
                                    }))
                                    .child(dynamic(move || {
                                        state.active.get().map(|tab| {
                                            loaded(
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
                            .child(dynamic(move || {
                                empty(state, Palette::current(), host_width.get())
                            }))
                            // Preserve the empty footer track and its 10px gap
                            // even when there is no status text.
                            .child(dynamic(move || {
                                status_footer(state, Palette::current()).unwrap_or_else(view)
                            }))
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
            Tone::Normal => 0x50bd80,
            Tone::Warning => 0xe0a64a,
            Tone::Error => 0xe46e77,
        };
        let surface = if palette.dark {
            palette.control
        } else {
            palette.card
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
            .bg(rgb(surface).alpha(0.87))
            .child(
                view()
                    .size(px(6.0))
                    .rounded_full()
                    .bg(rgb(tint))
                    .flex_shrink_0(),
            )
            .child(label(message, 9.0, 400, palette.muted).number_of_lines(2))
    })
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    ui::tab_row(palette, |row| {
        row.child(each(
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
        ))
        .child(
            ui::add_tab(palette, move || state.choose())
                .test_id("wem-open-tab")
                .ml(px(3.0))
                .disabled(move || state.io.busy.get()),
        )
    })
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
    let panel_color = palette.strong_surface();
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
                    .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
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
        .child(
            label("AUDIO WORKSPACE", 8.0, 800, palette.accent_text)
                .line_height(px(10.0))
                .letter_spacing(px(1.2)),
        )
        .child(
            label("打开音频，立即播放或转换", title_size, 600, palette.ink)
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

fn loaded(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    layout: Memo<WemLayout>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
) -> View {
    let doc = tab.document.get();
    let side_padding = computed(move || if layout.get().wide() { 16.0 } else { 13.0 });
    let status_visible = computed(move || state.io.status.with(Option::is_some));
    view()
        .test_id("wem-loaded")
        .grid()
        .min_w(px(0.0))
        .gap(px(10.0))
        .grid_template_columns(move || SharedString::from(layout.get().columns()))
        .grid_template_rows(move || {
            let outer = if viewport.get() <= 720.0 {
                157.0
            } else {
                168.0
            };
            let footer = if status_visible.get() { 39.0 } else { 0.0 };
            layout.get().rows(viewport_height.get() - outer - footer)
        })
        // Relocate the grid items without remounting playback, focus or the
        // target Select as the viewport goes through the tablet arrangement.
        .child(
            source(tab, &doc, palette, side_padding)
                .col_start(1i16)
                .row_start(move || {
                    if layout.get() == WemLayout::Tablet {
                        2i16
                    } else {
                        1
                    }
                }),
        )
        .child(
            player(
                tab.playback,
                &doc,
                palette,
                layout,
                viewport,
                viewport_height,
            )
            .col_start(move || if layout.get().stacked() { 1i16 } else { 2 })
            .col_end(move || if layout.get().phone() { 2i16 } else { 3 })
            .row_start(move || if layout.get().phone() { 2i16 } else { 1 }),
        )
        .child(
            converter(state, tab, &doc, palette, side_padding)
                .col_start(move || match layout.get() {
                    WemLayout::Tablet => 2i16,
                    WemLayout::Phone | WemLayout::Tight => 1,
                    _ => 3,
                })
                .row_start(move || match layout.get() {
                    WemLayout::Tablet => 2i16,
                    WemLayout::Phone | WemLayout::Tight => 3,
                    _ => 1,
                }),
        )
}

fn box_panel(palette: Palette) -> View {
    card(palette, 16.0)
        .relative()
        .min_h(px(0.0))
        .shadow(ui::document_shadow(palette.dark))
}

fn source(tab: Tab, doc: &Document, palette: Palette, padding: Memo<f32>) -> View {
    let info = doc.info.clone();
    let channels = doc
        .info
        .channels
        .map_or_else(|| "未知".into(), model::channel_label);
    let sample_rate = doc
        .info
        .sample_rate
        .map_or_else(|| "未知".into(), model::sample_rate_label);
    let panel_height = signal(0.0_f32);
    box_panel(palette)
        .test_id("wem-source")
        .role(AccessibilityRole::Region)
        .label("源音频")
        .child(
            wem_side_scroll("wem-source-scroll")
                .on_layout(move |bounds: &Bounds<Points>| {
                    let height = bounds.size.height.0;
                    if height != panel_height.get_untracked() {
                        panel_height.set(height);
                    }
                })
                .child(
                    view()
                        .min_w(px(0.0))
                        .w_full()
                        // Stretch the route to the bottom on desktop, but
                        // let the entire contents scroll on shorter panels.
                        .min_h(move || px(panel_height.get()))
                        .p(move || px(padding.get()))
                        .child(
                            wem_side_heading(palette, "SOURCE", "源音频", AUDIO)
                                .test_id("wem-source-heading"),
                        )
                        .child(wem_source_identity(doc, palette))
                        .child(
                            view()
                                .test_id("wem-source-metadata")
                                .mt(px(14.0))
                                .flex_shrink_0()
                                .children(
                                    [
                                        ("编码", doc.info.codec.clone()),
                                        ("声道", channels),
                                        ("采样率", sample_rate),
                                        ("文件大小", wem_display_bytes(doc.info.byte_size)),
                                    ]
                                    .map(|(name, value)| wem_source_fact(palette, name, value)),
                                ),
                        )
                        .child(view().min_h(px(18.0)).flex_grow(1.0))
                        .child(
                            view()
                                .test_id("wem-source-route")
                                .flex_row()
                                .flex_shrink_0()
                                .justify_center()
                                .items_center()
                                .gap(px(9.0))
                                .child(wem_route_pill(
                                    palette,
                                    model::format_short(doc.info.format),
                                ))
                                .child(
                                    label("→", 16.0, 400, palette.faint)
                                        .accessibility_elements_hidden(true),
                                )
                                .child(dynamic(move || {
                                    wem_route_pill(
                                        palette,
                                        model::target_short(tab.target.get(), &info),
                                    )
                                })),
                        ),
                ),
        )
}

fn wem_side_scroll(id: &'static str) -> Scroll {
    scroll().test_id(id).flex_1().min_h(px(0.0)).w_full()
}

fn wem_side_heading(
    palette: Palette,
    eyebrow: &'static str,
    title: &'static str,
    glyph: &'static str,
) -> View {
    view()
        .h(px(32.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(
                    label(eyebrow, 8.0, 800, palette.accent_text)
                        .line_height(px(10.0))
                        .letter_spacing(px(1.2)),
                )
                .child(
                    label(title, 13.0, 600, palette.ink)
                        .line_height(px(16.25))
                        .role(AccessibilityRole::Header),
                ),
        )
        .child(
            view()
                .w(px(32.0))
                .h(px(32.0))
                .flex_shrink_0()
                .rounded(px(12.0))
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .child(icon(glyph, palette.accent_text, 17.0)),
        )
}

fn wem_source_identity(doc: &Document, palette: Palette) -> View {
    let mark = match doc.info.format {
        wem_audio_worker::SourceFormat::Wem => "W",
        wem_audio_worker::SourceFormat::Wav => "∿",
        wem_audio_worker::SourceFormat::Ogg => "O",
        wem_audio_worker::SourceFormat::Aac => "A",
    };
    view()
        .test_id("wem-source-identity")
        .mt(px(22.0))
        .pb(px(16.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(11.0))
        .child(wem_file_mark(mark, 44.0, 15.0, palette).test_id("wem-source-mark"))
        .child(wem_file_labels(
            doc.name.clone(),
            format!(
                "{} · {}",
                model::format_label(doc.info.format),
                doc.info.codec
            ),
            palette,
        ))
}

fn wem_source_fact(palette: Palette, name: &'static str, value: String) -> View {
    view()
        .h(px(35.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .border_b_1()
        .border_color(rgb(palette.border).alpha(0.72))
        .child(
            label(name, 9.0, 400, palette.muted)
                .flex_shrink_0()
                .number_of_lines(1),
        )
        .child(label(value, 9.0, 700, palette.ink).text_right().truncate())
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
            label(name, 11.0, 700, palette.ink)
                .line_height(px(13.0))
                .truncate(),
        )
        .child(
            label(detail, 9.0, 400, palette.muted)
                .line_height(px(11.0))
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
            label(mark, 9.0, 900, palette.muted)
                .font_family("ui-monospace, SFMono-Regular, Menlo, monospace"),
        )
}

fn wem_route_pill(palette: Palette, name: &'static str) -> View {
    view()
        .min_w(px(48.0))
        .h(px(25.0))
        .rounded(px(10.0))
        .items_center()
        .justify_center()
        .bg(rgb(palette.accent_soft))
        .child(
            label(name, 8.0, 800, palette.accent_text)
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
    box_panel(palette)
        .test_id("wem-player")
        .relative()
        .justify_center()
        .overflow_hidden()
        .p(move || px(if layout.get().wide() { 34.0 } else { 20.0 }))
        .child(
            view()
                .absolute()
                .top(px(18.0))
                .left(px(20.0))
                .right(px(20.0))
                .flex_row()
                .justify_between()
                .items_center()
                .gap(px(12.0))
                .test_id("wem-player-heading")
                .child(
                    view()
                        .gap(px(3.0))
                        .child(
                            label("PLAYER", 8.0, 800, palette.accent_text)
                                .line_height(px(10.0))
                                .letter_spacing(px(1.2)),
                        )
                        .child(
                            label("预听", 13.0, 700, palette.ink)
                                .line_height(px(16.25))
                                .role(AccessibilityRole::Header),
                        ),
                )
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
                                .bg(rgb(palette.accent))
                                .shadow([wem_shadow(
                                    0.0,
                                    0.0,
                                    4.0,
                                    palette.accent_soft << 8 | 0xff,
                                )]),
                        )
                        .child(label(value, 8.0, 700, palette.muted).line_height(px(11.0)))
                })),
        )
        .child(waveform(palette, playback, sizes).mt(px(30.0)).mb(px(22.0)))
        .child(wem_now_playing(doc, palette).mb(px(11.0)))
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

fn wem_now_playing(doc: &Document, palette: Palette) -> View {
    use wem_audio_worker::SourceFormat;

    let mark = match doc.info.format {
        SourceFormat::Wem => "W",
        SourceFormat::Wav => "∿",
        SourceFormat::Ogg => "O",
        SourceFormat::Aac => "A",
    };
    let channels = doc
        .info
        .channels
        .map_or_else(|| "未知声道".into(), model::channel_label);
    view()
        .h(px(36.0))
        .flex_shrink_0()
        .flex_row()
        .min_w(px(0.0))
        .items_center()
        .gap(px(10.0))
        .test_id("wem-now-playing")
        .child(
            view()
                .w(px(36.0))
                .h(px(36.0))
                .flex_shrink_0()
                .rounded(px(10.0))
                .items_center()
                .justify_center()
                .bg(rgba(palette.accent << 8 | 0x38))
                .test_id("wem-now-playing-mark")
                .child(label(mark, 9.0, 800, palette.muted).font_family("monospace")),
        )
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(label(doc.name.clone(), 11.0, 700, palette.ink).number_of_lines(1))
                .child(
                    label(
                        format!("{} · {channels}", doc.info.codec),
                        9.0,
                        400,
                        palette.muted,
                    )
                    .number_of_lines(1),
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
        .child(label(warning, 9.0, 400, color).line_height(px(13.5)))
}

fn wem_player_sizes(viewport_height: f32, layout: WemLayout) -> (f32, f32) {
    let wave = (viewport_height * 0.22).clamp(112.0, 210.0);
    if !layout.phone() {
        return (wave, 50.0);
    }

    // The 350px panel leaves 209px for the wave and the two-row controls
    // after borders, padding, waveform margins and the track identity.
    // CSS weights shrink by the controls' content basis, without its 18px
    // of vertical padding/border; mirror that allocation without moving rows.
    let controls = if layout.tight() { 94.0 } else { 95.0 };
    let overflow = (wave + controls - 209.0).max(0.0);
    let wave_shrink = overflow * wave / (wave + controls - 18.0);
    (wave - wave_shrink, controls - (overflow - wave_shrink))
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

fn wem_idle_levels() -> [f32; BARS] {
    std::array::from_fn(|index| {
        let index = index as f32;
        0.075 + ((index * 0.72).sin() * 0.035 + (index * 0.23 + 1.4).sin() * 0.025).abs()
    })
}

fn waveform(palette: Palette, playback: Playback, sizes: Memo<(f32, f32)>) -> View {
    let width = signal(0.0_f32);
    let idle = wem_idle_levels();
    let levels = wem_live_waveform_levels(playback, idle);
    view()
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
        )
        .child(
            canvas(move || {
                let (width, height) = (width.get(), sizes.get().0);
                let painter = Painter::new();
                if width <= 0.0 || height <= 0.0 {
                    return painter;
                }
                let levels = levels.get();
                let gap = (width / 165.0).clamp(2.0, 6.0);
                let bar =
                    ((width - gap * (BARS - 1) as f32).max(1.0) / BARS as f32).clamp(2.0, 5.0);
                let start = (width - (bar * BARS as f32 + gap * (BARS - 1) as f32)) * 0.5;
                levels.into_iter().enumerate().fold(
                    painter.fill_color(rgb(palette.accent)).shadow(
                        rgb(palette.accent),
                        px((height * 0.07).min(14.0)),
                        Point {
                            x: px(0.0),
                            y: px(0.0),
                        },
                    ),
                    |painter, (index, level)| {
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
                    },
                )
            })
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .w(percentage(1.0))
            .h(percentage(1.0))
            .test_id("wem-waveform-canvas"),
        )
}

fn wem_live_waveform_levels(playback: Playback, idle: [f32; BARS]) -> Signal<[f32; BARS]> {
    use std::time::Duration;

    let levels = signal(idle);
    // Only a change in playback/spectrum availability can restart the task.
    // Seeking, timestamps and individual analyser updates don't affect it.
    let active = computed(move || playback.spectrum(nsh_core::time::now()).is_some());
    effect(move || {
        let active = active.get();
        let mut shown = levels.get_untracked();
        if !active && shown == idle {
            return;
        }

        let task = spawn(async move {
            let mut sampled_at = None;
            loop {
                let at = next_frame().await;
                let elapsed = sampled_at.map(|last| at.duration_since(last));
                if active && elapsed.is_some_and(|elapsed| elapsed < Duration::from_millis(30)) {
                    continue;
                }
                sampled_at = Some(at);
                // Dioxus analysed every other frame at 60 Hz, settling on
                // every frame. Normalize both envelopes for fast displays.
                let cadence = if active { 30.0 } else { 60.0 };
                let steps = elapsed.map_or(1.0, |time| (time.as_secs_f32() * cadence).min(4.0));
                let live = if active { playback.spectrum(at) } else { None };
                let next = wem_smooth_waveform(shown, live, idle, steps);
                if shown != next {
                    levels.set(next);
                    shown = next;
                }
                // Stop driving frames once the display reaches the exact idle
                // envelope. A later transition or returning spectrum wakes it.
                if live.is_none() && shown == idle {
                    break;
                }
            }
        });
        cleanup(move || task.cancel());
    });
    levels
}

fn wem_smooth_waveform(
    shown: [f32; BARS],
    live: Option<[f32; BARS]>,
    idle: [f32; BARS],
    steps: f32,
) -> [f32; BARS] {
    let [decay, attack, release] =
        [0.16_f32, 0.58, 0.20].map(|speed| 1.0 - (1.0 - speed).powf(steps));
    std::array::from_fn(|index| {
        let current = shown[index];
        let target = live.map_or(idle[index], |bands| bands[index]);
        let (target, speed, snap) = if live.is_none() || !target.is_finite() {
            (idle[index], decay, 0.004)
        } else {
            let target = target.clamp(0.045, 1.0);
            (
                target,
                if target > current { attack } else { release },
                1.0 / 1024.0,
            )
        };
        let next = current + (target - current) * speed;
        if (next - target).abs() <= snap {
            target
        } else {
            next
        }
    })
}

#[cfg(test)]
#[test]
fn wem_waveform_attack_release_and_idle() {
    let idle = wem_idle_levels();
    let rise = wem_smooth_waveform([0.2; BARS], Some([0.7; BARS]), idle, 1.0);
    let fall = wem_smooth_waveform([0.7; BARS], Some([0.2; BARS]), idle, 1.0);
    assert!((rise[0] - 0.49).abs() < f32::EPSILON);
    assert!((fall[0] - 0.60).abs() < f32::EPSILON);
    let settled = (0..40).fold(rise, |levels, _| {
        wem_smooth_waveform(levels, None, idle, 1.0)
    });
    assert_eq!(settled, idle);
    assert_eq!(wem_smooth_waveform(idle, None, idle, 1.0), idle);

    let target = Some([0.7; BARS]);
    let half = wem_smooth_waveform([0.2; BARS], target, idle, 0.5);
    let twice = wem_smooth_waveform(half, target, idle, 0.5);
    assert!((twice[0] - rise[0]).abs() < f32::EPSILON);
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
        .col_start(move || if layout.get().phone() { 1i16 } else { 2 })
        .col_end(3i16)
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
        .w(px(36.0))
        .h(px(36.0))
        .rounded(px(13.0))
        .flex_shrink_0()
        .bg_linear(deg(135.0))
        .gradient_from(rgb(palette.accent))
        .gradient_to(rgb(palette.accent_text))
        .shadow([wem_shadow(8.0, 22.0, 0.0, palette.accent << 8 | 0x38)])
        .hover(move |style| style.gradient_from(rgb(0x4bd2c3)))
        .active(|style| style.scale(0.94))
        .focus_visible(move |style| style.shadow([focus_ring]))
        .disabled(move || !playback.active.get())
        .test_id("wem-play")
        .child(dynamic(move || {
            if playback.desired.get() {
                view().child(icon(PAUSE, 0x062824, 17.0))
            } else {
                view().child(
                    canvas(
                        Painter::new()
                            .scale(17.0 / 24.0, 17.0 / 24.0)
                            .fill_color(rgb(0x062824))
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
        .col_start(move || if layout.get().phone() { 2i16 } else { 3 })
        .row_start(move || if layout.get().phone() { 2i16 } else { 1 })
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
                .w(px(62.0))
                .h(px(36.0))
                .flex_shrink_0()
                .test_id("wem-volume-control")
                .style_when(move || layout.get().tight(), |style| style.hidden())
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
                label(format!("{}×", playback.rate.get()), 9.0, 800, palette.muted)
                    .font_family("monospace")
                    .number_of_lines(1)
            })),
        );
    let transport = view()
        .h(px(36.0))
        .flex_row()
        .items_center()
        .col_start(1i16)
        .row_start(move || if layout.get().phone() { 2i16 } else { 1 })
        .child(play);
    let focused = signal(false);
    let shortcuts = KeyCapture::keys(
        [
            "space", "k", "shift+k", "left", "right", "m", "shift+m", "home", "end",
        ]
        .map(|key| Keystroke::parse_with(key, false).expect("WEM playback shortcut")),
    );
    card(palette, 17.0)
        .bg(rgba(
            (if palette.dark {
                palette.control
            } else {
                palette.card
            }) << 8
                | 0xdb,
        ))
        .backdrop_blur(px(18.0))
        .shadow([
            wem_shadow(
                0.0,
                0.0,
                1.0,
                if palette.dark { 0xffffff14 } else { 0x141a260f },
            ),
            wem_shadow(
                1.0,
                2.0,
                0.0,
                if palette.dark { 0x0000004d } else { 0x141a260f },
            ),
        ])
        .focus_visible(move |style| style.border_color(rgb(palette.accent)).shadow([focus_ring]))
        .grid()
        .grid_template_columns(move || {
            SharedString::from(if layout.get().phone() {
                "minmax(0, 1fr) auto"
            } else {
                "auto minmax(120px, 1fr) auto"
            })
        })
        .grid_template_rows(move || {
            SharedString::from(if layout.get().phone() {
                "36px 36px"
            } else {
                "36px"
            })
        })
        .items_start()
        .gap_x(move || {
            let responsive = layout.get();
            px(if responsive.tight() {
                7.0
            } else if responsive.phone() {
                10.0
            } else {
                (viewport.get() * 0.014).clamp(10.0, 18.0)
            })
        })
        .gap_y(move || px(if layout.get().tight() { 4.0 } else { 5.0 }))
        .h(move || px(sizes.get().1))
        .px(px(8.0))
        .py(move || px(if layout.get().phone() { 8.0 } else { 6.0 }))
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
        .active(|style| style.scale(0.94))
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
        .w(move || px(if layout.get().tight() { 34.0 } else { 38.0 }))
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
                9.0,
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
                        .h(px(4.0))
                        .rounded_full()
                        .bg(rgba(palette.muted << 8 | if seek { 0x66 } else { 0x33 }))
                })
                .range_style(move |style| {
                    let style = style.rounded_full().bg(rgb(palette.accent));
                    if seek {
                        style
                            .bg_linear(deg(90.0))
                            .gradient_from(rgb(palette.accent_text))
                            .gradient_to(rgb(palette.accent))
                            .shadow([wem_shadow(0.0, 10.0, 0.0, palette.accent << 8 | 0x3d)])
                    } else {
                        style
                    }
                })
                .thumb_style(move |style| {
                    style
                        .w(px(12.0))
                        .h(px(12.0))
                        .rounded_full()
                        .border(px(2.0))
                        .border_color(rgb(if palette.dark { 0x1b1e23 } else { 0xced0d3 }))
                        .bg(rgb(palette.accent))
                        .shadow([wem_shadow(2.0, 8.0, 0.0, 0x020c1259)])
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

fn converter(
    state: Workspace,
    tab: Tab,
    doc: &Document,
    palette: Palette,
    padding: Memo<f32>,
) -> View {
    let choices = model::available_targets(&doc.info);
    let description = choices.clone();
    let busy = move || state.io.busy.get();
    box_panel(palette)
        .test_id("wem-converter")
        .role(AccessibilityRole::Region)
        .label("转换与导出")
        .child(
            wem_side_scroll("wem-converter-scroll").child(
                view()
                    .min_w(px(0.0))
                    .w_full()
                    .p(move || px(padding.get()))
                    .child(
                        wem_side_heading(palette, "CONVERT", "转换与导出", CONVERT)
                            .test_id("wem-converter-heading"),
                    )
                    .child(wem_target_field(state, tab, palette, choices))
                    .child(dynamic(move || {
                        label(
                            selected_target(&description, tab.target.get()).detail,
                            9.0,
                            400,
                            palette.muted,
                        )
                        .test_id("wem-target-detail")
                        .mx(px(1.0))
                        .mt(px(10.0))
                        .mb(px(14.0))
                        .min_h(px(43.0))
                        .flex_shrink_0()
                        .line_height(px(13.95))
                    }))
                    .child(
                        button("开始转换", move || state.convert(tab))
                            .test_id("wem-convert")
                            .label(move || SharedString::from(wem_conversion_label(busy())))
                            .focusable(true)
                            .h(px(40.0))
                            .flex_shrink_0()
                            .w_full()
                            .rounded(px(14.0))
                            .bg_linear(deg(135.0))
                            .gradient_from(rgb(palette.accent))
                            .gradient_to(rgb(palette.accent_text))
                            .shadow([BoxShadow {
                                offset_y: px(10.0),
                                blur: px(24.0),
                                color: rgb(palette.accent).alpha(0.17).into(),
                                ..Default::default()
                            }])
                            .focus_visible(move |style| {
                                style.inset_ring(px(2.0)).inset_ring_color(rgb(0x072925))
                            })
                            .disabled_style(|style| style.opacity(0.48).cursor(Cursor::Default))
                            .disabled(busy)
                            .child(icon(CONVERT, 0x072925, 17.0))
                            .child(dynamic(move || {
                                label(wem_conversion_label(busy()), 10.0, 800, 0x072925)
                            })),
                    )
                    .child(dynamic(move || {
                        if let Some(output) = tab.output.get() {
                            wem_generated_output(state, tab, output, palette)
                        } else {
                            wem_output_placeholder(palette)
                        }
                    })),
            ),
        )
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
    use crate::ui::select::select_control;

    const CAPTION: &str = "输出格式";
    let current = choices.clone();
    let caption = choices.clone();
    let open = signal(false);
    let values = choices
        .iter()
        .map(|choice| SelectItem::new(target_key(choice.target), choice.label))
        .collect::<Vec<_>>();
    view()
        .test_id("wem-output-format")
        .mt(px(22.0))
        .gap(px(8.0))
        .min_w(px(0.0))
        .flex_shrink_0()
        .child(label(CAPTION, 9.0, 700, palette.muted).line_height(px(12.0)))
        .child(
            select_control(palette)
                .accessibility_label(CAPTION)
                .items(values)
                .value(move || {
                    nsh_base::SelectValue::from(target_key(
                        selected_target(&current, tab.target.get()).target,
                    ))
                })
                .disabled(move || state.io.busy.get())
                .offset(px(7.0))
                .popup_class("rounded-[17px] border shadow-lg")
                .popup_style(move |style| {
                    style
                        .border_color(rgb(palette.border).alpha(0.8))
                        .bg(rgb(wem_panel_fill(palette)).alpha(0.9))
                        .backdrop_blur(px(24.0))
                        .backdrop_saturate(1.5)
                })
                // Give each virtual option its 34px legacy highlight and a
                // 3px gap without replacing the Select's keyboard/list logic.
                .list_style(|style| style.px(px(7.0)).py(px(5.5)).max_h(px(280.0)))
                .item_class("group disabled:opacity-[0.4]")
                .item_style(|style| {
                    style
                        .h(px(37.0))
                        .flex_col()
                        .items_stretch()
                        .pt(px(1.5))
                        .cursor(Cursor::Pointer)
                })
                .render_item(move |entry: &nsh_base::SelectEntry| {
                    wem_target_option(palette, tab.target, entry)
                })
                .trigger(wem_target_trigger(palette, open, move || {
                    selected_target(&caption, tab.target.get()).label
                }))
                .on_change(move |value: &Option<SharedString>| {
                    if let Some(choice) = choices
                        .iter()
                        .find(|choice| value.as_deref() == Some(target_key(choice.target)))
                    {
                        state.select_target(tab, choice.target);
                    }
                })
                .on_open_change(move |event: &nsh_base::SelectEvent| {
                    if let nsh_base::SelectEvent::OpenChange(next, _) = event {
                        open.set(*next);
                    }
                }),
        )
}

fn wem_target_option(
    palette: Palette,
    target: Signal<ExportTarget>,
    entry: &nsh_base::SelectEntry,
) -> View {
    let value = entry.value.clone();
    view()
        .test_id("wem-target-option-row")
        .w_full()
        .h(px(34.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(9.0))
        .rounded(px(11.0))
        .app_class(format!(
            "group-hover:bg-[#{surface:06x}b8] group-focus:bg-[#{surface:06x}b8] group-selected:bg-[#{:06x}]",
            palette.accent_soft,
            surface = wem_panel_fill(palette),
        ))
        .child(
            view()
                .w(px(12.0))
                .h(px(17.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .accessibility_elements_hidden(true)
                .child(
                    view()
                        .test_id("wem-option-dot")
                        .w(px(7.0))
                        .h(px(7.0))
                        .rounded_full()
                        .bg(rgb(palette.muted).alpha(0.34))
                        .style_when(
                            move || value.as_ref() == target_key(target.get()),
                            move |style| {
                                style.bg(rgb(palette.accent)).shadow([BoxShadow {
                                    blur: px(8.0),
                                    color: rgb(palette.accent).alpha(0.45).into(),
                                    ..Default::default()
                                }])
                            },
                        ),
                ),
        )
        .child(
            text(entry.title.clone())
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(9.0))
                .line_height(px(11.0))
                .font_weight(FontWeight(750))
                .app_class(format!(
                    "text-[#{:06x}] group-hover:text-[#{ink:06x}] group-focus:text-[#{ink:06x}] group-selected:text-[#{accent:06x}]",
                    palette.muted,
                    ink = palette.ink,
                    accent = palette.accent_text,
                )),
        )
        .child(
            view()
                .test_id("toolkit-select-check")
                .w(px(17.0))
                .h(px(17.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .accessibility_elements_hidden(true)
                .app_class("opacity-0 group-selected:opacity-100")
                .child(crate::ui::icon_with_stroke(
                    "m5 12 4 4L19 6",
                    palette.accent_text,
                    14.0,
                    2.2,
                )),
        )
}

fn wem_target_trigger(
    palette: Palette,
    open: Signal<bool>,
    caption: impl Fn() -> &'static str + 'static,
) -> View {
    let active_fill = wem_mix(wem_panel_fill(palette), palette.accent_soft, 12);
    let active_border = wem_mix(palette.border, palette.accent, 50);
    let highlight = if palette.dark {
        0x44474a
    } else {
        palette.control_hover
    };
    card(palette, 14.0)
        .w_full()
        .h(px(42.0))
        .px(px(12.0))
        .gap(px(12.0))
        .flex_row()
        .items_center()
        .cursor(Cursor::Pointer)
        .border_color(rgb(palette.border).alpha(0.78))
        .bg(rgb(wem_panel_fill(palette)).alpha(0.74))
        .shadow([BoxShadow {
            offset_y: px(1.0),
            color: rgb(highlight).into(),
            inset: true,
            ..Default::default()
        }])
        .style_when(
            move || open.get(),
            move |style| style.border_color(active_border).bg(active_fill),
        )
        .hover(move |style| style.border_color(active_border).bg(active_fill))
        .focus_visible(move |style| {
            style
                .outline(px(3.0))
                .outline_color(rgb(palette.accent_soft))
        })
        .disabled_style(|style| style.opacity(0.48).cursor(Cursor::Default))
        .child(
            view()
                .w(px(18.0))
                .h(px(18.0))
                .rounded_full()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .mr(px(-3.0))
                .child(
                    view()
                        .w(px(7.0))
                        .h(px(7.0))
                        .rounded_full()
                        .bg(rgb(palette.accent))
                        .shadow([BoxShadow {
                            blur: px(9.0),
                            color: rgb(palette.accent).alpha(0.55).into(),
                            ..Default::default()
                        }]),
                ),
        )
        .child(dynamic(move || {
            label(caption(), 10.0, 800, palette.ink).flex_1().truncate()
        }))
        .child(
            view()
                .w(px(20.0))
                .h(px(20.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .child(
                    icon("m8 10 4 4 4-4", palette.muted, 15.0)
                        .rotate(move || deg(if open.get() { 180.0 } else { 0.0 }))
                        .transition_transform()
                        .duration(180.0),
                ),
        )
}

fn wem_output_frame(palette: Palette) -> View {
    card(palette, 16.0)
        .mt(px(13.0))
        .flex_shrink_0()
        .bg(rgb(wem_panel_fill(palette)).alpha(0.7))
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
                .child(label("输出将在这里出现", 9.0, 700, palette.muted).line_height(px(12.0)))
                .child(
                    label("转换完成后可直接导出", 8.0, 400, palette.faint).line_height(px(10.0)),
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
                        .child(label("✓", 10.0, 900, palette.accent_text)),
                ),
        )
        .child(
            button("导出文件", move || state.export(tab))
                .test_id("wem-save")
                .h(px(34.0))
                .w_full()
                .rounded(px(14.0))
                .focusable(true)
                .bg(rgb(palette.accent_soft))
                .focus_visible(move |style| {
                    style
                        .inset_ring(px(2.0))
                        .inset_ring_color(rgb(palette.accent_text))
                })
                .disabled_style(|style| style.opacity(0.48).cursor(Cursor::Default))
                .disabled(move || state.io.busy.get())
                .child(icon(DOWNLOAD, palette.accent_text, 17.0))
                .child(label("导出文件", 10.0, 800, palette.accent_text)),
        )
}

fn wem_panel_fill(palette: Palette) -> u32 {
    if palette.dark {
        palette.control
    } else {
        palette.card
    }
}

fn wem_mix(base: u32, accent: u32, amount: u32) -> Rgba {
    let component = |shift: u32| {
        let base = (base >> shift) & 0xff;
        let accent = (accent >> shift) & 0xff;
        (base * (100 - amount) + accent * amount + 50) / 100
    };
    rgb((component(16) << 16) | (component(8) << 8) | component(0))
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
    use super::WemLayout;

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

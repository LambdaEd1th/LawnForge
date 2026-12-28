use nsh_base::{PopoverEvent, SelectItem, SliderValue, popover, slider};
use nsh_core::{
    Checked,
    overlay::{Align, Placement},
    prelude::*,
};
use pam_tool::model::{EditorTab, Locale};

use crate::{
    i18n::pam as tr,
    ui::{Palette, button, card, icon_with_stroke, label, studio},
};

use super::{
    EDITOR_PROPERTIES, PamWorkspace,
    command_style::{glyph, hit_target, surface},
    controls::{SelectKind, number_field, pam_select, styled_switch},
};

const PLAY: &str = "M6 3 20 12 6 21Z";
const PAUSE: &str = "M7 4h2a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1ZM15 4h2a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1Z";
const PREV: &str = "M19 20 9 12 19 4ZM5 19V5";
const NEXT: &str = "M5 4 15 12 5 20ZM19 5v14";
const PLAYBACK_FACTORS: [(&str, &str, f64); 7] = [
    ("0.25", "0.25x", 0.25),
    ("0.5", "0.5x", 0.5),
    ("1", "1x", 1.0),
    ("1.5", "1.5x", 1.5),
    ("2", "2x", 2.0),
    ("3", "3x", 3.0),
    ("4", "4x", 4.0),
];

pub(super) fn transport(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    width: Memo<f32>,
    floating_timeline: Memo<bool>,
) -> View {
    let narrow = move || width.get() <= 498.0;
    let range = move || {
        state
            .active
            .get()
            .map(|tab| tab.model.with(|tab| tab.frame_range))
    };
    let frame = move || state.active.get().map_or(0, |tab| tab.frame.get());
    let no_tab = move || state.active.get().is_none();
    let transport_button = move |button: View, primary| {
        let size = if primary { 42.0 } else { 36.0 };
        surface(button, palette, primary)
            .size(px(size))
            .flex_shrink_0()
            .rounded_full()
            .focusable(true)
            .disabled(no_tab)
    };
    let transport = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .flex_shrink_0()
        .child(hit_target(
            transport_button(
                button(tr(locale, "previous_frame"), move || {
                    state.advance(-1, true)
                }),
                false,
            )
            .test_id("pam-previous-frame")
            .child(glyph(PREV, palette, false, 18.0)),
        ))
        .child(hit_target(
            transport_button(
                button(tr(locale, "play_pause"), move || state.toggle_play()),
                true,
            )
            .accessibility_state(move || AccessibilityState {
                pressed: Some(if state.playing.get() {
                    Checked::True
                } else {
                    Checked::False
                }),
                ..Default::default()
            })
            .test_id("pam-play")
            // Only replace the icon, keeping keyboard focus on the play control.
            .child(dynamic(move || {
                glyph(
                    if state.playing.get() { PAUSE } else { PLAY },
                    palette,
                    true,
                    19.0,
                )
            })),
        ))
        .child(hit_target(
            transport_button(
                button(tr(locale, "next_frame"), move || state.advance(1, true)),
                false,
            )
            .test_id("pam-next-frame")
            .child(glyph(NEXT, palette, false, 18.0)),
        ))
        .child(dynamic(move || {
            let max = state
                .active
                .get()
                .map_or(0, |tab| tab.model.with(EditorTab::frame_count));
            label(
                format!("{}/{max}", if max > 0 { frame() + 1 } else { 0 }),
                12.0,
                550,
                palette.muted,
            )
            .min_w(px(58.0))
            .font_family("ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace")
            .tabular_nums()
            .text_center()
            .test_id("pam-frame-number")
        }))
        .child(when(
            move || floating_timeline.get(),
            move || {
                popover()
                    .placement(Placement::Top)
                    .align(Align::Center)
                    .offset(px(8.0))
                    .margin(px(8.0))
                    .trigger(
                        studio::icon_action(palette, tr(locale, "timeline"), studio::LINES, || {})
                            .test_id("pam-show-timeline"),
                    )
                    .child(
                        studio::surface(palette)
                            .test_id("pam-floating-timeline")
                            .w(|| px((window().width.0 - 24.0).clamp(0.0, 700.0)))
                            .shadow(crate::ui::workspace::document_shadow(palette.dark))
                            .child(super::timeline(state, palette, locale, true)),
                    )
            },
        ));
    let scrubber = view()
        .flex_row()
        .flex_1()
        .min_w(px(0.0))
        .items_center()
        .gap(px(5.0))
        .child(
            view().flex_1().min_w(px(34.0)).child(
                slider()
                    .value(move || Some(SliderValue::Single(frame() as f64)))
                    .min(move || range().map_or(0.0, |range| range.begin as f64))
                    .max(move || range().map_or(0.0, |range| range.end as f64))
                    .disabled(no_tab)
                    .test_id("pam-frame-scrubber")
                    .accessibility_label(Some(SharedString::from(tr(locale, "timeline"))))
                    .track_style(|style| style.h(px(32.0)).px(px(8.0)).justify_center())
                    .indicator_style(|style| {
                        style
                            .h(px(8.0))
                            .rounded_full()
                            .bg(rgb(palette.control_hover))
                    })
                    .range_style(move |style| style.rounded(px(4.0)).bg(rgb(palette.accent)))
                    .thumb_style(move |style| {
                        style
                            .w(px(10.0))
                            .h(px(26.0))
                            .rounded_full()
                            .bg(rgb(palette.accent))
                    })
                    .on_change(move |value: &SliderValue| state.seek(value.start() as usize)),
            ),
        )
        .child(
            number_field(
                palette,
                if locale == Locale::ZhCn {
                    "起始帧"
                } else {
                    "First frame"
                },
                move || range().map_or(0, |r| r.begin).to_string(),
                move |value| {
                    if let Ok(value) = value.parse() {
                        state.set_range(true, value)
                    }
                },
            )
            .ml(px(3.0))
            .disabled(no_tab)
            .test_id("pam-frame-range-begin"),
        )
        .child(label("–", 12.0, 620, palette.muted))
        .child(
            number_field(
                palette,
                if locale == Locale::ZhCn {
                    "结束帧"
                } else {
                    "Last frame"
                },
                move || range().map_or(0, |r| r.end).to_string(),
                move |value| {
                    if let Ok(value) = value.parse() {
                        state.set_range(false, value)
                    }
                },
            )
            .disabled(no_tab)
            .test_id("pam-frame-range-end"),
        );
    let transport_and_range = view()
        .style_when(move || !narrow(), |view| view.flex_row().items_center())
        .min_w(px(0.0))
        .flex_1()
        .gap(move || px(if narrow() { 4.0 } else { 12.0 }))
        .child(transport)
        .child(scrubber);

    let title = tr(locale, "playback_settings");
    let opened = signal(false);
    view()
        .test_id("pam-playback-dock")
        .flex_row()
        .style_when(narrow, |view| view.items_end())
        .style_when(move || !narrow(), |view| view.items_center())
        .min_h(move || px(if narrow() { 102.0 } else { 60.0 }))
        .flex_shrink_0()
        .gap(move || px(if narrow() { 5.0 } else { 12.0 }))
        .px(px(10.0))
        .py(px(8.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(transport_and_range)
        .child(
            popover()
                .placement(Placement::Top)
                .align(Align::End)
                .offset(px(12.0))
                .margin(px(8.0))
                .on_open_change(move |event: &PopoverEvent| {
                    if let PopoverEvent::OpenChange(next, _) = event {
                        opened.set(*next);
                    }
                })
                .trigger(
                    button(title.clone(), || {})
                        .test_id("pam-playback-settings")
                        .focusable(true)
                        .flex_shrink_0()
                        .h(px(38.0))
                        .px(move || px(if narrow() { 10.0 } else { 12.0 }))
                        .gap(px(5.0))
                        .rounded_full()
                        .tooltip(crate::ui::tooltip(title.clone()))
                        .active(|s| s.opacity(1.0))
                        .bg(move || {
                            if opened.get() {
                                rgb(palette.accent_soft)
                            } else {
                                rgb(palette.control)
                            }
                        })
                        .child(dynamic(move || {
                            let color = if opened.get() {
                                palette.accent_text
                            } else {
                                palette.muted
                            };
                            icon_with_stroke(EDITOR_PROPERTIES, color, 17.0, 2.0)
                        }))
                        .child(when(
                            move || width.get() > 610.0,
                            move || {
                                label(title.clone(), 12.0, 560, palette.muted)
                                    .text_color(move || {
                                        rgb(if opened.get() {
                                            palette.accent_text
                                        } else {
                                            palette.muted
                                        })
                                    })
                                    .number_of_lines(1)
                            },
                        )),
                )
                .child(dynamic(move || {
                    card(palette, 21.0)
                        .w(px(276.0))
                        .p(px(12.0))
                        .bg(rgb(palette.strong_surface()))
                        .shadow(crate::ui::workspace::document_shadow(palette.dark))
                        .test_id("pam-playback-options")
                        .child(playback_options(state, palette, locale, width))
                })),
        )
}

fn playback_options(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    width: Memo<f32>,
) -> View {
    let speed = view()
        .flex_row()
        .gap(px(5.0))
        .items_center()
        .child(label(tr(locale, "speed"), 11.0, 700, palette.muted))
        .child(
            number_field(
                palette,
                "FPS",
                move || {
                    state
                        .active
                        .get()
                        .map_or(30, |tab| tab.model.with(|model| model.speed_fps))
                        .to_string()
                },
                move |value| {
                    if let Ok(value) = value.parse() {
                        state.set_speed(value)
                    }
                },
            )
            .w(px(58.0))
            .when(cfg!(target_os = "macos"), super::controls::focus_panel)
            .disabled(move || state.active.get().is_none())
            .test_id("pam-playback-fps"),
        )
        .child(label("FPS", 10.0, 700, palette.faint))
        .child(playback_speed_select(state, palette, locale));
    type Setter = fn(PamWorkspace, bool);
    let controls: [(&str, &str, Signal<bool>, Setter); 5] = [
        (
            "loop",
            "pam-loop-toggle",
            state.loop_playback,
            PamWorkspace::set_loop,
        ),
        (
            "reverse",
            "pam-reverse-toggle",
            state.reverse,
            PamWorkspace::set_reverse,
        ),
        (
            "autoplay",
            "pam-autoplay-toggle",
            state.autoplay,
            PamWorkspace::set_autoplay,
        ),
        (
            "keep_speed",
            "pam-keep-speed-toggle",
            state.keep_speed,
            PamWorkspace::set_keep_speed,
        ),
        (
            "boundary",
            "pam-stage-boundary-toggle",
            state.boundary,
            PamWorkspace::set_boundary,
        ),
    ];
    view()
        .gap(px(12.0))
        .style_when(move || width.get() > 1050.0, |v| v.self_end())
        .style_when(
            move || (720.0..=1050.0).contains(&width.get()),
            |v| v.self_start(),
        )
        .child(speed)
        .child(view().gap(px(10.0)).children(controls.into_iter().map(
            |(key, id, checked, setter)| {
                styled_switch(palette, tr(locale, key))
                    .checked(checked)
                    .on_change(move |&checked: &bool| setter(state, checked))
                    .test_id(id)
                    .w_full()
                    .justify_between()
            },
        )))
}

fn playback_speed_select(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
    let speed = computed(move || {
        state.active.get().map(|tab| {
            tab.model.with(|model| {
                let base = model
                    .active_sprite_info()
                    .and_then(|sprite| sprite.frame_rate)
                    .unwrap_or(f64::from(model.document.pam.frame_rate));
                (base, model.speed_fps)
            })
        })
    });
    let items = computed(move || {
        // Custom describes a manually entered FPS; it is not a preset.
        std::iter::once(SelectItem::new("custom", tr(locale, "custom")).disabled(true))
            .chain(PLAYBACK_FACTORS.map(|(key, title, _)| SelectItem::new(key, title)))
            .collect::<Vec<_>>()
    });
    let selected = computed(move || {
        speed
            .get()
            .map(|(base, fps)| {
                SharedString::from(
                    PLAYBACK_FACTORS
                        .iter()
                        .find(|(_, _, factor)| (base * factor).round() as u32 == fps)
                        .map_or("custom", |(key, _, _)| *key),
                )
            })
            .or_else(|| Some(SharedString::from("custom")))
    });
    view().flex_shrink_0().child(pam_select(
        palette,
        tr(locale, "speed"),
        SelectKind::Speed,
        items,
        selected,
        move || speed.get().is_none(),
        move |key| {
            if let Some((base, _)) = speed.get()
                && let Some((_, _, factor)) = PLAYBACK_FACTORS.iter().find(|(id, _, _)| *id == key)
            {
                state.set_speed((base * factor).round().clamp(1.0, 120.0) as u32);
            }
        },
    ))
}

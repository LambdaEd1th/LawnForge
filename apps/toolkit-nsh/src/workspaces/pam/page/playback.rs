use nsh_base::{SelectItem, SliderValue, popover, slider};
use nsh_core::{
    Checked,
    overlay::{Align, Placement},
    prelude::*,
};
use pam_tool::model::{EditorTab, Locale};

use crate::{
    i18n::pam as tr,
    ui::{Palette, button, card, icon, label},
};

use super::{
    ADJUST, PamWorkspace, action,
    controls::{number_field, pam_select, styled_switch},
};

const PLAY: &str = "M8 5v14l11-7Z";
const PAUSE: &str = "M8 5v14M16 5v14";
const PREV: &str = "M7 5v14m11-14-8 7 8 7Z";
const NEXT: &str = "M17 5v14M6 5l8 7-8 7Z";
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
    narrow: bool,
    editor: bool,
) -> View {
    let range = move || {
        state
            .active
            .get()
            .map(|tab| tab.model.with(|tab| tab.frame_range))
    };
    let frame = move || state.active.get().map_or(0, |tab| tab.frame.get());
    let no_tab = move || state.active.get().is_none();
    let transport_button = move |button: View| {
        button.when(editor, |view| view.h(px(28.0)).min_w(px(28.0)).px(px(0.0)))
    };
    let transport = view()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .flex_shrink_0()
        .child(
            transport_button(action(
                palette,
                tr(locale, "previous_frame"),
                PREV,
                false,
                true,
                move || state.advance(-1, true),
            ))
            .disabled(no_tab)
            .test_id("pam-previous-frame"),
        )
        .child(dynamic(move || {
            let playing = state.playing.get();
            transport_button(action(
                palette,
                tr(locale, "play_pause"),
                if playing { PAUSE } else { PLAY },
                true,
                true,
                move || state.toggle_play(),
            ))
            .when(editor, |view| {
                view.bg(rgb(if palette.dark { 0x4dd2c5 } else { 0x007e72 }))
            })
            .disabled(no_tab)
            .accessibility_state(AccessibilityState {
                pressed: Some(if playing {
                    Checked::True
                } else {
                    Checked::False
                }),
                ..Default::default()
            })
            .test_id("pam-play")
        }))
        .child(
            transport_button(action(
                palette,
                tr(locale, "next_frame"),
                NEXT,
                false,
                true,
                move || state.advance(1, true),
            ))
            .disabled(no_tab)
            .test_id("pam-next-frame"),
        )
        .child(dynamic(move || {
            let max = state
                .active
                .get()
                .map_or(0, |tab| tab.model.with(EditorTab::frame_count));
            label(
                format!("{}/{max}", if max > 0 { frame() + 1 } else { 0 }),
                10.0,
                500,
                palette.muted,
            )
            .min_w(px(44.0))
            .text_center()
            .test_id("pam-frame-number")
        }));
    let scrubber = view()
        .flex_row()
        .flex_1()
        .min_w(px(0.0))
        .items_center()
        .gap(px(4.0))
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
                            .h(px(7.0))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(rgb(palette.border))
                            .bg(rgb(palette.control_hover))
                    })
                    .range_style(|style| style.rounded(px(4.0)).bg(rgb(palette.accent)))
                    .thumb_style(|style| {
                        style
                            .w(px(14.0))
                            .h(px(14.0))
                            .rounded(px(7.0))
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
            .when(editor, |field| {
                field.w(px(54.0)).h(px(40.0)).rounded(px(13.0))
            })
            .disabled(no_tab)
            .test_id("pam-frame-range-begin"),
        )
        .child(label("–", 11.0, 500, palette.muted))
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
            .when(editor, |field| {
                field.w(px(54.0)).h(px(40.0)).rounded(px(13.0))
            })
            .disabled(no_tab)
            .test_id("pam-frame-range-end"),
        );
    let transport_and_range = view()
        .when(!narrow, |view| view.flex_row().items_center())
        .min_w(px(0.0))
        .flex_1()
        .gap(px(if editor && !narrow { 12.0 } else { 6.0 }))
        .child(transport)
        .child(scrubber);

    if editor {
        let title = tr(locale, "playback_settings");
        view()
            .test_id("pam-playback-dock")
            .flex_row()
            .when(narrow, |view| view.items_end())
            .when(!narrow, |view| view.items_center())
            // Match the measured editor dock; wrapped compact transport
            // gets two rows without changing the stage on popup open.
            .min_h(px(if narrow { 91.0 } else { 57.0 }))
            .flex_shrink_0()
            .gap(px(if narrow { 5.0 } else { 12.0 }))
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
                    .trigger(
                        button(title.clone(), || {})
                            .test_id("pam-playback-settings")
                            .focusable(true)
                            .flex_shrink_0()
                            .h(px(25.0))
                            .px(px(6.0))
                            .gap(px(5.0))
                            .rounded(px(6.0))
                            .hover(move |style| style.bg(rgb(palette.accent_soft)))
                            .child(icon(ADJUST, palette.muted, 13.0))
                            .child(label(title, 10.0, 500, palette.muted).number_of_lines(1)),
                    )
                    .child(dynamic(move || {
                        card(palette, 12.0)
                            .w(px(254.0))
                            .p(px(12.0))
                            .shadow_lg()
                            .test_id("pam-playback-options")
                            .child(playback_options(state, palette, locale, true))
                    })),
            )
    } else {
        card(palette, 19.0)
            .test_id("pam-playback-dock")
            .flex_shrink_0()
            .p(px(7.0))
            .gap(px(6.0))
            .bg(rgb(palette.surface))
            .when(!narrow, |view| view.flex_row().items_center())
            .child(transport_and_range)
            .child(
                scroll()
                    .horizontal()
                    .h(px(36.0))
                    .scrollbar(false)
                    .child(playback_options(state, palette, locale, false)),
            )
    }
}

fn playback_options(state: PamWorkspace, palette: Palette, locale: Locale, stacked: bool) -> View {
    let speed = view()
        .flex_row()
        .gap(px(6.0))
        .items_center()
        .child(label(tr(locale, "speed"), 11.0, 500, palette.muted))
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
            .disabled(move || state.active.get().is_none())
            .test_id("pam-playback-fps"),
        )
        .child(label("FPS", 11.0, 500, palette.muted))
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
        .gap(px(6.0))
        .when(!stacked, |view| view.flex_row().items_center())
        .child(speed)
        .child(
            view()
                .gap(px(6.0))
                .when(!stacked, |view| view.flex_row().items_center())
                .children(controls.into_iter().map(|(key, id, checked, setter)| {
                    styled_switch(palette, tr(locale, key))
                        .checked(checked)
                        .on_change(move |&checked: &bool| setter(state, checked))
                        .test_id(id)
                        .when(stacked, |control| control.w_full().justify_between())
                })),
        )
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
        speed.get().map(|(base, fps)| {
            SharedString::from(
                PLAYBACK_FACTORS
                    .iter()
                    .find(|(_, _, factor)| (base * factor).round() as u32 == fps)
                    .map_or("custom", |(key, _, _)| *key),
            )
        })
    });
    view().w(px(65.0)).flex_shrink_0().child(pam_select(
        palette,
        tr(locale, "speed"),
        "pam-speed-select",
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

use nsh_base::{PopoverEvent, SelectItem, SliderValue, popover, slider};
use nsh_core::{
    Checked,
    overlay::{Align, Placement},
    prelude::*,
};
use pam_tool::model::{EditorTab, Locale};

use crate::{
    i18n::pam as tr,
    ui::{Palette, button, card, icon_with_stroke, label},
};

use super::{
    EDITOR_PROPERTIES, PamWorkspace,
    command_style::{glyph, hit_target, surface},
    controls::{SelectKind, number_field, pam_select, styled_switch},
    editor_surface,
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
    width: f32,
    editor: bool,
) -> View {
    let narrow = width <= if editor { 480.0 } else { 720.0 };
    let compact_empty = !editor && narrow;
    let stacked_empty = !editor && !narrow && width <= 1050.0;
    let range = move || {
        state
            .active
            .get()
            .map(|tab| tab.model.with(|tab| tab.frame_range))
    };
    let frame = move || state.active.get().map_or(0, |tab| tab.frame.get());
    let no_tab = move || state.active.get().is_none();
    let transport_button = move |button: View, primary| {
        let size = if editor { 28.0 } else { 36.0 };
        surface(button, palette, primary)
            .size(px(size))
            .flex_shrink_0()
            .rounded(px(if editor { 7.0 } else { 14.0 }))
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
            .child(glyph(PREV, palette, false, 16.0)),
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
                    16.0,
                )
            })),
        ))
        .child(hit_target(
            transport_button(
                button(tr(locale, "next_frame"), move || state.advance(1, true)),
                false,
            )
            .test_id("pam-next-frame")
            .child(glyph(NEXT, palette, false, 16.0)),
        ))
        .child(dynamic(move || {
            let max = state
                .active
                .get()
                .map_or(0, |tab| tab.model.with(EditorTab::frame_count));
            label(
                format!("{}/{max}", if max > 0 { frame() + 1 } else { 0 }),
                if editor { 10.0 } else { 11.0 },
                400,
                palette.muted,
            )
            .min_w(px(if editor { 44.0 } else { 58.0 }))
            .font_family("ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace")
            .tabular_nums()
            .text_center()
            .test_id("pam-frame-number")
        }));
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
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(rgb(if palette.dark { 0x858585 } else { 0xb2b2b2 }))
                            .bg(rgb(if palette.dark { 0x3b3b3b } else { 0xefefef }))
                    })
                    .range_style(move |style| {
                        style.rounded(px(4.0)).bg(rgb(if compact_empty {
                            palette.border
                        } else {
                            palette.accent
                        }))
                    })
                    .thumb_style(move |style| {
                        style
                            .size(px(15.0))
                            .rounded_full()
                            .bg(rgb(if compact_empty {
                                palette.border
                            } else {
                                palette.accent
                            }))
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
        .child(label("-", 10.0, 700, palette.faint))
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
        .when(!narrow, |view| view.flex_row().items_center())
        .min_w(px(0.0))
        .flex_1()
        .gap(px(if editor && !narrow {
            12.0
        } else if compact_empty {
            7.0
        } else if editor {
            6.0
        } else {
            8.0
        }))
        .when(compact_empty, |view| view.flex_shrink_0())
        .child(transport)
        .child(scrubber);

    if editor {
        let title = tr(locale, "playback_settings");
        let opened = signal(false);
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
                            .h(px(25.0))
                            .px(px(6.0))
                            .gap(px(5.0))
                            .rounded(px(6.0))
                            .active(|s| s.opacity(1.0))
                            .bg(move || {
                                if opened.get() {
                                    rgb(palette.accent_soft)
                                } else {
                                    rgba(0)
                                }
                            })
                            .child(dynamic(move || {
                                let color = if opened.get() {
                                    palette.accent_text
                                } else {
                                    palette.muted
                                };
                                icon_with_stroke(EDITOR_PROPERTIES, color, 13.0, 2.0)
                            }))
                            .child(
                                label(title, 10.0, 400, palette.muted)
                                    .text_color(move || {
                                        rgb(if opened.get() {
                                            palette.accent_text
                                        } else {
                                            palette.muted
                                        })
                                    })
                                    .number_of_lines(1),
                            ),
                    )
                    .child(dynamic(move || {
                        card(palette, 12.0)
                            .w(px(254.0))
                            .p(px(12.0))
                            .bg(rgb(editor_surface(palette)))
                            .shadow([BoxShadow {
                                offset_y: px(8.0),
                                blur: px(30.0),
                                color: rgba(if palette.dark { 0x0000006b } else { 0x1118272e })
                                    .into(),
                                ..Default::default()
                            }])
                            .test_id("pam-playback-options")
                            .child(playback_options(state, palette, locale, true, width))
                    })),
            )
    } else if compact_empty {
        card(palette, 15.0)
            .test_id("pam-playback-dock")
            .flex_shrink_0()
            .mt(px(2.0))
            .p(px(8.0))
            .gap(px(7.0))
            .bg(rgb(palette.control).alpha(0.76))
            .child(transport_and_range)
            .child(playback_options(state, palette, locale, false, width))
    } else if stacked_empty {
        card(palette, 18.0)
            .test_id("pam-playback-dock")
            .flex_shrink_0()
            .px(px(9.0))
            .py(px(7.0))
            .gap(px(7.0))
            .bg(rgb(palette.control).alpha(0.76))
            .child(
                transport_and_range
                    .min_h(px(40.0))
                    .flex_grow(0.0)
                    .flex_shrink_0(),
            )
            .child(playback_options(state, palette, locale, false, width))
    } else {
        card(palette, 18.0)
            .test_id("pam-playback-dock")
            .flex_shrink_0()
            .min_h(px(56.0))
            .py(px(7.0))
            .px(px(9.0))
            .gap(px(10.0))
            .bg(rgb(palette.control).alpha(0.76))
            .when(!narrow, |view| view.flex_row().items_center())
            .child(transport_and_range)
            .child(
                scroll()
                    .horizontal()
                    .h(px(40.0))
                    .scrollbar(false)
                    .child(playback_options(state, palette, locale, false, width)),
            )
    }
}

fn playback_options(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    stacked: bool,
    width: f32,
) -> View {
    let compact_empty = !stacked && width <= 720.0;
    let stacked_empty = !stacked && !compact_empty && width <= 1050.0;
    // Round the legacy translated controls to the toolkit's pixel grid.
    // They must keep their own width so the empty dock can wrap only the
    // trailing switches when the workspace or a docked drawer gets narrow.
    let (speed_width, switch_widths) = if locale == Locale::ZhCn {
        (182.0, [73.0, 73.0, 95.0, 95.0, 73.0])
    } else {
        (214.0, [78.0, 96.0, 101.0, 116.0, 105.0])
    };
    let speed = view()
        .flex_row()
        .gap(px(5.0))
        .items_center()
        .when(stacked_empty, |view| {
            view.min_h(px(40.0)).w(px(speed_width)).flex_shrink_0()
        })
        .child((!compact_empty).then(|| label(tr(locale, "speed"), 11.0, 700, palette.muted)))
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
            // AppKit hosts the popover in its own panel. A click after a
            // switch must also give the panel keyboard focus, not just
            // start editing the native text field.
            .when(stacked && cfg!(target_os = "macos"), |input| {
                let fps = element_ref();
                input.element_ref(&fps).on_press(move || fps.focus())
            })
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
        .gap(px(if stacked {
            12.0
        } else if compact_empty {
            7.0
        } else {
            6.0
        }))
        .when(stacked && width > 1050.0, |v| v.self_end())
        .when(stacked && width > 720.0 && width <= 1050.0, |v| {
            v.self_start()
        })
        .when(!stacked && !compact_empty, |view| {
            view.flex_row().items_center()
        })
        .when(compact_empty || stacked_empty, |view| {
            view.flex_shrink_0()
                .border_t_1()
                .border_color(rgb(palette.border).alpha(0.78))
                .pt(px(7.0))
        })
        .child(speed)
        .child(
            view()
                .gap(px(if stacked { 10.0 } else { 6.0 }))
                .when(!stacked && !compact_empty, |view| {
                    view.flex_row().items_center()
                })
                .when(stacked_empty, |view| {
                    view.flex_1().min_w(px(0.0)).flex_wrap().justify_end()
                })
                .when(compact_empty, |view| {
                    // Match the old 112px minimum plus 6px gap after
                    // page and dock insets; let short viewports shrink
                    // the stage, rather than hiding these controls.
                    let cols = ((width - 24.0) / 118.0)
                        .floor()
                        .clamp(1.0, controls.len() as f32) as u16;
                    view.grid()
                        .grid_cols(cols)
                        .test_id("pam-empty-playback-switches")
                })
                .children(controls.into_iter().enumerate().map(
                    |(index, (key, id, checked, setter))| {
                        styled_switch(palette, tr(locale, key))
                            .checked(checked)
                            .on_change(move |&checked: &bool| setter(state, checked))
                            .test_id(id)
                            .when(stacked_empty, |control| {
                                control.w(px(switch_widths[index])).flex_shrink_0()
                            })
                            .when(stacked || compact_empty, |control| {
                                control.w_full().justify_between()
                            })
                    },
                )),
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

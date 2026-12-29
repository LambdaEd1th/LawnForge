use crate::i18n::I18n;
use nsh_core::{Checked, keymap::Keystroke, prelude::*};
use pam_editor_core::FrameInfo;
use pam_tool::model::EditorTab;

use super::{PLUS, editor_command, hit_target};
use crate::{
    ui::{Palette, button, icon_with_stroke, label, studio, target_size, tooltip_bubble},
    workspaces::pam::workspace::{PamTab, PamWorkspace},
};

const FRAME_WIDTH: f32 = 32.0;
const NUMBER_HEIGHT: f32 = 24.0;
const CELL_HEIGHT: f32 = 28.0;
const RAIL_GUTTER: f32 = 12.0;
const COPY: &str = "M9 8h11v13H9zM5 16H4V3h11v1";
const TRASH: &str = "M3 6h18M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2M10 11v6M14 11v6";

pub(super) fn timeline(state: PamWorkspace, palette: Palette, locale: I18n, narrow: bool) -> View {
    let selected_name = computed(move || {
        state.active.get().and_then(|tab| {
            tab.model.with(|model| {
                model
                    .active_sprite_info()
                    .and_then(|sprite| sprite.name.as_deref())
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
            })
        })
    });
    let fallback = SharedString::from(locale.pam("main_timeline"));
    let name = computed(move || {
        selected_name
            .get()
            .map_or_else(|| fallback.clone(), SharedString::from)
    });

    let size = target_size(34.0);
    let remove = locale.pam("delete_frame");
    let commands = view()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .gap(px(if narrow { 4.0 } else { 6.0 }))
        .child(hit_target(
            editor_command(
                palette,
                locale.pam("add_frame"),
                PLUS,
                false,
                true,
                move || state.edit(|tab| tab.insert_frame(false)),
            )
            .size(px(size))
            .min_w(px(size))
            .test_id("pam-insert-frame")
            .disabled(move || state.busy.get()),
        ))
        .child(hit_target(
            editor_command(
                palette,
                nsh_core::t!("studio-pam-repeat-frame"),
                COPY,
                false,
                true,
                move || state.edit(|tab| tab.insert_frame(true)),
            )
            .size(px(size))
            .min_w(px(size))
            .test_id("pam-duplicate-frame")
            .disabled(move || state.busy.get()),
        ))
        .child(hit_target(
            super::command_style::surface(
                button(remove.clone(), move || state.edit(EditorTab::delete_frame)),
                palette,
                false,
            )
            .ml(px(8.0))
            .size(px(size))
            .tooltip(crate::ui::tooltip(remove))
            .child(icon_with_stroke(TRASH, palette.error, 17.0, 2.0))
            .test_id("pam-delete-frame")
            .disabled(move || {
                state.busy.get()
                    || state
                        .active
                        .get()
                        .is_none_or(|tab| tab.model.with(EditorTab::frame_count) <= 1)
            }),
        ));
    view()
        .flex_shrink_0()
        .min_w(px(0.0))
        .role(AccessibilityRole::Group)
        .label(locale.pam("timeline"))
        .child(
            view()
                .test_id("pam-timeline-heading")
                .h(px(size + 14.0))
                .px(px(12.0))
                .flex_row()
                .gap(px(10.0))
                .items_center()
                .child(
                    studio::heading(palette, studio::LINES, locale.pam("timeline"))
                        .flex_shrink(1.0),
                )
                .child(
                    text(move || name.get())
                        .test_id("pam-timeline-name")
                        .text_size(px(12.0))
                        .text_color(rgb(palette.muted))
                        .number_of_lines(1)
                        .min_w(px(0.0))
                        .flex_1()
                        .tooltip(tooltip(name)),
                )
                .child((!narrow).then(|| {
                    view()
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .gap(px(5.0))
                        .child(diamond().bg(rgb(palette.muted)))
                        .child(label(locale.pam("keyframe"), 12.0, 490, palette.muted))
                }))
                .child(commands),
        )
        .child(dynamic(move || {
            state
                .active
                .get()
                .map(|tab| rail(state, tab, palette, locale))
        }))
}

fn rail(state: PamWorkspace, tab: PamTab, palette: Palette, locale: I18n) -> List {
    let frame_width = target_size(FRAME_WIDTH);
    let count = computed(move || tab.model.with(EditorTab::frame_count));
    let scroll = element_ref();
    let width = signal(0.0);
    let offset = signal(0.0);
    let active_sprite = computed(move || tab.model.with(|model| model.active_sprite));

    effect(move || {
        // Follow scrubbing, playback, sprite switches and frame edits, but
        // don't fight a manual scroll when the playhead hasn't changed.
        let viewport = width.get();
        let length = count.get();
        let frame = tab.frame.get();
        let _sprite = active_sprite.get();
        if viewport > 0.0 && frame < length {
            after_answer(move || {
                let from = offset.get_untracked();
                let to = reveal_offset(frame, length, viewport, from, frame_width);
                if (from - to).abs() >= 0.5 {
                    offset.set(to);
                    scroll.scroll_to_offset(px(to), false);
                }
            });
        }
    });

    list(
        move || count.get(),
        move |item| {
            // The backend reuses a cell at new positions after scrolling.
            dynamic(move || frame_button(state, tab, item.index(), count, palette, locale))
        },
    )
    // A sibling may have the same frame count and viewport, but a different
    // physical scroll offset. Remount the list so its native offset and the
    // effect's zero-based cache agree; the first layout reveals its playhead.
    .key(format!("pam-timeline-{}", tab.id))
    .horizontal()
    .estimated_item_size(px(frame_width))
    .content_padding_x(px(RAIL_GUTTER))
    .content_padding_bottom(px(7.0))
    .h(px(NUMBER_HEIGHT + CELL_HEIGHT + 7.0))
    .min_w(px(0.0))
    .element_ref(&scroll)
    .role(AccessibilityRole::Group)
    .label(locale.pam("frames"))
    .focusable(true)
    .capture_keys(keys())
    .on_key_down(move |event: &KeyEvent| {
        move_playhead(state, tab, scroll, tab.frame.get_untracked(), event);
    })
    .on_layout(move |bounds: &Bounds<Points>| {
        let next = bounds.size.width.0;
        if (next - width.get_untracked()).abs() >= 0.5 {
            #[cfg(target_arch = "wasm32")]
            drop(request_animation_frame(move |_| width.set(next)));
            #[cfg(not(target_arch = "wasm32"))]
            width.set(next);
        }
    })
    .on_scroll(move |event: &ScrollEvent| offset.set(event.offset.x.0))
    .test_id("pam-timeline")
}

fn reveal_offset(frame: usize, count: usize, viewport: f32, offset: f32, frame_width: f32) -> f32 {
    let max_offset = (2.0 * RAIL_GUTTER + count as f32 * frame_width - viewport).max(0.0);
    let start = RAIL_GUTTER + frame as f32 * frame_width;
    let end = start + frame_width;
    let nearest = if start < offset {
        start
    } else if end > offset + viewport {
        end - viewport
    } else {
        offset
    };
    nearest.clamp(0.0, max_offset)
}

fn keys() -> KeyCapture {
    KeyCapture::keys(
        ["left", "right", "home", "end"]
            .map(|binding| Keystroke::parse_with(binding, false).expect("timeline key binding")),
    )
}

fn move_playhead(
    state: PamWorkspace,
    tab: PamTab,
    scroll: ElementRef,
    from: usize,
    event: &KeyEvent,
) {
    if state.active.get_untracked() != Some(tab) {
        return;
    }
    let range = tab.model.with_untracked(|model| model.frame_range);
    let next = match event.key.as_str() {
        "ArrowLeft" => from.saturating_sub(1),
        "ArrowRight" => from.saturating_add(1),
        "Home" => range.begin,
        "End" => range.end,
        _ => return,
    };
    // A cell can be recycled as it leaves the viewport. Once the user
    // starts using the arrow keys, keep focus on the stable rail.
    scroll.focus();
    state.seek(next);
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FrameMarks {
    keyframe: bool,
    stop: bool,
    label: Option<String>,
    command: bool,
}

impl FrameMarks {
    fn new(frame: &FrameInfo) -> Self {
        Self {
            keyframe: !frame.append.is_empty()
                || !frame.remove.is_empty()
                || !frame.change.is_empty(),
            stop: frame.stop,
            label: frame.label.clone(),
            command: !frame.command.is_empty(),
        }
    }

    fn event(&self) -> bool {
        self.stop || self.label.is_some() || self.command
    }
}

fn frame_button(
    state: PamWorkspace,
    tab: PamTab,
    index: usize,
    count: Memo<usize>,
    palette: Palette,
    locale: I18n,
) -> View {
    let number = index + 1;
    let selected = computed(move || tab.frame.get() == index);
    let last = move || number == count.get();
    let event_color = if palette.dark { 0xd9a441 } else { 0xa56900 };
    let marks = computed(move || {
        tab.model.with(|model| {
            model
                .active_sprite_info()
                .and_then(|sprite| sprite.frame.get(index))
                .map_or_else(FrameMarks::default, FrameMarks::new)
        })
    });
    let frame_name = locale.pam("frame_settings");
    let stop_name = locale.pam("stop_frame");
    let keyframe_name = locale.pam("keyframe");
    let commands_name = locale.pam("frame_source");
    let description = computed(move || {
        let mut description = format!("{frame_name} {number}");
        marks.with(|marks| {
            for part in [
                marks.label.as_deref().filter(|label| !label.is_empty()),
                marks.keyframe.then_some(keyframe_name.as_str()),
                marks.stop.then_some(stop_name.as_str()),
                marks.command.then_some(commands_name.as_str()),
            ]
            .into_iter()
            .flatten()
            {
                description.push_str(" · ");
                description.push_str(part);
            }
        });
        SharedString::from(description)
    });
    button(number.to_string(), move || {
        if state.active.get_untracked() == Some(tab) {
            state.seek(index);
        }
    })
    .test_id(&format!("pam-timeline-frame-{number}"))
    .accessibility_description(move || description.get())
    .tooltip(tooltip(description))
    .focusable(true)
    .group()
    .accessibility_state(move || AccessibilityState {
        pressed: Some(if selected.get() {
            Checked::True
        } else {
            Checked::False
        }),
        ..Default::default()
    })
    .flex_col()
    .w(px(target_size(FRAME_WIDTH)))
    .h(px(NUMBER_HEIGHT + CELL_HEIGHT))
    .rounded(px(16.0))
    .flex_shrink_0()
    .gap(px(0.0))
    .focus_visible(move |style| {
        style
            .outline(px(2.0))
            .outline_offset(px(-2.0))
            .outline_color(rgb(palette.focus()))
    })
    .child(
        view()
            .test_id("pam-frame-number-area")
            .w_full()
            .h(px(NUMBER_HEIGHT))
            .items_center()
            .justify_center()
            .style_when(
                move || selected.get(),
                move |style| style.rounded_t(px(10.0)).bg(rgb(palette.accent)),
            )
            .child(
                label(
                    number.to_string(),
                    if number < 1000 { 12.0 } else { 11.0 },
                    400,
                    palette.faint,
                )
                .test_id("pam-frame-number-ink")
                .tabular_nums()
                .number_of_lines(1)
                .text_color(move || {
                    if selected.get() {
                        rgb(Palette::ON_ACCENT)
                    } else if number == 1 || number.is_multiple_of(5) {
                        rgb(palette.faint)
                    } else {
                        rgba(0)
                    }
                })
                .style_when(move || selected.get(), |s| s.font_weight(FontWeight(700))),
            ),
    )
    .child(
        view()
            .test_id("pam-frame-cell")
            .w_full()
            .h(px(CELL_HEIGHT))
            .items_center()
            .justify_center()
            .border_t_1()
            .border_b_1()
            .border_r_1()
            .when(index == 0, |view| view.border_l_1())
            .style_when(move || index == 0 && !last(), |s| s.rounded_l(px(9.0)))
            .style_when(last, |s| s.rounded_r(px(9.0)))
            .border_color(move || {
                rgb(if selected.get() {
                    palette.accent
                } else {
                    palette.border
                })
            })
            .bg(move || {
                rgb(if selected.get() {
                    palette.accent_soft
                } else {
                    palette.control
                })
            })
            .group_hover(move |style| style.bg(rgb(palette.accent_soft)))
            .style_when(
                move || selected.get(),
                move |style| {
                    style.shadow([BoxShadow {
                        offset_x: px(2.0),
                        inset: true,
                        color: rgb(palette.accent).into(),
                        ..Default::default()
                    }])
                },
            )
            .child(when(
                move || marks.with(|marks| marks.keyframe),
                move || {
                    diamond()
                        .bg(move || {
                            rgb(if selected.get() {
                                palette.accent_text
                            } else {
                                palette.muted
                            })
                        })
                        .test_id(&format!("pam-frame-keyframe-{number}"))
                },
            ))
            .child(when(
                move || marks.with(FrameMarks::event),
                move || {
                    view()
                        .absolute()
                        .right(px(3.0))
                        .top(px(3.0))
                        .size(px(5.0))
                        .rounded_full()
                        .bg(rgb(event_color))
                        .test_id(&format!("pam-frame-event-{number}"))
                },
            )),
    )
}

fn tooltip(value: Memo<SharedString>) -> View {
    tooltip_bubble(text(move || value.get()).number_of_lines(3)).max_w(px(260.0))
}

fn diamond() -> View {
    view().size(px(7.0)).rotate(deg(45.0)).flex_shrink_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playhead_follows_nearest_edge_without_fighting_user_scroll() {
        assert_eq!(reveal_offset(3, 300, 160.0, 40.0, FRAME_WIDTH), 40.0);
        assert_eq!(reveal_offset(10, 300, 160.0, 40.0, FRAME_WIDTH), 204.0);
        assert_eq!(reveal_offset(1, 300, 160.0, 60.0, FRAME_WIDTH), 44.0);
        assert_eq!(reveal_offset(1, 2, 160.0, 0.0, FRAME_WIDTH), 0.0);
        assert_eq!(reveal_offset(1, 2, 160.0, 120.0, FRAME_WIDTH), 0.0);
    }

    #[test]
    fn reveals_the_complete_touch_cell_when_scrubbing() {
        assert_eq!(reveal_offset(4, 15, 200.0, 0.0, 48.0), 52.0);
        assert_eq!(reveal_offset(1, 15, 200.0, 130.0, 48.0), 60.0);
    }

    #[test]
    fn separates_instance_keyframes_from_label_stop_and_command_events() {
        let mut frame = FrameInfo::default();
        assert_eq!(FrameMarks::new(&frame), FrameMarks::default());
        frame.remove.push(pam_editor_core::RemovesInfo { index: 1 });
        assert!(FrameMarks::new(&frame).keyframe);
        assert!(!FrameMarks::new(&frame).event());
        frame.remove.clear();

        for frame in [
            FrameInfo {
                label: Some("idle".into()),
                ..Default::default()
            },
            FrameInfo {
                stop: true,
                ..Default::default()
            },
            FrameInfo {
                command: vec![["event".into(), "idle".into()]],
                ..Default::default()
            },
        ] {
            let marks = FrameMarks::new(&frame);
            assert!(marks.event());
            assert!(!marks.keyframe);
        }
    }
}

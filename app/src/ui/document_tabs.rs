//! File tabs use a tonal selection, a visible indicator and independent edit markers.
use nsh_core::{RevealOptions, ScrollAlignment, prelude::*};

use super::{
    Palette, button,
    expressive::{self, Edge},
    icon_with_stroke, target_size, workspace,
};

pub(crate) const GAP: f32 = 1.0;
const PLUS: &str = "M12 5v14m-7-7h14";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";

/// Each strip shares one tab width with drag hit testing. Its scroll
/// viewport can shrink even when tabs are already at their maximum width.
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub width: Memo<f32>,
    viewport: Signal<f32>,
}

impl Layout {
    pub fn new(available: Memo<f32>) -> Self {
        let width = computed(move || {
            let viewport = available.get();
            let minimum = if is_desktop() {
                (viewport - 210.0).clamp(108.0, 150.0)
            } else {
                // Four pinned actions, the strip insets and a glimpse of the next
                // document for starting a horizontal swipe on a phone.
                (viewport - 4.0 * super::TOUCH_TARGET - 64.0).clamp(104.0, 150.0)
            };
            (viewport * 0.22).clamp(minimum, 260.0)
        });
        Self {
            width,
            viewport: signal(0.0),
        }
    }
}

pub(crate) fn strip(palette: Palette) -> View {
    view()
        .test_id("document-tab-strip")
        .h(px(target_size(33.0) + 1.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        // The scroll viewport starts at the first tab, so TabOrder can map
        // pointer coordinates to a tab without accounting for this inset.
        .px(|| px(if window().width.0 < 370.0 { 2.0 } else { 8.0 }))
        .gap(|| px(if window().width.0 < 370.0 { 2.0 } else { 6.0 }))
        .bg(rgb(palette.background))
}

pub(crate) fn scroll(label: impl Into<SharedString>) -> Scroll {
    nsh_core::prelude::scroll()
        .horizontal()
        .h(px(target_size(33.0)))
        .flex_1()
        .min_w(px(0.0))
        .scrollbar(false)
        .role(AccessibilityRole::Tablist)
        .label(label.into())
}

/// Keep file actions adjacent to the last tab while they fit, then pin
/// them outside the scrolling viewport. The measured row handles different
/// tab widths without an independent estimate of how much space to reserve.
pub(crate) fn with_actions(
    layout: Layout,
    scroller: Scroll,
    list: View,
    actions: impl IntoElement,
) -> View {
    let width = signal(None);
    view()
        .test_id("document-tab-lane")
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .flex_row()
        .items_center()
        .gap(px(GAP))
        .child(
            scroller
                .on_layout(move |bounds: &Bounds<Points>| {
                    let viewport = bounds.size.width.0;
                    if layout.viewport.get_untracked() != viewport {
                        layout.viewport.set(viewport);
                    }
                })
                .max_w(move || px(width.get().unwrap_or_else(|| window().width.0)))
                .child(
                    list.flex_shrink_0()
                        .on_layout(move |bounds: &Bounds<Points>| {
                            let value = bounds.size.width.0;
                            if value > 0.0 && width.get_untracked() != Some(value) {
                                width.set(Some(value));
                            }
                        }),
                ),
        )
        .child(actions)
}

pub(crate) fn list() -> View {
    view().flex_row().items_center().gap(px(GAP))
}

/// The workspace supplies keyboard focus policy and any reorder gesture.
pub(crate) fn tab_label(
    palette: Palette,
    name: impl Fn() -> SharedString + Clone + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
    dirty: impl Fn() -> bool + Copy + 'static,
    activate: impl Fn() + 'static,
) -> View {
    let lit = move || selected() || dirty();
    button("", activate)
        .role(AccessibilityRole::Tab)
        .label(name.clone())
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            ..Default::default()
        })
        .flex_1()
        .min_w(px(0.0))
        .justify_start()
        .h_full()
        .pl(px(if is_desktop() { 13.0 } else { 9.0 }))
        .pr(px(if is_desktop() { 5.0 } else { 0.0 }))
        .focus_visible(move |style| {
            style
                .rounded(px(12.0))
                .inset_ring(px(2.0))
                .inset_ring_color(rgb(palette.on_soft))
        })
        .child(
            view()
                .test_id("document-tab-dot")
                .w(px(6.0))
                .h(px(6.0))
                .rounded(px(3.0))
                .flex_shrink_0()
                .bg(move || {
                    if lit() {
                        rgb(palette.accent_text)
                    } else {
                        rgba((palette.muted << 8) | 0x6b)
                    }
                }),
        )
        .child(
            text(name)
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(13.0))
                .line_height(px(18.0))
                .font_weight(FontWeight(550))
                .text_color(move || {
                    rgb(if selected() {
                        palette.on_soft
                    } else {
                        palette.muted
                    })
                })
                .group_hover(move |style| style.text_color(rgb(palette.ink))),
        )
}

pub(crate) fn close_button(
    palette: Palette,
    label: impl IntoReactive<SharedString>,
    selected: impl Fn() -> bool + Copy + 'static,
    close: impl Fn() + 'static,
) -> View {
    button("", close)
        .test_id("document-tab-close")
        .label(label)
        .size(px(target_size(28.0)))
        .mr(px(if is_desktop() { 3.0 } else { 0.0 }))
        .flex_shrink_0()
        .focusable(true)
        .rounded_full()
        // On touch, the entire inactive tab selects its document.
        .style_when(move || !is_desktop() && !selected(), |s| s.hidden())
        .hover(move |style| style.bg(rgb(palette.control)))
        .focus_visible(move |style| {
            style
                .opacity(1.0)
                .inset_ring(px(2.0))
                .inset_ring_color(rgb(palette.on_soft))
        })
        .disabled_style(|style| style.opacity(0.25))
        .child(icon_with_stroke(CLOSE, palette.muted, 15.0, 2.0))
}

pub(crate) fn tab(
    palette: Palette,
    layout: Layout,
    selected: impl Fn() -> bool + Copy + 'static,
    label: View,
    close: View,
) -> View {
    // Reveal the whole selected tab, including Close, after either size
    // changes. Leave focus with the editor and allow manual scrolling.
    let frame = element_ref();
    effect(move || {
        if selected() && layout.viewport.get() > 0.0 {
            layout.width.get();
            after_answer(move || {
                frame.reveal(
                    RevealOptions::default()
                        .vertical(ScrollAlignment::Nearest)
                        .animated(false),
                );
            });
        }
    });
    // A transparent button still intercepts taps. Only expose the pointer
    // target while the glyph is visible, retaining keyboard focus on desktop.
    let hovered = signal(false);
    let show_close = move || selected() || hovered.get();
    let close = close
        .opacity(move || if show_close() { 1.0_f32 } else { 0.0 })
        .pointer_events(move || {
            if show_close() {
                PointerEvents::Auto
            } else {
                PointerEvents::None
            }
        });
    view()
        .element_ref(&frame)
        .when(is_desktop(), |v| {
            v.on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
                .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        })
        .test_id("document-tab-frame")
        .group()
        .relative()
        .min_w(px(0.0))
        .w(move || px(layout.width.get()))
        .h(px(target_size(33.0)))
        .rounded(px(12.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .transition()
        .duration(150.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .bg(move || {
            if selected() {
                rgb(palette.accent_soft)
            } else {
                rgba(0)
            }
        })
        .hover(move |style| {
            style.bg(move || {
                rgb(if selected() {
                    palette.accent_soft
                } else {
                    palette.control
                })
            })
        })
        .child(label)
        .child(close)
        .child(
            view()
                .test_id("document-tab-accent")
                .absolute()
                .left(px(15.0))
                .right(px(15.0))
                .bottom(px(0.0))
                .h(px(3.0))
                .rounded_tl(px(3.0))
                .rounded_tr(px(3.0))
                .bg(rgb(if palette.dark {
                    palette.accent
                } else {
                    palette.accent_text
                }))
                .opacity(move || if selected() { 1.0_f32 } else { 0.0 })
                .transition_opacity()
                .duration(150.0)
                .style_when(reduce_motion, |s| s.transition_none())
                .pointer_events(PointerEvents::None),
        )
}

/// Opening a local file and creating a blank document have different icons.
/// A chevron is only attached when the trigger opens a menu.
pub(crate) fn add_button(
    p: Palette,
    label: impl Into<SharedString>,
    action: impl Fn() + 'static,
) -> View {
    let title = label.into();
    tab_action(p, title.clone(), workspace::OPEN_FOLDER, action).tooltip(crate::ui::tooltip(title))
}

fn tab_action(p: Palette, title: SharedString, glyph: &str, run: impl Fn() + 'static) -> View {
    let control = button(title, run)
        .h(px(target_size(32.0)))
        .min_w(px(target_size(34.0)))
        .ml(px(if is_desktop() { 2.0 } else { 0.0 }))
        .px(px(if is_desktop() { 7.0 } else { 5.0 }))
        .gap(px(3.0))
        .flex_shrink_0()
        .focusable(true)
        .bg(rgb(p.tool_surface()))
        .hover(move |s| s.bg(rgb(p.accent_soft)))
        .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
        .child(icon_with_stroke(glyph, p.on_soft, 18.0, 1.9));
    Edge::Single.shape(control, target_size(32.0))
}

pub(crate) fn file_trigger(p: Palette, open: Signal<bool>) -> View {
    let title = nsh_core::t!("desk-file");
    tab_action(p, title.clone().into(), workspace::OPEN_FOLDER, || {})
        .tooltip(crate::ui::tooltip(title).disabled(move || open.get()))
        .child(expressive::arrow(p.on_soft, move || open.get()))
}

pub(crate) fn new_button(
    p: Palette,
    title: impl Fn() -> SharedString + Copy + 'static,
    run: impl Fn() + 'static,
) -> View {
    Edge::First.shape(
        button("", run)
            .label(title)
            .tooltip(crate::ui::tooltip(title))
            .focusable(true)
            .ml(px(if is_desktop() { 2.0 } else { 0.0 }))
            .h(px(target_size(32.0)))
            .min_w(px(target_size(36.0)))
            .px(px(7.0))
            .bg(rgb(p.accent_soft))
            .hover(move |s| s.bg(rgb(super::mix(p.accent_soft, p.accent, 16))))
            .child(icon_with_stroke(PLUS, p.on_soft, 18.0, 2.0)),
        target_size(32.0),
    )
}

/// A conversion or export that still needs to run. Unlike a warning badge
/// on the save action, the original tabs use the same gold in both themes.
pub(crate) fn pending_dot() -> View {
    status_dot(0xf0bd55).test_id("document-tab-pending")
}

pub(crate) fn unsaved_dot(palette: Palette) -> View {
    status_dot(palette.warning)
}

fn status_dot(color: u32) -> View {
    view()
        .w(px(6.0))
        .h(px(6.0))
        .flex_shrink_0()
        .rounded(px(3.0))
        .bg(rgb(color))
        .accessible(false)
        .pointer_events(PointerEvents::None)
}

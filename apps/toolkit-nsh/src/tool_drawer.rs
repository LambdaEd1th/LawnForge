//! The floating tool panel shared by tool workspaces.
use nsh_core::prelude::*;

use crate::ui::{Palette, button, icon, island, label};

const SLIDERS: &str = "M4 5h7m4 0h5M4 12h3m4 0h9M4 19h12m4 0h1M11 3v4m-4 3v4m9 3v4";
const NEXT: &str = "m9 6 6 6-6 6";
const PREVIOUS: &str = "m15 6-6 6 6 6";

#[derive(Clone, Copy)]
pub(crate) struct ToolDrawer {
    pub open: Signal<bool>,
    top: Signal<Option<f32>>,
}

impl ToolDrawer {
    pub(crate) fn new() -> Self {
        Self::at(28.0)
    }

    pub(crate) fn at(top: f32) -> Self {
        Self {
            open: signal(false),
            top: signal(Some(top)),
        }
    }

    pub(crate) fn centered() -> Self {
        Self {
            open: signal(false),
            top: signal(None),
        }
    }

    fn default_top() -> f32 {
        ((window().height.0 - 218.0) / 2.0).max(0.0)
    }

    pub(crate) fn overlay<E: IntoElement + 'static>(
        self,
        palette: Palette,
        width: f32,
        actions: impl Fn() -> E + 'static,
    ) -> impl IntoElement {
        let pane_width = (width - 76.0).clamp(120.0, 320.0);
        // These are siblings, not a fullscreen hit target around the
        // collapsed handle. Canvas and timeline remain directly interactive.
        view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::None)
            .child(when(
                move || self.open.get(),
                move || {
                    view()
                        .absolute()
                        .inset_0()
                        .pointer_events(PointerEvents::Auto)
                        .child(
                            view()
                                .absolute()
                                .inset_0()
                                .label(move || SharedString::from(nsh_core::t!("toolbar-collapse")))
                                .on_press(move || self.open.set(false)),
                        )
                        .child(
                            island(palette)
                                .absolute()
                                .left(px(12.0))
                                .top(px(48.0))
                                .bottom(px(12.0))
                                .w(px(pane_width))
                                .p(px(12.0))
                                .test_id("tool-drawer-panel")
                                .child(scroll().flex_1().min_h(px(0.0)).w_full().child(actions())),
                        )
                },
            ))
            .child(
                button("", move || self.open.update(|open| *open = !*open))
                    .label(move || {
                        SharedString::from(nsh_core::t!(if self.open.get() {
                            "toolbar-collapse"
                        } else {
                            "toolbar-expand"
                        }))
                    })
                    .absolute()
                    .left(move || {
                        px(if self.open.get() {
                            pane_width + 12.0
                        } else {
                            0.0
                        })
                    })
                    .top(move || px(self.top.get().unwrap_or_else(Self::default_top)))
                    .w(px(44.0))
                    .h(px(120.0))
                    .gap(px(3.0))
                    .flex_col()
                    .pointer_events(PointerEvents::Auto)
                    .test_id("tool-drawer-handle")
                    .rounded_r(px(18.0))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.card))
                    .shadow_sm()
                    .focusable(true)
                    .on_key_down(move |event: &KeyEvent| {
                        if event.key.as_str() == "Escape" {
                            self.open.set(false);
                        }
                    })
                    .on_pan_end(move |event: &PanEvent| {
                        let displacement = event.translation.y.0;
                        if !event.cancelled && displacement.abs() >= 4.0 {
                            self.top.update(|top| {
                                *top = Some(
                                    (top.unwrap_or_else(Self::default_top) + displacement)
                                        .clamp(0.0, (window().height.0 - 230.0).max(0.0)),
                                );
                            });
                        }
                    })
                    .child(icon(SLIDERS, palette.accent_text, 14.0))
                    .child(dynamic(move || {
                        let title = nsh_core::t!("toolbar-label");
                        if title
                            .chars()
                            .all(|ch| ('\u{4e00}'..='\u{9fff}').contains(&ch))
                        {
                            view().items_center().children(title.chars().map(|ch| {
                                label(ch.to_string(), 10.0, 600, palette.muted)
                                    .line_height(px(11.0))
                            }))
                        } else {
                            view().w(px(14.0)).h(px(82.0)).child(
                                label(title, 10.0, 650, palette.muted)
                                    .absolute()
                                    .left(px(-34.0))
                                    .top(px(34.0))
                                    .w(px(82.0))
                                    .h(px(14.0))
                                    .text_center()
                                    .number_of_lines(1)
                                    .rotate(nsh_core::geometry::Radians(
                                        std::f32::consts::FRAC_PI_2,
                                    )),
                            )
                        }
                    }))
                    .child(dynamic(move || {
                        icon(
                            if self.open.get() { PREVIOUS } else { NEXT },
                            palette.accent_text,
                            13.0,
                        )
                    })),
            )
    }
}

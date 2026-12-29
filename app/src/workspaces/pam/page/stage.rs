use crate::i18n::I18n;
use nsh_core::prelude::*;

use crate::ui::{
    Palette, button,
    expressive::{self, Edge},
    label, studio,
};

use super::super::stage::Status;
use super::PamWorkspace;

mod gesture;
mod interaction;

const EXPAND: &str = "M4 9V4h5m6 0h5v5m0 6v5h-5m-6 0H4v-5";
const SHRINK: &str = "M9 4v5H4m16 0h-5V4m0 16v-5h5M4 15h5v5";

pub(super) fn heading(
    state: PamWorkspace,
    p: Palette,
    locale: I18n,
    size: Signal<[f32; 2]>,
    focus: nsh_core::element::LinkedSignal<bool>,
    docked: Memo<bool>,
) -> View {
    let zoom = move |factor| {
        let extent = size.get_untracked();
        state.zoom(extent, extent.map(|n| n / 2.0), factor);
    };
    view()
        .test_id("pam-stage-heading")
        .flex_row()
        .h(px(52.0))
        .flex_shrink_0()
        .px(px(10.0))
        .items_center()
        .gap(px(5.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .overflow_hidden()
                .child(
                    when(
                        move || docked.get(),
                        move || studio::heading(p, studio::PREVIEW, locale.pam("stage")),
                    )
                    .otherwise(move || super::scenes::chooser(state, p, locale)),
                )
                .child(when(
                    move || focus.get() && window().width.0 >= 540.0,
                    move || {
                        text(move || {
                            SharedString::from(state.active.get().map_or_else(String::new, |tab| {
                                tab.model.with(|model| model.display_name())
                            }))
                        })
                        .test_id("pam-preview-document")
                        .ml(px(10.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(13.0))
                        .font_weight(FontWeight(600))
                        .text_color(rgb(p.muted))
                        .truncate()
                    },
                )),
        )
        .child(
            expressive::connected()
                .flex_shrink_0()
                .test_id("pam-stage-zoom")
                .child(
                    Edge::First.shape(
                        studio::icon_action(
                            p,
                            nsh_core::t!("studio-pam-zoom-out"),
                            super::MINUS,
                            move || zoom(0.8),
                        )
                        .test_id("pam-stage-zoom-out"),
                        36.0,
                    ),
                )
                .child(
                    Edge::Middle.shape(
                        button(nsh_core::t!("studio-fit-view"), move || state.reset_view())
                            .tooltip(crate::ui::tooltip(locale.pam("reset_view")))
                            .test_id("pam-stage-fit")
                            .h(px(36.0))
                            .min_w(px(58.0))
                            .focusable(true)
                            .px(px(6.0))
                            .bg(rgb(p.accent_soft))
                            .hover(move |s| s.bg(rgb(p.control_hover)))
                            .child(
                                text(move || {
                                    let zoom = state
                                        .active
                                        .get()
                                        .map_or(1.0, |t| t.model.with(|m| m.zoom));
                                    SharedString::from(format!("{:.0}%", zoom * 100.0))
                                })
                                .test_id("pam-zoom-percentage")
                                .text_size(px(12.0))
                                .font_weight(FontWeight(650))
                                .text_color(rgb(p.on_soft))
                                .tabular_nums(),
                            ),
                        36.0,
                    ),
                )
                .child(
                    Edge::Last.shape(
                        studio::icon_action(
                            p,
                            nsh_core::t!("studio-pam-zoom-in"),
                            super::PLUS,
                            move || zoom(1.25),
                        )
                        .test_id("pam-stage-zoom-in"),
                        36.0,
                    ),
                ),
        )
        .child(dynamic(move || {
            let (title, glyph) = if focus.get() {
                (nsh_core::t!("studio-pam-restore"), SHRINK)
            } else {
                (nsh_core::t!("studio-pam-stage"), EXPAND)
            };
            studio::icon_action(p, title, glyph, move || {
                state.properties.set(false);
                focus.update(|value| *value = !*value);
            })
            .test_id("pam-focus-stage")
            .style_when(
                move || focus.get(),
                move |s| s.bg(rgb(p.accent_soft)).rounded(px(10.0)),
            )
        }))
}

pub(super) fn surface(
    state: PamWorkspace,
    palette: Palette,
    locale: I18n,
    size: Signal<[f32; 2]>,
) -> View {
    let gpu_status = signal(Status::Starting);
    // List regexes, export settings and saved status live on the same tab
    // as the animation. Only changes that affect the stage reach WGPU.
    let scene = computed(move || state.scene(palette.dark));
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .test_id("pam-stage")
        .on_layout(move |bounds: &Bounds<Points>| {
            let next = [bounds.size.width.0, bounds.size.height.0];
            #[cfg(target_arch = "wasm32")]
            if next != size.get() {
                drop(request_animation_frame(move |_| size.set(next)));
            }
            #[cfg(not(target_arch = "wasm32"))]
            size.set(next);
        })
        .child(state.stage.surface(move |_| scene.get(), size, gpu_status))
        .child(
            interaction::input(state, size)
                .child(dynamic(move || match gpu_status.get() {
                    Status::Starting => Some(label("WGPU…", 12.0, 600, palette.muted)),
                    Status::Ready => None,
                    Status::Failed(error) => Some(label(error, 12.0, 600, palette.error)),
                }))
                .child(when(
                    move || gpu_status.get() == Status::Ready,
                    move || {
                        view()
                            .test_id("pam-gpu-ready")
                            .w(px(1.0))
                            .h(px(1.0))
                            .pointer_events(PointerEvents::None)
                    },
                )),
        )
        .child(super::drop_overlay(state, palette, locale))
}

pub(super) fn status_bar(
    state: PamWorkspace,
    palette: Palette,
    locale: I18n,
    width: Memo<f32>,
) -> View {
    view()
        .h(px(34.0))
        .flex_shrink_0()
        .px(px(10.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .overflow_hidden()
        .border_t_1()
        .border_color(rgb(palette.border))
        .test_id("pam-status")
        .child(dynamic(move || {
            let (message, foreground) = match (state.exporting(), state.status.get()) {
                (Some(format), _) => (
                    format!("{} · {format}", locale.pam("exporting")),
                    palette.muted,
                ),
                _ if state.busy.get() => (locale.pam("loading"), palette.muted),
                (_, Some((message, error))) => {
                    (message, if error { palette.error } else { palette.muted })
                }
                (_, None) => state.active.get()?.model.with(|tab| {
                    let loaded = tab.loaded_images;
                    let count = tab.document.pam.image.len();
                    let message = locale.t_args(
                        "pam.stage_summary",
                        &[
                            ("name", tab.display_name()),
                            ("loaded", loaded.to_string()),
                            ("images", count.to_string()),
                            ("sprites", tab.document.pam.sprite.len().to_string()),
                        ],
                    );
                    (
                        message,
                        if loaded == count {
                            palette.accent_text
                        } else {
                            palette.warning
                        },
                    )
                }),
            };
            Some(
                label(message.clone(), 12.0, 500, foreground)
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .tooltip(crate::ui::tooltip(message))
                    .test_id("pam-stage-message")
                    .number_of_lines(1),
            )
        }))
        .child(when(
            move || width.get() > 640.0,
            move || {
                dynamic(move || {
                    let tab = state.active.get()?;
                    Some(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .flex_shrink_0()
                            .child(dynamic(move || {
                                state.cursor_world.get().map(|[x, y]| {
                                    status_chip(
                                        palette,
                                        format!("x {x:.1}  y {y:.1}"),
                                        "pam-stage-coordinate",
                                    )
                                })
                            }))
                            .child(dynamic(move || {
                                let [width, height] = tab.model.with(|tab| tab.export_size);
                                status_chip(
                                    palette,
                                    format!("{width} x {height}"),
                                    "pam-export-dimensions",
                                )
                            })),
                    )
                })
            },
        ))
}

fn status_chip(palette: Palette, value: String, id: &'static str) -> Text {
    label(value, 11.0, 520, palette.on_soft)
        .font_family("monospace")
        .number_of_lines(1)
        .flex_shrink_0()
        .px(px(7.0))
        .py(px(4.0))
        .rounded(px(999.0))
        .bg(rgb(palette.accent_soft))
        .border_1()
        .border_color(rgb(palette.border))
        .test_id(id)
}

use nsh_core::prelude::*;
use pam_tool::model::Locale;

use crate::{
    i18n::{I18n, pam as tr},
    ui::{Palette, button, card, icon, label},
};

use super::super::stage::Status;
use super::{FOLDER, PamWorkspace, export};

mod gesture;
mod interaction;

pub(super) fn heading(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
    view()
        .test_id("pam-stage-heading")
        .flex_row()
        .h(px(34.0))
        .flex_shrink_0()
        .px(px(12.0))
        .items_center()
        .justify_between()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(label(tr(locale, "stage"), 11.0, 700, palette.ink))
        .child(dynamic(move || {
            state.active.get().map(|tab| {
                let (size, fps) = tab
                    .model
                    .with(|tab| (tab.document.pam.size, tab.document.pam.frame_rate));
                label(
                    format!("{} × {} · {fps} FPS", size[0], size[1]),
                    11.0,
                    500,
                    palette.muted,
                )
            })
        }))
}

pub(super) fn surface(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    size: Signal<[f32; 2]>,
    loaded: Memo<bool>,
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
        .child(when(
            move || !loaded.get(),
            move || {
                view()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .gap(px(9.0))
                    .child(
                        canvas(move || checkerboard(palette, size.get()))
                            .absolute()
                            .inset_0()
                            .pointer_events(PointerEvents::None),
                    )
                    .child(
                        card(palette, 19.0)
                            .w(px(56.0))
                            .h(px(56.0))
                            .items_center()
                            .justify_center()
                            .bg(rgb(palette.accent_soft))
                            .child(icon(FOLDER, palette.accent_text, 22.0)),
                    )
                    .child(label(tr(locale, "drop_title"), 17.0, 720, palette.ink).text_center())
                    .child(
                        label(tr(locale, "drop_subtitle"), 12.0, 500, palette.muted).text_center(),
                    )
                    .child(view().flex_row().gap(px(5.0)).children(
                        ["PAM", "JSON", "YAML", "TOML"].map(|name| {
                            card(palette, 9.0)
                                .px(px(11.0))
                                .py(px(6.0))
                                .bg(rgb(palette.control))
                                .child(label(name, 11.0, 660, palette.muted))
                        }),
                    ))
                    .child(
                        button(tr(locale, "load"), move || state.open(true))
                            .h(px(42.0))
                            .w(px(88.0))
                            .mt(px(3.0))
                            .rounded(px(14.0))
                            .bg(rgb(if palette.dark {
                                0x4dd2c5
                            } else {
                                palette.accent_text
                            }))
                            .shadow_sm()
                            .focusable(true)
                            .disabled(move || state.busy.get())
                            .test_id("pam-load-folder")
                            .child(icon(FOLDER, 0xffffff, 15.0))
                            .child(label(tr(locale, "load"), 12.0, 660, 0xffffff)),
                    )
            },
        ))
        .child(when(
            move || loaded.get(),
            move || state.stage.surface(move |_| scene.get(), size, gpu_status),
        ))
        .child(when(
            move || loaded.get(),
            move || {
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
                    ))
            },
        ))
        .child(when(
            move || state.drag_over.get(),
            move || {
                view()
                    .absolute()
                    .inset_0()
                    .bg(rgba((palette.accent_soft << 8) | 0xee))
                    .pointer_events(PointerEvents::None)
                    .items_center()
                    .justify_center()
                    .child(label(
                        tr(locale, "drop_title"),
                        17.0,
                        720,
                        palette.accent_text,
                    ))
            },
        ))
}

fn checkerboard(palette: Palette, [width, height]: [f32; 2]) -> Painter {
    let (a, b) = if palette.dark {
        (0x17191d, 0x202328)
    } else {
        (0xf8fafc, 0xe9eef1)
    };
    let step = 10;
    let columns = (width as u32).div_ceil(step);
    let rows = (height as u32).div_ceil(step);
    let mut painter = Painter::new()
        .fill_color(rgb(a))
        .fill_rect(0.0, 0.0, width, height)
        .fill_color(rgb(b));
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            painter = painter.fill_rect((column * step) as f32, (row * step) as f32, 10.0, 10.0);
        }
    }
    painter
}

pub(super) fn status_bar(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    width: f32,
) -> View {
    let i18n = I18n::new(if locale == Locale::ZhCn { "zh" } else { "en" });
    view()
        .h(px(29.0))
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
                    format!("{} · {format}", tr(locale, "exporting")),
                    palette.muted,
                ),
                _ if state.busy.get() => (tr(locale, "loading"), palette.muted),
                (_, Some((message, error))) => {
                    (message, if error { palette.error } else { palette.muted })
                }
                (_, None) => state.active.get().map_or_else(
                    || (tr(locale, "status_hint"), palette.muted),
                    |tab| {
                        tab.model.with(|tab| {
                            let loaded = tab.loaded_images;
                            let count = tab.document.pam.image.len();
                            let message = i18n.t_args(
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
                        })
                    },
                ),
            };
            label(message, 10.0, 450, foreground)
                .test_id("pam-stage-message")
                .number_of_lines(1)
        }))
        .child(export::cancel(state, palette, locale, "pam-export-cancel"))
        .child((width > 640.0).then(|| {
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
                        }))
                        .child(dynamic(move || {
                            let zoom = tab.model.with(|tab| tab.zoom);
                            status_chip(
                                palette,
                                format!("{:.0}%", zoom * 100.0),
                                "pam-zoom-percentage",
                            )
                        })),
                )
            })
        }))
}

fn status_chip(palette: Palette, value: String, id: &'static str) -> Text {
    label(value, 9.0, 400, palette.accent_text)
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

use nsh_core::prelude::*;
use pam_tool::model::Locale;

use crate::{
    i18n::{I18n, pam as tr},
    ui::{
        Palette, icon, label,
        workspace::{stage_folder, stage_formats},
    },
};

use super::super::stage::Status;
use super::{FOLDER, PamWorkspace, drawer};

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
        .child(label(tr(locale, "stage"), 10.0, 650, palette.muted))
        .child(dynamic(move || {
            state.active.get().map(|tab| {
                let (size, fps) = tab
                    .model
                    .with(|tab| (tab.document.pam.size, tab.document.pam.frame_rate));
                label(
                    format!("{} × {} · {fps} FPS", size[0], size[1]),
                    10.0,
                    400,
                    palette.faint,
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
    width: f32,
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
                    .px(px(28.0))
                    .items_center()
                    .justify_center()
                    .gap(px(9.0))
                    .child(
                        canvas(move || {
                            checkerboard(palette.dark, size.get(), nsh_core::element::pixel_ratio())
                        })
                        .absolute()
                        .inset_0()
                        .test_id("pam-empty-checkerboard")
                        .pointer_events(PointerEvents::None),
                    )
                    .child(stage_folder(view(), palette, 22.0).test_id("pam-empty-stage-icon"))
                    .child(
                        label(tr(locale, "drop_title"), 18.0, 600, palette.ink)
                            .test_id("pam-empty-stage-title")
                            .line_height(px(21.0))
                            .letter_spacing(px(-0.36))
                            .text_center(),
                    )
                    .child(
                        label(
                            tr(locale, "drop_subtitle"),
                            12.0,
                            400,
                            if palette.dark {
                                0x94a3b8
                            } else {
                                palette.muted
                            },
                        )
                        .test_id("pam-empty-stage-subtitle")
                        .max_w(px(410.0))
                        .line_height(px(19.2))
                        .text_center(),
                    )
                    .child(
                        (width > 640.0)
                            .then(|| stage_formats(palette, "PAM").test_id("pam-empty-formats")),
                    )
                    .child(
                        drawer::action_frame(palette, tr(locale, "load").into(), true, move || {
                            state.open(true)
                        })
                        .h(px(42.0))
                        .px(px(18.0))
                        .gap(px(7.0))
                        .mt(px(5.0))
                        .rounded(px(14.0))
                        .disabled(move || state.busy.get())
                        .test_id("pam-load-folder")
                        .child(icon(FOLDER, 0xffffff, 16.0))
                        .child(
                            label(tr(locale, "load"), 13.0, 750, 0xffffff)
                                .line_height(px(13.0))
                                .number_of_lines(1),
                        ),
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
            move || crate::ui::workspace::drop_indicator(palette, tr(locale, "drop_title")),
        ))
}

fn checkerboard(dark: bool, [width, height]: [f32; 2], pixel_ratio: f32) -> Painter {
    // The PAM shader uses framebuffer coordinates: ten device pixels per
    // tile, with its base color at (0, 0), regardless of display scale.
    let (base, alternate) = if dark {
        (0x181b20, 0x212327)
    } else {
        (0xfafafa, 0xf4f4f4)
    };
    let step = 10.0 / pixel_ratio.max(1.0);
    let mut painter = Painter::new()
        .fill_color(rgb(base))
        .fill_rect(0.0, 0.0, width, height)
        .fill_color(rgb(alternate))
        .begin_path();
    // The odd strips on either axis are alternate; their intersections
    // cancel. Emit rows + columns rather than a draw command per tile.
    for column in (1..(width / step).ceil() as usize).step_by(2) {
        painter = painter.rect(Bounds {
            origin: Point {
                x: px(column as f32 * step),
                y: px(0.0),
            },
            size: Size {
                width: px(step),
                height: px(height),
            },
        });
    }
    for row in (1..(height / step).ceil() as usize).step_by(2) {
        painter = painter.rect(Bounds {
            origin: Point {
                x: px(0.0),
                y: px(row as f32 * step),
            },
            size: Size {
                width: px(width),
                height: px(step),
            },
        });
    }
    painter.fill_with(nsh_core::canvas::FillRule::EvenOdd)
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

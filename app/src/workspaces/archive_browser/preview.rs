//! Shared read-only archive viewer for images, audio, text and raw bytes.
mod controls;
mod file;
mod geometry;
mod viewer;

use geometry::Viewport;
use nsh_base::ContextMenuElement;
use nsh_core::{prelude::*, t};
use viewer::PreviewState;
pub(crate) use viewer::{PreviewImage, PreviewKind, Viewer};

use crate::{
    shell::topbar_bottom,
    ui::{
        Palette, dialog,
        file_menu::{self, item},
        icon, label, mix, studio, tooltip,
        workspace::{self, document_shadow},
    },
};

pub(crate) const IMAGE: &str =
    "M6 3h12q3 0 3 3v12q0 3-3 3H6q-3 0-3-3V6q0-3 3-3ZM3 16l5-5 5 5 3-3 5 5M15 8h.01";
const ZOOM_STEP: f32 = 1.25;

pub(crate) fn overlay(
    viewer: Viewer,
    palette: Palette,
    narrow: Memo<bool>,
    locale: Signal<&'static str>,
) -> impl IntoElement {
    when(
        move || viewer.preview.with(Option::is_some),
        move || dialog_view(viewer, palette, narrow, locale),
    )
}

fn dialog_view(
    viewer: Viewer,
    palette: Palette,
    narrow: Memo<bool>,
    locale: Signal<&'static str>,
) -> Dialog {
    let failed = computed(move || {
        viewer
            .preview
            .with(|state| matches!(state, Some(PreviewState::Failed { .. })))
    });
    let file = computed(move || {
        viewer
            .preview
            .with(|state| matches!(state, Some(PreviewState::File(_))))
    });
    let full = computed(move || narrow.get() || window().height.0 <= 520.0);
    dialog::workspace_modal()
        .animation(ModalAnimation::None)
        .on_cancel(move || viewer.close())
        .close_on_escape(true)
        .close_on_backdrop_press(false)
        .bg(rgba(0))
        .role(move || {
            if failed.get() {
                AccessibilityRole::AlertDialog
            } else {
                AccessibilityRole::Dialog
            }
        })
        .label(move || {
            viewer.preview.with(|state| match state {
                Some(PreviewState::Failed { kind, .. }) => failure_title(*kind),
                Some(PreviewState::Loading {
                    kind,
                    thumbnail: None,
                    ..
                }) => loading_title(*kind),
                Some(PreviewState::File(file)) => file.content.title(),
                _ => t!("rsb-preview-name"),
            })
        })
        .child(preview_backdrop(viewer))
        .child(
            // Lay out the whole dialog in the visible area. Clipping a centered
            // viewer at the app bar would leave its close button unreachable.
            view()
                .test_id("rsb-preview-paint")
                .absolute()
                .inset_0()
                .top(move || {
                    px(if full.get() {
                        0.0
                    } else {
                        topbar_bottom(window().width.0)
                    })
                })
                .pointer_events(PointerEvents::BoxNone)
                .items_center()
                .justify_center()
                .px(move || px(if full.get() { 0.0 } else { 24.0 }))
                .pt(move || px(if full.get() { 0.0 } else { 12.0 }))
                .pb(move || px(if full.get() { 0.0 } else { 20.0 }))
                .child(when(
                    move || failed.get(),
                    move || preview_error(viewer, palette, full),
                ))
                .child(when(
                    move || file.get(),
                    move || {
                        dynamic(move || {
                            let PreviewState::File(file) = viewer.preview.get()? else {
                                return None;
                            };
                            Some(file.panel(viewer, palette, narrow, full, locale))
                        })
                    },
                ))
                .child(when(
                    move || !failed.get() && !file.get(),
                    move || {
                        let available = computed(move || {
                            viewer.preview.with(|state| {
                                state.as_ref().and_then(PreviewState::image).is_some()
                            })
                        });
                        studio::surface(palette)
                            .test_id("rsb-preview-dialog")
                            .w_full()
                            .h_full()
                            .max_w(move || px(if full.get() { window().width.0 } else { 1120.0 }))
                            .max_h(move || px(if full.get() { window().height.0 } else { 816.0 }))
                            .rounded(move || px(if full.get() { 0.0 } else { 32.0 }))
                            .shadow(document_shadow(palette.dark))
                            .overflow_hidden()
                            .child(controls::header(viewer, palette, narrow))
                            .child(when(
                                move || !available.get(),
                                move || decode_progress(viewer, palette),
                            ))
                            .child(when(
                                move || available.get(),
                                move || stage(viewer, palette, full),
                            ))
                            .child(when(
                                move || available.get(),
                                move || controls::footer(viewer, palette, narrow),
                            ))
                    },
                )),
        )
}

fn preview_backdrop(viewer: Viewer) -> View {
    view()
        .test_id("rsb-preview-backdrop")
        .absolute()
        .inset_0()
        .focusable(false)
        .on_press(move || viewer.close())
        .child(dialog::workspace_scrim().test_id("rsb-preview-scrim"))
        .child(dialog::toolbar_shade())
}

fn stage(viewer: Viewer, palette: Palette, full: Memo<bool>) -> View {
    let viewport = viewer.viewport;
    let drag = signal(None::<[f32; 2]>);
    let can_pan = move || viewport.get().can_pan();
    let frame = computed(move || viewport.get().frame());
    let stage_size = computed(move || viewport.with(|view| view.size));
    let canvas = element_ref();
    after_answer(move || canvas.focus());
    let input = view()
        .element_ref(&canvas)
        .test_id("rsb-preview-canvas")
        .w_full()
        .h_full()
        .focusable(true)
        .label(t!("rsb-preview-canvas"))
        .cursor(Cursor::Default)
        .style_when(can_pan, |style| style.cursor(Cursor::Grab))
        .style_when(
            move || drag.get().is_some(),
            |style| style.cursor(Cursor::Grabbing),
        )
        .on_wheel(move |event: &WheelEvent| {
            let delta = event.delta.points(px(16.0)).y.0;
            if delta != 0.0 {
                let anchor = [event.position.x.0, event.position.y.0];
                viewport.update(|view| {
                    view.zoom_by((-delta * 0.0015).exp().clamp(0.8, 1.25), Some(anchor))
                });
            }
        })
        .on_press(move |event: &PressEvent| {
            if event.clicks == 2 {
                viewport.update(Viewport::toggle_size);
            }
        })
        .on_key_down(move |event: &KeyEvent| {
            if event.modifiers.cmd || event.modifiers.ctrl || event.modifiers.alt {
                return;
            }
            match event.key.as_str() {
                "0" => viewport.update(Viewport::fit),
                "1" => viewport.update(Viewport::actual),
                "+" | "=" => viewport.update(|view| view.zoom_by(ZOOM_STEP, None)),
                "-" => viewport.update(|view| view.zoom_by(1.0 / ZOOM_STEP, None)),
                _ => {}
            }
        })
        .claim_touches(TouchClaim::on_move().ask(move |request: &ClaimRequest| {
            // Wait for motion so taps and the context menu still belong to the canvas.
            let delta = request.event.gesture.delta;
            if can_pan() && delta.x.0.hypot(delta.y.0) > 3.0 {
                request.claim();
            }
        }))
        .on_responder_grant(move |_: &ResponderEvent| drag.set(Some(viewport.get_untracked().pan)))
        .on_responder_move(move |event: &ResponderEvent| {
            if let Some([x, y]) = drag.get_untracked() {
                let delta = event.gesture.delta;
                viewport.update(|view| view.set_pan([x + delta.x.0, y + delta.y.0]));
            }
        })
        .on_responder_release(move |_: &ResponderEvent| drag.set(None))
        .on_responder_terminate(move |_: &ResponderEvent| drag.set(None))
        .child(dynamic(move || {
            let (uri, name, rendered) = viewer.preview.with(|preview| {
                let image = preview.as_ref()?.image()?;
                Some((image.asset.url(), image.name.clone(), image.rendered))
            })?;
            Some(
                // Keep layout in decoded pixels; apply zoom and pan after
                // layout so snapping a very thin texture to whole points
                // does not distort its aspect ratio or make it vanish.
                view()
                    .absolute()
                    .left_0()
                    .top_0()
                    .w(px(rendered[0] as f32))
                    .h(px(rendered[1] as f32))
                    .translate_x(move || px(frame.get().origin[0]))
                    .translate_y(move || px(frame.get().origin[1]))
                    .pointer_events(PointerEvents::None)
                    .child(
                        image(uri.to_string())
                            .test_id("rsb-image-preview")
                            .label(name)
                            .w_full()
                            .h_full()
                            .origin_top_left()
                            .scale(move || frame.get().size[0] / rendered[0].max(1) as f32)
                            .object_fit(ResizeMode::Contain)
                            .pointer_events(PointerEvents::None),
                    ),
            )
        }));
    view()
        .test_id("rsb-preview-stage")
        .mx(move || px(if full.get() { 0.0 } else { 16.0 }))
        .rounded(move || px(if full.get() { 0.0 } else { 20.0 }))
        .relative()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .on_layout(move |bounds: &Bounds<Points>| {
            viewport.update(|view| view.resize([bounds.size.width.0, bounds.size.height.0]));
        })
        .child(checkerboard(palette, move || stage_size.get()))
        .child(
            image_menu(
                viewer,
                palette,
                input,
                move || viewer.copy_current_preview(),
                move || viewer.export_current_preview(),
            )
            .absolute()
            .inset_0(),
        )
}

pub(crate) fn preview_spinner(palette: Palette, size: f32) -> View {
    view()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .border(px(if size > 14.0 { 3.0 } else { 2.0 }))
        .border_color(rgb(palette.accent).alpha(0.22))
        .border_t_color(rgb(palette.accent))
        .when(!reduce_motion(), |ring| {
            ring.animation(KeyframeAnimation::new(Keyframes::Spin).duration(750.0))
        })
}

fn loading_title(kind: PreviewKind) -> String {
    match kind {
        PreviewKind::Texture => t!("rsb-preview-decoding"),
        PreviewKind::Resource => t!("rsb-preview-loading"),
    }
}

fn failure_title(kind: PreviewKind) -> String {
    match kind {
        PreviewKind::Texture => t!("rsb-preview-texture-failed"),
        PreviewKind::Resource => t!("rsb-preview-failed"),
    }
}

fn decode_progress(viewer: Viewer, p: Palette) -> View {
    view()
        .test_id("rsb-preview-loading")
        .flex_1()
        .min_h(px(0.0))
        .mx(px(16.0))
        .mb(px(16.0))
        .gap(px(9.0))
        .rounded(px(20.0))
        .bg(rgb(p.control))
        .items_center()
        .justify_center()
        .child(preview_spinner(p, 32.0).test_id("rsb-preview-spinner"))
        .child(dynamic(move || {
            viewer.preview.with(|state| match state {
                Some(PreviewState::Loading { kind, .. }) => {
                    Some(label(loading_title(*kind), 15.0, 650, p.ink))
                }
                _ => None,
            })
        }))
        .child(label(t!("rsb-preview-cancel-hint"), 12.0, 450, p.muted))
}

fn preview_error(viewer: Viewer, p: Palette, full: Memo<bool>) -> View {
    let dismiss = element_ref();
    after_answer(move || dismiss.focus());
    dialog::panel(p)
        .test_id("rsb-preview-dialog")
        .w_full()
        .max_w(|| px(448.0_f32.min(window().width.0 - 32.0)))
        .max_h(move || px(window().height.0 - if full.get() { 32.0 } else { 120.0 }))
        .p(px(24.0))
        .gap(px(16.0))
        .child(
            scroll()
                .test_id("rsb-preview-error")
                .min_h(px(0.0))
                .flex_shrink(1.0)
                .child(dynamic(move || {
                    let PreviewState::Failed {
                        kind,
                        name,
                        message,
                        ..
                    } = viewer.preview.get()?
                    else {
                        return None;
                    };
                    Some(
                        view()
                            .gap(px(8.0))
                            .child(error_icon(p))
                            .child(
                                label(failure_title(kind), 19.0, 650, p.ink).line_height(px(25.0)),
                            )
                            .child(
                                label(name.clone(), 13.0, 600, p.ink)
                                    .truncate()
                                    .tooltip(tooltip(name)),
                            )
                            .child(
                                label(message, 13.0, 450, p.muted)
                                    .line_height(px(19.0))
                                    .role(AccessibilityRole::Alert),
                            ),
                    )
                })),
        )
        .child(
            view()
                .flex_row()
                .justify_end()
                .gap(px(8.0))
                .child(when(
                    move || {
                        viewer.preview.with(|state| {
                            matches!(state, Some(PreviewState::Failed { raw: Some(_), .. }))
                        })
                    },
                    move || {
                        dialog::action(
                            p,
                            t!("archive.hex-preview"),
                            dialog::Action::Cancel,
                            move || viewer.fallback(),
                        )
                        .test_id("archive-error-hex")
                    },
                ))
                .child(
                    dialog::action(p, t!("studio-close"), dialog::Action::Confirm, move || {
                        viewer.close()
                    })
                    .test_id("rsb-preview-error-dismiss")
                    .element_ref(&dismiss),
                ),
        )
}

pub(crate) fn error_icon(p: Palette) -> View {
    view()
        .size(px(42.0))
        .rounded(px(15.0))
        .bg(rgb(mix(p.tool_surface(), p.error, 12)))
        .items_center()
        .justify_center()
        .child(icon(IMAGE, p.error, 21.0))
}

pub(crate) fn resolution([w, h]: [u32; 2]) -> String {
    t!("rsb-preview-resolution", size = format!("{w} × {h}"))
}

pub(crate) fn checkerboard(palette: Palette, size: impl Fn() -> [f32; 2] + 'static) -> CanvasView {
    canvas(move || {
        let [width, height] = size();
        let base = mix(palette.tool_surface(), palette.muted, 5);
        let tile = mix(palette.tool_surface(), palette.muted, 15);
        let mut painter = Painter::new()
            .fill_color(rgb(base))
            .fill_rect(0.0, 0.0, width, height)
            .fill_color(rgb(tile));
        // The board is repainted on resize/theme changes, not on zoom or pan.
        for row in 0..(height.ceil() as u32).div_ceil(8) {
            for col in (row % 2..(width.ceil() as u32).div_ceil(8)).step_by(2) {
                painter = painter.fill_rect((col * 8) as f32, (row * 8) as f32, 8.0, 8.0);
            }
        }
        painter
    })
    .absolute()
    .inset_0()
    .pointer_events(PointerEvents::None)
}

pub(crate) fn image_menu(
    viewer: Viewer,
    palette: Palette,
    trigger: View,
    copy: impl Fn() + 'static,
    export: impl Fn() + 'static,
) -> ContextMenuElement {
    file_menu::context(palette)
        .disabled(move || viewer.busy())
        .trigger(trigger)
        .child(item(
            palette,
            nsh_core::t!("rsb-preview-copy"),
            file_menu::COPY,
            copy,
        ))
        .child(item(
            palette,
            nsh_core::t!("rsb-preview-export"),
            workspace::DOWNLOAD,
            export,
        ))
}

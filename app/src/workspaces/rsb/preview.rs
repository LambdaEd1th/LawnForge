//! Shared, non-destructive viewer for physical textures and logical images.
mod controls;
mod thumbnail;

use nsh_core::{prelude::*, t};

use super::{
    context,
    preview_geometry::Viewport,
    session::{PreviewKind, RsbPreview, RsbTab},
};
use crate::{
    shell::topbar_bottom,
    ui::{Palette, dialog, icon, label, mix, studio, tooltip, workspace::document_shadow},
};

pub(super) use thumbnail::inspector;

pub(super) const IMAGE: &str =
    "M6 3h12q3 0 3 3v12q0 3-3 3H6q-3 0-3-3V6q0-3 3-3ZM3 16l5-5 5 5 3-3 5 5M15 8h.01";
const ZOOM_STEP: f32 = 1.25;

pub(crate) fn overlay(tab: RsbTab, palette: Palette, narrow: Memo<bool>) -> impl IntoElement {
    when(
        move || tab.preview.with(Option::is_some),
        move || viewer(tab, palette, narrow),
    )
}

fn viewer(tab: RsbTab, palette: Palette, narrow: Memo<bool>) -> Dialog {
    let failed = computed(move || {
        tab.preview
            .with(|state| matches!(state, Some(RsbPreview::Failed { .. })))
    });
    let full = computed(move || narrow.get() || window().height.0 <= 520.0);
    dialog::workspace_modal()
        .animation(ModalAnimation::None)
        .on_cancel(move || tab.close_preview())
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
            tab.preview.with(|state| match state {
                Some(RsbPreview::Failed { kind, .. }) => failure_title(*kind),
                Some(RsbPreview::Loading {
                    kind,
                    thumbnail: None,
                    ..
                }) => loading_title(*kind),
                _ => t!("rsb-preview-name"),
            })
        })
        .child(preview_backdrop(tab))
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
                    move || preview_error(tab, palette, full),
                ))
                .child(when(
                    move || !failed.get(),
                    move || {
                        let available = computed(move || {
                            tab.preview
                                .with(|state| state.as_ref().and_then(RsbPreview::image).is_some())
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
                            .child(controls::header(tab, palette, narrow, available))
                            .child(when(
                                move || !available.get(),
                                move || decode_progress(tab, palette),
                            ))
                            .child(when(
                                move || available.get(),
                                move || stage(tab, palette, full),
                            ))
                            .child(when(
                                move || available.get(),
                                move || controls::footer(tab, palette, narrow),
                            ))
                    },
                )),
        )
}

fn preview_backdrop(tab: RsbTab) -> View {
    view()
        .test_id("rsb-preview-backdrop")
        .absolute()
        .inset_0()
        .focusable(false)
        .on_press(move || tab.close_preview())
        .child(dialog::workspace_scrim().test_id("rsb-preview-scrim"))
        .child(dialog::toolbar_shade())
}

fn stage(tab: RsbTab, palette: Palette, full: Memo<bool>) -> View {
    let viewport = tab.preview_viewport;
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
            let (uri, name, rendered) = tab.preview.with(|preview| {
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
            context::image_menu(
                tab,
                palette,
                input,
                move || tab.copy_current_preview(),
                move || tab.export_current_preview(),
            )
            .absolute()
            .inset_0(),
        )
}

fn preview_spinner(palette: Palette, size: f32) -> View {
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

fn decode_progress(tab: RsbTab, p: Palette) -> View {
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
            tab.preview.with(|state| match state {
                Some(RsbPreview::Loading { kind, .. }) => {
                    Some(label(loading_title(*kind), 15.0, 650, p.ink))
                }
                _ => None,
            })
        }))
        .child(label(t!("rsb-preview-cancel-hint"), 12.0, 450, p.muted))
}

fn preview_error(tab: RsbTab, p: Palette, full: Memo<bool>) -> View {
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
                    let RsbPreview::Failed {
                        kind,
                        name,
                        message,
                    } = tab.preview.get()?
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
            view().items_end().child(
                dialog::action(p, t!("studio-close"), dialog::Action::Confirm, move || {
                    tab.close_preview()
                })
                .test_id("rsb-preview-error-dismiss")
                .element_ref(&dismiss),
            ),
        )
}

fn error_icon(p: Palette) -> View {
    view()
        .size(px(42.0))
        .rounded(px(15.0))
        .bg(rgb(mix(p.tool_surface(), p.error, 12)))
        .items_center()
        .justify_center()
        .child(icon(IMAGE, p.error, 21.0))
}

fn resolution([w, h]: [u32; 2]) -> String {
    t!("rsb-preview-resolution", size = format!("{w} × {h}"))
}

fn checkerboard(palette: Palette, size: impl Fn() -> [f32; 2] + 'static) -> CanvasView {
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

use nsh_core::{Checked, ClipInset, prelude::*};
use rsb_tool::preview::PreviewAsset;

use super::{
    context,
    preview_geometry::{MAX_ZOOM, MIN_ZOOM, Viewport},
    session::{RsbPreview, RsbTab},
};
use crate::{
    shell::topbar_bottom,
    ui::{Palette, button, card, controls::icon_action, dialog::toolbar_shade, icon, label},
};

const COPY: &str = "M8 8h12v12H8zM16 8V4H4v12h4";
const EXPORT: &str = "M12 3v12m-4-4 4 4 4-4M4 16v5h16v-5";
const IMAGE: &str = "M4 4h16v16H4zM4 15l5-5 4 4 2-2 5 5M15 8h.01";
const ZOOM_STEP: f32 = 1.25;
const VIEWER_WIDTH: f32 = 960.0;
const VIEWER_HEIGHT: f32 = 720.0;

fn viewer_gutter(narrow: bool) -> f32 {
    if narrow { 10.0 } else { 24.0 }
}

#[derive(Clone, Copy, PartialEq)]
struct ToolbarOverlap {
    width: f32,
    toolbar_bottom: f32,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

impl ToolbarOverlap {
    fn new(width: f32, height: f32, narrow: bool) -> Self {
        let inset = viewer_gutter(narrow);
        let viewer_width = (width - 2.0 * inset).clamp(0.0, VIEWER_WIDTH);
        let viewer_height = (height - 2.0 * inset).clamp(0.0, VIEWER_HEIGHT);
        let left = (width - viewer_width) / 2.0;
        let top = (height - viewer_height) / 2.0;
        let toolbar_bottom = topbar_bottom(width).min(height);
        Self {
            width,
            toolbar_bottom,
            left,
            right: left + viewer_width,
            top: top.min(toolbar_bottom),
            bottom: (top + viewer_height).min(toolbar_bottom),
        }
    }

    fn overlaps(self) -> bool {
        self.bottom > self.top && self.right > self.left
    }

    fn band(self, left: f32, right: f32, top: f32, bottom: f32) -> ClipInset {
        ClipInset::new()
            .left(px(left))
            .right(px(self.width - right))
            .top(px(top))
            .bottom(px((self.toolbar_bottom - bottom).max(0.0)))
    }
}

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
    let cold = computed(move || {
        tab.preview.with(|state| {
            matches!(
                state,
                Some(RsbPreview::Loading {
                    thumbnail: None,
                    ..
                })
            )
        })
    });
    let overlap = computed(move || {
        let viewport = window();
        ToolbarOverlap::new(viewport.width.0, viewport.height.0, narrow.get())
    });
    nsh_core::element::modal()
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
            if failed.get() {
                "纹理预览失败"
            } else if cold.get() {
                "正在准备纹理预览"
            } else {
                "图片预览"
            }
        })
        .child(preview_backdrop(tab, palette, overlap))
        .child(
            // Keep the old preview's full layout and pointer coordinate
            // space. Only the portion behind the shell toolbar is clipped.
            view()
                .test_id("rsb-preview-paint")
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::BoxNone)
                .clip_path(move || {
                    let geometry = overlap.get();
                    ClipInset::new().top(px(if geometry.overlaps() {
                        geometry.toolbar_bottom
                    } else {
                        0.0
                    }))
                })
                .items_center()
                .justify_center()
                .p(move || px(viewer_gutter(narrow.get())))
                .child(
                    card(palette, 25.0)
                        .rounded(move || px(if narrow.get() { 20.0 } else { 25.0 }))
                        .test_id("rsb-preview-dialog")
                        .bg(rgb(preview_surface(palette)))
                        .border_color(rgb(if palette.dark { 0x494b4d } else { 0xe1e3e5 }))
                        .w_full()
                        .h_full()
                        .max_w(px(VIEWER_WIDTH))
                        .max_h(px(VIEWER_HEIGHT))
                        .overflow_hidden()
                        .shadow([preview_shadow(30.0, 100.0, 0.32)])
                        .child(when(
                            move || !failed.get(),
                            move || {
                                view()
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .child(header(tab, palette, narrow, cold))
                                    .child(stage(tab, palette, narrow))
                                    .child(when(
                                        move || !cold.get(),
                                        move || footer(tab, palette, narrow),
                                    ))
                            },
                        ))
                        .child(when(
                            move || failed.get(),
                            move || preview_error(tab, palette),
                        )),
                ),
        )
}

fn preview_backdrop(tab: RsbTab, palette: Palette, overlap: Memo<ToolbarOverlap>) -> View {
    let scrim = rgba(0x0c1413ad);
    let tint = if palette.dark {
        rgb(0x030a12).alpha(0.08)
    } else {
        rgb(0x0c1413).alpha(0.16)
    };
    let pane_tint = if palette.dark {
        rgb(0x1f2023).alpha(0.22)
    } else {
        rgb(0x0c1413).alpha(0.014)
    };
    view()
        .test_id("rsb-preview-backdrop")
        .absolute()
        .inset_0()
        .focusable(false)
        .on_press(move || tab.close_preview())
        .child(
            view()
                .test_id("rsb-preview-scrim")
                .absolute()
                .inset_0()
                .top(move || px(topbar_bottom(window().width.0)))
                .bg(scrim)
                .pointer_events(PointerEvents::None),
        )
        .child(when(
            move || !overlap.get().overlaps(),
            move || toolbar_shade(scrim, tint),
        ))
        .child(when(
            move || overlap.get().overlaps(),
            move || {
                // Legacy draws translucent toolbar glass over the preview.
                // Where a card lay behind that glass, it tinted differently
                // from the rest of the toolbar. Do not darken the card area
                // twice, or let the faintly tinted toolbar receive input.
                type Band = fn(ToolbarOverlap) -> ClipInset;
                let bands: [(Band, Rgba); 5] = [
                    (|g| g.band(0.0, g.width, 0.0, g.top), tint),
                    (|g| g.band(0.0, g.left, g.top, g.bottom), tint),
                    (|g| g.band(g.right, g.width, g.top, g.bottom), tint),
                    (|g| g.band(0.0, g.width, g.bottom, g.toolbar_bottom), tint),
                    (|g| g.band(g.left, g.right, g.top, g.bottom), pane_tint),
                ];
                view()
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::None)
                    .children(bands.map(|(clip, tint)| {
                        toolbar_shade(scrim, tint).clip_path(move || clip(overlap.get()))
                    }))
            },
        ))
}

fn preview_surface(palette: Palette) -> u32 {
    if palette.dark {
        palette.control
    } else {
        palette.card
    }
}

fn preview_shadow(y: f32, blur: f32, alpha: f32) -> BoxShadow {
    BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        color: rgb(0x06110f).alpha(alpha).into(),
        ..Default::default()
    }
}

fn header(tab: RsbTab, palette: Palette, narrow: Memo<bool>, cold: Memo<bool>) -> View {
    view()
        .test_id("rsb-preview-header")
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(px(10.0))
        .pl(move || px(if narrow.get() { 12.0 } else { 14.0 }))
        .pr(move || px(if narrow.get() { 10.0 } else { 14.0 }))
        .py(move || px(if narrow.get() { 9.0 } else { 11.0 }))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(dynamic(move || {
                    let state = tab.preview.get()?;
                    let (name, metadata) = match state.image() {
                        Some(image) => (
                            state.name(),
                            format!(
                                "{} × {} · {}{}",
                                image.dimensions[0],
                                image.dimensions[1],
                                image.format,
                                if image.apple_channel_order {
                                    " · Apple channel order"
                                } else {
                                    ""
                                }
                            ),
                        ),
                        None => (loading_title(state.name()), "后台解码不会阻塞界面".into()),
                    };
                    Some(
                        view()
                            .gap(px(3.0))
                            .when(cold.get(), |layout| {
                                layout.flex_row().items_baseline().gap(px(0.0))
                            })
                            .child(
                                label(name.to_owned(), 12.0, 700, palette.ink).number_of_lines(1),
                            )
                            .child(label(metadata, 8.0, 570, palette.faint).number_of_lines(1)),
                    )
                })),
        )
        .child(
            button("关闭预览", move || tab.close_preview())
                .test_id("rsb-preview-close")
                .focusable(true)
                .flex_shrink_0()
                .w(move || px(if cold.get() { 26.0 } else { 32.0 }))
                .h(move || px(if cold.get() { 24.0 } else { 32.0 }))
                .rounded(move || px(if cold.get() { 16.0 } else { 11.0 }))
                .bg(move || {
                    rgb(if cold.get() && palette.dark {
                        0x6b6b6b
                    } else {
                        palette.control
                    })
                })
                .border(move || px(if cold.get() { 0.0 } else { 1.0 }))
                .border_color(rgb(palette.border))
                .focus(move |style| {
                    style
                        .outline(px(2.0))
                        .outline_offset(px(-2.0))
                        .outline_color(rgb(if palette.dark { 0x9cc9ff } else { 0x1e5fbc }))
                })
                .child(dynamic(move || {
                    label(
                        "×",
                        if cold.get() { 16.0 } else { 18.0 },
                        400,
                        palette.muted,
                    )
                    .line_height(px(22.0))
                })),
        )
}

fn stage(tab: RsbTab, palette: Palette, narrow: Memo<bool>) -> View {
    let viewport = tab.preview_viewport;
    let drag = signal(None::<[f32; 2]>);
    let available = move || {
        tab.preview
            .with(|preview| preview.as_ref().and_then(RsbPreview::image).is_some())
    };
    let can_pan = move || available() && viewport.get().can_pan();
    let frame = computed(move || viewport.get().frame());
    let stage_size = computed(move || viewport.with(|view| view.size));
    let input = view()
        .test_id("rsb-preview-canvas")
        .w_full()
        .h_full()
        .focusable(true)
        .label("纹理画布，可使用滚轮缩放并拖拽移动")
        .cursor(Cursor::Default)
        .style_when(can_pan, |style| style.cursor(Cursor::Grab))
        .style_when(
            move || drag.get().is_some(),
            |style| style.cursor(Cursor::Grabbing),
        )
        .on_wheel(move |event: &WheelEvent| {
            if available() {
                let delta = event.delta.points(px(16.0)).y.0;
                if delta != 0.0 {
                    let anchor = [event.position.x.0, event.position.y.0];
                    viewport.update(|view| {
                        view.zoom_by((-delta * 0.0015).exp().clamp(0.8, 1.25), Some(anchor))
                    });
                }
            }
        })
        .on_press(move |event: &PressEvent| {
            if event.clicks == 2 && available() {
                viewport.update(Viewport::toggle_size);
            }
        })
        .on_key_down(move |event: &KeyEvent| {
            if !available() || event.modifiers.cmd || event.modifiers.ctrl || event.modifiers.alt {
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
                available,
                move || tab.copy_current_preview(),
                move || tab.export_current_preview(),
            )
            .absolute()
            .inset_0(),
        )
        .child(dynamic(move || {
            let state = tab.preview.get()?;
            match state {
                RsbPreview::Ready(_) => None,
                RsbPreview::Loading {
                    thumbnail: Some(_), ..
                } => Some(
                    view()
                        .test_id("rsb-preview-loading")
                        .absolute()
                        .right(px(14.0))
                        .top(px(14.0))
                        .pointer_events(PointerEvents::None)
                        .child(
                            card(palette, 999.0)
                                .test_id("rsb-preview-loading-badge")
                                .bg(rgb(preview_surface(palette)))
                                .shadow([preview_shadow(8.0, 24.0, 0.14)])
                                .flex_row()
                                .items_center()
                                .gap(px(7.0))
                                .h(px(32.0))
                                .px(px(10.0))
                                .child(preview_spinner(palette, 14.0))
                                .child(
                                    label("正在加载高分辨率预览", 8.0, 400, palette.muted)
                                        .line_height(px(11.0)),
                                ),
                        ),
                ),
                RsbPreview::Loading {
                    thumbnail: None,
                    name,
                } => Some(decode_progress(palette, is_ptx(&name))),
                RsbPreview::Failed { .. } => None,
            }
        }))
        .child(when(available, move || controls(tab, palette, narrow)))
}

fn preview_spinner(palette: Palette, size: f32) -> View {
    view()
        .test_id("rsb-preview-spinner")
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

fn is_ptx(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("ptx"))
}

fn loading_title(name: &str) -> &'static str {
    if is_ptx(name) {
        "正在准备纹理预览"
    } else {
        "正在准备图片预览"
    }
}

fn decode_progress(palette: Palette, ptx: bool) -> View {
    view()
        .test_id("rsb-preview-loading")
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .gap(px(9.0))
        .pointer_events(PointerEvents::None)
        .child(preview_spinner(palette, 24.0))
        .child(
            label(
                if ptx {
                    "正在解码 PTX"
                } else {
                    "正在读取资源…"
                },
                11.0,
                700,
                palette.ink,
            )
            .line_height(px(16.0)),
        )
        .child(label("可以随时关闭或切换文件", 8.0, 400, palette.faint).line_height(px(11.0)))
}

fn preview_error(tab: RsbTab, palette: Palette) -> View {
    let dismiss = element_ref();
    after_answer(move || dismiss.focus());
    view()
        .test_id("rsb-preview-error")
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .p(px(34.0))
        .gap(px(8.0))
        .child(icon(IMAGE, 0xc96767, 16.0))
        .child(label("无法预览此纹理", 12.0, 700, palette.ink).line_height(px(16.0)))
        .child(dynamic(move || match tab.preview.get() {
            Some(RsbPreview::Failed { message, .. }) => Some(
                label(message, 9.0, 400, palette.faint)
                    .line_height(px(14.4))
                    .text_center()
                    .role(AccessibilityRole::Alert),
            ),
            _ => None,
        }))
        .child(
            button("关闭", move || tab.close_preview())
                .test_id("rsb-preview-error-dismiss")
                .element_ref(&dismiss)
                .focusable(true)
                .min_w(px(60.0))
                .h(px(30.0))
                .mt(px(4.0))
                .px(px(13.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.control))
                .focus_visible(move |style| {
                    style.outline(px(2.0)).outline_color(rgb(palette.accent))
                })
                .child(label("关闭", 16.0, 400, palette.ink).line_height(px(22.0))),
        )
}

fn controls(tab: RsbTab, palette: Palette, narrow: Memo<bool>) -> View {
    let viewport = tab.preview_viewport;
    view()
        .absolute()
        .left_0()
        .right_0()
        .bottom(move || px(if narrow.get() { 10.0 } else { 14.0 }))
        .items_center()
        .pointer_events(PointerEvents::BoxNone)
        .child(
            card(palette, 15.0)
                .test_id("rsb-preview-controls")
                .bg(rgb(palette.card).alpha(0.678))
                .border_color(rgb(0xdddfe2).alpha(if palette.dark { 0.12 } else { 0.9 }))
                .backdrop_blur(px(22.0))
                .backdrop_saturate(1.75)
                .shadow([preview_shadow(12.0, 34.0, 0.20)])
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .p(px(4.0))
                .child(
                    tool_button(palette, "缩小纹理", "−", viewport, None, move || {
                        viewport.update(|view| view.zoom_by(1.0 / ZOOM_STEP, None))
                    })
                    .disabled(move || viewport.with(|view| view.zoom() <= MIN_ZOOM)),
                )
                .child(tool_button(
                    palette,
                    "使纹理适应预览窗口",
                    "适应",
                    viewport,
                    Some(Viewport::is_fit),
                    move || viewport.update(Viewport::fit),
                ))
                .child(tool_button(
                    palette,
                    "以实际尺寸显示纹理",
                    "1:1",
                    viewport,
                    Some(Viewport::is_actual),
                    move || viewport.update(Viewport::actual),
                ))
                .child(view().w(px(50.0)).items_center().child(dynamic(move || {
                    label(
                        format!("{:.0}%", (viewport.get().zoom() * 100.0).round()),
                        10.0,
                        720,
                        palette.ink,
                    )
                    .test_id("rsb-preview-zoom")
                })))
                .child(
                    tool_button(palette, "放大纹理", "+", viewport, None, move || {
                        viewport.update(|view| view.zoom_by(ZOOM_STEP, None))
                    })
                    .disabled(move || viewport.with(|view| view.zoom() >= MAX_ZOOM)),
                )
                .child(
                    view()
                        .w(px(1.0))
                        .h(px(20.0))
                        .mx(px(1.0))
                        .bg(rgb(palette.border)),
                )
                .child(when(
                    move || {
                        tab.preview
                            .with(|state| matches!(state, Some(RsbPreview::Ready(_))))
                    },
                    move || {
                        icon_action(palette, "复制纹理到剪贴板", COPY, move || {
                            tab.copy_current_preview()
                        })
                        .w(px(32.0))
                        .h(px(30.0))
                        .disabled(move || tab.busy())
                    },
                ))
                .child(
                    icon_action(palette, "导出原始尺寸 PNG", EXPORT, move || {
                        tab.export_current_preview()
                    })
                    .w(px(32.0))
                    .h(px(30.0))
                    .disabled(move || tab.busy()),
                ),
        )
}

fn tool_button(
    palette: Palette,
    name: &'static str,
    glyph: &'static str,
    viewport: Signal<Viewport>,
    selected: Option<fn(Viewport) -> bool>,
    activate: impl Fn() + 'static,
) -> View {
    let active = move || selected.is_some_and(|test| test(viewport.get()));
    button(name, activate)
        .min_w(px(32.0))
        .h(px(30.0))
        .px(px(9.0))
        .rounded(px(10.0))
        .focusable(true)
        .border_1()
        .border_color(move || {
            rgba(if active() {
                (palette.accent << 8) | 61
            } else {
                0
            })
        })
        .bg(move || {
            rgba(if active() {
                (palette.accent_soft << 8) | 255
            } else {
                0
            })
        })
        .hover(move |style| style.bg(rgb(palette.accent_soft)))
        .accessibility_state(move || AccessibilityState {
            pressed: selected.map(|_| {
                if active() {
                    Checked::True
                } else {
                    Checked::False
                }
            }),
            ..Default::default()
        })
        .child(dynamic(move || {
            label(
                glyph,
                11.0,
                750,
                if active() {
                    palette.accent_text
                } else {
                    palette.muted
                },
            )
        }))
}

fn footer(tab: RsbTab, palette: Palette, narrow: Memo<bool>) -> View {
    view()
        .test_id("rsb-preview-footer")
        .h(px(36.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .px(px(14.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(dynamic(move || {
            tab.preview.with(|state| {
                let image = state.as_ref()?.image()?;
                Some(
                    label(image.footer.clone(), 9.0, 560, palette.faint)
                        .flex_1()
                        .number_of_lines(1),
                )
            })
        }))
        .child(when(
            move || !narrow.get(),
            move || {
                label(
                    "滚轮缩放 · 拖拽移动 · 双击切换适应/1:1",
                    9.0,
                    550,
                    palette.faint,
                )
                .number_of_lines(1)
            },
        ))
}

pub(super) fn thumbnail(tab: RsbTab, palette: Palette, asset: PreviewAsset) -> impl IntoElement {
    let size = signal([0.0; 2]);
    let poster = button("打开大图预览", move || tab.open_file_preview())
        .test_id("rsb-physical-ptx-thumbnail")
        .w_full()
        .h(px(168.0))
        .p(px(8.0))
        .relative()
        .overflow_hidden()
        .rounded(px(15.0))
        .border_1()
        .border_color(rgb(palette.border))
        .cursor(Cursor::ZoomIn)
        .disabled(move || tab.busy())
        .on_layout(move |bounds: &Bounds<Points>| {
            size.set([bounds.size.width.0, bounds.size.height.0]);
        })
        .child(checkerboard(palette, move || size.get()))
        .child(
            image(asset.url().to_string())
                .object_fit(ResizeMode::Contain)
                .w_full()
                .h_full()
                .pointer_events(PointerEvents::None),
        );
    context::preview(tab, palette, asset, poster)
}

fn checkerboard(palette: Palette, size: impl Fn() -> [f32; 2] + 'static) -> CanvasView {
    canvas(move || {
        let [width, height] = size();
        let (base, tile) = if palette.dark {
            (0x1a2221, 0x28302f)
        } else {
            (0xeef2f1, 0xdee6e5)
        };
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

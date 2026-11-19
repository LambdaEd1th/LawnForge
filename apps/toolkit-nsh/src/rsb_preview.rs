use nsh_core::{Checked, prelude::*};
use rsb_tool::preview::PreviewAsset;

use crate::{
    rsb_context,
    rsb_page::icon_action,
    rsb_preview_geometry::{MAX_ZOOM, MIN_ZOOM, Viewport},
    rsb_workspace::{RsbPreview, RsbTab},
    ui::{Palette, button, card, label},
};

const CLOSE: &str = "M6 6l12 12M18 6 6 18";
const COPY: &str = "M8 8h12v12H8zM16 8V4H4v12h4";
const EXPORT: &str = "M12 3v12m-4-4 4 4 4-4M4 16v5h16v-5";
const ZOOM_STEP: f32 = 1.25;

pub(super) fn overlay(tab: RsbTab, palette: Palette, narrow: Memo<bool>) -> impl IntoElement {
    when(
        move || tab.preview.with(Option::is_some),
        move || viewer(tab, palette, narrow),
    )
}

fn viewer(tab: RsbTab, palette: Palette, narrow: Memo<bool>) -> Modal {
    nsh_core::element::modal()
        .animation(ModalAnimation::None)
        .on_cancel(move || tab.close_preview())
        .close_on_escape(true)
        .close_on_backdrop_press(true)
        .bg(rgba(0x0c1413ad))
        .items_center()
        .justify_center()
        .p(move || px(if narrow.get() { 10.0 } else { 24.0 }))
        .label("图片预览")
        .child(
            card(palette, 25.0)
                .rounded(move || px(if narrow.get() { 20.0 } else { 25.0 }))
                .test_id("rsb-preview-dialog")
                .w_full()
                .h_full()
                .max_w(px(960.0))
                .max_h(px(720.0))
                .overflow_hidden()
                .shadow_lg()
                .child(header(tab, palette, narrow))
                .child(stage(tab, palette, narrow))
                .child(footer(tab, palette, narrow)),
        )
}

fn header(tab: RsbTab, palette: Palette, narrow: Memo<bool>) -> View {
    view()
        .bg(rgb(palette.surface))
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(px(10.0))
        .px(move || px(if narrow.get() { 10.0 } else { 14.0 }))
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
                        None if matches!(state, RsbPreview::Failed { .. }) => {
                            (state.name(), "预览未能生成".into())
                        }
                        None => (state.name(), "正在准备图片预览".into()),
                    };
                    Some(
                        view()
                            .gap(px(3.0))
                            .child(
                                label(name.to_owned(), 12.0, 700, palette.ink).number_of_lines(1),
                            )
                            .child(label(metadata, 8.0, 570, palette.faint).number_of_lines(1)),
                    )
                })),
        )
        .child(
            icon_action(palette, "关闭预览", CLOSE, move || tab.close_preview())
                .w(px(32.0))
                .h(px(32.0))
                .rounded(px(11.0))
                .bg(rgb(palette.control))
                .border_1()
                .border_color(rgb(palette.border)),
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
            let (uri, name) = tab.preview.with(|preview| {
                let image = preview.as_ref()?.image()?;
                Some((image.asset.url(), image.name.clone()))
            })?;
            Some(
                image(uri.to_string())
                    .test_id("rsb-image-preview")
                    .label(name)
                    .absolute()
                    .left(move || px(frame.get().origin[0]))
                    .top(move || px(frame.get().origin[1]))
                    .w(move || px(frame.get().size[0]))
                    .h(move || px(frame.get().size[1]))
                    .object_fit(ResizeMode::Contain)
                    .pointer_events(PointerEvents::None),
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
            rsb_context::image_menu(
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
                    card(palette, 16.0)
                        .test_id("rsb-preview-loading")
                        .absolute()
                        .right(px(14.0))
                        .top(px(14.0))
                        .p(px(8.0))
                        .pointer_events(PointerEvents::None)
                        .child(label("正在加载高分辨率预览", 9.0, 640, palette.muted)),
                ),
                RsbPreview::Loading {
                    thumbnail: None, ..
                } => Some(
                    stage_message(palette, "正在准备图片预览", "可以随时关闭".into())
                        .test_id("rsb-preview-loading"),
                ),
                RsbPreview::Failed { message, .. } => Some(
                    stage_message(palette, "无法预览图片", message)
                        .test_id("rsb-preview-error")
                        .role(AccessibilityRole::Alert),
                ),
            }
        }))
        .child(when(available, move || controls(tab, palette, narrow)))
}

fn stage_message(palette: Palette, title: &'static str, detail: String) -> View {
    view()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .p(px(18.0))
        .gap(px(6.0))
        .pointer_events(PointerEvents::None)
        .child(label(title, 14.0, 690, palette.ink))
        .child(label(detail, 11.0, 560, palette.muted))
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
                .bg(rgba((palette.card << 8) | 0xf2))
                .backdrop_blur(px(20.0))
                .backdrop_saturate(1.75)
                .shadow_md()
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
                        format!("{:.0}%", viewport.get().zoom() * 100.0),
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
                .child(view().w(px(1.0)).h(px(20.0)).bg(rgb(palette.border)))
                .child(
                    icon_action(palette, "复制纹理到剪贴板", COPY, move || {
                        tab.copy_current_preview()
                    })
                    .w(px(32.0))
                    .h(px(30.0))
                    .disabled(move || tab.busy()),
                )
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
        .h(px(36.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .px(px(14.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.surface))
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
    rsb_context::preview(tab, palette, asset, poster)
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

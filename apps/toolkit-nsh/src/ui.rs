use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::prelude::*;

pub(crate) mod appearance_motion;
pub(crate) mod controls;
pub(crate) mod dialog;
pub(crate) mod document_tabs;
pub(crate) mod editor;
pub(crate) mod form;
pub(crate) mod list;
pub(crate) mod select;
pub(crate) mod tree;
pub(crate) mod workspace;

/// Semantic colors matched to the legacy toolkit palette on each platform.
#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub dark: bool,
    pub background: u32,
    pub card: u32,
    pub surface: u32,
    pub control: u32,
    pub control_hover: u32,
    pub ink: u32,
    pub muted: u32,
    pub faint: u32,
    pub border: u32,
    pub accent: u32,
    pub accent_text: u32,
    pub accent_soft: u32,
    pub warning: u32,
    pub error: u32,
}

impl Palette {
    pub(crate) fn current() -> Self {
        if dark() {
            Self {
                dark: true,
                background: 0x121314,
                card: 0x151618,
                surface: 0x1a1b1d,
                control: 0x1f2023,
                control_hover: 0x27292b,
                ink: 0xeceef0,
                muted: 0xa5a8ad,
                faint: 0x8a8e94,
                border: 0x303235,
                accent: 0x33ccbb,
                accent_text: 0x6cf8e6,
                accent_soft: 0x204240,
                warning: 0xfbbf24,
                error: 0xff897d,
            }
        } else {
            Self {
                dark: false,
                background: 0xf4f5f6,
                card: 0xffffff,
                surface: 0xf8f9f9,
                control: 0xeff0f1,
                control_hover: 0xe9eaec,
                ink: 0x17181a,
                muted: 0x5a5e64,
                faint: 0x8a8e94,
                border: 0xdddfe2,
                accent: 0x33ccbb,
                accent_text: 0x007e72,
                accent_soft: 0xe2f8f5,
                warning: 0x7e5700,
                error: 0xba1a1a,
            }
        }
    }
}

pub(crate) fn label(value: impl Into<SharedString>, size: f32, weight: u16, color: u32) -> Text {
    text(value.into())
        .text_color(rgb(color))
        .text_size(px(size))
        .line_height(px(size * 1.35))
        .font_weight(FontWeight(weight))
        .min_w(px(0.0))
}

pub(crate) fn card(palette: Palette, radius: f32) -> View {
    view()
        .rounded(px(radius))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.card))
        .min_w(px(0.0))
}

pub(crate) fn island(palette: Palette) -> View {
    card(palette, 28.0)
        .bg(rgba((palette.card << 8) | 0xc2))
        .backdrop_blur(px(20.0))
        .backdrop_saturate(1.7)
        .shadow_sm()
}

pub(crate) fn button(label_text: impl Into<SharedString>, action: impl Fn() + 'static) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .cursor(Cursor::Pointer)
        .role(AccessibilityRole::Button)
        .label(label_text.into())
        .active(|s| s.opacity(0.75))
        .on_press(action)
}

pub(crate) fn icon(path: &str, color: u32, size: f32) -> Svg {
    icon_with_stroke(path, color, size, 1.8)
}

pub(crate) const CHEVRON_UP: &str = "m5 15 7-7 7 7";

pub(crate) fn icon_with_stroke(path: &str, color: u32, size: f32, stroke: f32) -> Svg {
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" fill="none" stroke="#{color:06x}" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round"/></svg>"##
    );
    svg(format!(
        "data:image/svg+xml;base64,{}",
        STANDARD.encode(markup)
    ))
    .w(px(size))
    .h(px(size))
    .flex_shrink_0()
}

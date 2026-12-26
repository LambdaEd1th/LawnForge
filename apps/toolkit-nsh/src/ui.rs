use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::{
    element::{LinkedSignal, linked_signal},
    prelude::*,
};

pub(crate) mod appearance_motion;
pub(crate) mod controls;
pub(crate) mod dialog;
pub(crate) mod document_tabs;
pub(crate) mod editor;
pub(crate) mod form;
pub(crate) mod list;
pub(crate) mod select;
pub(crate) mod tree;
pub(crate) mod typography;
pub(crate) mod workspace;
pub(crate) use typography::{PortalText, portal_kicker};

/// Keep an open surface painted through its exit. Only a real open-to-closed
/// transition can start an exit; mounting closed or changing the motion
/// preference must not bring a hidden surface back.
pub(crate) fn animated_presence(
    open: impl Fn() -> bool + 'static,
    animate_exit: impl Fn() -> bool + 'static,
) -> LinkedSignal<bool> {
    let last = stored(false);
    linked_signal(move || {
        let shown = open();
        let was_shown = last.replace(shown);
        shown || (was_shown && animate_exit() && !reduce_motion())
    })
}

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
    /// Legacy --tk-surface, distinct from the low-contrast container
    /// surface in light mode.
    pub(crate) fn tool_surface(self) -> u32 {
        if self.dark { self.surface } else { self.card }
    }

    pub(crate) fn strong_surface(self) -> u32 {
        if self.dark { self.control } else { self.card }
    }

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

/// sRGB mix, in the same units as the original theme's color-mix percentages.
pub(crate) fn mix(base: u32, accent: u32, percent: u32) -> u32 {
    let channel = |shift: u32| {
        let a = (base >> shift) & 255;
        let b = (accent >> shift) & 255;
        (a * (100 - percent) + b * percent + 50) / 100
    };
    channel(16) << 16 | channel(8) << 8 | channel(0)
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

/// The app bar and navigation rail stay mounted across appearance changes.
pub(crate) fn island() -> View {
    view()
        .min_w(px(0.0))
        .rounded(px(28.0))
        .border_1()
        .border_color(|| rgba(if dark() { 0xdddfe21f } else { 0xdddfe2e6 }))
        .bg(|| rgba((Palette::current().card << 8) | 0xc2))
        .backdrop_blur(px(20.0))
        .backdrop_saturate(1.7)
        .style_with(|s| s.shadow(workspace::document_shadow(dark())))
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

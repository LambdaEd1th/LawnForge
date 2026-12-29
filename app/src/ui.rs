use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::{
    element::{LinkedSignal, linked_signal},
    prelude::*,
};

pub(crate) mod appearance_motion;
pub(crate) mod commands;
pub(crate) mod controls;
pub(crate) mod dialog;
pub(crate) mod document_tabs;
pub(crate) mod editor;
pub(crate) mod expressive;
pub(crate) mod file_menu;
pub(crate) mod form;
pub(crate) mod icons;
pub(crate) mod launch;
pub(crate) mod list;
pub(crate) mod output;
pub(crate) mod panels;
pub(crate) mod portal;
pub(crate) mod sections;
pub(crate) mod select;
pub(crate) mod studio;
pub(crate) mod theme;
pub(crate) mod tree;
pub(crate) mod workspace;

pub(crate) const TOUCH_TARGET: f32 = 48.0;

/// Keep mouse layouts compact. NSH reports phones and tablets independently
/// of the window width, so a narrow desktop window stays compact too.
pub(crate) fn target_size(desktop: f32) -> f32 {
    if is_desktop() {
        desktop
    } else {
        desktop.max(TOUCH_TARGET)
    }
}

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

/// Shared color roles for NSH on native and Web.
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
    pub on_soft: u32,
    pub warning: u32,
    pub error: u32,
}

/// Mix two sRGB colors by an integer percentage.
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

/// Give hints their own opaque surface. The overlay does not inherit the
/// trigger's colors, and the app bar stays mounted through theme changes.
pub(crate) fn tooltip(caption: impl IntoReactive<SharedString>) -> nsh_base::TooltipElement {
    nsh_base::tooltip()
        .offset(px(8.0))
        .margin(px(8.0))
        .child(tooltip_bubble(text(caption)))
}

pub(crate) fn tooltip_bubble(caption: Text) -> View {
    view()
        .test_id("lawnforge-tooltip")
        .max_w(|| px((window().width.0 - 16.0).clamp(0.0, 360.0)))
        .rounded(px(10.0))
        .px(px(11.0))
        .py(px(7.0))
        .bg(|| rgb(Palette::current().ink))
        .shadow_sm()
        .child(
            caption
                .min_w(px(0.0))
                .text_size(px(13.0))
                .font_weight(FontWeight(550))
                .line_height(px(18.0))
                .text_color(|| rgb(Palette::current().background)),
        )
}

pub(crate) fn card(palette: Palette, radius: f32) -> View {
    view()
        .rounded(px(radius))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.tool_surface()))
        .min_w(px(0.0))
}

/// Reserve translucency for the floating app bar and navigation rail.
/// Forms and panels use solid tones.
/// The shell stays mounted across appearance changes.
pub(crate) fn floating_surface() -> View {
    view()
        .min_w(px(0.0))
        .rounded(px(28.0))
        .border_1()
        .border_color(|| rgba(if dark() { 0xffffff12 } else { 0xffffffb3 }))
        .bg(|| rgba((Palette::current().tool_surface() << 8) | 0xe8))
        .backdrop_blur(px(20.0))
        .backdrop_saturate(1.35)
        .style_with(|s| s.shadow(workspace::document_shadow(dark())))
}

pub(crate) fn checked(value: bool) -> nsh_core::Checked {
    if value {
        nsh_core::Checked::True
    } else {
        nsh_core::Checked::False
    }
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
        .focus_visible(|s| {
            s.outline(px(2.0))
                .outline_color(|| rgb(Palette::current().accent_text))
                .outline_offset(px(-2.0))
        })
        .active(|s| s.opacity(0.84))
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

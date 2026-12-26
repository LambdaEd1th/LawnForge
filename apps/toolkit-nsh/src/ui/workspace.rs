//! Shared visual primitives for document workspaces.

use nsh_core::prelude::*;

use crate::{
    file_io::{FileIo, Tone},
    tool_drawer::ToolDrawer,
    ui::{Palette, button, card, icon, label},
};

mod drop_indicator;
pub(crate) use drop_indicator::drop_indicator;

pub const FILE: &str = "M6 3h8l4 4v14H6V3Zm8 0v5h4";
pub const FOLDER: &str = "M3 7V5h7l2 2h9v12H3V7Z";
pub const OPEN_FOLDER: &str = "M3 7h6l2 2h10v10H3zM3 7V5h7l2 2";
pub const ARCHIVE: &str = "M4 7h16v13H4V7Zm-1-3h18v3H3V4Zm6 7h6";
pub const DOWNLOAD: &str = "M12 3v12m0 0 5-5m-5 5-5-5M4 19h16";
pub const SETTINGS: &str = "M4 7h16M4 17h16M8 4v6m8 4v6";
pub const CODE: &str = "M9 6L3 12L9 18M15 6L21 12L15 18M14 4L10 20";
pub const SHIELD: &str = "M12 3 5 6v6c0 5 7 9 7 9s7-4 7-9V6l-7-3Zm-3 9 2 2 4-4";

/// The legacy tool card's edge, contact shadow and ambient shadow.
pub(crate) fn document_shadow(dark: bool) -> [BoxShadow; 3] {
    let shadow = |offset_y, blur, spread, tint| BoxShadow {
        offset_y: px(offset_y),
        blur: px(blur),
        spread: px(spread),
        color: rgba(tint).into(),
        ..Default::default()
    };
    let (edge, contact, ambient) = if dark {
        (0xffffff14, 0x0000004d, 0x00000066)
    } else {
        (0x141a260f, 0x141a260f, 0x141a2629)
    };
    [
        shadow(0.0, 0.0, 1.0, edge),
        shadow(1.0, 2.0, 0.0, contact),
        shadow(4.0, 12.0, -4.0, ambient),
    ]
}

pub fn frame(width: f32, inset: f32) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .pl(px(if width < 720.0 { 8.0 } else { inset }))
        .pr(px(if width < 720.0 { 8.0 } else { 12.0 }))
        .py(px(10.0))
        .gap(px(9.0))
}

/// The legacy workspaces that don't reserve a track for a tool drawer.
pub(crate) fn drawerless_frame() -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(10.0))
        .p(px(12.0))
}

/// A tool drawer starts at the screen/sidebar edge. Only on a desktop does
/// that edge extend left of the common content viewport.
pub(crate) fn drawer_margin(viewport: f32) -> f32 {
    if viewport > 1200.0 { -12.0 } else { 0.0 }
}

pub fn drawer_frame(width: f32, inset: f32, drawer: ToolDrawer) -> View {
    let resting = if width < 720.0 { 8.0 } else { inset };
    let origin = drawer_margin(untracked(window).width.0);
    frame(width, inset)
        .element_ref(&drawer.content_ref())
        .pl(move || drawer.content_padding(width, resting, origin))
}

/// Document tools whose card runs to within two points of the edge on
/// the compact host, with room for the drawer track on desktop.
pub(crate) fn document_frame(width: f32, viewport: f32, drawer: ToolDrawer) -> View {
    let edge = viewport <= 1200.0;
    let inset = if edge { 2.0 } else { 10.0 };
    let origin = drawer_margin(viewport);
    frame(width, inset)
        .element_ref(&drawer.content_ref())
        .pt(px(if edge { 0.0 } else { 4.0 }))
        .pb(px(inset))
        .pr(px(inset))
        .pl(move || drawer.content_padding(width, inset, origin))
        .gap(px(10.0))
}

pub(crate) fn document_card(
    palette: Palette,
    io: FileIo,
    prompt: impl Fn() -> &'static str + 'static,
) -> View {
    workspace_card_with_hint(palette, io, prompt).rounded(px(18.0))
}

pub fn workspace_card(palette: Palette, io: FileIo, prompt: &'static str) -> View {
    workspace_card_with_hint(palette, io, move || prompt)
}

fn workspace_card_with_hint(
    palette: Palette,
    io: FileIo,
    prompt: impl Fn() -> &'static str + 'static,
) -> View {
    card(palette, 23.0)
        .flex_1()
        .min_h(px(0.0))
        .overflow_hidden()
        .child(when(
            move || io.drag_over.get(),
            move || drop_indicator(palette, prompt()),
        ))
}

/// Center launch screens while there is room. On short windows let the
/// illustration and actions scroll together, with no clipped first row.
pub fn centered_landing(content: View) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .justify_center()
        .items_center()
        .child(
            scroll()
                .w_full()
                .max_h(percentage(1.0))
                .child(content.w_full().items_center()),
        )
}

/// The larger empty-workspace controls use a 17px glyph, independent of
/// the compact commands in a toolbar. Each workspace supplies its own fill.
pub fn landing_action(
    title: &'static str,
    glyph: Option<&'static str>,
    ink: u32,
    font: (f32, u16),
    press: impl Fn() + 'static,
) -> View {
    button(title, press)
        .focusable(true)
        .flex_shrink_0()
        .h(px(38.0))
        .px(px(14.0))
        .gap(px(7.0))
        .rounded(px(13.0))
        .border_1()
        .border_color(rgba(0))
        .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
        .child(glyph.map(|path| icon(path, ink, 17.0)))
        .child(label(title, font.0, font.1, ink).number_of_lines(1))
}

pub(crate) const STAGE_FOLDER: &str = "m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2";

/// PAM's passive illustration and RTON's open button share the same plate.
pub(crate) fn stage_folder(host: View, palette: Palette, size: f32) -> View {
    host.size(px(56.0))
        .mb(px(2.0))
        .flex_shrink_0()
        .rounded(px(20.0))
        .border_1()
        .items_center()
        .justify_center()
        .border_color(rgba(if palette.dark { 0x59d0c462 } else { 0xa6d9d5ed }))
        .bg(rgb(if palette.dark { 0x203c3b } else { 0xe4f7f4 }))
        .shadow([
            BoxShadow {
                offset_y: px(12.0),
                blur: px(28.0),
                color: rgb(palette.accent).alpha(0.15).into(),
                ..Default::default()
            },
            BoxShadow {
                offset_y: px(1.0),
                inset: true,
                color: rgb(0xffffff).alpha(0.42).into(),
                ..Default::default()
            },
        ])
        .child(super::icon_with_stroke(
            STAGE_FOLDER,
            palette.accent_text,
            size,
            2.0,
        ))
}

pub(crate) fn stage_formats(palette: Palette, format: &'static str) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .justify_center()
        .gap(px(5.0))
        .mt(px(2.0))
        .accessibility_elements_hidden(true)
        .children([format, "JSON", "YAML", "TOML"].map(|name| {
            card(palette, 8.0)
                .h(px(30.0))
                .px(px(12.0))
                .justify_center()
                .bg(rgb(palette.control))
                .child(label(name, 11.0, 600, palette.muted))
        }))
}

pub fn status(io: FileIo, palette: Palette) -> View {
    view().px(px(12.0)).flex_shrink_0().child(dynamic(move || {
        io.status.get().map(|(message, tone)| {
            let color = match tone {
                Tone::Normal => palette.muted,
                Tone::Warning => palette.warning,
                Tone::Error => palette.error,
            };
            label(message, 11.0, 580, color)
                .py(px(7.0))
                .number_of_lines(2)
                .role(if tone == Tone::Error {
                    AccessibilityRole::Alert
                } else {
                    AccessibilityRole::Summary
                })
        })
    }))
}

pub fn tab_row(palette: Palette, contents: impl FnOnce(View) -> View) -> View {
    super::document_tabs::strip(palette).child(
        super::document_tabs::scroll("打开的文件").child(contents(super::document_tabs::list())),
    )
}

/// Edited documents light the leading dot; pending conversions and
/// animations also show a gold marker after the filename.
pub enum TabChange {
    Edited,
    Pending,
}

pub fn file_tab(
    palette: Palette,
    viewport_width: f32,
    name: String,
    selected: bool,
    change: Option<TabChange>,
    activate: impl Fn() + 'static,
    close: impl Fn() + 'static,
) -> View {
    let close_name = format!("关闭 {name}");
    let name = SharedString::from(name);
    let dirty = change.is_some();
    let tab_label = super::document_tabs::tab_label(
        palette,
        move || name.clone(),
        move || selected,
        move || dirty,
        activate,
    )
    .focusable(true)
    .child(matches!(change, Some(TabChange::Pending)).then(super::document_tabs::pending_dot));
    super::document_tabs::tab(
        palette,
        super::document_tabs::width(viewport_width),
        move || selected,
        tab_label,
        super::document_tabs::close_button(palette, close_name, move || selected, close),
    )
}

pub fn add_tab(palette: Palette, select_file: impl Fn() + 'static) -> View {
    super::document_tabs::add_button(palette, "打开文件", select_file)
}

pub fn action(
    palette: Palette,
    title: &'static str,
    glyph: Option<&'static str>,
    strong: bool,
    action: impl Fn() + 'static,
) -> View {
    let ink = if strong {
        if palette.dark {
            palette.accent_text
        } else {
            0x00584e
        }
    } else {
        palette.ink
    };
    button(title, action)
        .h(px(34.0))
        .px(px(10.0))
        .gap(px(6.0))
        .focusable(true)
        .rounded(px(10.0))
        .border_1()
        .border_color(rgb(if strong {
            palette.accent
        } else {
            palette.border
        }))
        .bg(rgb(if strong {
            palette.accent_soft
        } else {
            palette.control
        }))
        .hover(|s| s.opacity(0.85))
        .disabled_style(|s| s.opacity(0.45))
        .child(glyph.map(|glyph| icon(glyph, ink, 14.0)))
        .child(label(title, 11.0, 650, ink).number_of_lines(1))
}

pub fn badge(palette: Palette, glyph: &'static str, size: f32) -> View {
    view()
        .h(px(size))
        .w(px(size))
        .flex_shrink_0()
        .rounded(px(size * 0.31))
        .items_center()
        .justify_center()
        .bg(rgb(palette.accent_soft))
        .child(icon(glyph, palette.accent_text, size * 0.46))
}

pub fn kicker(palette: Palette, title: &'static str) -> Text {
    label(title, 9.0, 760, palette.accent_text).letter_spacing(px(1.4))
}

/// File heading shared by the SMF and Crypt-Data document layouts.
pub(crate) fn converter_heading(
    palette: Palette,
    tool: &'static str,
    id: &'static str,
    name: String,
    summary: String,
) -> View {
    view()
        .min_w(px(0.0))
        .pt(px(7.0))
        .child(
            label(tool, 9.0, 800, palette.accent_text)
                .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                .line_height(px(11.0))
                .letter_spacing(px(1.44)),
        )
        .child(
            label(name, 17.0, 600, palette.ink)
                .test_id(id)
                .mt(px(5.0))
                .line_height(px(20.0))
                .truncate(),
        )
        .child(
            label(summary, 9.0, 400, palette.muted)
                .mt(px(2.0))
                .line_height(px(13.0))
                .truncate(),
        )
}

pub fn fact(palette: Palette, key: &'static str, value: String) -> View {
    view()
        .flex_row()
        .justify_between()
        .items_center()
        .gap(px(6.0))
        .py(px(5.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(label(key, 10.0, 520, palette.muted).flex_shrink_0())
        .child(
            label(value, 10.0, 560, palette.muted)
                .min_w(px(0.0))
                .text_right()
                .number_of_lines(1),
        )
}

pub fn units(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

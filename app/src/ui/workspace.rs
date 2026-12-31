//! Shared visual primitives for document workspaces.

use nsh_core::{LiveRegion, prelude::*};

use crate::{
    file_io::{FileIo, Tone},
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

/// The edge, contact shadow and ambient shadow of elevated panels.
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

pub(crate) fn busy_badge(p: Palette) -> View {
    card(p, 24.0)
        .min_h(px(44.0))
        .max_w(percentage(1.0))
        .px(px(16.0))
        .py(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .shadow(document_shadow(p.dark))
        .pointer_events(PointerEvents::None)
}

pub(crate) fn frame() -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(10.0))
        .p(px(12.0))
}

/// Keep the document's usable width in sync with the padding in this frame.
/// Panels can size their contents without waiting for a second layout pass.
pub(crate) fn document_frame(width: Memo<f32>, viewport: Memo<f32>) -> (View, Memo<f32>) {
    let edge = computed(move || viewport.get() <= 1200.0);
    let inset = move || if edge.get() { 2.0 } else { 10.0 };
    let available = computed(move || (width.get() - 2.0 * inset()).max(0.0));
    let frame = frame()
        .pt(move || px(if edge.get() { 0.0 } else { 4.0 }))
        .pb(move || px(inset()))
        .px(move || px(inset()));
    (frame, available)
}

pub(crate) fn document_card(
    palette: Palette,
    io: FileIo,
    prompt_key: impl Fn() -> &'static str + 'static,
) -> View {
    workspace_card_with_hint(palette, io, prompt_key).rounded(px(18.0))
}

pub fn workspace_card(palette: Palette, io: FileIo, prompt_key: &'static str) -> View {
    workspace_card_with_hint(palette, io, move || prompt_key)
}

fn workspace_card_with_hint(
    palette: Palette,
    io: FileIo,
    prompt_key: impl Fn() -> &'static str + 'static,
) -> View {
    card(palette, 24.0)
        .bg(rgb(palette.tool_surface()))
        .flex_1()
        .min_h(px(0.0))
        .overflow_hidden()
        .child(when(
            move || io.drag_over.get(),
            move || drop_indicator(palette, nsh_core::t!(prompt_key())),
        ))
}

pub(crate) fn formats<const N: usize>(palette: Palette, names: [&'static str; N]) -> View {
    view()
        .flex_row()
        .flex_wrap()
        .justify_center()
        .gap(px(6.0))
        .mt(px(2.0))
        .accessibility_elements_hidden(true)
        .children(names.map(|name| {
            view()
                .rounded(px(9.0))
                .h(px(29.0))
                .px(px(11.0))
                .justify_center()
                .bg(rgb(palette.control))
                .child(label(name, 12.0, 550, palette.muted))
        }))
}

/// Use a second cue besides color when a file operation reports a problem.
pub(crate) fn notice_mark(ink: u32, tone: Tone, busy: bool) -> Svg {
    let glyph = match tone {
        Tone::Normal if busy => "M5 3h14M5 21h14M7 3v4l5 5-5 5v4M17 3v4l-5 5 5 5v4",
        Tone::Normal => "M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20Zm0 9v6m0-10v.3",
        Tone::Warning => "M12 3 2 21h20L12 3M12 9v5M12 17h.01",
        Tone::Error => "M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20ZM9 9l6 6m0-6-6 6",
    };
    icon(glyph, ink, 18.0).flex_shrink_0()
}

/// Reserve space below the board. A persistent notice over the bottom edge
/// would cover pagination, add buttons and the last editable field.
pub(crate) fn board_status(io: FileIo, p: Palette, id: &'static str) -> impl IntoElement {
    board_status_or(io, p, id, || None)
}

/// A document summary can occupy the same space as a transient notice,
/// keeping the editor and its scroll positions stable as the notice clears.
pub(crate) fn board_status_or(
    io: FileIo,
    p: Palette,
    id: &'static str,
    fallback: impl Fn() -> Option<String> + 'static,
) -> impl IntoElement {
    dynamic(move || {
        let status = io.status.get();
        let idle = status.is_none();
        status
            .or_else(|| fallback().map(|text| (text, Tone::Normal)))
            .map(|(message, tone)| {
                let (color, role) = match tone {
                    Tone::Normal => (p.accent_text, AccessibilityRole::Summary),
                    Tone::Warning => (p.warning, AccessibilityRole::Summary),
                    Tone::Error => (p.error, AccessibilityRole::Alert),
                };
                view()
                    .test_id(&format!("{id}-card"))
                    .tooltip(crate::ui::tooltip(message.clone()))
                    .flex_shrink_0()
                    .flex_row()
                    .items_center()
                    .mx(px(10.0))
                    .mb(px(10.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .gap(px(9.0))
                    .min_h(px(34.0))
                    .rounded(px(14.0))
                    .bg(rgb(crate::ui::mix(p.tool_surface(), color, 7)))
                    .child(notice_mark(color, tone, io.busy.get()))
                    .child(
                        label(message, 12.0, 550, color)
                            .test_id(id)
                            .role(role)
                            .when(!idle, |s| {
                                s.accessibility_live_region(|| LiveRegion::Polite)
                            })
                            .flex_1()
                            .line_height(px(17.0))
                            .number_of_lines(3),
                    )
            })
    })
}

pub fn tab_row(
    palette: Palette,
    layout: super::document_tabs::Layout,
    tabs: impl IntoElement,
    actions: impl IntoElement,
) -> View {
    use super::document_tabs;
    document_tabs::strip(palette).child(document_tabs::with_actions(
        layout,
        document_tabs::scroll(nsh_core::t!("desk-documents")),
        document_tabs::list().child(tabs),
        actions,
    ))
}

/// Edited documents light the leading dot; pending conversions and
/// animations also show a gold marker after the filename.
pub enum TabChange {
    Edited,
    Pending,
}

pub fn file_tab(
    palette: Palette,
    layout: super::document_tabs::Layout,
    name: String,
    selected: bool,
    change: Option<TabChange>,
    activate: impl Fn() + 'static,
    close: impl Fn() + 'static,
) -> View {
    let close_name = nsh_core::t!("common.close", name = name);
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
        layout,
        move || selected,
        tab_label,
        super::document_tabs::close_button(palette, close_name, move || selected, close),
    )
}

pub fn add_tab(palette: Palette, select_file: impl Fn() + 'static) -> View {
    super::document_tabs::add_button(palette, nsh_core::t!("desk-open"), select_file)
}

pub fn action(
    palette: Palette,
    title: impl Into<SharedString>,
    glyph: Option<&'static str>,
    strong: bool,
    action: impl Fn() + 'static,
) -> View {
    let ink = if strong { palette.on_soft } else { palette.ink };
    let title = title.into();
    button(title.clone(), action)
        .h(px(34.0))
        .px(px(10.0))
        .gap(px(6.0))
        .focusable(true)
        .rounded_full()
        .bg(rgb(if strong {
            palette.accent_soft
        } else {
            palette.control
        }))
        .hover(|s| s.opacity(0.85))
        .disabled_style(|s| s.opacity(0.45))
        .child(glyph.map(|glyph| icon(glyph, ink, 16.0)))
        .child(label(title, 12.0, 600, ink).number_of_lines(1))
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

pub fn fact(palette: Palette, key: impl Into<SharedString>, value: String) -> View {
    view()
        .flex_row()
        .justify_between()
        .items_center()
        .gap(px(6.0))
        .py(px(5.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(label(key, 11.0, 520, palette.muted).flex_shrink_0())
        .child(
            label(value, 12.0, 560, palette.ink)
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

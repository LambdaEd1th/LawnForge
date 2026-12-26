use super::{
    ADJUST, EditorTab, FOLDER, Locale, MINUS, PLUS, Palette, PamWorkspace, X, button, export, icon,
    label, pam_animation_selects, pam_special_layer_controls, resources, tr,
};
use crate::workspaces::pam::workspace::ResourceSheet;
use nsh_core::prelude::*;

pub(super) fn content(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    size: Signal<[f32; 2]>,
    width: f32,
) -> View {
    let zh = locale == Locale::ZhCn;
    let disabled = move || state.busy.get();
    let title = move || {
        state.active.get().map_or_else(
            || tr(locale, "no_animation"),
            |tab| tab.model.with(EditorTab::display_name),
        )
    };
    view()
        .gap(px(8.0))
        .test_id("pam-drawer-actions")
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .items_center()
                .child(resources::trigger(
                    state,
                    palette,
                    locale,
                    ResourceSheet::Images,
                ))
                .child(
                    action(palette, tr(locale, "load"), FOLDER, true, move || {
                        state.open(true)
                    })
                    .test_id("pam-load-folder")
                    .disabled(disabled),
                )
                .child(
                    action(palette, tr(locale, "clear"), X, false, move || {
                        state.request_clear()
                    })
                    .test_id("pam-clear-tabs")
                    .element_ref(&state.clear_trigger)
                    .disabled(move || state.busy.get() || state.tabs.with(Vec::is_empty)),
                )
                .child((width > 920.0).then(|| {
                    view()
                        .test_id("pam-drawer-document")
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .h(px(34.0))
                        .max_w(px(230.0))
                        .px(px(11.0))
                        .rounded_full()
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.accent_soft))
                        .child(
                            view()
                                .w(px(7.0))
                                .h(px(7.0))
                                .rounded_full()
                                .bg(rgb(palette.accent))
                                .flex_shrink_0(),
                        )
                        .child(dynamic(move || {
                            label(title(), 11.0, 700, palette.accent_text).truncate()
                        }))
                }))
                .child(resources::trigger(
                    state,
                    palette,
                    locale,
                    ResourceSheet::Sprites,
                )),
        )
        .child(group(
            palette,
            "pam-drawer-selectors",
            pam_animation_selects(state, palette, locale),
        ))
        .child(when(
            move || state.active.get().is_some(),
            move || {
                group(
                    palette,
                    "pam-drawer-layers",
                    pam_special_layer_controls(state, palette, locale),
                )
            },
        ))
        .child(group(
            palette,
            "pam-drawer-view",
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .child(
                    group_action(palette, tr(locale, "reset_view"), ADJUST, move || {
                        state.reset_view()
                    })
                    .test_id("pam-reset-view"),
                )
                .children(
                    [
                        (false, MINUS, if zh { "缩小" } else { "Zoom out" }),
                        (true, PLUS, if zh { "放大" } else { "Zoom in" }),
                    ]
                    .map(|(zoom_in, glyph, title)| {
                        button(title, move || {
                            let frame = size.get();
                            state.zoom(
                                frame,
                                frame.map(|n| n / 2.0),
                                if zoom_in { 1.25 } else { 0.8 },
                            )
                        })
                        .test_id(if zoom_in {
                            "pam-zoom-in"
                        } else {
                            "pam-zoom-out"
                        })
                        .focusable(true)
                        .w(px(36.0))
                        .h(px(36.0))
                        .rounded_full()
                        .hover(move |s| s.bg(rgb(palette.accent_soft)))
                        .child(icon(glyph, palette.ink, 16.0))
                    }),
                ),
        ))
        .child(export::controls(state, palette, locale))
        // NSH also accepts a loose set of files. Keep that picker without
        // replacing the legacy one-click directory import in the top row.
        .child(
            view().flex_row().child(
                action(
                    palette,
                    if zh { "加载文件" } else { "Load files" },
                    FOLDER,
                    false,
                    move || state.open(false),
                )
                .disabled(disabled)
                .test_id("pam-load-files"),
            ),
        )
}

pub(super) fn group(palette: Palette, id: &'static str, body: View) -> View {
    view()
        .test_id(id)
        .min_w(px(0.0))
        .flex_shrink_0()
        .p(px(10.0))
        .border_1()
        .rounded(px(17.0))
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control).alpha(0.78))
        .child(body)
}

pub(super) fn field(palette: Palette, title: String, control: impl IntoElement) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .max_w(percentage(1.0))
        .child(
            label(title, 11.0, 700, palette.muted)
                .flex_shrink_0()
                .number_of_lines(1),
        )
        .child(view().min_w(px(45.0)).flex_shrink(1.0).child(control))
}

pub(super) fn action(
    palette: Palette,
    caption: impl Into<SharedString>,
    glyph: &str,
    primary: bool,
    press: impl Fn() + 'static,
) -> View {
    let ink = if primary { 0xffffff } else { palette.ink };
    let caption = caption.into();
    action_frame(palette, caption.clone(), primary, press)
        .child(icon(glyph, ink, 16.0))
        .child(
            label(caption, 11.0, 650, ink)
                .line_height(px(11.0))
                .number_of_lines(1),
        )
}

pub(super) fn action_frame(
    palette: Palette,
    caption: SharedString,
    primary: bool,
    press: impl Fn() + 'static,
) -> View {
    let edge = if palette.dark {
        rgb(0x646669).alpha(0.314)
    } else {
        rgb(palette.border).alpha(0.924)
    };
    button(caption, press)
        .focusable(true)
        .flex_shrink_0()
        .h(px(36.0))
        .min_w(px(36.0))
        .px(px(10.0))
        .gap(px(6.0))
        .border_1()
        .rounded_full()
        .border_color(if primary {
            rgb(0x52d4c5).alpha(1.0)
        } else {
            edge
        })
        .bg(rgb(if primary { 0x50d3c5 } else { palette.control }))
        .shadow(action_shadow(palette, primary, false))
        .hover(move |s| {
            s.bg(rgb(if primary {
                palette.accent
            } else {
                palette.control_hover
            }))
            .border_color(rgb(palette.accent).alpha(if primary { 1.0 } else { 0.45 }))
            .shadow(action_shadow(palette, primary, true))
        })
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(palette.accent))
        })
        .disabled_style(|s| s.opacity(0.42).cursor(Cursor::Default))
}

pub(super) fn group_action(
    palette: Palette,
    caption: impl Into<SharedString>,
    glyph: &str,
    press: impl Fn() + 'static,
) -> View {
    action(palette, caption, glyph, false, press)
        .px(px(12.0))
        .gap(px(7.0))
}

fn action_shadow(palette: Palette, primary: bool, hovered: bool) -> Vec<BoxShadow> {
    if primary {
        return vec![BoxShadow {
            offset_y: px(if hovered { 12.0 } else { 8.0 }),
            blur: px(if hovered { 30.0 } else { 24.0 }),
            color: rgb(palette.accent)
                .alpha(if hovered { 0.38 } else { 0.28 })
                .into(),
            ..Default::default()
        }];
    }
    if hovered {
        return vec![
            BoxShadow {
                offset_y: px(8.0),
                blur: px(24.0),
                color: rgb(palette.accent).alpha(0.09).into(),
                ..Default::default()
            },
            BoxShadow {
                offset_y: px(1.0),
                inset: true,
                color: rgb(0xffffff).alpha(0.46).into(),
                ..Default::default()
            },
        ];
    }
    let edge = if palette.dark {
        rgb(0xffffff).alpha(0.08)
    } else {
        rgb(0x141a26).alpha(0.06)
    };
    let contact = if palette.dark {
        rgb(0).alpha(0.30)
    } else {
        rgb(0x141a26).alpha(0.06)
    };
    vec![
        BoxShadow {
            spread: px(1.0),
            color: edge.into(),
            ..Default::default()
        },
        BoxShadow {
            offset_y: px(1.0),
            blur: px(2.0),
            color: contact.into(),
            ..Default::default()
        },
    ]
}

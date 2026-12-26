use nsh_base::{MenuEvent, menu, menu_item};
use nsh_core::prelude::*;

use super::{COMPOSITE, MANIFEST_GROUP, ManifestFormat, Palette, Workspace, button, label};
use crate::ui::icon_with_stroke;

const OPEN: &str = "M3 7h5l2 2h11v10H3V7Zm0 0V5h6l2 2";
const NEW: &str = "M14 2H6a2 2 0 0 0-2 2v16h16V8l-6-6Zm0 0v6h6M12 12v6m-3-3h6";
const VALIDATE: &str = "m5 12 4 4L19 6";
const SAVE: &str = "M12 3v12m0 0 5-5m-5 5-5-5M4 20h16";
const MANIFEST: &str = "M14 2H6a2 2 0 0 0-2 2v16h16V8l-6-6Zm0 0v6h6M8 13h8M8 17h6";
const CODE: &str = "m8 9-3 3 3 3m8-6 3 3-3 3m-2-9-4 18";

pub(super) fn toolbar(state: Workspace, palette: Palette) -> View {
    let inactive = move || state.io.busy.get() || state.active.get().is_none();
    view()
        .test_id("newton-drawer-actions")
        .gap(px(8.0))
        .child(
            drawer_row()
                .child(
                    action(
                        palette,
                        "打开清单",
                        "打开 NEWTON / JSON / YAML / TOML",
                        OPEN,
                        153.0,
                        true,
                        move || state.choose(),
                    )
                    .test_id("newton-drawer-open")
                    .disabled(move || state.io.busy.get()),
                )
                .child(
                    action(
                        palette,
                        "新建清单",
                        "新建清单",
                        NEW,
                        89.0,
                        false,
                        move || state.blank(),
                    )
                    .test_id("newton-drawer-new")
                    .disabled(move || state.io.busy.get()),
                ),
        )
        .child(
            view()
                .test_id("newton-drawer-divider")
                .h(px(1.0))
                .w_full()
                .bg(rgb(palette.border))
                .my(px(4.0)),
        )
        .child(
            drawer_row()
                .child(
                    action(
                        palette,
                        "添加复合资源组",
                        "添加复合资源组",
                        COMPOSITE,
                        122.0,
                        false,
                        move || {
                            if let Some(tab) = state.active.get_untracked() {
                                state.add_group(tab, true);
                            }
                        },
                    )
                    .test_id("newton-drawer-composite")
                    .disabled(inactive),
                )
                .child(
                    action(
                        palette,
                        "添加简单资源组",
                        "添加简单资源组",
                        MANIFEST_GROUP,
                        122.0,
                        false,
                        move || {
                            if let Some(tab) = state.active.get_untracked() {
                                state.add_group(tab, false);
                            }
                        },
                    )
                    .test_id("newton-drawer-simple")
                    .disabled(inactive),
                )
                .child(
                    action(
                        palette,
                        "重新校验",
                        "重新校验",
                        VALIDATE,
                        89.0,
                        false,
                        move || {
                            if let Some(tab) = state.active.get_untracked() {
                                state.validate(tab);
                            }
                        },
                    )
                    .test_id("newton-validate")
                    .disabled(inactive),
                )
                .child(export_menu(state, palette, inactive)),
        )
}

fn drawer_row() -> View {
    view().flex_row().flex_wrap().items_center().gap(px(8.0))
}

fn action(
    palette: Palette,
    title: &'static str,
    caption: &'static str,
    glyph: &'static str,
    width: f32,
    primary: bool,
    press: impl Fn() + 'static,
) -> View {
    let ink = if primary { 0x17181a } else { palette.muted };
    button(title, press)
        .group()
        .focusable(true)
        .w(px(width))
        .h(px(36.0))
        .gap(px(6.0))
        .flex_shrink_0()
        .rounded_full()
        .border_1()
        .border_color(rgba(0))
        .bg(if primary {
            rgb(palette.accent)
        } else {
            rgba(0)
        })
        .when(primary, |action| {
            action.shadow([BoxShadow {
                offset_y: px(8.0),
                blur: px(22.0),
                color: rgb(palette.accent).alpha(0.2).into(),
                ..Default::default()
            }])
        })
        .transition()
        .duration(150.0)
        .hover(move |style| {
            if primary {
                style.bg(rgb(palette.accent_text))
            } else {
                style
                    .bg(rgb(palette.accent_soft))
                    .border_color(rgb(if palette.dark { 0x315d5b } else { 0xaddad7 }))
            }
        })
        .focus_visible(move |style| {
            style
                .outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(palette.accent))
        })
        .disabled_style(|style| style.opacity(0.36))
        .active(|style| style.scale(0.965))
        .child(icon_with_stroke(glyph, ink, 17.0, 2.0))
        .child(
            label(caption, 11.0, 650, ink)
                .line_height(px(11.0))
                .max_w(px(108.0))
                .number_of_lines(1)
                .when(!primary, |caption| {
                    caption.group_hover(move |style| style.text_color(rgb(palette.accent_text)))
                }),
        )
}

fn export_menu(
    state: Workspace,
    palette: Palette,
    inactive: impl Fn() -> bool + Copy + 'static,
) -> impl IntoElement {
    menu()
        .flex_shrink_0()
        .w(px(89.0))
        .open(move || Some(state.export_menu.get()))
        .on_open_change(move |event: &MenuEvent| {
            if let MenuEvent::OpenChange(open, _) = *event {
                state.export_menu.set(open);
            }
        })
        .trigger(
            action(palette, "导出清单", "导出清单", SAVE, 89.0, true, || {})
                .disabled(inactive)
                .test_id("newton-export"),
        )
        // Keep the legacy bottom/end anchor, but don't clip the glyphs
        // against the window edge when the drawer is close to the left.
        .align(Align::End)
        .offset(px(10.0))
        .margin(px(12.0))
        .popup_style(move |style| {
            style
                .w(px(230.0))
                .p(px(7.0))
                .rounded(px(18.0))
                .border_1()
                .border_color(rgb(0xdddfe2).alpha(if palette.dark { 0.12 } else { 0.9 }))
                .bg(rgb(if palette.dark { 0x161d1f } else { 0xf7fdfc }))
                .shadow(export_shadow(palette.dark))
        })
        .child(
            view()
                .gap(px(4.0))
                .role(AccessibilityRole::Group)
                .label("导出格式")
                .test_id("newton-export-menu")
                .children(ManifestFormat::ALL.map(|format| export_item(state, palette, format))),
        )
}

fn export_shadow(dark: bool) -> [BoxShadow; 3] {
    let ink = rgb(if dark { 0 } else { 0x141a26 });
    [
        BoxShadow {
            spread: px(1.0),
            color: if dark {
                rgb(0xffffff).alpha(0.08)
            } else {
                ink.alpha(0.06)
            }
            .into(),
            ..Default::default()
        },
        BoxShadow {
            offset_y: px(4.0),
            blur: px(8.0),
            spread: px(-2.0),
            color: ink.alpha(if dark { 0.35 } else { 0.1 }).into(),
            ..Default::default()
        },
        BoxShadow {
            offset_y: px(16.0),
            blur: px(32.0),
            spread: px(-10.0),
            color: ink.alpha(if dark { 0.45 } else { 0.22 }).into(),
            ..Default::default()
        },
    ]
}

fn export_item(state: Workspace, palette: Palette, format: ManifestFormat) -> impl IntoElement {
    menu_item()
        .accessibility_label(format.label())
        .accessibility_description(format.description())
        .on_select(move || {
            if let Some(tab) = state.active.get_untracked() {
                state.export(tab, format);
            }
        })
        .flex_row()
        .items_center()
        .group()
        .cursor(Cursor::Pointer)
        .active(|style| style.opacity(0.75))
        .h(px(46.0))
        .px(px(9.0))
        .gap(px(10.0))
        .justify_start()
        .rounded_full()
        .hover(move |style| style.bg(rgb(palette.accent_soft)))
        .focus(move |style| style.bg(rgb(palette.accent_soft)))
        .child(
            view()
                .test_id("newton-export-format-mark")
                .w(px(30.0))
                .h(px(30.0))
                .flex_shrink_0()
                .rounded(px(10.0))
                .bg(rgb(palette.accent_soft))
                .items_center()
                .justify_center()
                .child(icon_with_stroke(
                    if format == ManifestFormat::Newton {
                        MANIFEST
                    } else {
                        CODE
                    },
                    palette.accent_text,
                    17.0,
                    2.0,
                )),
        )
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(
                    label(format.label(), 10.0, 820, palette.muted)
                        .line_height(px(10.0))
                        .group_hover(move |style| style.text_color(rgb(palette.ink))),
                )
                .child(
                    label(format.description(), 8.0, 650, palette.faint)
                        .line_height(px(8.0))
                        .number_of_lines(1),
                ),
        )
}

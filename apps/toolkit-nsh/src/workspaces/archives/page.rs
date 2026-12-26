use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

use nsh_base::{
    ContextMenuElement, ContextMenuEvents, SelectItem, SelectValue, ToggleElement, TreeEntry,
    TreeItem, context_menu, menu_item, menu_separator, toggle as nsh_toggle, tree,
};
use nsh_core::{LiveRegion, StyleKey, StyleValue, element::Style, keymap::Keystroke, prelude::*};
use pak_archive::PakEntryKind;
use pak_tool::model as pak;
use rsb_tool::view_model::BrowserSortKey;

use crate::{
    file_io::{Tone, with_drop},
    ui::workspace::{self as ui, ARCHIVE, CODE, DOWNLOAD, FILE, FOLDER, SETTINGS, SHIELD},
    ui::{
        Palette, button, card,
        form::{input_field, select_field},
        icon, label,
        list::live_rows,
        mix,
        tree::{FOCUS_CLASS, NODE_LIMIT, bounded_items},
    },
};

use super::{
    forms,
    model::{
        self, Data, Document, Kind, Row, Target, compression_label, leaf, parent, parse_compression,
    },
    workspace::{Dialog, Tab, Workspace},
};

const PANELS: &str = "M3 4h18v16H3V4Zm6 0v16m6-16v16";
const TREE: &str = "M4 4v16m0-12h5m-5 8h5m2-10h9v4h-9V6Zm0 8h9v4h-9v-4Z";
const TREE_RIGHT: &str = "m9 6 6 6-6 6";
const TREE_DOWN: &str = "m6 9 6 6 6-6";
const NEW: &str = "M12 5v14M5 12h14";
const REPLACE: &str = "M4 7h16l-4-4m4 14H4l4 4";
const PENCIL: &str = "m4 16 11-11 4 4L8 20H4v-4Zm9-9 4 4";
const DELETE: &str = "M4 6h16m-13 0 1 14h8l1-14m-8 0V3h6v3";
const LINK: &str =
    "M10 14l4-4m-6 6-2 2a3 3 0 0 1-4-4l5-5a3 3 0 0 1 4 0m2 6a3 3 0 0 0 4 0l5-5a3 3 0 0 0-4-4l-2 2";
const SEARCH: &str = "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0Zm-2 4 6 6";
const ARCHIVE_MONO: &str = "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
const INCOMPLETE: &str = "当前只加载了部分分卷；浏览可用，但读取相关文件时可能失败。";
const WARNING: &str = "M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0ZM12 9v4m0 4h.01";

pub(crate) fn page(state: Workspace, palette: Palette, width: f32) -> View {
    let drop_hint = move || match state.kind {
        Kind::Pak => "拖放一个或多个 PAK 以打开",
        Kind::Dzip if state.active.get().is_some() => "拖放 DZip 归档或要添加的文件",
        Kind::Dzip => "拖放 DZip 主文件及其分卷",
    };
    let viewport = untracked(window).width.0;
    let drawer_origin = ui::drawer_margin(viewport);
    let page = ui::document_frame(width, viewport, state.drawer)
        .capture_keys(KeyCapture::keys(
            ["ctrl+s", "cmd+s", "ctrl+o", "cmd+o"]
                .into_iter()
                .filter_map(|binding| Keystroke::parse_with(binding, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if (event.modifiers.cmd || event.modifiers.ctrl)
                && !event.modifiers.alt
                && state.dialog.get_untracked().is_none()
            {
                match event.key.as_str() {
                    "o" | "O" => state.choose(),
                    "s" | "S" => {
                        if let Some(tab) = state.active.get_untracked() {
                            state.save(tab);
                        }
                    }
                    _ => {}
                }
            }
        })
        .child(tabs(state, palette, width))
        .child(
            ui::document_card(palette, state.io, drop_hint)
                .test_id("archive-workspace-card")
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => document(state, tab, palette),
                    None => empty(state, palette, viewport),
                }))
                .child(archive_notice(state, palette))
                .child(when(
                    move || state.processing.get(),
                    move || archive_busy(state.kind, palette),
                )),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .left(px(drawer_origin))
                .pointer_events(PointerEvents::None)
                .child(
                    state
                        .drawer
                        .overlay(palette, width, move || drawer(state, palette)),
                ),
        )
        .child(dynamic(move || {
            state
                .dialog
                .get()
                .map(|dialog| forms::dialog(state, dialog, palette, untracked(window).width.0))
        }));
    with_drop(page, state.kind.test_id(), state.io, move |files| {
        state.drop_files(files)
    })
}

fn archive_notice(state: Workspace, palette: Palette) -> View {
    let pak = state.kind == Kind::Pak;
    let inset = if pak { 22.0 } else { 14.0 };
    view()
        .test_id("archive-status")
        .absolute()
        .left(px(inset))
        .right(px(inset))
        .bottom(px(if pak { 13.0 } else { 14.0 }))
        .z_index(if pak { 25 } else { 35 })
        .pointer_events(PointerEvents::None)
        .when(!pak, |notice| notice.items_end())
        .child(dynamic(move || {
            let status = state.io.status.get();
            let idle = status.is_none();
            status
                .or_else(|| {
                    state.active.get().is_none().then(|| {
                        let prompt = if pak {
                            "打开或拖入一个 PAK 归档"
                        } else {
                            "打开、拖入或新建一个 DZip 归档"
                        };
                        (prompt.to_owned(), Tone::Normal)
                    })
                })
                .map(|(message, tone)| {
                    let color = match tone {
                        Tone::Normal if idle || state.processing.get() => palette.muted,
                        Tone::Normal => palette.accent_text,
                        Tone::Warning => palette.warning,
                        Tone::Error => palette.error,
                    };
                    view()
                        .test_id(if idle {
                            "archive-idle-status"
                        } else {
                            "archive-status-message"
                        })
                        .justify_center()
                        .min_h(px(30.0))
                        .min_w(px(0.0))
                        .when(pak, |notice| notice.w_full().backdrop_blur(px(18.0)))
                        .when(!pak, |notice| {
                            let [edge, contact, _] = ui::document_shadow(palette.dark);
                            notice.max_w(px(520.0)).shadow([edge, contact])
                        })
                        .role(if tone == Tone::Error {
                            AccessibilityRole::Alert
                        } else {
                            AccessibilityRole::Summary
                        })
                        .accessibility_live_region(|| LiveRegion::Polite)
                        .child(label(message, 11.0, 400, color).number_of_lines(2))
                })
        }))
}

fn archive_busy(kind: Kind, palette: Palette) -> View {
    let pak = kind == Kind::Pak;
    let size = if pak { 7.0 } else { 18.0 };
    let accent = palette.accent;
    let indicator = view()
        .test_id("archive-busy-spinner")
        .size(px(size))
        .rounded_full()
        .border(px(2.0))
        .border_color(rgba((accent << 8) | 0x3d))
        .border_t_color(rgb(accent))
        .flex_shrink_0()
        .when(!reduce_motion(), |ring| {
            ring.animation(KeyframeAnimation::new(Keyframes::Spin).duration(700.0))
        });
    view()
        .test_id("archive-busy-presentation")
        .absolute()
        .z_index(if pak { 40 } else { 45 })
        .flex_row()
        .items_center()
        .justify_center()
        .role(AccessibilityRole::Summary)
        .accessibility_live_region(|| LiveRegion::Polite)
        .when(pak, |pill| {
            let [edge, contact, _] = ui::document_shadow(palette.dark);
            pill.right(px(20.0))
                .top(px(15.0))
                .py(px(7.0))
                .px(px(10.0))
                .gap(px(8.0))
                .rounded_full()
                .border_1()
                .border_color(rgba((accent << 8) | 0x52))
                .bg(rgb(palette.card))
                .shadow([edge, contact])
                .pointer_events(PointerEvents::None)
        })
        .when(!pak, |veil| {
            veil.inset_0()
                .gap(px(10.0))
                .bg(rgba((palette.background << 8) | 0xa8))
                .backdrop_blur(px(4.0))
                .on_press(|| {})
        })
        .child(indicator)
        .child(if pak {
            label("正在处理归档…", 9.0, 400, palette.accent_text)
                .line_height(px(archive_text_metrics().detail))
        } else {
            label("正在处理 DZip…", 11.0, 700, palette.ink)
        })
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    use crate::ui::document_tabs;
    let contents = |row: View| {
        row.child(each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let tab = tab.get_untracked();
                dynamic(move || {
                    tab.doc.with(|doc| {
                        ui::file_tab(
                            palette,
                            width,
                            doc.name.clone(),
                            state.active.get() == Some(tab),
                            doc.dirty.then_some(ui::TabChange::Edited),
                            move || state.activate(tab),
                            move || state.close_request(tab),
                        )
                        .test_id(if doc.dirty {
                            "archive-dirty-tab"
                        } else {
                            "archive-tab"
                        })
                    })
                })
            },
        ))
        .child(
            ui::add_tab(palette, move || state.choose())
                .test_id("archive-open-tab")
                .disabled(move || state.io.busy.get()),
        )
    };
    // The legacy CSS has a 34px list plus its 1px rail border.
    document_tabs::strip(palette).h(px(35.0)).child(
        document_tabs::scroll("打开的文件")
            .h(px(34.0))
            .child(contents(document_tabs::list())),
    )
}

fn drawer(state: Workspace, palette: Palette) -> View {
    let pak = state.kind == Kind::Pak;
    let (open, save, validate, properties) = if pak {
        ("打开 PAK", "另存为", "校验归档", "归档属性")
    } else {
        ("打开 DZip", "保存", "检查归档", "归档设置")
    };
    let glyph = move |pak_glyph, dzip_glyph| if pak { pak_glyph } else { dzip_glyph };
    // The shell already remounts the drawer layout on resize. These legacy
    // media queries use the window, not the post-sidebar workspace width.
    let viewport_width = untracked(window).width.0;
    let show_divider = !pak || viewport_width > 680.0;
    let show_format = viewport_width > if pak { 680.0 } else { 1100.0 };
    let busy = move || state.io.busy.get();
    let no_archive = move || state.active.get().is_none();
    let inactive = move || busy() || no_archive();
    view()
        .test_id("archive-drawer-actions")
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(drawer_toggle(
            palette,
            "目录",
            "显示或隐藏目录",
            glyph(
                "M7 4v16 M7 8h7 M7 15h7 M14 6v4 M14 13v4",
                "M6 3v12 M6 7h6 M6 13h6 M12 5h6v4h-6z M12 11h6v4h-6z M6 17h6v4H6z",
            ),
            state.tree,
            no_archive,
        ))
        .child(
            drawer_action(
                palette,
                open,
                glyph(
                    "M3 7h6l2 2h10v10H3z M3 7V5h6l2 2",
                    "M3 7h6l2 2h10l-2 10H5z M5 7V4h5l2 2h6v3",
                ),
                Some(state.kind),
                move || state.choose(),
            )
            .test_id("archive-drawer-open")
            .disabled(busy),
        )
        .child(
            drawer_action(
                palette,
                "返回上级",
                glyph("M6 15l6-6 6 6", "M12 19V5 M6 11l6-6 6 6"),
                None,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        tab.up(state.kind);
                    }
                },
            )
            .disabled(move || {
                busy()
                    || state
                        .active
                        .get()
                        .is_none_or(|tab| tab.directory.with(String::is_empty))
            }),
        )
        .child(
            drawer_action(
                palette,
                "提取",
                glyph(
                    "M12 3v12 M7 10l5 5 5-5 M4 20h16",
                    "M12 3v12 M7 10l5 5 5-5 M4 19h16",
                ),
                None,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.extract(tab, tab.selection.get_untracked());
                    }
                },
            )
            .disabled(inactive),
        )
        .child(show_divider.then(|| {
            // The separator consumes a full row with 4px above and below its rule.
            view()
                .test_id("archive-drawer-divider")
                .w_full()
                .h(px(9.0))
                .flex_shrink_0()
                .justify_center()
                .accessible(false)
                .child(view().w_full().h(px(1.0)).bg(rgb(palette.border)))
        }))
        .child(
            drawer_action(
                palette,
                "添加文件",
                glyph(
                    "M5 3h9l5 5v13H5z M14 3v5h5 M12 11v6 M9 14h6",
                    "M6 3h8l4 4v14H6z M14 3v5h5 M12 11v6 M9 14h6",
                ),
                None,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.import(tab);
                    }
                },
            )
            .disabled(inactive),
        )
        .child(pak.then(|| {
            drawer_action(
                palette,
                "新建文件夹",
                "M3 7h7l2 2h9v10H3z M12 11v6 M9 14h6",
                None,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.show(Dialog::Folder(tab));
                    }
                },
            )
            .disabled(inactive)
        }))
        .child(
            drawer_action(
                palette,
                save,
                glyph(
                    "M5 3h12l2 2v16H5z M8 3v6h8V3 M8 14h8v7",
                    "M5 3h12l3 3v15H4V3z M8 3v6h8V3 M8 14h8v7H8z",
                ),
                None,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.save(tab);
                    }
                },
            )
            .test_id("archive-drawer-save")
            .disabled(move || {
                busy()
                    || state
                        .active
                        .get()
                        .is_none_or(|tab| !tab.doc.with(Document::can_save))
            })
            .child(dynamic(move || {
                state
                    .active
                    .get()
                    .filter(|tab| tab.doc.with(|doc| doc.dirty))
                    .map(|_| {
                        crate::ui::document_tabs::unsaved_dot(palette)
                            .absolute()
                            .right(px(5.0))
                            .top(px(5.0))
                    })
            })),
        )
        .child(show_format.then(|| {
            dynamic(move || {
                state.active.get().map(|tab| {
                    view()
                        .test_id("archive-drawer-format")
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .px(px(12.0))
                        .h(px(28.0))
                        .max_w(px(if pak { 170.0 } else { 190.0 }))
                        .rounded_full()
                        .border_1()
                        .border_color(rgba((palette.accent << 8) | 0x42))
                        .bg(rgba((palette.accent_soft << 8) | 0xc2))
                        .child(
                            label(
                                tab.doc.with(Document::format),
                                10.0,
                                700,
                                palette.accent_text,
                            )
                            .font_family("monospace")
                            .letter_spacing(px(0.4))
                            .number_of_lines(1),
                        )
                })
            })
        }))
        .child((!pak).then(|| {
            drawer_action(palette, "新建归档", NEW, None, move || {
                state.blank();
                state.drawer.open.set(false);
            })
            .disabled(busy)
        }))
        .child(
            drawer_action(
                palette,
                validate,
                glyph(
                    "M12 3l8 4v5c0 5-3 8-8 10-5-2-8-5-8-10V7z M8 12l3 3 5-6",
                    "M5 12l4 4L19 6",
                ),
                None,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.validate(tab);
                    }
                },
            )
            .disabled(inactive),
        )
        .child(
            drawer_action(
                palette,
                properties,
                glyph(
                    "M4 5h16 M4 12h16 M4 19h16 M8 3v4 M16 10v4 M10 17v4",
                    "M4 7h10 M18 7h2 M4 17h2 M10 17h10 M14 4v6 M6 14v6",
                ),
                None,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.show(Dialog::Properties(tab));
                    }
                },
            )
            .disabled(inactive),
        )
        .child(drawer_toggle(
            palette,
            "属性",
            "显示或隐藏属性",
            glyph(
                "M4 4h16v16H4z M14 4v16 M7 8h4 M7 12h4",
                "M4 4h16v16H4z M14 4v16 M7 8h4 M7 12h4 M7 16h3",
            ),
            state.inspector,
            no_archive,
        ))
}

fn drawer_action(
    palette: Palette,
    title: &'static str,
    glyph: &'static str,
    primary: Option<Kind>,
    action: impl Fn() + 'static,
) -> View {
    let (fill, ink, border) = match primary {
        Some(Kind::Pak) => (palette.accent, 0x052d34, (palette.accent << 8) | 0xa3),
        Some(Kind::Dzip) => (palette.accent, 0x17181a, (palette.accent << 8) | 0xb3),
        None => (palette.control, palette.muted, (palette.border << 8) | 0xff),
    };
    button(title, action)
        .relative()
        .h(px(36.0))
        .min_w(px(36.0))
        .flex_shrink_0()
        .px(px(10.0))
        .gap(px(6.0))
        .rounded_full()
        .border_1()
        .border_color(rgba(border))
        .bg(rgb(fill))
        .when(primary == Some(Kind::Pak), |view| {
            view.bg_linear_to_br()
                .gradient_from(rgb(0x54d4c6))
                .gradient_to(rgb(palette.accent_text))
        })
        .focusable(true)
        .hover(move |style| {
            if primary.is_some() {
                style.opacity(0.9)
            } else {
                style
                    .bg(rgb(palette.control_hover))
                    .border_color(rgba((palette.accent << 8) | 0x7a))
            }
        })
        .disabled_style(|style| style.opacity(0.38))
        .child(icon(glyph, ink, 17.0))
        .child(label(title, 11.0, 650, ink).number_of_lines(1))
}

fn drawer_toggle(
    palette: Palette,
    title: &'static str,
    accessibility_label: &'static str,
    glyph: &'static str,
    value: Signal<bool>,
    disabled: impl Fn() -> bool + 'static,
) -> ToggleElement {
    let focus = element_ref();
    let ink = move || {
        if value.get() {
            palette.accent_text
        } else {
            palette.muted
        }
    };
    nsh_toggle()
        .element_ref(&focus)
        .pressed(value)
        .accessibility_label(accessibility_label)
        .on_change(move |pressed: &bool| {
            value.set(*pressed);
            focus.focus();
        })
        .disabled(disabled)
        .flex_row()
        .items_center()
        .justify_center()
        .cursor(Cursor::Pointer)
        .h(px(36.0))
        .min_w(px(36.0))
        .flex_shrink_0()
        .px(px(10.0))
        .gap(px(6.0))
        .rounded_full()
        .border_1()
        .border_color(move || {
            if value.get() {
                rgba((palette.accent << 8) | 0x6b)
            } else {
                rgb(palette.border)
            }
        })
        .bg(move || {
            rgb(if value.get() {
                palette.accent_soft
            } else {
                palette.control
            })
        })
        .hover(|style| style.opacity(0.85))
        .active(|style| style.opacity(0.75))
        .disabled_style(|style| style.opacity(0.38))
        .child(dynamic(move || icon(glyph, ink(), 17.0)))
        .child(
            label(title, 11.0, 650, palette.muted)
                .text_color(move || rgb(ink()))
                .number_of_lines(1),
        )
}

fn archive_mark(palette: Palette, pak: bool) -> View {
    let (size, radius, glyph, icon_size) = if pak {
        (72.0, 23.0, "M4 4h16v4H4z M5 8h14v12H5z M9 12h6", 33.0)
    } else {
        (62.0, 21.0, "M4 7h16v13H4z M3 3h18v4H3z M9 11h6", 29.0)
    };
    view()
        .test_id("archive-empty-mark")
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .rounded(px(radius))
        .border_1()
        .border_color(rgb(mix(palette.border, palette.accent, 32)))
        .bg(rgb(palette.accent_soft))
        .when(pak, |mark| {
            let glow = if palette.dark {
                "radial-gradient(circle at 35% 30%, #2a5350, #204240)"
            } else {
                "radial-gradient(circle at 35% 30%, #cce8e2, #e2f8f5)"
            };
            let key = StyleKey::BackgroundImage;
            mark.border_color(rgba((palette.accent << 8) | 0x4d))
                .inline_style(
                    Style::default().with(
                        key,
                        key.parse_value(StyleValue::Str(glow))
                            .expect("PAK highlight"),
                    ),
                )
        })
        .items_center()
        .justify_center()
        .mb(px(if pak { 16.0 } else { 13.0 }))
        .child(icon(glyph, palette.accent_text, icon_size))
}

fn empty(state: Workspace, palette: Palette, viewport: f32) -> View {
    let pak = state.kind == Kind::Pak;
    let (eyebrow, title, description, open, hint) = match state.kind {
        Kind::Pak => (
            "POPCAP ARCHIVE WORKSPACE",
            "打开 PopCap PAK",
            "浏览 PC XOR、Plain、Xbox 360 与 TV ZIP 归档，编辑文件后以校验过的格式重新保存。",
            "选择 PAK",
            "也可以把一个或多个 .pak / TV ZIP 文件拖到这里",
        ),
        Kind::Dzip => (
            "DZIP ARCHIVE",
            "打开或创建归档",
            "选择主 .dz/.dzip 与所有数字分卷；文件只在本地解析和重建。",
            "选择归档与分卷",
            "支持 DZ · Zlib · BZip · LZMA · Copy · Zero",
        ),
    };
    let title_size = if pak {
        (viewport * 0.03).clamp(20.0, 30.0)
    } else {
        18.0
    };
    let action = |caption: &'static str, glyph, ink, primary| {
        button(caption, move || {
            if primary {
                state.choose();
            } else {
                state.blank();
            }
        })
        .test_id(if primary {
            "archive-open"
        } else {
            "archive-new"
        })
        .h(px(38.0))
        .px(px(if pak { 17.0 } else { 14.0 }))
        .rounded(px(12.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgba((palette.strong_surface() << 8) | 0xc2))
        .when(primary, |v| {
            v.border_color(rgba((palette.accent << 8) | if pak { 0xa3 } else { 0xb3 }))
                .bg(rgb(palette.accent))
        })
        .when(pak, |v| {
            v.bg_linear_to_br()
                .gradient_from(rgb(mix(0xffffff, palette.accent, 84)))
                .gradient_to(rgb(palette.accent_text))
        })
        .focusable(true)
        .hover(|style| style.opacity(0.88))
        .disabled_style(|style| style.opacity(0.45))
        .disabled(move || state.io.busy.get())
        .child(icon(glyph, ink, 16.0))
        .child(
            label(
                caption,
                if pak { 11.0 } else { 10.0 },
                if pak { 800 } else { 700 },
                ink,
            )
            .number_of_lines(1),
        )
    };
    let picker = if pak {
        action(open, ui::OPEN_FOLDER, 0x052d34, true)
    } else {
        action(
            open,
            "M3 7h6l2 2h10l-2 10H5z M5 7V4h5l2 2h6v3",
            0x052c34,
            true,
        )
    };
    ui::centered_landing(
        view()
            .p(px(if pak { 30.0 } else { 24.0 }))
            .child(archive_mark(palette, pak))
            .child(
                label(
                    eyebrow,
                    9.0,
                    if pak { 700 } else { 750 },
                    palette.accent_text,
                )
                .font_family(ARCHIVE_MONO)
                .line_height(px(if pak { 10.0 } else { 9.0 }))
                .letter_spacing(px(1.44)),
            )
            .child(
                label(title, title_size, 600, palette.ink)
                    .mt(px(if pak { 9.0 } else { 8.0 }))
                    .mb(px(8.0))
                    .line_height(px((title_size * 1.4).round()))
                    .text_center(),
            )
            .child(
                label(description, 11.0, 400, palette.muted)
                    .line_height(px(18.7))
                    .text_center()
                    .w_full()
                    .max_w(px(if pak { 560.0 } else { 460.0 })),
            )
            .child(
                view()
                    .test_id("archive-empty-actions")
                    .when(pak || viewport > 560.0, |row| {
                        row.flex_row().flex_wrap().justify_center()
                    })
                    .mt(px(if pak { 20.0 } else { 16.0 }))
                    .gap(px(8.0))
                    .child(picker)
                    .child((!pak).then(|| action("新建归档", NEW, palette.muted, false))),
            )
            .child(
                label(hint, 9.0, if pak { 400 } else { 650 }, palette.faint)
                    .mt(px(if pak { 11.0 } else { 15.0 }))
                    .line_height(px(if pak { 13.0 } else { 12.6 }))
                    .when(!pak, |text| text.font_family(ARCHIVE_MONO))
                    .text_center(),
            ),
    )
}

#[derive(Clone, Copy)]
struct ArchiveRows {
    data: Memo<Arc<Vec<Row>>>,
    visible: Memo<usize>,
}

impl ArchiveRows {
    fn new(tab: Tab) -> Self {
        let data = computed(move || {
            tab.doc.with(|doc| {
                Arc::new(
                    doc.catalog
                        .rows(&tab.directory.get(), &tab.query.get(), tab.sort.get()),
                )
            })
        });
        Self {
            data,
            visible: computed(move || data.with(|rows| rows.len()).min(tab.limit.get())),
        }
    }

    fn more(self) -> usize {
        self.data
            .with(|rows| rows.len())
            .saturating_sub(self.visible.get())
    }
}

fn table_row_height(kind: Kind) -> f32 {
    if kind == Kind::Pak { 46.0 } else { 43.0 }
}

fn table_toolbar_height(kind: Kind, viewport: f32) -> f32 {
    match kind {
        Kind::Pak => 47.0,
        Kind::Dzip if viewport <= 860.0 => 81.0,
        Kind::Dzip => 53.0,
    }
}

fn table_head_height(kind: Kind) -> f32 {
    if kind == Kind::Pak { 34.0 } else { 31.0 }
}

fn table_inset(kind: Kind) -> f32 {
    if kind == Kind::Pak { 5.0 } else { 4.0 }
}

fn dzip_list_height(viewport: f32, rows: ArchiveRows) -> f32 {
    let length = rows.visible.get();
    let items = if length == 0 {
        180.0
    } else {
        length as f32 * table_row_height(Kind::Dzip)
    };
    table_toolbar_height(Kind::Dzip, viewport)
        + table_head_height(Kind::Dzip)
        + 2.0
        + 2.0 * table_inset(Kind::Dzip)
        + items
        + if rows.more() > 0 { 32.0 } else { 0.0 }
}

#[derive(Clone, Copy)]
struct ArchiveTextMetrics {
    dzip_summary: f32,
    detail: f32,
}

fn archive_text_metrics() -> ArchiveTextMetrics {
    const NATIVE: ArchiveTextMetrics = ArchiveTextMetrics {
        dzip_summary: 52.0,
        detail: 13.0,
    };
    #[cfg(target_arch = "wasm32")]
    {
        thread_local! {
            static METRICS: std::cell::OnceCell<ArchiveTextMetrics> = const { std::cell::OnceCell::new() };
        }

        fn measure() -> Option<ArchiveTextMetrics> {
            let [file, number, detail] = crate::ui::typography::measure_lines([
                ("文件", 10, 400),
                ("2", 13, 700),
                ("数据块", 9, 400),
            ])?;
            Some(ArchiveTextMetrics {
                dzip_summary: 20.0 + (file + number + 2.0).max(31.0),
                detail,
            })
        }

        METRICS.with(|metrics| {
            if let Some(metrics) = metrics.get() {
                return *metrics;
            }
            if let Some(value) = measure() {
                let _ = metrics.set(value);
                return value;
            }
            NATIVE
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    NATIVE
}

fn document(state: Workspace, tab: Tab, palette: Palette) -> View {
    let kind = state.kind;
    // These are legacy viewport media queries; only the tracks themselves
    // depend on the space left by the sidebar or a docked tool drawer.
    let viewport = untracked(window).width.0;
    let show_tree =
        move || state.tree.get() && viewport > if kind == Kind::Pak { 680.0 } else { 860.0 };
    let show_inspector =
        move || state.inspector.get() && viewport > if kind == Kind::Pak { 980.0 } else { 860.0 };
    let rows = ArchiveRows::new(tab);
    let inspector_height = signal(0.0_f32);
    let incomplete = move || {
        tab.doc
            .with(|doc| matches!(&doc.data, Data::Dzip(draft) if !draft.complete))
    };
    let padding = match kind {
        Kind::Pak if viewport <= 680.0 => 8.0,
        Kind::Pak => 12.0,
        Kind::Dzip if viewport <= 560.0 => 7.0,
        Kind::Dzip => 10.0,
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .p(px(padding))
        .gap(px(10.0))
        .child(
            (kind == Kind::Dzip || viewport > 680.0).then(|| {
                dynamic(move || tab.doc.with(|doc| summary(doc, palette, kind, viewport)))
            }),
        )
        .child(when(incomplete, move || {
            card(palette, 11.0)
                .test_id("archive-volume-warning")
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .min_h(px(32.0))
                .px(px(10.0))
                .py(px(6.0))
                .gap(px(8.0))
                .bg(rgba(0x8d61172b))
                .border_color(rgb(if palette.dark { 0x716143 } else { 0xe1d1ae }))
                .child(icon(WARNING, 0xe8bd6d, 15.0).flex_shrink_0())
                .child(
                    label(INCOMPLETE, 11.0, 400, 0xe8bd6d)
                        .flex_1()
                        .min_w(px(0.0)),
                )
        }))
        .child(
            view()
                .test_id("archive-browser-grid")
                .grid()
                .grid_template_rows(SharedString::from("minmax(0px, 1fr)"))
                .grid_template_columns(move || {
                    SharedString::from(browser_tracks(
                        kind,
                        viewport,
                        show_tree(),
                        state.inspector.get(),
                    ))
                })
                .when(kind == Kind::Pak, |board| board.flex_1())
                .when(kind == Kind::Dzip, |board| {
                    // Legacy DZip lays out the complete archive in its auto
                    // track. An incomplete set puts the warning in that
                    // track instead, so the browser then uses the fill track.
                    board
                        .flex_grow(move || if incomplete() { 1.0_f32 } else { 0.0 })
                        .flex_shrink(1.0)
                        .h(move || {
                            if incomplete() {
                                return Length::Auto;
                            }
                            let mut preferred = dzip_list_height(viewport, rows);
                            if show_tree() {
                                let folders = tab.doc.with(|doc| doc.catalog.directories.len());
                                preferred = preferred.max(55.0 + (folders + 1) as f32 * 31.0);
                            }
                            if show_inspector() {
                                preferred = preferred.max(inspector_height.get());
                            }
                            Length::from(px(preferred))
                        })
                })
                .min_h(px(0.0))
                .min_w(px(0.0))
                .gap(px(9.0))
                .child(when(show_tree, move || directory_tree(state, tab, palette)))
                .child(file_table(state, tab, palette, viewport, rows))
                .child(when(show_inspector, move || {
                    inspector(state, tab, palette, inspector_height)
                })),
        )
}

fn browser_tracks(kind: Kind, viewport: f32, tree: bool, inspector: bool) -> &'static str {
    match (kind, viewport, tree, inspector) {
        (Kind::Pak, width, _, _) if width <= 680.0 => "minmax(0px, 1fr)",
        (Kind::Pak, width, true, true) if width <= 980.0 => {
            "minmax(150px, 0.25fr) minmax(300px, 1fr)"
        }
        (Kind::Pak, width, false, _) if width <= 980.0 => "minmax(0px, 1fr)",
        (Kind::Pak, _, true, true) => {
            "minmax(170px, 0.23fr) minmax(320px, 1fr) minmax(210px, 0.3fr)"
        }
        (Kind::Pak, _, true, false) => "minmax(170px, 0.23fr) minmax(320px, 1fr)",
        (Kind::Pak, _, false, true) => "minmax(320px, 1fr) minmax(210px, 0.3fr)",
        (Kind::Dzip, width, _, _) if width <= 860.0 => "minmax(0px, 1fr)",
        (Kind::Dzip, width, true, true) if width <= 1100.0 => {
            "minmax(150px, 188px) minmax(320px, 1fr) minmax(210px, 240px)"
        }
        (Kind::Dzip, width, true, false) if width <= 1100.0 => {
            "minmax(150px, 188px) minmax(320px, 1fr)"
        }
        (Kind::Dzip, width, false, true) if width <= 1100.0 => {
            "minmax(320px, 1fr) minmax(210px, 240px)"
        }
        (Kind::Dzip, _, true, true) => {
            "minmax(170px, 218px) minmax(360px, 1fr) minmax(228px, 278px)"
        }
        (Kind::Dzip, _, true, false) => "minmax(170px, 218px) minmax(360px, 1fr)",
        (Kind::Dzip, _, false, true) => "minmax(360px, 1fr) minmax(228px, 278px)",
        (_, _, false, false) => "minmax(0px, 1fr)",
    }
}

fn summary(doc: &Document, palette: Palette, kind: Kind, viewport: f32) -> View {
    let values = match &doc.data {
        Data::Pak(archive) => [
            ("格式", doc.format(), ARCHIVE),
            ("文件", pak::file_count(archive).to_string(), FILE),
            ("目录", doc.catalog.directories.len().to_string(), FOLDER),
            ("原始大小", pak::format_bytes(doc.catalog.size), DOWNLOAD),
        ],
        Data::Dzip(draft) => [
            ("文件", draft.entries.len().to_string(), FILE),
            ("解压大小", ui::units(doc.catalog.size), DOWNLOAD),
            (
                "压缩大小",
                doc.catalog
                    .packed
                    .map_or_else(|| "待重建".into(), ui::units),
                CODE,
            ),
            (
                "分卷",
                format!("{} / {}", draft.loaded, draft.options.volumes),
                ARCHIVE,
            ),
        ],
    };
    let (columns, count) = match kind {
        Kind::Pak if viewport <= 980.0 => (2_u16, 4),
        Kind::Dzip if viewport <= 560.0 => (1, 2),
        Kind::Dzip if viewport <= 860.0 => (2, 4),
        _ => (4, 4),
    };
    view()
        .test_id("archive-summary")
        .grid()
        .grid_cols(columns)
        .flex_shrink_0()
        .gap(px(if kind == Kind::Pak { 9.0 } else { 8.0 }))
        .children(
            values
                .into_iter()
                .take(count)
                .map(|(name, value, glyph)| summary_metric(palette, kind, name, value, glyph)),
        )
}

fn summary_metric(
    palette: Palette,
    kind: Kind,
    name: &'static str,
    value: String,
    glyph: &'static str,
) -> View {
    let pak = kind == Kind::Pak;
    let badge_size = px(if pak { 34.0 } else { 31.0 });
    card(palette, if pak { 16.0 } else { 14.0 })
        .test_id("archive-summary-card")
        .h(px(if pak {
            54.0
        } else {
            archive_text_metrics().dzip_summary
        }))
        .bg(rgb(palette.surface))
        .px(px(if pak { 12.0 } else { 11.0 }))
        .flex_row()
        .items_center()
        .gap(px(if pak { 11.0 } else { 10.0 }))
        .child(
            view()
                .w(badge_size)
                .h(badge_size)
                .flex_shrink_0()
                .rounded(px(11.0))
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .when(pak, |badge| {
                    badge
                        .border_1()
                        .border_color(rgba((palette.accent << 8) | 0x47))
                })
                .child(icon(glyph, palette.accent_text, 17.0)),
        )
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(if pak { 3.0 } else { 2.0 }))
                .child(
                    label(
                        name,
                        if pak { 9.0 } else { 10.0 },
                        400,
                        if pak { palette.muted } else { palette.faint },
                    )
                    .when(pak, |caption| caption.letter_spacing(px(0.72)))
                    .number_of_lines(1),
                )
                .child(
                    label(value, if pak { 14.0 } else { 13.0 }, 700, palette.ink)
                        .number_of_lines(1),
                ),
        )
}

fn directory_tree(state: Workspace, tab: Tab, palette: Palette) -> View {
    let pak = state.kind == Kind::Pak;
    let row_height = directory_row_height(state.kind);
    let directories = computed(move || {
        tab.doc
            .with(|doc| Arc::new(doc.catalog.directories.iter().cloned().collect::<Vec<_>>()))
    });
    let items = computed(move || directories.with(|paths| archive_tree_items(paths)));
    // Previously every directory was visible. Start the Tree expanded and
    // store only the branches the user intentionally closes.
    let collapsed = signal(BTreeSet::<String>::new());
    effect(move || {
        let mut current = tab.directory.get();
        if !current.is_empty() {
            collapsed.update(|closed| {
                while !current.is_empty() {
                    current.truncate(parent(&current).len());
                    closed.remove(&current);
                }
            });
        }
    });
    card(palette, if pak { 17.0 } else { 15.0 })
        .bg(rgb(palette.surface))
        .min_h(px(0.0))
        .overflow_hidden()
        .test_id("archive-directories")
        .child(
            panel_title(state.kind, palette, "目录", TREE).child(dynamic(move || {
                let count = directories.with(|paths| paths.len()).to_string();
                let text = label(count, 9.0, 700, palette.faint);
                if pak {
                    return text
                        .font_family(ARCHIVE_MONO)
                        .text_size(px(10.0))
                        .font_weight(FontWeight(400))
                        .into_element();
                }
                view()
                    .test_id("archive-directory-count")
                    .h(px(17.0))
                    .px(px(7.0))
                    .rounded_full()
                    .bg(rgb(palette.control))
                    .items_center()
                    .justify_center()
                    .child(text)
                    .into_element()
            })),
        )
        .child(dynamic(move || {
            let Some((items, folders)) = items.get() else {
                return view()
                    .flex_1()
                    .min_h(px(0.0))
                    .p(px(7.0))
                    .child(directory_button(state, tab, palette, String::new(), false))
                    .child(live_rows(
                        move || directories.with(|dirs| dirs.len()),
                        row_height,
                        move |row| {
                            directories
                                .with(|dirs| dirs.get(row).cloned())
                                .map_or_else(view, |path| {
                                    directory_button(state, tab, palette, path, false)
                                })
                        },
                    ))
                    .into_element();
            };
            let branches = folders.clone();
            tree()
                .items(items)
                .item_class(FOCUS_CLASS)
                .list_style(|style| style.p(px(7.0)))
                .test_id("archive-native-tree")
                .accessibility_label("归档目录")
                .flex_1()
                .min_h(px(0.0))
                .expanded(move || {
                    Some(collapsed.with(|closed| {
                        folders
                            .iter()
                            .filter(|id| !closed.contains(id.as_ref()))
                            .cloned()
                            .collect::<Vec<_>>()
                    }))
                })
                .on_expanded_change(move |opened: &Vec<SharedString>| {
                    let opened: HashSet<&str> = opened.iter().map(SharedString::as_ref).collect();
                    collapsed.set(
                        branches
                            .iter()
                            .filter(|id| !opened.contains(id.as_ref()))
                            .map(ToString::to_string)
                            .collect(),
                    );
                })
                .selected(move || SelectValue::from(tab.directory.get()))
                .on_selected_change(move |path: &SharedString| {
                    tab.navigate(state.kind, path.to_string())
                })
                .render_item(move |entry: &TreeEntry| {
                    styled_archive_tree_row(state, tab, palette, collapsed, entry)
                })
                .into_element()
        }))
}

fn archive_tree_items(paths: &[String]) -> Option<(Vec<TreeItem>, Arc<Vec<SharedString>>)> {
    if paths.len() >= NODE_LIMIT {
        return None;
    }
    let mut children = BTreeMap::<&str, Vec<&str>>::new();
    for path in paths {
        children.entry(parent(path)).or_default().push(path);
    }
    let items = bounded_items("", paths.len() + 1, |path| {
        let label = if path.is_empty() {
            "归档根目录"
        } else {
            leaf(path)
        };
        Some((label, children.get(path).into_iter().flatten().copied()))
    })?;
    Some((
        items,
        Arc::new(
            children
                .keys()
                .map(|path| SharedString::from((*path).to_owned()))
                .collect(),
        ),
    ))
}

#[cfg(test)]
#[test]
fn archive_directory_tree_preserves_paths_and_includes_empty_directories() {
    let paths = ["audio", "audio/empty", "images"].map(String::from);
    let (items, opened) = archive_tree_items(&paths).unwrap();
    let root = &items[0];
    assert_eq!(root.children[0].id.as_ref(), "audio");
    assert_eq!(root.children[0].children[0].id.as_ref(), "audio/empty");
    assert!(root.children[0].children[0].children.is_empty());
    assert_eq!(root.children[1].id.as_ref(), "images");
    assert_eq!(
        opened.iter().map(SharedString::as_ref).collect::<Vec<_>>(),
        ["", "audio"]
    );
    assert!(archive_tree_items(&["missing/parent".into()]).is_none());
}

fn styled_archive_tree_row(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    collapsed: Signal<BTreeSet<String>>,
    entry: &TreeEntry,
) -> View {
    let path = entry.id.to_string();
    view()
        .test_id("archive-directory-painted-row")
        .h(px(directory_row_height(state.kind)))
        .relative()
        .app_class("group")
        .child(directory_button(state, tab, palette, path.clone(), true))
        .child(entry.folder.then(|| {
            let toggle = path.clone();
            button("切换目录展开", move || {
                collapsed.update(|closed| {
                    if !closed.remove(&toggle) {
                        closed.insert(toggle.clone());
                    }
                });
            })
            .test_id("archive-directory-toggle")
            .absolute()
            .right(px(5.0))
            .top(px(4.0))
            .w(px(23.0))
            .h(px(23.0))
            .rounded(px(6.0))
            .bg(rgb(palette.control_hover))
            .app_class("opacity-0 group-hover:opacity-100 focus-visible:opacity-100")
            .flex_shrink_0()
            .focusable(true)
            .child(dynamic(move || {
                icon(
                    if collapsed.with(|closed| closed.contains(&path)) {
                        TREE_RIGHT
                    } else {
                        TREE_DOWN
                    },
                    palette.muted,
                    11.0,
                )
            }))
        }))
}

fn directory_row_height(kind: Kind) -> f32 {
    if kind == Kind::Pak { 32.0 } else { 31.0 }
}

fn directory_button(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    path: String,
    native: bool,
) -> View {
    let name = if path.is_empty() {
        "归档根目录".to_owned()
    } else {
        leaf(&path).to_owned()
    };
    let is_root = path.is_empty();
    let pak = state.kind == Kind::Pak;
    let depth = if is_root {
        0
    } else {
        path.bytes().filter(|byte| *byte == b'/').count().min(31) + 1
    };
    let indent = if pak {
        10.0 * depth as f32
    } else {
        12.0 * depth.saturating_sub(1) as f32
    };
    let active = path.clone();
    let picked = move || tab.directory.with(|dir| *dir == active);
    let selection = picked.clone();
    let hovered = picked.clone();
    let outline = picked.clone();
    let glyph_pick = picked.clone();
    let glyph = if is_root { ARCHIVE } else { FOLDER };
    let selected_fill = if pak {
        if palette.dark { 0x203838 } else { 0xeafaf8 }
    } else {
        palette.accent_soft
    };
    button(name.clone(), move || tab.navigate(state.kind, path.clone()))
        .when(!native, |v| v.role(AccessibilityRole::TreeItem))
        .min_w(px(0.0))
        .focusable(true)
        .h(px(directory_row_height(state.kind)))
        .rounded(px(9.0))
        .px(px(8.0))
        .pl(px(8.0 + indent))
        .gap(px(if pak { 8.0 } else { 7.0 }))
        .flex_shrink_0()
        .justify_start()
        .when(pak, |row| {
            row.border_1().border_color(move || {
                rgba(if outline() {
                    (palette.accent << 8) | 0x57
                } else {
                    0
                })
            })
        })
        .bg(move || {
            if selection() {
                rgb(selected_fill)
            } else {
                rgba(0)
            }
        })
        .hover(move |style| {
            style.bg(move || {
                rgb(if !pak || hovered() {
                    selected_fill
                } else {
                    palette.control_hover
                })
            })
        })
        .child(
            view()
                .test_id("archive-tree-glyph")
                .w(px(if pak { 14.0 } else { 18.0 }))
                .h(px(14.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .child(dynamic(move || {
                    icon(
                        glyph,
                        if glyph_pick() {
                            palette.accent_text
                        } else {
                            palette.muted
                        },
                        14.0,
                    )
                })),
        )
        .child(dynamic(move || {
            label(
                name.clone(),
                10.0,
                if pak { 400 } else { 650 },
                if picked() {
                    palette.accent_text
                } else {
                    palette.muted
                },
            )
            .number_of_lines(1)
        }))
}

fn panel_title(kind: Kind, palette: Palette, caption: &'static str, glyph: &'static str) -> View {
    let pak = kind == Kind::Pak;
    view()
        .test_id("archive-panel-heading")
        .flex_row()
        .items_center()
        .gap(px(if pak { 8.0 } else { 7.0 }))
        .h(px(if pak { 43.0 } else { 39.0 }))
        .px(px(if pak { 13.0 } else { 11.0 }))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(icon(
            glyph,
            if pak {
                palette.accent_text
            } else {
                palette.muted
            },
            15.0,
        ))
        .child(
            label(
                caption,
                11.0,
                700,
                if pak { palette.ink } else { palette.muted },
            )
            .flex_1(),
        )
}

fn file_table(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    viewport: f32,
    rows: ArchiveRows,
) -> View {
    let kind = state.kind;
    let pak = kind == Kind::Pak;
    let stacked = !pak && viewport <= 860.0;
    let search_width = if pak {
        if viewport <= 680.0 { 116.0 } else { 190.0 }
    } else {
        (viewport * 0.22).clamp(120.0, 220.0)
    };
    let row_height = table_row_height(kind);
    let inset = table_inset(kind);
    let list_height = signal(0.0_f32);
    let list_width = signal(0.0_f32);
    let horizontal = move || !pak && list_width.with(|width| *width > 0.0 && *width < 650.0);
    let entries = move || {
        live_rows(rows.visible, row_height, move |position| {
            rows.data
                .with(|items| items.get(position).cloned())
                .map_or_else(view, |row| file_row(state, tab, palette, row, viewport))
        })
        .test_id("archive-entry-list")
    };
    let blank_height =
        move || (list_height.get() - rows.visible.get() as f32 * row_height).max(0.0);
    card(palette, if pak { 17.0 } else { 15.0 })
        .test_id("archive-file-table")
        .bg(if pak {
            // Legacy PAK mixes surface-strong 88% with the page surface.
            rgb(if palette.dark { 0x1d1e21 } else { 0xfefefe })
        } else {
            rgb(if palette.dark {
                palette.control
            } else {
                palette.card
            })
            .alpha(0.60)
        })
        .min_h(px(0.0))
        .min_w(px(0.0))
        .flex_1()
        .overflow_hidden()
        .child(
            view()
                .test_id("archive-list-toolbar")
                .when(!stacked, |v| v.flex_row().items_center())
                .h(px(table_toolbar_height(kind, viewport)))
                .gap(px(if pak {
                    12.0
                } else if stacked {
                    5.0
                } else {
                    10.0
                }))
                .pl(px(if pak {
                    10.0
                } else if stacked {
                    8.0
                } else {
                    11.0
                }))
                .pr(px(if pak { 10.0 } else { 8.0 }))
                .when(stacked, |v| v.py(px(6.0)))
                .border_b_1()
                .border_color(rgb(palette.border))
                .flex_shrink_0()
                .child(breadcrumb(state, tab, palette, stacked))
                .child(
                    card(palette, 10.0)
                        .test_id("archive-search")
                        .h(px(if pak { 31.0 } else { 42.0 }))
                        .flex_shrink_0()
                        .flex_row()
                        .items_center()
                        .px(px(9.0))
                        .gap(px(if pak { 7.0 } else { 6.0 }))
                        .bg(rgb(if pak {
                            palette.background
                        } else {
                            palette.control
                        }))
                        .focus_within(move |style| {
                            style.border_color(rgba((palette.accent << 8) | 0x8c))
                        })
                        .when(!stacked, |field| field.w(px(search_width)))
                        .when(pak && viewport > 680.0, |field| {
                            field.max_w(percentage(0.35)).min_w(px(104.0))
                        })
                        .child(icon(SEARCH, palette.muted, 13.0))
                        .child(
                            input_field(palette, "搜索归档", tab.query, move || {
                                tab.limit.set(state.kind.page_size());
                                tab.selection.set(None);
                            })
                            .h_full()
                            .border(px(0.0))
                            .p_0()
                            .text_size(px(10.0))
                            .bg(rgba(0x00000000))
                            .flex_1(),
                        ),
                ),
        )
        .child(table_header(kind, tab, palette, viewport))
        .child(
            view().flex_1().min_h(px(0.0)).p(px(inset)).child(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .relative()
                    .on_layout(move |bounds: &Bounds<Points>| {
                        list_height.set(bounds.size.height.0);
                        list_width.set(bounds.size.width.0);
                    })
                    .child(when(
                        move || rows.visible.get() > 0,
                        move || {
                            when(horizontal, move || {
                                // Let the original 650px metadata tracks
                                // pan without giving up the vertical virtual list.
                                scroll()
                                    .horizontal()
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .test_id("archive-entry-pan")
                                    .child(
                                        view()
                                            .w(px(650.0))
                                            .h(move || px(list_height.get()))
                                            .child(entries()),
                                    )
                            })
                            .otherwise(entries)
                        },
                    ))
                    // The blank area is a sibling of the rows, not an ancestor.
                    // NSH then never sees a row's held finger on both triggers.
                    .child(when(
                        move || blank_height() > 0.5,
                        move || {
                            archive_menu(state, tab, palette, None, false)
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom_0()
                                .h(move || px(blank_height()))
                                .trigger(
                                    view()
                                        .w_full()
                                        .h_full()
                                        .focusable(true)
                                        .role(AccessibilityRole::Group)
                                        .label("归档操作")
                                        .test_id("archive-list-blank")
                                        .child(when(
                                            move || rows.visible.get() == 0,
                                            move || empty_file_list(state.kind, tab, palette),
                                        )),
                                )
                        },
                    )),
            ),
        )
        .child(when(
            move || rows.more() > 0,
            move || {
                button("再显示更多项目", move || {
                    tab.limit.update(|limit| *limit += state.kind.page_size())
                })
                .h(px(32.0))
                .focusable(true)
                .flex_shrink_0()
                .child(dynamic(move || {
                    let shown = rows.visible.get();
                    let total = rows.data.with(|rows| rows.len());
                    label(
                        format!(
                            "再显示 {} 项 · {shown} / {total}",
                            (total - shown).min(state.kind.page_size())
                        ),
                        11.0,
                        600,
                        palette.accent_text,
                    )
                }))
            },
        ))
}

fn empty_file_list(kind: Kind, tab: Tab, palette: Palette) -> View {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .p(px(12.0))
        .child(dynamic(move || {
            let (glyph, title, hint) = if !tab.query.with(String::is_empty) {
                (SEARCH, "没有匹配项", "尝试其他搜索关键词")
            } else {
                let hint = match kind {
                    Kind::Pak => "可添加文件或新建文件夹",
                    Kind::Dzip => "可添加文件到当前目录",
                };
                (FOLDER, "此目录为空", hint)
            };
            view()
                .items_center()
                .gap(px(4.0))
                .child(icon(glyph, palette.muted, 24.0))
                .child(label(title, 12.0, 620, palette.muted))
                .child(label(hint, 10.0, 500, palette.faint))
        }))
}

fn breadcrumb(state: Workspace, tab: Tab, palette: Palette, stacked: bool) -> Scroll {
    scroll()
        .horizontal()
        .min_w(px(0.0))
        .h(px(if stacked { 23.0 } else { 30.0 }))
        .when(!stacked, |v| v.flex_1())
        .test_id("archive-breadcrumb")
        .child(dynamic(move || {
            let dir = tab.directory.get();
            let name = tab.doc.with(|doc| doc.name.clone());
            let mut ancestors = Vec::new();
            let mut path = String::new();
            for part in dir.split('/').filter(|part| !part.is_empty()) {
                path = model::join(&path, part);
                ancestors.push((part.to_owned(), path.clone()));
            }
            view()
                .flex_row()
                .gap(px(5.0))
                .items_center()
                .h_full()
                .child(
                    button(name.clone(), move || {
                        tab.navigate(state.kind, String::new())
                    })
                    .focusable(true)
                    .h(px(21.0))
                    .flex_shrink_0()
                    .gap(px(5.0))
                    .px(px(5.0))
                    .rounded(px(7.0))
                    .when(dir.is_empty(), |button| {
                        button.bg(rgb(palette.control_hover))
                    })
                    .hover(move |style| style.bg(rgb(palette.control_hover)))
                    .child(icon(ARCHIVE, palette.muted, 13.0))
                    .child(label(name, 10.0, 400, palette.ink)),
                )
                .children(ancestors.into_iter().map(move |(name, path)| {
                    view()
                        .flex_row()
                        .gap(px(5.0))
                        .items_center()
                        .h_full()
                        .flex_shrink_0()
                        .child(label("/", 10.0, 550, palette.faint))
                        .child(
                            button(name.clone(), move || tab.navigate(state.kind, path.clone()))
                                .focusable(true)
                                .h(px(21.0))
                                .px(px(5.0))
                                .rounded(px(7.0))
                                .hover(move |style| style.bg(rgb(palette.control_hover)))
                                .child(label(name, 10.0, 400, palette.ink)),
                        )
                }))
        }))
}

fn table_tracks(kind: Kind, viewport: f32) -> &'static str {
    match kind {
        Kind::Pak if viewport <= 680.0 => "minmax(150px, 1fr) 70px 75px",
        Kind::Pak => "minmax(170px, 1fr) 86px 92px minmax(76px, 0.42fr)",
        Kind::Dzip => "minmax(210px, 1fr) 82px 82px 72px 52px",
    }
}

fn table_cells(kind: Kind, viewport: f32) -> View {
    view()
        .grid()
        .grid_template_columns(SharedString::from(table_tracks(kind, viewport)))
        .items_center()
        .w_full()
        .when(kind == Kind::Dzip, |row| row.min_w(px(650.0)))
}

fn table_header(kind: Kind, tab: Tab, palette: Palette, viewport: f32) -> View {
    let size = if kind == Kind::Pak { 8.0 } else { 9.0 };
    table_cells(kind, viewport)
        .test_id("archive-table-head")
        .h(px(table_head_height(kind)))
        .px(px(if kind == Kind::Pak { 11.0 } else { 9.0 }))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(sort_header(
            palette,
            tab,
            "名称",
            BrowserSortKey::Name,
            size,
            false,
        ))
        .children(
            columns_for(kind, viewport)
                .iter()
                .copied()
                .map(|(title, key)| {
                    key.map_or_else(
                        || {
                            view().child(
                                label(title, size, 700, palette.faint)
                                    .letter_spacing(px(0.4))
                                    .when(kind == Kind::Dzip, |text| text.text_right()),
                            )
                        },
                        |key| {
                            sort_header(
                                palette,
                                tab,
                                title,
                                key,
                                size,
                                key == BrowserSortKey::Size || kind == Kind::Dzip,
                            )
                        },
                    )
                }),
        )
}

fn sort_header(
    palette: Palette,
    tab: Tab,
    title: &'static str,
    key: BrowserSortKey,
    size: f32,
    right: bool,
) -> View {
    button(title, move || {
        tab.sort.update(|sort| *sort = sort.toggled(key))
    })
    .h_full()
    .min_w(px(0.0))
    .focusable(true)
    .when(right, |v| v.justify_end())
    .when(!right, |v| v.justify_start())
    .focus_visible(move |s| {
        s.rounded(px(6.0))
            .outline(px(2.0))
            .outline_offset(px(2.0))
            .outline_color(rgba((palette.accent << 8) | 0x85))
    })
    .child(dynamic(move || {
        let sort = tab.sort.get();
        label(
            if sort.key == key {
                format!("{title}  {}", sort.indicator(key))
            } else {
                title.to_owned()
            },
            size,
            700,
            if sort.key == key {
                palette.accent_text
            } else {
                palette.faint
            },
        )
        .letter_spacing(px(0.4))
    }))
}

fn columns_for(kind: Kind, viewport: f32) -> &'static [(&'static str, Option<BrowserSortKey>)] {
    use BrowserSortKey::{Size, Type};
    match kind {
        Kind::Pak if viewport <= 680.0 => &[("类型", Some(Type)), ("大小", Some(Size))],
        Kind::Pak => &[("类型", Some(Type)), ("大小", Some(Size)), ("属性", None)],
        Kind::Dzip => &[
            ("原始", Some(Size)),
            ("压缩", None),
            ("算法", Some(Type)),
            ("分卷", None),
        ],
    }
}

fn file_row(state: Workspace, tab: Tab, palette: Palette, row: Row, viewport: f32) -> View {
    let selected = row.target.clone();
    let styled = selected.clone();
    let pressed = selected.clone();
    let keyboard = selected.clone();
    let name = row.name().to_owned();
    let is_folder = row.kind == PakEntryKind::Directory;
    let pak = state.kind == Kind::Pak;
    let row_height = table_row_height(state.kind);
    let values = if pak {
        let mut cells = vec![
            pak::kind_label(row.kind).to_owned(),
            pak::format_bytes(row.size),
        ];
        if viewport > 680.0 {
            cells.push(row.detail.clone());
        }
        cells
    } else {
        vec![
            ui::units(row.size),
            row.packed.map_or_else(|| "—".into(), ui::units),
            row.compression
                .map_or(if is_folder { "目录" } else { "—" }, compression_label)
                .to_owned(),
            row.volume
                .map_or_else(|| "—".into(), |volume| volume.to_string()),
        ]
    };
    let marked = move || tab.selection.with(|v| v.as_ref() == Some(&styled));
    let border_selected = marked.clone();
    let ink_selected = marked.clone();
    let hover_selected = marked.clone();
    let selected_fill = rgb(if pak {
        // Legacy PAK mixes accent-soft 72% with surface-strong.
        if palette.dark { 0x203838 } else { 0xeafaf8 }
    } else {
        palette.accent_soft
    });
    let hover_fill = if pak {
        // Legacy PAK mixes control-hover 88% with accent-soft.
        rgb(if palette.dark { 0x262c2e } else { 0xe8eced })
    } else {
        rgb(palette.control).alpha(0.78)
    };
    let trigger = table_cells(state.kind, viewport)
        .h(px(row_height))
        .px(px(if pak { 6.0 } else { 5.0 }))
        .rounded(px(if pak { 11.0 } else { 10.0 }))
        .border_1()
        .border_color(move || {
            if border_selected() {
                rgb(palette.accent).alpha(if pak { 0.34 } else { 0.28 })
            } else {
                rgba(0)
            }
        })
        .label(name.clone())
        .role(AccessibilityRole::Button)
        .focusable(true)
        .cursor(Cursor::Default)
        .test_id(if is_folder {
            "archive-directory-row"
        } else {
            "archive-file-row"
        })
        .accessibility_state(move || AccessibilityState {
            selected: tab.selection.with(|v| v.as_ref() == Some(&selected)),
            ..Default::default()
        })
        .bg(move || if marked() { selected_fill } else { rgba(0) })
        .text_color(move || {
            rgb(if ink_selected() {
                palette.ink
            } else {
                palette.muted
            })
        })
        .hover(move |style| {
            let hover_ink = hover_selected.clone();
            // A chosen row retains its accent fill while the mouse is over it.
            style
                .bg(move || {
                    if hover_selected() {
                        selected_fill
                    } else {
                        hover_fill
                    }
                })
                .text_color(move || {
                    rgb(if pak || hover_ink() {
                        palette.ink
                    } else {
                        palette.muted
                    })
                })
        })
        .on_press(move |event: &PressEvent| {
            let already_selected = tab
                .selection
                .with_untracked(|v| v.as_ref() == Some(&pressed));
            tab.selection.set(Some(pressed.clone()));
            if event.clicks == 2 && already_selected {
                state.open_target(tab, pressed.clone());
            }
        })
        .on_key_down(move |event: &KeyEvent| {
            if event.key.as_str() == "Enter" {
                state.open_target(tab, keyboard.clone());
            }
        })
        .child(
            view()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(9.0))
                .child(table_row_badge(pak, row.kind, palette))
                .child(
                    view()
                        .min_w(px(0.0))
                        .flex_1()
                        .gap(px(if pak { 3.0 } else { 2.0 }))
                        .child(table_row_text(name, 10.0, 700).test_id("archive-row-name"))
                        .child(label(row.path.clone(), 8.0, 400, palette.faint).number_of_lines(1)),
                ),
        )
        .children(values.into_iter().enumerate().map(move |(index, value)| {
            table_row_text(value, 9.0, if pak { 400 } else { 650 })
                .when(!pak, |text| text.text_right().font_family(ARCHIVE_MONO))
                .when(!pak && index == 2, |text| {
                    text.text_color(rgb(palette.accent_text))
                })
        }));
    view()
        .h(px(row_height))
        .child(archive_menu(state, tab, palette, Some(row.target), is_folder).trigger(trigger))
}

fn table_row_text(value: String, size: f32, weight: u16) -> Text {
    text(value)
        .text_size(px(size))
        .line_height(px(size * 1.35))
        .font_weight(FontWeight(weight))
        .min_w(px(0.0))
        .number_of_lines(1)
}

fn table_row_badge(pak: bool, kind: PakEntryKind, palette: Palette) -> View {
    let (fill, ink) = match (pak, kind) {
        (false, PakEntryKind::Directory) => (rgb(0xa87520).alpha(0.18), 0xe6bd6e),
        (true, PakEntryKind::File) => (rgb(palette.control), palette.muted),
        (true, PakEntryKind::Symlink) => (
            rgb(if palette.dark { 0x2c3f4f } else { 0xebf6ff }),
            if palette.dark { 0x6dbeff } else { 0x0075b1 },
        ),
        _ => (rgb(palette.accent_soft), palette.accent_text),
    };
    view()
        .test_id("archive-row-icon")
        .size(px(if pak { 28.0 } else { 27.0 }))
        .flex_shrink_0()
        .rounded(px(9.0))
        .bg(fill)
        .items_center()
        .justify_center()
        .child(icon(entry_icon(kind), ink, if pak { 14.0 } else { 15.0 }))
}

fn archive_menu(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    target: Option<Target>,
    dir: bool,
) -> ContextMenuElement {
    let open = target.clone();
    let extract = target.clone();
    let rename = target.clone();
    let select = target.clone();
    let can_edit = target.is_some();
    context_menu()
        .disabled(move || state.io.busy.get())
        .on_open_change(move |event: &ContextMenuEvents| {
            if matches!(event, ContextMenuEvents::OpenChange(true, _))
                && let Some(target) = &select
            {
                tab.selection.set(Some(target.clone()));
            }
        })
        .popup_style(move |style| {
            style
                .w(px(165.0))
                .p(px(4.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.card))
                .shadow_md()
        })
        .child(open.filter(|_| dir || state.kind == Kind::Pak).map(|open| {
            menu_action(palette, "打开", FOLDER, true, move || {
                state.open_target(tab, open.clone());
            })
        }))
        .child(menu_action(palette, "提取", DOWNLOAD, true, move || {
            // The background action matches the toolbar: extract the current
            // selection when present, or the entire archive otherwise.
            state.extract(
                tab,
                extract.clone().or_else(|| tab.selection.get_untracked()),
            )
        }))
        .child(menu_separator())
        .child((state.kind == Kind::Pak).then(|| {
            menu_action(palette, "新建文件夹", NEW, true, move || {
                state.show(Dialog::Folder(tab))
            })
        }))
        .child(menu_action(
            palette,
            "重命名",
            PENCIL,
            can_edit,
            move || {
                if let Some(rename) = &rename {
                    state.ask_edit(tab, rename.clone(), false);
                }
            },
        ))
        .child(menu_action(
            palette,
            "删除",
            DELETE,
            can_edit,
            move || {
                if let Some(target) = &target {
                    state.ask_edit(tab, target.clone(), true);
                }
            },
        ))
}

fn menu_action(
    palette: Palette,
    name: &'static str,
    glyph: &'static str,
    enabled: bool,
    activate: impl Fn() + 'static,
) -> impl IntoElement {
    menu_item()
        .accessibility_label(name)
        .disabled(!enabled)
        .on_select(activate)
        .child(
            view()
                .h(px(30.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .px(px(8.0))
                .child(icon(
                    glyph,
                    if !enabled {
                        palette.faint
                    } else if name == "删除" {
                        palette.error
                    } else {
                        palette.muted
                    },
                    13.0,
                ))
                .child(label(
                    name,
                    11.0,
                    600,
                    if enabled { palette.ink } else { palette.faint },
                )),
        )
}

fn entry_icon(kind: PakEntryKind) -> &'static str {
    match kind {
        PakEntryKind::Directory => FOLDER,
        PakEntryKind::File => FILE,
        PakEntryKind::Symlink => LINK,
    }
}

fn inspector(state: Workspace, tab: Tab, palette: Palette, preferred_height: Signal<f32>) -> View {
    let dzip = state.kind == Kind::Dzip;
    let heading = if dzip { 39.0 } else { 43.0 };
    card(palette, if dzip { 15.0 } else { 17.0 })
        .bg(rgb(palette.surface))
        .min_h(px(0.0))
        .test_id("archive-inspector")
        .child(panel_title(state.kind, palette, "属性", PANELS))
        .child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
            let selection = tab.selection.get();
            tab.doc
                .with(|doc| inspector_body(state, tab, doc, selection, palette))
                .when(dzip, |body| {
                    body.on_layout(move |bounds: &Bounds<Points>| {
                        let height = bounds.size.height.0 + heading + 2.0;
                        if preferred_height.get_untracked() != height {
                            preferred_height.set(height);
                        }
                    })
                })
        })))
}

fn inspector_body(
    state: Workspace,
    tab: Tab,
    doc: &Document,
    selection: Option<Target>,
    palette: Palette,
) -> View {
    if let Data::Dzip(draft) = &doc.data {
        return dzip_inspector_body(state, tab, palette, doc, draft, selection);
    }
    let body = view().p(px(10.0)).gap(px(7.0));
    if let Some(target) = selection {
        match &target {
            Target::Directory(dir) => {
                return body
                    .child(hero(palette, FOLDER, leaf(dir), "目录".into()))
                    .child(ui::fact(palette, "路径", dir.clone()))
                    .child(ui::fact(
                        palette,
                        "条目",
                        doc.catalog.entries_in(dir).to_string(),
                    ))
                    .child(edit_actions(state, tab, target, palette, false));
            }
            Target::Entry(id) => {
                let id = *id;
                match &doc.data {
                    Data::Pak(archive) => {
                        if let Some(entry) = archive.entry_at(id as usize) {
                            let path = model::normalized(&entry.path().to_string_lossy());
                            let mut details = body
                                .child(hero(
                                    palette,
                                    entry_icon(entry.kind()),
                                    leaf(&path),
                                    format!("条目 #{id}"),
                                ))
                                .child(ui::fact(palette, "路径", path))
                                .child(ui::fact(
                                    palette,
                                    "类型",
                                    pak::kind_label(entry.kind()).into(),
                                ))
                                .child(ui::fact(
                                    palette,
                                    "大小",
                                    pak::format_bytes(entry.data().len() as u64),
                                ))
                                .child(ui::fact(
                                    palette,
                                    "时间",
                                    pak::timestamp_label(entry.timestamp()),
                                ));
                            if let Some(zip) = entry.zip_metadata() {
                                details = details
                                    .child(ui::fact(
                                        palette,
                                        "压缩",
                                        pak::zip_compression_label(zip.compression()).into(),
                                    ))
                                    .child(ui::fact(
                                        palette,
                                        "权限",
                                        pak::unix_mode_label(zip.unix_mode()),
                                    ));
                            }
                            return details.child(edit_actions(
                                state,
                                tab,
                                target,
                                palette,
                                entry.kind() != PakEntryKind::Directory,
                            ));
                        }
                    }
                    Data::Dzip(_) => unreachable!("DZip uses its own inspector layout"),
                }
            }
        }
    }
    match &doc.data {
        Data::Pak(archive) => body
            .child(overview(palette, &doc.name, doc.format()))
            .child(ui::fact(
                palette,
                "文件",
                pak::file_count(archive).to_string(),
            ))
            .child(ui::fact(palette, "条目", archive.len().to_string()))
            .child(ui::fact(
                palette,
                "源格式",
                pak::source_format_label(archive).into(),
            ))
            .child(ui::action(
                palette,
                "校验归档",
                Some(SHIELD),
                false,
                move || state.validate(tab),
            )),
        Data::Dzip(_) => unreachable!("DZip uses its own inspector layout"),
    }
}

fn dzip_facts<const N: usize>(palette: Palette, rows: [(&'static str, String); N]) -> View {
    let height = archive_text_metrics().detail + 15.0;
    view().pb(px(10.0)).children(rows.map(|(key, value)| {
        view()
            .h(px(height))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .border_b_1()
            .border_color(rgba((palette.border << 8) | 0xb3))
            .child(
                label(key, 9.0, 400, palette.faint)
                    .w(px(68.0))
                    .flex_shrink_0(),
            )
            .child(
                label(value, 9.0, 400, palette.muted)
                    .flex_1()
                    .min_w(px(0.0))
                    .text_right()
                    .number_of_lines(1),
            )
    }))
}

fn dzip_inspector_body(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    doc: &Document,
    draft: &model::DzipDraft,
    selection: Option<Target>,
) -> View {
    let selected_hero = |glyph, title: &str, detail: String| {
        view()
            .h(px(62.0))
            .px(px(13.0))
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(ui::badge(palette, glyph, 36.0))
            .child(
                view()
                    .min_w(px(0.0))
                    .gap(px(3.0))
                    .child(label(title.to_owned(), 12.0, 700, palette.ink).number_of_lines(1))
                    .child(label(detail, 9.0, 400, palette.faint).number_of_lines(1)),
            )
    };
    let actions = |target: &Target, is_file| {
        edit_actions(state, tab, target.clone(), palette, is_file)
            .px(px(13.0))
            .pt(px(3.0))
            .pb(px(13.0))
    };
    match selection.as_ref() {
        Some(target @ Target::Directory(path)) => {
            return view()
                .child(selected_hero(FOLDER, leaf(path), "目录".into()))
                .child(
                    dzip_facts(
                        palette,
                        [
                            ("路径", path.clone()),
                            ("文件", doc.catalog.entries_in(path).to_string()),
                        ],
                    )
                    .px(px(13.0)),
                )
                .child(actions(target, false));
        }
        Some(target @ Target::Entry(id)) => {
            let id = *id;
            if let Some(entry) = draft.entry(id) {
                let codec = entry.compression.name().to_owned();
                let volume = entry.volume.to_string();
                return view()
                    .child(selected_hero(
                        FILE,
                        leaf(&entry.path),
                        format!("条目 #{}", entry.source_id.map_or(id as usize, |id| id + 1)),
                    ))
                    .child(
                        dzip_facts(
                            palette,
                            [
                                ("路径", entry.path.clone()),
                                ("原始大小", ui::units(entry.size)),
                                (
                                    "压缩大小",
                                    entry.packed_size.map_or_else(|| "—".into(), ui::units),
                                ),
                                (
                                    "数据块",
                                    entry.segments.as_ref().map_or(1, Vec::len).to_string(),
                                ),
                            ],
                        )
                        .px(px(13.0)),
                    )
                    .child(
                        select_field(
                            palette,
                            "压缩算法",
                            move || codec.clone(),
                            forms::compression_options(),
                            move |value| state.dzip_entry(tab, id, parse_compression(&value), None),
                        )
                        .px(px(13.0))
                        .pb(px(10.0)),
                    )
                    .child(
                        select_field(
                            palette,
                            "分卷",
                            move || volume.clone(),
                            (0..draft.options.volumes)
                                .map(|v| SelectItem::new(v.to_string(), format!("Volume {v}")))
                                .collect(),
                            move |value| state.dzip_entry(tab, id, None, value.parse().ok()),
                        )
                        .px(px(13.0))
                        .pb(px(10.0)),
                    )
                    .child(actions(target, true));
            }
        }
        None => {}
    }
    view()
        .pt(px(18.0))
        .pb(px(26.0))
        .px(px(26.0))
        .child(
            view()
                .items_center()
                .child(ui::badge(palette, ARCHIVE, 36.0).mb(px(12.0)))
                .child(
                    label(doc.name.clone(), 12.0, 700, palette.ink)
                        .line_height(px(15.0))
                        .number_of_lines(1),
                )
                .child(
                    label(
                        if draft.opened() {
                            "已打开的 DZip 归档"
                        } else {
                            "新建 DZip 归档"
                        },
                        9.0,
                        400,
                        palette.faint,
                    )
                    .line_height(px(archive_text_metrics().detail))
                    .mt(px(3.0))
                    .number_of_lines(1),
                ),
        )
        .child(dzip_facts(
            palette,
            [
                ("文件", draft.entries.len().to_string()),
                ("数据块", draft.chunks.to_string()),
                ("源大小", ui::units(draft.source_size)),
                (
                    "默认算法",
                    compression_label(draft.options.compression).into(),
                ),
                (
                    "对齐",
                    if draft.options.alignment == 0 {
                        "无".into()
                    } else {
                        format!("{} B", draft.options.alignment)
                    },
                ),
            ],
        ))
        .child(
            ui::action(palette, "归档设置", Some(SETTINGS), false, move || {
                state.show(Dialog::Properties(tab))
            })
            .h(px(33.0)),
        )
}

fn overview(palette: Palette, title: &str, description: String) -> View {
    view()
        .items_center()
        .gap(px(5.0))
        .py(px(8.0))
        .child(ui::badge(palette, ARCHIVE, 38.0).mb(px(4.0)))
        .child(label(title.to_owned(), 12.0, 700, palette.ink).number_of_lines(1))
        .child(label(description, 10.0, 540, palette.muted).number_of_lines(1))
}

fn hero(palette: Palette, glyph: &'static str, title: &str, description: String) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .mb(px(3.0))
        .child(ui::badge(palette, glyph, 39.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(label(title.to_owned(), 12.0, 700, palette.ink).number_of_lines(1))
                .child(label(description, 10.0, 540, palette.muted).number_of_lines(1)),
        )
}

fn edit_actions(
    state: Workspace,
    tab: Tab,
    target: Target,
    palette: Palette,
    replace: bool,
) -> View {
    let extract = target.clone();
    let rename = target.clone();
    let id = match &target {
        Target::Entry(id) if replace => Some(*id),
        _ => None,
    };
    let busy = move || state.io.busy.get();
    let actions_height = if state.kind == Kind::Dzip { 33.0 } else { 34.0 };
    let extract = ui::action(palette, "提取", Some(DOWNLOAD), false, move || {
        state.extract(tab, Some(extract.clone()))
    })
    .h(px(actions_height))
    .flex_1()
    .min_w(px(0.0))
    .disabled(busy);
    let rename = ui::action(palette, "重命名", Some(PENCIL), false, move || {
        state.ask_edit(tab, rename.clone(), false)
    })
    .h(px(actions_height))
    .flex_1()
    .min_w(px(0.0))
    .disabled(busy);
    let delete = ui::action(palette, "删除", Some(DELETE), false, move || {
        state.ask_edit(tab, target.clone(), true)
    })
    .h(px(actions_height))
    .flex_1()
    .min_w(px(0.0))
    .disabled(busy);
    let line = || view().flex_row().gap(px(6.0));
    if let Some(id) = id {
        let replace = ui::action(palette, "替换", Some(REPLACE), false, move || {
            state.replace(tab, id)
        })
        .h(px(actions_height))
        .flex_1()
        .min_w(px(0.0))
        .disabled(busy);
        view()
            .gap(px(6.0))
            .child(line().child(extract).child(replace))
            .child(line().child(rename).child(delete))
    } else {
        view()
            .gap(px(6.0))
            .child(line().child(extract).child(rename))
            .child(line().child(delete).child(view().flex_1()))
    }
}

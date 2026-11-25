use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

use nsh_base::{
    ContextMenuElement, ContextMenuEvents, SelectItem, SelectValue, ToggleElement, TreeEntry,
    TreeItem, context_menu, menu_item, menu_separator, toggle as nsh_toggle, tree,
};
use nsh_core::{keymap::Keystroke, prelude::*};
use pak_archive::PakEntryKind;
use pak_tool::model as pak;
use rsb_tool::view_model::BrowserSortKey;

use crate::{
    file_io::with_drop,
    ui::workspace::{self as ui, ARCHIVE, CODE, DOWNLOAD, FILE, FOLDER, SETTINGS, SHIELD},
    ui::{
        Palette, button, card,
        form::{input_field, select_field},
        icon, label,
        list::{live_rows, row_layout},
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
const ROW_HEIGHT: f32 = 43.0;

pub(crate) fn page(state: Workspace, palette: Palette, width: f32) -> View {
    let drop_hint = match state.kind {
        Kind::Pak => "松开以打开 PAK / TV ZIP",
        Kind::Dzip => "松开以打开 DZip 归档和分卷",
    };
    let narrow_frame = width <= 720.0;
    let loaded = move || state.active.with(Option::is_some);
    let page = ui::drawer_frame(width, 10.0, state.drawer)
        .pt(move || {
            px(if !loaded() {
                3.0
            } else if narrow_frame {
                2.0
            } else {
                5.0
            })
        })
        .gap(move || px(if loaded() && !narrow_frame { 10.0 } else { 9.0 }))
        .pl(move || {
            let rest = if narrow_frame && loaded() {
                2.0
            } else if width < 720.0 {
                8.0
            } else {
                10.0
            };
            state.drawer.content_padding(width, rest, -12.0)
        })
        .pr(move || {
            px(if loaded() {
                if narrow_frame { 2.0 } else { 10.0 }
            } else if width < 720.0 {
                8.0
            } else {
                12.0
            })
        })
        .pb(move || px(if loaded() && narrow_frame { 0.0 } else { 10.0 }))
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
            ui::workspace_card(palette, state.io, drop_hint)
                .test_id("archive-workspace-card")
                .rounded(px(18.0))
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => document(state, tab, palette, width),
                    None => empty(state, palette, width),
                }))
                .child(dynamic(move || {
                    ui::status(state.io, palette)
                        .test_id("archive-status")
                        .when(loaded(), |status| {
                            status
                                .absolute()
                                .left(px(10.0))
                                .right(px(2.0))
                                .bottom(px(12.0))
                                .pointer_events(PointerEvents::None)
                                .when(state.kind == Kind::Dzip, |v| v.items_end())
                        })
                })),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .left(px(if width > 720.0 { -12.0 } else { 0.0 }))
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
                .map(|dialog| forms::dialog(state, dialog, palette, width))
        }));
    with_drop(page, state.kind.test_id(), state.io, move |files| {
        state.drop_files(files)
    })
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    ui::tab_row(palette, |row| {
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
                            doc.dirty,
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
    })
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

fn empty(state: Workspace, palette: Palette, width: f32) -> View {
    let (eyebrow, title, description, open, hint, status) = match state.kind {
        Kind::Pak => (
            "POPCAP ARCHIVE WORKSPACE",
            "打开 PopCap PAK",
            "浏览 PC XOR、Plain、Xbox 360 与 TV ZIP 归档，编辑文件后以校验过的格式重新保存。",
            "选择 PAK",
            "也可以把一个或多个 .pak / TV ZIP 文件拖到这里",
            "打开或拖入一个 PAK 归档",
        ),
        Kind::Dzip => (
            "DZIP ARCHIVE",
            "打开或创建归档",
            "选择主 .dz/.dzip 与所有数字分卷；文件只在本地解析和重建。",
            "选择归档与分卷",
            "支持 DZ · Zlib · BZip · LZMA · Copy · Zero",
            "打开、拖入或新建一个 DZip 归档",
        ),
    };
    let pak = state.kind == Kind::Pak;
    let cta_ink = 0x052d34;
    let picker = button(open, move || state.choose())
        .h(px(38.0))
        .px(px(if pak { 17.0 } else { 14.0 }))
        .rounded(px(12.0))
        .border_1()
        .border_color(rgba((palette.accent << 8) | 0xb3))
        .bg(rgb(palette.accent))
        .when(pak, |view| {
            view.bg_linear_to_br()
                .gradient_from(rgb(0x54d4c6))
                .gradient_to(rgb(palette.accent_text))
        })
        .focusable(true)
        .hover(|style| style.opacity(0.88))
        .disabled_style(|style| style.opacity(0.45))
        .disabled(move || state.io.busy.get())
        .test_id("archive-open")
        .child(icon(FOLDER, cta_ink, 16.0))
        .child(label(open, if pak { 11.0 } else { 10.0 }, 800, cta_ink));
    view()
        .relative()
        .flex_1()
        .min_h(px(0.0))
        .p(px(16.0))
        .gap(px(if pak { 9.0 } else { 8.0 }))
        .items_center()
        .justify_center()
        .child(
            ui::badge(palette, ARCHIVE, if pak { 72.0 } else { 62.0 })
                .mb(px(if pak { 7.0 } else { 5.0 }))
                .border_1()
                .border_color(rgba((palette.accent << 8) | 0x56)),
        )
        .child(ui::kicker(palette, eyebrow).font_family("monospace"))
        .child(
            label(
                title,
                if pak {
                    (width * 0.03).clamp(20.0, 30.0)
                } else {
                    18.0
                },
                720,
                palette.ink,
            )
            .text_center(),
        )
        .child(
            label(description, 11.0, 400, palette.muted)
                .line_height(px(18.7))
                .text_center()
                .max_w(px(if pak { 560.0 } else { 460.0 })),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .justify_center()
                .mt(px(if pak { 11.0 } else { 8.0 }))
                .gap(px(8.0))
                .child(picker)
                .child((!pak).then(|| {
                    ui::action(palette, "新建归档", Some(NEW), false, move || {
                        state.blank();
                    })
                    .h(px(38.0))
                    .px(px(14.0))
                    .rounded(px(12.0))
                    .test_id("archive-new")
                    .disabled(move || state.io.busy.get())
                })),
        )
        .child(
            label(hint, 9.0, if pak { 400 } else { 650 }, palette.faint)
                .when(!pak, |text| text.font_family("monospace"))
                .text_center(),
        )
        .child(when(
            move || state.io.status.with(Option::is_none),
            move || {
                label(status, 11.0, 400, palette.muted)
                    .absolute()
                    .bottom(px(19.0))
                    .when(pak, |text| text.left(px(22.0)))
                    .when(!pak, |text| text.right(px(14.0)))
                    .test_id("archive-idle-status")
            },
        ))
}

fn document(state: Workspace, tab: Tab, palette: Palette, width: f32) -> View {
    let kind = state.kind;
    // These are legacy viewport media queries; only the tracks themselves
    // depend on the space left by the sidebar or a docked tool drawer.
    let viewport = untracked(window).width.0;
    let show_tree =
        move || state.tree.get() && viewport > if kind == Kind::Pak { 680.0 } else { 860.0 };
    let show_inspector =
        move || state.inspector.get() && viewport > if kind == Kind::Pak { 980.0 } else { 860.0 };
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
        .child(dynamic(move || {
            tab.doc.with(|doc| {
                matches!(&doc.data, Data::Dzip(draft) if !draft.complete).then(|| {
                    label(
                        "当前只加载了部分分卷；浏览可用，但读取相关文件时可能失败。",
                        11.0,
                        620,
                        palette.warning,
                    )
                    .test_id("archive-volume-warning")
                    .number_of_lines(2)
                })
            })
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
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .gap(px(9.0))
                .child(when(show_tree, move || directory_tree(state, tab, palette)))
                .child(file_table(state, tab, palette, width, viewport))
                .child(when(show_inspector, move || inspector(state, tab, palette))),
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
        .h(px(if pak { 54.0 } else { 52.0 }))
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
    card(palette, 14.0)
        .bg(rgb(palette.surface))
        .min_h(px(0.0))
        .overflow_hidden()
        .test_id("archive-directories")
        .child(panel_title(palette, "目录", TREE).child(dynamic(move || {
            label(
                directories.with(|paths| paths.len()).to_string(),
                10.0,
                550,
                palette.faint,
            )
        })))
        .child(dynamic(move || {
            let Some((items, folders)) = items.get() else {
                return view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(directory_button(state, tab, palette, String::new(), false))
                    .child(live_rows(
                        move || directories.with(|dirs| dirs.len()),
                        29.0,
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
    let active = path.clone();
    let depth = entry.depth.saturating_sub(1).min(5) as f32;
    view()
        .h(px(29.0))
        .mx(px(5.0))
        .pl(px(3.0 + 11.0 * depth))
        .pr(px(6.0))
        .flex_row()
        .items_center()
        .rounded(px(8.0))
        .bg(move || {
            rgb(if tab.directory.with(|directory| *directory == active) {
                palette.accent_soft
            } else {
                palette.surface
            })
        })
        .child(if entry.folder {
            let toggle = path.clone();
            let expanded = path.clone();
            button("切换目录展开", move || {
                collapsed.update(|closed| {
                    if !closed.remove(&toggle) {
                        closed.insert(toggle.clone());
                    }
                });
            })
            .test_id("archive-directory-toggle")
            .w(px(18.0))
            .h(px(25.0))
            .flex_shrink_0()
            .focusable(true)
            .child(dynamic(move || {
                icon(
                    if collapsed.with(|closed| closed.contains(&expanded)) {
                        TREE_RIGHT
                    } else {
                        TREE_DOWN
                    },
                    palette.muted,
                    11.0,
                )
            }))
        } else {
            view().w(px(18.0)).flex_shrink_0()
        })
        .child(directory_button(state, tab, palette, path, true))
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
    let depth = path.bytes().filter(|byte| *byte == b'/').count().min(5) as f32;
    let active = path.clone();
    let glyph = if path.is_empty() { ARCHIVE } else { FOLDER };
    button(name.clone(), move || tab.navigate(state.kind, path.clone()))
        .when(!native, |v| {
            v.role(AccessibilityRole::TreeItem)
                .mx(px(5.0))
                .pr(px(6.0))
                .pl(px(9.0 + 11.0 * depth))
        })
        .when(native, |v| v.flex_1().min_w(px(0.0)))
        .focusable(true)
        .h(px(29.0))
        .rounded(px(8.0))
        .gap(px(6.0))
        .flex_shrink_0()
        .justify_start()
        .bg(move || {
            rgb(if tab.directory.with(|dir| *dir == active) {
                palette.accent_soft
            } else {
                palette.surface
            })
        })
        .child(icon(glyph, palette.accent_text, 13.0))
        .child(label(name, 11.0, 570, palette.ink).number_of_lines(1))
}

fn panel_title(palette: Palette, caption: &'static str, glyph: &'static str) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .h(px(34.0))
        .px(px(9.0))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(icon(glyph, palette.accent_text, 13.0))
        .child(label(caption, 11.0, 680, palette.ink).flex_1())
}

fn file_table(state: Workspace, tab: Tab, palette: Palette, width: f32, viewport: f32) -> View {
    let rows = computed(move || {
        tab.doc.with(|doc| {
            Arc::new(
                doc.catalog
                    .rows(&tab.directory.get(), &tab.query.get(), tab.sort.get()),
            )
        })
    });
    let length = computed(move || rows.with(|rows| rows.len()).min(tab.limit.get()));
    let pak = state.kind == Kind::Pak;
    let show_details = if pak {
        viewport > 680.0
    } else {
        width > 1020.0
    };
    let show_columns = pak || width > 650.0;
    let stacked = !pak && viewport <= 860.0;
    let search_width = if pak {
        if viewport <= 680.0 { 116.0 } else { 190.0 }
    } else {
        (viewport * 0.22).clamp(120.0, 220.0)
    };
    let list_height = signal(0.0_f32);
    let blank_height = move || (list_height.get() - length.get() as f32 * ROW_HEIGHT).max(0.0);
    card(palette, 14.0)
        .test_id("archive-file-table")
        .bg(rgb(palette.surface))
        .min_h(px(0.0))
        .min_w(px(0.0))
        .flex_1()
        .overflow_hidden()
        .child(
            view()
                .when(!stacked, |v| v.flex_row().items_center())
                .h(px(if pak {
                    47.0
                } else if stacked {
                    81.0
                } else {
                    53.0
                }))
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
                .when(stacked, |v| v.py(px(5.0)))
                .border_b_1()
                .border_color(rgb(palette.border))
                .flex_shrink_0()
                .child(breadcrumb(state, tab, palette, stacked))
                .child(
                    card(palette, 10.0)
                        .h(px(if pak { 31.0 } else { 42.0 }))
                        .flex_row()
                        .items_center()
                        .pl(px(8.0))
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
                            .text_size(px(10.0))
                            .bg(rgb(palette.card))
                            .border_color(rgb(palette.card))
                            .flex_1()
                            .test_id("archive-search"),
                        ),
                ),
        )
        .child(table_header(
            state.kind,
            tab,
            palette,
            show_columns,
            show_details,
        ))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .relative()
                .on_layout(move |bounds: &Bounds<Points>| {
                    list_height.set(bounds.size.height.0);
                })
                .child(when(
                    move || length.get() > 0,
                    move || {
                        live_rows(length, ROW_HEIGHT, move |position| {
                            rows.with(|items| items.get(position).cloned()).map_or_else(
                                view,
                                |row| {
                                    file_row(state, tab, palette, row, show_columns, show_details)
                                },
                            )
                        })
                        .test_id("archive-entry-list")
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
                                        move || length.get() == 0,
                                        move || empty_file_list(state.kind, tab, palette),
                                    )),
                            )
                    },
                )),
        )
        .child(when(
            move || length.get() < rows.with(|rows| rows.len()),
            move || {
                button("再显示更多项目", move || {
                    tab.limit.update(|limit| *limit += state.kind.page_size())
                })
                .h(px(32.0))
                .focusable(true)
                .flex_shrink_0()
                .child(dynamic(move || {
                    let shown = length.get();
                    let total = rows.with(|rows| rows.len());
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
                .gap(px(5.0))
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
                    .h_full()
                    .flex_shrink_0()
                    .gap(px(4.0))
                    .child(icon(ARCHIVE, palette.accent_text, 13.0))
                    .child(label(name, 11.0, 630, palette.ink)),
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
                                .h_full()
                                .child(label(name, 11.0, 570, palette.ink)),
                        )
                }))
        }))
}

fn table_header(kind: Kind, tab: Tab, palette: Palette, columns: bool, details: bool) -> View {
    row_layout(palette, 30.0)
        .flex_shrink_0()
        .bg(rgb(palette.control))
        .child(
            sort_header(palette, tab, "名称", BrowserSortKey::Name)
                .flex_1()
                .min_w(px(0.0)),
        )
        .children(
            columns_for(kind, columns, details)
                .into_iter()
                .map(|(title, key, width)| {
                    key.map_or_else(
                        || view().child(label(title, 10.0, 630, palette.muted)),
                        |key| sort_header(palette, tab, title, key),
                    )
                    .w(px(width))
                    .flex_shrink_0()
                }),
        )
}

fn sort_header(palette: Palette, tab: Tab, title: &'static str, key: BrowserSortKey) -> View {
    button(title, move || {
        tab.sort.update(|sort| *sort = sort.toggled(key))
    })
    .h(px(27.0))
    .focusable(true)
    .justify_start()
    .child(dynamic(move || {
        label(
            format!("{title}  {}", tab.sort.get().indicator(key)),
            10.0,
            630,
            palette.muted,
        )
    }))
}

fn columns_for(
    kind: Kind,
    columns: bool,
    detail: bool,
) -> Vec<(&'static str, Option<BrowserSortKey>, f32)> {
    use BrowserSortKey::{Size, Type};
    if !columns {
        return Vec::new();
    }
    match kind {
        Kind::Pak => {
            let mut cols = vec![("类型", Some(Type), 72.0), ("大小", Some(Size), 74.0)];
            if detail {
                cols.push(("属性", None, 108.0));
            }
            cols
        }
        Kind::Dzip => {
            let mut cols = vec![
                ("原始", Some(Size), 67.0),
                ("压缩", None, 64.0),
                ("算法", Some(Type), 62.0),
            ];
            if detail {
                cols.push(("分卷", None, 47.0));
            }
            cols
        }
    }
}

fn file_row(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    row: Row,
    columns: bool,
    details: bool,
) -> View {
    let selected = row.target.clone();
    let styled = selected.clone();
    let pressed = selected.clone();
    let keyboard = selected.clone();
    let name = row.name().to_owned();
    let is_folder = row.kind == PakEntryKind::Directory;
    let values = if !columns {
        Vec::new()
    } else if state.kind == Kind::Pak {
        let mut cells = vec![
            pak::kind_label(row.kind).to_owned(),
            pak::format_bytes(row.size),
        ];
        if details {
            cells.push(row.detail.clone());
        }
        cells
    } else {
        let mut cells = vec![
            ui::units(row.size),
            row.packed.map_or_else(|| "—".into(), ui::units),
            row.compression.map_or("—", compression_label).to_owned(),
        ];
        if details {
            cells.push(
                row.volume
                    .map_or_else(|| "—".into(), |volume| volume.to_string()),
            );
        }
        cells
    };
    let trigger = row_layout(palette, ROW_HEIGHT)
        .label(name.clone())
        .role(AccessibilityRole::Button)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .test_id(if is_folder {
            "archive-directory-row"
        } else {
            "archive-file-row"
        })
        .accessibility_state(move || AccessibilityState {
            selected: tab.selection.with(|v| v.as_ref() == Some(&selected)),
            ..Default::default()
        })
        .bg(move || {
            rgb(if tab.selection.with(|v| v.as_ref() == Some(&styled)) {
                palette.accent_soft
            } else {
                palette.surface
            })
        })
        .hover(move |style| style.bg(rgb(palette.accent_soft)))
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
                .flex_1()
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .child(ui::badge(palette, entry_icon(row.kind), 27.0))
                .child(
                    view()
                        .min_w(px(0.0))
                        .flex_1()
                        .gap(px(1.0))
                        .child(label(name, 11.0, 630, palette.ink).number_of_lines(1))
                        .child(
                            label(
                                if is_folder {
                                    row.detail.clone()
                                } else {
                                    row.path.clone()
                                },
                                9.0,
                                520,
                                palette.muted,
                            )
                            .number_of_lines(1),
                        ),
                ),
        )
        .children(
            values
                .into_iter()
                .zip(columns_for(state.kind, columns, details))
                .map(|(value, (_, _, width))| {
                    label(value, 10.0, 560, palette.muted)
                        .w(px(width))
                        .flex_shrink_0()
                        .number_of_lines(1)
                }),
        );
    view()
        .h(px(ROW_HEIGHT))
        .child(archive_menu(state, tab, palette, Some(row.target), is_folder).trigger(trigger))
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

fn inspector(state: Workspace, tab: Tab, palette: Palette) -> View {
    card(palette, 14.0)
        .bg(rgb(palette.surface))
        .min_h(px(0.0))
        .test_id("archive-inspector")
        .child(panel_title(palette, "属性", PANELS))
        .child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
            let selection = tab.selection.get();
            tab.doc
                .with(|doc| inspector_body(state, tab, doc, selection, palette))
        })))
}

fn inspector_body(
    state: Workspace,
    tab: Tab,
    doc: &Document,
    selection: Option<Target>,
    palette: Palette,
) -> View {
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
                    Data::Dzip(draft) => {
                        if let Some(entry) = draft.entry(id) {
                            let codec = entry.compression.name().to_owned();
                            let volume = entry.volume.to_string();
                            return body
                                .child(hero(
                                    palette,
                                    FILE,
                                    leaf(&entry.path),
                                    format!(
                                        "条目 #{}",
                                        entry.source_id.map_or(id as usize, |id| id + 1)
                                    ),
                                ))
                                .child(ui::fact(palette, "路径", entry.path.clone()))
                                .child(ui::fact(palette, "原始大小", ui::units(entry.size)))
                                .child(ui::fact(
                                    palette,
                                    "压缩大小",
                                    entry.packed_size.map_or_else(|| "—".into(), ui::units),
                                ))
                                .child(ui::fact(
                                    palette,
                                    "数据块",
                                    entry.segments.as_ref().map_or(1, Vec::len).to_string(),
                                ))
                                .child(select_field(
                                    palette,
                                    "压缩算法",
                                    move || codec.clone(),
                                    forms::compression_options(),
                                    move |value| {
                                        state.dzip_entry(tab, id, parse_compression(&value), None);
                                    },
                                ))
                                .child(select_field(
                                    palette,
                                    "分卷",
                                    move || volume.clone(),
                                    (0..draft.options.volumes)
                                        .map(|volume| {
                                            SelectItem::new(
                                                volume.to_string(),
                                                format!("Volume {volume}"),
                                            )
                                        })
                                        .collect(),
                                    move |value| {
                                        state.dzip_entry(tab, id, None, value.parse().ok())
                                    },
                                ))
                                .child(edit_actions(state, tab, target, palette, true));
                        }
                    }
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
        Data::Dzip(draft) => body
            .child(overview(
                palette,
                &doc.name,
                if draft.opened() {
                    "已打开的 DZip 归档"
                } else {
                    "新建 DZip 归档"
                }
                .into(),
            ))
            .child(ui::fact(palette, "文件", draft.entries.len().to_string()))
            .child(ui::fact(palette, "数据块", draft.chunks.to_string()))
            .child(ui::fact(palette, "源大小", ui::units(draft.source_size)))
            .child(ui::fact(
                palette,
                "默认算法",
                compression_label(draft.options.compression).into(),
            ))
            .child(ui::fact(
                palette,
                "对齐",
                if draft.options.alignment == 0 {
                    "无".into()
                } else {
                    format!("{} B", draft.options.alignment)
                },
            ))
            .child(ui::action(
                palette,
                "归档设置",
                Some(SETTINGS),
                false,
                move || state.show(Dialog::Properties(tab)),
            )),
    }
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
    let extract = ui::action(palette, "提取", Some(DOWNLOAD), false, move || {
        state.extract(tab, Some(extract.clone()))
    })
    .flex_1()
    .min_w(px(0.0))
    .disabled(busy);
    let rename = ui::action(palette, "重命名", Some(PENCIL), false, move || {
        state.ask_edit(tab, rename.clone(), false)
    })
    .flex_1()
    .min_w(px(0.0))
    .disabled(busy);
    let delete = ui::action(palette, "删除", Some(DELETE), false, move || {
        state.ask_edit(tab, target.clone(), true)
    })
    .flex_1()
    .min_w(px(0.0))
    .disabled(busy);
    let line = || view().flex_row().gap(px(6.0));
    if let Some(id) = id {
        let replace = ui::action(palette, "替换", Some(REPLACE), false, move || {
            state.replace(tab, id)
        })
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

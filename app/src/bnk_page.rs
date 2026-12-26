use std::{collections::BTreeMap, sync::Arc};

use bnk_archive::{BankChunk, HierarchyKind};
use bnk_tool::model::*;
use nsh_base::editor;
use nsh_core::{element::ImageSrc, keymap::Keystroke, prelude::*};

mod records;

use crate::{
    bnk_workspace::{Tab, Workspace},
    file_io::{Tone, with_drop},
    ui::editor::editor_styles,
    ui::workspace::{self as ui, DOWNLOAD},
    ui::{
        Palette, button, card, dialog::dialog_layer, form::input_field, icon, icon_with_stroke,
        label, list::live_rows,
    },
};

const BANK: &str = "M4 7h16v13H4V7M8 7V4h8v3M8 11h8M8 15h5";
const CHUNKS: &str = "M4 4h7v7H4V4M13 4h7v7h-7V4M4 13h7v7H4v-7M13 13h7v7h-7v-7";
const TREE: &str = "M12 4v5M6 14v-2h12v2M4 14h4v6H4v-6M10 14h4v6h-4v-6M16 14h4v6h-4v-6";
const AUDIO: &str =
    "M9 18V5l10-2v13M9 9l10-2M6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6M16 19a3 3 0 1 0 0-6 3 3 0 0 0 0 6";
const VERSION: &str = "M12 3a9 9 0 1 0 9 9M12 7v5l3 2";
const OPEN_BNK: &str = "M3 7h5l2 2h11v10H3V7M3 7V5h6l2 2";
const WARNING: &str = "M12 3 2 21h20L12 3M12 9v5M12 17h.01";
const APPLY: &str = "m5 12 4 4L19 6M4 4h16v16H4V4";
const PLAY: &str = "m8 5 11 7-11 7V5";
const CHECK: &str = "m4 12 5 5 11-11";
const SAVE_WEM: &str = "M12 3v12m7-5 5 5 5-5M4 20h16";
const REPLACE: &str = "M20 7h-7a4 4 0 0 0-4 4v1m8-8 3 3-3 3M4 17h7a4 4 0 0 0 4-4v-1M7 20l-3-3 3-3";
const NEXT: &str = "m9 6 6 6-6 6";
const SECTIONS: [BrowserSection; 4] = [
    BrowserSection::Overview,
    BrowserSection::Chunks,
    BrowserSection::Hierarchy,
    BrowserSection::Media,
];

pub(super) fn page(
    state: Workspace,
    palette: Palette,
    width: f32,
    viewport: f32,
    height: Memo<f32>,
) -> View {
    let drawer_origin = ui::drawer_margin(viewport);
    let inset = if width <= 480.0 {
        5.0
    } else if width <= 720.0 {
        6.0
    } else {
        10.0
    };
    let narrow = viewport <= 720.0;
    let page = view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .gap(px(if narrow { 7.0 } else { 10.0 }))
        .element_ref(&state.drawer.content_ref())
        .pl(move || state.drawer.content_padding(width, inset, drawer_origin))
        .pr(px(inset))
        .pt(px(if narrow { 2.0 } else { 4.0 }))
        // The narrow shell already leaves a bottom safe margin outside the
        // tool; only one more pixel belongs to the BNK host.
        .pb(px(if narrow { 6.0 } else { 10.0 }))
        .capture_keys(KeyCapture::keys(
            ["ctrl+s", "cmd+s", "ctrl+o", "cmd+o"]
                .into_iter()
                .filter_map(|binding| Keystroke::parse_with(binding, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if (event.modifiers.cmd || event.modifiers.ctrl)
                && !event.modifiers.alt
                && state.discard.get_untracked().is_none()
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
            ui::workspace_card(palette, state.io, "拖放一个或多个 BNK 以打开")
                .test_id("bnk-document-frame")
                .rounded(px(16.0))
                .shadow(ui::document_shadow(palette.dark))
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => document(state, tab, palette, width, height),
                    None => empty(state, palette, viewport),
                }))
                .child(status(state, palette, width <= 700.0)),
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
            state.discard.get().map(|tab| discard(state, tab, palette))
        }));
    with_drop(page, "bnk-workspace", state.io, move |files| {
        state.drop_files(files)
    })
}

fn drawer(state: Workspace, palette: Palette) -> View {
    let blocked = move || state.io.busy.get() || state.active.get().is_none();
    let dirty = move || state.active.get().is_some_and(|tab| tab.dirty.get());
    view()
        .test_id("bnk-drawer-actions")
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(
            drawer_button(palette, "打开 BNK", OPEN_BNK, true, move || {
                state.choose()
            })
            .test_id("bnk-drawer-open")
            .disabled(move || state.io.busy.get()),
        )
        .child(
            drawer_button(palette, "校验当前 BNK", CHECK, false, move || {
                if let Some(tab) = state.active.get_untracked() {
                    state.validate(tab);
                }
            })
            .test_id("bnk-drawer-validate")
            .disabled(blocked),
        )
        .child(
            drawer_button(
                palette,
                "重建并另存当前 BNK",
                DOWNLOAD,
                false,
                move || {
                    if let Some(tab) = state.active.get_untracked() {
                        state.save(tab);
                    }
                },
            )
            .test_id("bnk-drawer-save")
            .disabled(blocked)
            .border_color(move || {
                if dirty() {
                    rgb(mixed(palette.border, palette.warning, 40))
                } else {
                    rgba(0)
                }
            })
            .child(when(dirty, move || {
                view()
                    .absolute()
                    .top(px(6.0))
                    .right(px(6.0))
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(palette.card))
                    .bg(rgb(palette.warning))
            })),
        )
        .child(
            card(palette, 999.0)
                .test_id("bnk-experiment")
                .role(AccessibilityRole::Group)
                .label("BNK Archive 目前是实验性功能")
                .h(px(28.0))
                .pl(px(7.0))
                .pr(px(10.0))
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .border_color(rgb(mixed(palette.border, palette.warning, 35)))
                .bg(rgb(mixed(palette.surface, palette.warning, 10)))
                .child(
                    view()
                        .w(px(16.0))
                        .h(px(16.0))
                        .rounded_full()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .bg(rgb(palette.warning).alpha(0.18))
                        .child(label("!", 10.0, 850, palette.warning).line_height(px(10.0))),
                )
                .child(
                    label("实验性", 8.0, 850, palette.warning)
                        .letter_spacing(px(0.72))
                        .number_of_lines(1),
                ),
        )
}

fn drawer_button(
    palette: Palette,
    title: &'static str,
    path: &'static str,
    primary: bool,
    action: impl Fn() + 'static,
) -> View {
    let ink = if primary { 0x17181a } else { palette.muted };
    button(title, action)
        .relative()
        .focusable(true)
        .flex_shrink_0()
        .h(px(36.0))
        .px(px(10.0))
        .gap(px(6.0))
        .rounded_full()
        .border_1()
        .border_color(rgba(0))
        .when(primary, |v| {
            v.bg(rgb(palette.accent))
                .shadow([shadow(8.0, 22.0, 0.0, (palette.accent << 8) | 0x33)])
        })
        .hover(move |style| {
            style.bg(rgb(if primary {
                palette.accent
            } else {
                palette.accent_soft
            }))
        })
        .disabled_style(|style| style.opacity(0.35))
        .child(glyph(path, ink, 17.0))
        .child(
            label(title, 11.0, 650, ink)
                .line_height(px(11.0))
                .number_of_lines(1),
        )
}

fn status(state: Workspace, palette: Palette, compact: bool) -> View {
    view()
        .absolute()
        .left(px(10.0))
        .right(px(10.0))
        .bottom(px(if compact { 10.0 } else { 14.0 }))
        .items_center()
        .pointer_events(PointerEvents::None)
        .z_index(5)
        .child(dynamic(move || {
            state.io.status.get().map(|(message, tone)| {
                let (color, role) = match tone {
                    Tone::Normal => (palette.accent_text, AccessibilityRole::Summary),
                    Tone::Warning => (palette.warning, AccessibilityRole::Summary),
                    Tone::Error => (palette.error, AccessibilityRole::Alert),
                };
                card(palette, 14.0)
                    .test_id("bnk-status-card")
                    .when(compact, |v| v.w_full())
                    .when(!compact, |v| v.max_w(px(520.0)))
                    .min_h(px(34.0))
                    .px(px(12.0))
                    .py(px(7.0))
                    .justify_center()
                    .bg(rgb(palette.card).alpha(0.94))
                    .backdrop_blur(px(22.0))
                    .backdrop_saturate(1.5)
                    .shadow(raised_shadow(palette))
                    .child(
                        label(message, 11.0, 400, color)
                            .role(role)
                            .test_id("bnk-status"),
                    )
            })
        }))
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    ui::tab_row(palette, |row| {
        row.child(each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let tab = tab.get_untracked();
                dynamic(move || {
                    ui::file_tab(
                        palette,
                        width,
                        tab.doc.with(|doc| doc.name.clone()),
                        state.active.get() == Some(tab),
                        tab.dirty.get().then_some(ui::TabChange::Edited),
                        move || state.activate(tab),
                        move || state.close_request(tab),
                    )
                })
            },
        ))
        .child(
            ui::add_tab(palette, move || state.choose())
                .test_id("bnk-open-tab")
                .disabled(move || state.io.busy.get()),
        )
    })
    .mx(px(2.0))
}

fn empty(state: Workspace, palette: Palette, viewport: f32) -> View {
    let size = (viewport * 0.04).clamp(25.0, 36.0);
    view()
        .flex_1()
        .min_h(px(0.0))
        .justify_center()
        .items_center()
        .px(px(17.0))
        .py(px(8.0))
        .child(
            scroll().w_full().max_h(percentage(1.0)).child(
                view()
                    .test_id("bnk-empty")
                    .w_full()
                    .max_w(px(520.0))
                    .self_center()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        card(palette, 21.0)
                            .test_id("bnk-empty-mark")
                            .w(px(62.0))
                            .h(px(62.0))
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .border_color(rgb(mixed(palette.border, palette.warning, 28)))
                            .bg(rgb(mixed(palette.surface, palette.warning, 9)))
                            .shadow([shadow(18.0, 48.0, 0.0, (palette.warning << 8) | 0x1f)])
                            .child(glyph(BANK, palette.warning, 28.0)),
                    )
                    .child(
                        label(
                            "EXPERIMENTAL SOUNDBANK WORKSPACE",
                            8.0,
                            850,
                            palette.warning,
                        )
                        .line_height(px(10.0))
                        .letter_spacing(px(1.28))
                        .text_center()
                        .test_id("bnk-empty-kicker"),
                    )
                    .child(
                        label("打开 Wwise BNK", size, 600, palette.ink)
                            .line_height(px((size * 1.4).round()))
                            .letter_spacing(px(-size * 0.04))
                            .text_center()
                            .test_id("bnk-empty-heading"),
                    )
                    .child(
                        label(
                            "浏览并编辑 BKHD、版本化 HIRC 结构和内嵌 WEM，再重建为新的 SoundBank。",
                            11.0,
                            400,
                            palette.muted,
                        )
                        .text_center()
                        .line_height(px(18.15))
                        .max_w(px(460.0))
                        .test_id("bnk-empty-description"),
                    )
                    .child(
                        card(palette, 14.0)
                            .test_id("bnk-empty-warning")
                            .max_w(px(430.0))
                            .px(px(11.0))
                            .py(px(8.0))
                            .border_color(rgb(mixed(palette.border, palette.warning, 25)))
                            .bg(rgb(mixed(palette.surface, palette.warning, 6)))
                            .flex_row()
                            .items_center()
                            .gap(px(9.0))
                            .child(glyph(WARNING, palette.warning, 17.0))
                            .child(
                                view()
                                    .min_w(px(0.0))
                                    .gap(px(2.0))
                                    .child(
                                        label("请保留原文件备份", 9.0, 700, palette.warning)
                                            .line_height(px(13.0)),
                                    )
                                    .child(
                                        label(
                                            "部分插件私有数据只能保留，尚不能进行语义编辑。",
                                            8.0,
                                            400,
                                            palette.muted,
                                        )
                                        .line_height(px(11.0)),
                                    ),
                            ),
                    )
                    .child(
                        button("选择 BNK", move || state.choose())
                            .test_id("bnk-open")
                            .focusable(true)
                            .h(px(39.0))
                            .px(px(16.0))
                            .mt(px(2.0))
                            .rounded(px(13.0))
                            .gap(px(7.0))
                            .bg(rgb(palette.accent))
                            .shadow([shadow(8.0, 22.0, 0.0, (palette.accent << 8) | 0x33)])
                            .disabled(move || state.io.busy.get())
                            .disabled_style(|s| s.opacity(0.5))
                            .child(glyph(OPEN_BNK, 0x17181a, 17.0))
                            .child(label("选择 BNK", 11.0, 760, 0x17181a)),
                    )
                    .child(
                        label(
                            "也可以把一个或多个 .bnk 文件拖到这里",
                            8.0,
                            400,
                            palette.faint,
                        )
                        .line_height(px(11.0))
                        .text_center()
                        .test_id("bnk-empty-hint"),
                    ),
            ),
        )
}

fn document(state: Workspace, tab: Tab, palette: Palette, width: f32, height: Memo<f32>) -> View {
    let compact = width <= 700.0;
    let medium = width <= 980.0 && !compact;
    let panes = view().min_h(px(0.0)).gap(px(9.0)).test_id("bnk-panes");
    let content = view()
        .test_id("bnk-document")
        .when(!compact, |v| v.flex_1())
        .min_h(px(0.0))
        .min_w(px(0.0))
        .p(px(if compact { 7.0 } else { 11.0 }))
        .gap(px(if compact { 7.0 } else { 9.0 }))
        .child(dynamic(move || banner(&tab.doc.get(), palette, compact)))
        .child(dynamic(move || metrics(&tab.doc.get(), palette, width)))
        .child(if compact {
            panes
                .child(navigation(tab, palette, width))
                .child(
                    browser(tab, palette, width)
                        .h(move || px((height.get() * 0.58).max(360.0)))
                        .flex_shrink_0(),
                )
                .child(inspector(state, tab, palette, true, false).min_h(px(240.0)))
        } else {
            let (cols, rows) = if medium {
                (
                    "minmax(170px, 0.62fr) minmax(300px, 1.38fr)",
                    "minmax(0px, 1fr) minmax(160px, 0.58fr)",
                )
            } else {
                (
                    "minmax(190px, 0.68fr) minmax(340px, 1.65fr) minmax(270px, 0.98fr)",
                    "minmax(0px, 1fr)",
                )
            };
            panes
                .flex_1()
                .grid()
                .grid_template_columns(SharedString::from(cols))
                .grid_template_rows(SharedString::from(rows))
                .child(
                    navigation(tab, palette, width)
                        .col_start(1i16)
                        .row_start(1i16),
                )
                .child(browser(tab, palette, width).col_start(2i16).row_start(1i16))
                .child(
                    inspector(state, tab, palette, false, medium)
                        .col_start(if medium { 1i16 } else { 3 })
                        .col_end(if medium { 3i16 } else { 4 })
                        .row_start(if medium { 2i16 } else { 1 }),
                )
        });
    if compact {
        view()
            .flex_1()
            .min_h(px(0.0))
            .child(scroll().flex_1().min_h(px(0.0)).w_full().child(content))
    } else {
        content
    }
}

fn mixed(base: u32, tint: u32, percent: u32) -> u32 {
    [0, 8, 16].into_iter().fold(0, |out, shift| {
        let a = (base >> shift) & 255;
        let b = (tint >> shift) & 255;
        out | (((a * (100 - percent) + b * percent + 50) / 100) << shift)
    })
}

fn shadow(y: f32, blur: f32, spread: f32, ink: u32) -> BoxShadow {
    BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color: rgba(ink).into(),
        ..Default::default()
    }
}

fn control_shadow(palette: Palette) -> [BoxShadow; 2] {
    let [edge, contact, _] = ui::document_shadow(palette.dark);
    [edge, contact]
}

fn raised_shadow(palette: Palette) -> [BoxShadow; 3] {
    let [edge, _] = control_shadow(palette);
    let (near, far) = if palette.dark {
        (0x00000059, 0x00000073)
    } else {
        (0x141a261a, 0x141a2638)
    };
    [
        edge,
        shadow(4.0, 8.0, -2.0, near),
        shadow(16.0, 32.0, -10.0, far),
    ]
}

fn glyph(path: &str, color: u32, size: f32) -> Svg {
    icon_with_stroke(path, color, size, 2.0)
}

fn banner(doc: &BankDocument, palette: Palette, compact: bool) -> View {
    let (color, bg) = if doc.parse_mode == ParseMode::Strict {
        (palette.accent_text, rgb(palette.accent_soft))
    } else {
        (palette.warning, rgb(palette.warning).alpha(0.13))
    };
    card(palette, 17.0)
        .test_id("bnk-banner")
        .min_h(px(54.0))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .bg(rgb(mixed(palette.surface, palette.warning, 7)))
        .border_color(rgb(mixed(palette.border, palette.warning, 27)))
        .shadow(control_shadow(palette))
        .flex_shrink_0()
        .px(px(10.0))
        .py(px(8.0))
        .child(
            view().w(px(34.0)).h(px(34.0)).flex_shrink_0().rounded(px(11.0))
                .items_center().justify_center().bg(rgb(palette.warning).alpha(0.14))
                .child(glyph(WARNING, palette.warning, 17.0)),
        )
        .child(
            view().flex_1().min_w(px(0.0)).gap(px(2.0))
                .child(label("BNK Archive 目前是实验性功能", 11.0, 820, palette.ink))
                .child((!compact).then(|| label("编辑后会完整重建 BNK，而不是原位修改。未知块会保留；保存前仍请备份并校验游戏内行为。", 9.0, 400, palette.muted).line_height(px(13.05)))),
        )
        .child(
            view().rounded(px(999.0)).px(px(8.0)).py(px(5.0)).flex_shrink_0()
                .bg(bg)
                .child(label(doc.parse_mode.label(), 8.0, 800, color).test_id("bnk-parse-mode")),
        )
}

fn metrics(doc: &BankDocument, palette: Palette, width: f32) -> View {
    let phone = width <= 480.0;
    let size = if phone { 29.0 } else { 33.0 };
    let values = [
        (
            "Wwise 版本",
            doc.bank.version().number().to_string(),
            VERSION,
        ),
        ("数据块", doc.chunks.len().to_string(), CHUNKS),
        ("HIRC 对象", doc.hierarchy.len().to_string(), TREE),
        ("内嵌 WEM", doc.media.len().to_string(), AUDIO),
    ];
    view()
        .test_id("bnk-metrics")
        .grid()
        .grid_cols(if width <= 700.0 { 2 } else { 4 })
        .gap(px(8.0))
        .flex_shrink_0()
        .children(values.into_iter().map(|(name, value, path)| {
            card(palette, 17.0)
                .test_id("bnk-metric")
                .bg(rgb(palette.surface).alpha(0.88))
                .shadow(control_shadow(palette))
                .min_h(px(if phone { 51.0 } else { 58.0 }))
                .px(px(if phone { 8.0 } else { 11.0 }))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    view()
                        .w(px(size))
                        .h(px(size))
                        .rounded(px(11.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .bg(rgb(palette.accent_soft))
                        .child(glyph(path, palette.accent_text, 17.0)),
                )
                .child(
                    view()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(
                            label(name, 8.0, 720, palette.muted)
                                .letter_spacing(px(0.32))
                                .number_of_lines(1),
                        )
                        .child(label(value, 14.0, 800, palette.ink).number_of_lines(1)),
                )
        }))
}

fn section_icon(section: BrowserSection) -> &'static str {
    match section {
        BrowserSection::Overview => BANK,
        BrowserSection::Chunks => CHUNKS,
        BrowserSection::Hierarchy => TREE,
        BrowserSection::Media => AUDIO,
    }
}

fn panel(palette: Palette) -> View {
    card(palette, 20.0)
        .bg(rgb(palette.surface).alpha(0.91))
        .shadow(control_shadow(palette))
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
}

fn heading(palette: Palette, eyebrow: &'static str, title: &'static str) -> View {
    view()
        .h(px(55.0))
        .justify_center()
        .gap(px(3.0))
        .px(px(12.0))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(label(eyebrow, 8.0, 850, palette.accent_text).letter_spacing(px(1.28)))
        .child(label(title, 13.0, 800, palette.ink).number_of_lines(1))
}

fn navigation(tab: Tab, palette: Palette, width: f32) -> View {
    let compact = width <= 700.0;
    let entries = move |sections: &[BrowserSection]| {
        sections
            .iter()
            .copied()
            .map(|section| {
                dynamic(move || {
                    let selected = tab.section.get() == section;
                    let path = section_icon(section);
                    let ink = if selected {
                        palette.accent_text
                    } else {
                        palette.muted
                    };
                    let count = tab.doc.with(|doc| match section {
                        BrowserSection::Overview => "SoundBank 信息".into(),
                        BrowserSection::Chunks => format!("{} 项", doc.chunks.len()),
                        BrowserSection::Hierarchy => format!("{} 项", doc.hierarchy.len()),
                        BrowserSection::Media => format!("{} 项", doc.media.len()),
                    });
                    button(section.label(), move || tab.select_section(section))
                        .test_id("bnk-section")
                        .focusable(true)
                        .flex_shrink_0()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap(px(9.0))
                        .px(px(if compact { 5.0 } else { 8.0 }))
                        .h(px(47.0))
                        .when(compact, |v| v.justify_center())
                        .when(!compact, |v| v.justify_start().w_full())
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(if selected {
                            rgb(mixed(palette.border, palette.accent, 25))
                        } else {
                            rgba(0x00000000)
                        })
                        .bg(if selected {
                            rgb(palette.accent_soft)
                        } else {
                            rgba(0x00000000)
                        })
                        .hover(move |style| {
                            style.bg(rgb(if selected {
                                palette.accent_soft
                            } else {
                                palette.control
                            }))
                        })
                        .accessibility_state(AccessibilityState {
                            selected,
                            ..Default::default()
                        })
                        .child(
                            view()
                                .w(px(30.0))
                                .h(px(30.0))
                                .rounded(px(10.0))
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .bg(if selected {
                                    rgb(palette.accent).alpha(0.14)
                                } else {
                                    rgb(palette.control)
                                })
                                .child(glyph(path, ink, 17.0)),
                        )
                        .child(
                            view()
                                .min_w(px(0.0))
                                .gap(px(2.0))
                                .when(!compact, |v| v.flex_1())
                                .child(label(section.label(), 10.0, 780, ink).number_of_lines(1))
                                .child((!compact).then(|| {
                                    label(count, 8.0, 400, palette.faint).number_of_lines(1)
                                })),
                        )
                        .child((!compact).then(|| glyph(NEXT, palette.faint, 13.0)))
                })
            })
            .collect::<Vec<_>>()
    };
    let panel = panel(palette).test_id("bnk-navigation");
    if compact {
        panel.flex_shrink_0().child(
            view()
                .grid()
                .p(px(7.0))
                .gap(px(4.0))
                .grid_cols(if width <= 480.0 { 2 } else { 4 })
                .children(entries(&SECTIONS)),
        )
    } else {
        panel
            .child(heading(palette, "BANK", "结构"))
            .child(
                scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(view().w_full().p(px(7.0)).children(entries(&SECTIONS))),
            )
            .child(dynamic(move || {
                let doc = tab.doc.get();
                view()
                    .test_id("bnk-bank-identity")
                    .flex_row()
                    .flex_shrink_0()
                    .min_w(px(0.0))
                    .items_center()
                    .gap(px(9.0))
                    .px(px(10.0))
                    .py(px(9.0))
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.control).alpha(0.72))
                    .child(
                        view()
                            .w(px(36.0))
                            .h(px(30.0))
                            .rounded(px(10.0))
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .bg(rgb(mixed(palette.surface, palette.warning, 11)))
                            .child(
                                label("BKHD", 8.0, 900, palette.warning).font_family("monospace"),
                            ),
                    )
                    .child(
                        view()
                            .min_w(px(0.0))
                            .gap(px(2.0))
                            .child(
                                label(doc.name.clone(), 9.0, 700, palette.ink).number_of_lines(1),
                            )
                            .child(
                                label(
                                    format!(
                                        "ID {} · {}",
                                        doc.bank.header.id,
                                        format_bytes(doc.source_bytes.len())
                                    ),
                                    8.0,
                                    400,
                                    palette.faint,
                                )
                                .number_of_lines(1),
                            ),
                    )
            }))
    }
}

fn browser(tab: Tab, palette: Palette, width: f32) -> View {
    panel(palette)
        .when(width > 700.0, |v| v.flex_1())
        .test_id("bnk-browser")
        .child(dynamic(move || {
            let section = tab.section.get();
            if section == BrowserSection::Overview {
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(heading(palette, "BROWSER", section.label()))
                    .child(
                        scroll()
                            .flex_1()
                            .min_h(px(0.0))
                            .child(dynamic(move || overview(&tab.doc.get(), palette))),
                    )
            } else {
                records::list(tab, section, palette, width <= 480.0)
            }
        }))
}

fn overview(doc: &BankDocument, palette: Palette) -> View {
    let mut kinds = BTreeMap::new();
    for summary in &doc.hierarchy {
        *kinds
            .entry(hierarchy_kind_label(summary.kind))
            .or_insert(0_u32) += 1;
    }
    view()
        .p(px(9.0))
        .gap(px(9.0))
        .child(
            properties(
                palette,
                "SoundBank header",
                [
                    ("文件", doc.name.clone()),
                    ("Bank ID", doc.bank.header.id.to_string()),
                    ("语言", doc.bank.header.language.to_string()),
                    ("Wwise 版本", doc.bank.version().number().to_string()),
                    ("源文件大小", format_bytes(doc.source_bytes.len())),
                    ("解析策略", doc.parse_mode.label().into()),
                ],
            )
            .p(px(11.0))
            .test_id("bnk-overview-header"),
        )
        .child(
            section_card(palette, "HIRC composition")
                .p(px(11.0))
                .child(if kinds.is_empty() {
                    label("该 SoundBank 不包含 HIRC 对象。", 9.0, 400, palette.muted).into_element()
                } else {
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(5.0))
                        .children(kinds.into_iter().take(12).map(|(kind, count)| {
                            card(palette, 8.0)
                                .bg(rgb(palette.surface))
                                .flex_row()
                                .items_center()
                                .gap(px(5.0))
                                .px(px(7.0))
                                .py(px(5.0))
                                .child(label(count.to_string(), 8.0, 700, palette.accent_text))
                                .child(label(kind, 8.0, 400, palette.muted))
                        }))
                        .into_element()
                }),
        )
        .child(doc.strict_error.as_ref().map(|error| {
            section_card(palette, "严格解析没有通过")
                .test_id("bnk-fallback")
                .child(label(error.clone(), 11.0, 520, palette.warning))
                .child(label(
                    "当前内容以保留模式载入；未知或异常块会按原始字节保留。",
                    10.0,
                    525,
                    palette.muted,
                ))
        }))
}

fn inspector(state: Workspace, tab: Tab, palette: Palette, compact: bool, split: bool) -> View {
    panel(palette)
        .test_id("bnk-inspector")
        .flex_shrink_0()
        .child(dynamic(move || {
            heading(
                palette,
                "INSPECTOR",
                match tab.selection.get() {
                    BankSelection::Overview => "SoundBank",
                    BankSelection::Chunk(_) => "数据块",
                    BankSelection::Hierarchy { .. } => "HIRC 对象",
                    BankSelection::Media { .. } => "内嵌媒体",
                },
            )
        }))
        .child(if compact {
            view().child(dynamic(move || {
                inspector_content(state, tab, palette, false)
            }))
        } else {
            view()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    scroll()
                        .flex_1()
                        .min_h(px(0.0))
                        .w_full()
                        .child(dynamic(move || {
                            inspector_content(state, tab, palette, split)
                        })),
                )
        })
}

fn inspector_content(state: Workspace, tab: Tab, palette: Palette, split: bool) -> View {
    let content = view()
        .p(px(9.0))
        .gap(px(9.0))
        .when(split, |v| v.grid().grid_cols(2).items_start());
    match tab.selection.get() {
        BankSelection::Overview => content
            // Keep the form mounted when a submission updates the bank.
            .child(dynamic(move || {
                let doc = tab.doc.get();
                properties(
                    palette,
                    "SoundBank",
                    [
                        ("名称", doc.name.clone()),
                        ("版本", doc.bank.version().number().to_string()),
                        (
                            "Header 扩展",
                            format_bytes(doc.bank.header.header_expand.len()),
                        ),
                        ("解析模式", doc.parse_mode.label().into()),
                    ],
                )
            }))
            .child(header_editor(state, tab, palette))
            .child(
                card(palette, 13.0)
                    .test_id("bnk-header-note")
                    .px(px(10.0)).py(px(9.0))
                    .bg(rgb(palette.accent_soft))
                    .border_color(rgb(mixed(palette.border, palette.accent, 18)))
                    .child(label(
                        "BKHD 更改会进入当前标签的待保存状态；版本和 Header 扩展暂不允许从 GUI 修改。",
                        8.0, 400, palette.muted,
                    ).line_height(px(12.0))),
            ),
        BankSelection::Chunk(index) => {
            let doc = tab.doc.get();
            let Some(summary) = doc.chunks.get(index) else {
                return content.child(missing(palette));
            };
            content
                .child(
                    properties(
                        palette,
                        "Chunk",
                        [
                            ("标识", summary.title.clone()),
                            ("顺序", format!("#{}", index + 1)),
                            ("内容", summary.detail.clone()),
                        ],
                    ),
                )
                .child(chunk_content(&doc.bank.chunks[index], palette))
        }
        BankSelection::Hierarchy {
            chunk_index,
            object_index,
        } => {
            let doc = tab.doc.get();
            let Some(object) = hierarchy_object(&doc.bank, chunk_index, object_index) else {
                return content.child(missing(palette));
            };
            content
                .child(
                    properties(
                        palette,
                        "HIRC object",
                        [
                            ("对象 ID", object.id.to_string()),
                            ("类型", hierarchy_kind_label(object.kind).into()),
                            ("类型码", format!("0x{:02X}", object.type_code)),
                            ("摘要", hierarchy_object_detail(object, doc.bank.version())),
                        ],
                    )
                    .test_id("bnk-hirc-properties"),
                )
                .child(
                    hirc_editor(
                        state,
                        tab,
                        palette,
                        (chunk_index, object_index),
                        hierarchy_json(object),
                    ),
                )
        }
        BankSelection::Media {
            index_chunk,
            entry_index,
        } => {
            let doc = tab.doc.get();
            let Some(media) = doc
                .media
                .iter()
                .find(|media| media.index_chunk == index_chunk && media.entry_index == entry_index)
            else {
                return content.child(missing(palette));
            };
            content
                .child(
                    properties(
                        palette,
                        "Embedded WEM",
                        [
                            ("媒体 ID", media.id.to_string()),
                            ("DATA 偏移", media.offset.to_string()),
                            ("大小", format_bytes(media.size as usize)),
                            (
                                "数据状态",
                                if media.data_chunk.is_some() {
                                    "可读取"
                                } else {
                                    "缺少相邻 DATA"
                                }
                                .into(),
                            ),
                        ],
                    )
                    .test_id("bnk-media-properties"),
                )
                .child(media_actions(state, tab, palette, media))
                .child(media_note(palette).when(!split, |v| v.mb(px(9.0))))
        }
    }
}

fn header_editor(state: Workspace, tab: Tab, palette: Palette) -> View {
    let field = |name, value, test| {
        view()
            .grid()
            .grid_template_columns(SharedString::from("minmax(90px, 0.8fr) minmax(0px, 1.2fr)"))
            .items_center()
            .gap(px(9.0))
            .child(label(name, 9.0, 400, palette.muted))
            .child(
                input_field(palette, name, value, || {})
                    .keyboard_type(KeyboardType::Number)
                    .submit_behavior(SubmitBehavior::Submit)
                    .on_submit(move |_: &str| state.edit_header(tab))
                    .text_right()
                    .bg(rgb(palette.card))
                    .border_color(rgb(palette.faint))
                    .rounded(px(12.0))
                    .h(px(40.0))
                    .px(px(20.0))
                    .text_size(px(9.0))
                    .test_id(test)
                    .disabled(move || state.io.busy.get()),
            )
    };
    section_card(palette, "Editable BKHD")
        .test_id("bnk-header-editor")
        .bg(rgb(mixed(palette.control, palette.accent, 5)))
        .border_color(rgb(mixed(palette.border, palette.accent, 22)))
        .gap(px(8.0))
        .child(view().h(px(0.0)).flex_shrink_0())
        .child(field("Bank ID", tab.bank_id, "bnk-bank-id"))
        .child(field("语言 / Language ID", tab.language, "bnk-language"))
        .child(
            button("应用 BKHD 更改", move || state.edit_header(tab))
                .test_id("bnk-header-apply")
                .focusable(true)
                .h(px(34.0))
                .rounded(px(11.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.control))
                .hover(move |s| {
                    s.bg(rgb(palette.accent_soft)).border_color(rgb(mixed(
                        palette.border,
                        palette.accent,
                        28,
                    )))
                })
                .disabled(move || state.io.busy.get())
                .disabled_style(|s| s.opacity(0.45))
                .child(glyph(APPLY, palette.muted, 17.0))
                .child(label("应用 BKHD 更改", 11.0, 760, palette.ink)),
        )
}

fn hirc_editor(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    key: (usize, usize),
    initial: String,
) -> View {
    let initial: Arc<str> = initial.into();
    let baseline = initial.clone();
    let version = signal(0_u32);
    section_card(palette, "Version-aware structure")
        .test_id("bnk-hirc-section")
        .child(dynamic(move || {
            // Do not track draft edits here. Remount only on a deliberate Reset
            // or after the underlying selected object changes.
            version.get();
            let start = tab
                .hirc_drafts
                .with_untracked(|drafts| drafts.get(&key).cloned())
                .unwrap_or_else(|| baseline.clone());
            let baseline = baseline.clone();
            view()
                .w_full()
                .h(px(88.0))
                .min_w(px(0.0))
                .rounded(px(12.0))
                .overflow_hidden()
                .bg(rgb(palette.card))
                .border_1()
                .border_color(rgb(palette.faint))
                .p(px(4.0))
                .test_id("bnk-hirc-editor")
                .focusable(false)
                .child(
                    editor()
                        .default_value(SharedString::from(start.to_string()))
                        .language("json")
                        .accessibility_label("HIRC JSON 编辑器")
                        .soft_wrap(true)
                        .line_numbers(false)
                        .folding(false)
                        .indent_guides(false)
                        .font_size(Points(8.0))
                        .line_height(Points(12.0))
                        .read_only(move || state.io.busy.get())
                        .styles(editor_styles(palette))
                        .on_change(move |text: &SharedString| {
                            tab.hirc_drafts.update(|drafts| {
                                if text.as_str() == baseline.as_ref() {
                                    drafts.remove(&key);
                                } else {
                                    drafts.insert(key, Arc::from(text.as_str()));
                                }
                            });
                        })
                        .size_full(),
                )
        }))
        .child(
            view()
                .test_id("bnk-hirc-actions")
                .flex_row()
                .flex_wrap()
                .justify_end()
                .gap(px(6.0))
                .child(
                    hirc_action(palette, "重置", false, move || {
                        tab.hirc_drafts.update(|drafts| {
                            drafts.remove(&key);
                        });
                        version.update(|count| *count = count.wrapping_add(1));
                    })
                    .test_id("bnk-hirc-reset")
                    .disabled(move || state.io.busy.get()),
                )
                .child(
                    hirc_action(palette, "应用 JSON", true, move || {
                        let draft = tab
                            .hirc_drafts
                            .with_untracked(|drafts| drafts.get(&key).cloned());
                        state.edit_hierarchy(
                            tab,
                            key.0,
                            key.1,
                            draft.as_deref().unwrap_or(&initial),
                        );
                    })
                    .test_id("bnk-hirc-apply")
                    .disabled(move || state.io.busy.get()),
                ),
        )
        .child(
            label(
                "对象会先反序列化并通过 bnk-archive 结构校验，成功后才进入待保存状态。",
                8.0,
                400,
                palette.faint,
            )
            .test_id("bnk-hirc-note")
            .line_height(px(11.6))
            .mt(px(-1.0)),
        )
}

fn hirc_action(
    palette: Palette,
    title: &'static str,
    primary: bool,
    action: impl Fn() + 'static,
) -> View {
    let ink = if primary { 0x17181a } else { palette.muted };
    button(title, action)
        .focusable(true)
        .h(px(34.0))
        .px(px(11.0))
        .gap(px(7.0))
        .rounded(px(11.0))
        .border_1()
        .border_color(if primary {
            rgba(0)
        } else {
            rgb(palette.border)
        })
        .bg(rgb(if primary {
            palette.accent
        } else {
            palette.control
        }))
        .when(primary, |v| {
            v.shadow([shadow(8.0, 22.0, 0.0, (palette.accent << 8) | 0x33)])
                .child(glyph(APPLY, ink, 17.0))
        })
        .hover(|s| s.opacity(0.9))
        .disabled_style(|s| s.opacity(0.45))
        .child(label(title, 11.0, 760, ink).line_height(px(14.0)))
}

fn media_actions(state: Workspace, tab: Tab, palette: Palette, media: &MediaSummary) -> View {
    let disabled = media.data_chunk.is_none() || media.size == 0;
    let blocked = computed(move || disabled || state.io.busy.get());
    let (open, save, replace) = (media.clone(), media.clone(), media.clone());
    view()
        .test_id("bnk-media-actions")
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(
            media_action(
                palette,
                "在 WEM Audio 中打开",
                PLAY,
                true,
                blocked,
                move || state.open_media(tab, open.clone()),
            )
            .test_id("bnk-media-open"),
        )
        .child(
            media_action(palette, "提取 WEM", SAVE_WEM, false, blocked, move || {
                state.export_media(tab, save.clone())
            })
            .test_id("bnk-media-export"),
        )
        .child(
            media_action(palette, "替换 WEM", REPLACE, false, blocked, move || {
                state.replace_media(tab, replace.clone())
            })
            .test_id("bnk-media-replace"),
        )
}

fn media_action(
    palette: Palette,
    title: &'static str,
    path: &'static str,
    primary: bool,
    blocked: Memo<bool>,
    action: impl Fn() + 'static,
) -> View {
    let ink = if primary { 0x17181a } else { palette.muted };
    let background = rgb(if primary {
        palette.accent
    } else {
        palette.control
    });
    let border = if primary {
        rgba(0)
    } else {
        rgb(palette.border)
    };
    let hover_ink = move || {
        rgb(if blocked.get() {
            ink
        } else {
            palette.accent_text
        })
    };
    // One vector, themed by the same NSH group state as its text.
    let icon = ImageSrc::svg_markup(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    ));
    button(title, action)
        .focusable(true)
        .group()
        .w_full()
        .h(px(36.0))
        .px(px(6.0))
        .gap(px(7.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(border)
        .bg(background)
        .when(primary, |v| {
            v.shadow([shadow(8.0, 22.0, 0.0, (palette.accent << 8) | 0x33)])
        })
        .hover(move |style| {
            style.bg(rgb(palette.accent_soft)).border_color(rgb(mixed(
                palette.border,
                palette.accent,
                28,
            )))
        })
        .disabled(move || blocked.get())
        .disabled_style(move |style| style.opacity(0.36).bg(background).border_color(border))
        .child(
            svg(icon)
                .test_id("bnk-media-action-icon")
                .w(px(17.0))
                .h(px(17.0))
                .flex_shrink_0()
                .text_color(rgb(ink))
                .group_hover(move |style| style.text_color(hover_ink)),
        )
        .child(
            label(title, 11.0, 760, ink)
                .line_height(px(14.0))
                .number_of_lines(1)
                .group_hover(move |style| style.text_color(hover_ink)),
        )
}

fn media_note(palette: Palette) -> View {
    card(palette, 13.0)
        .test_id("bnk-media-notice")
        .px(px(10.0))
        .py(px(9.0))
        .bg(rgb(palette.accent_soft))
        .border_color(rgb(mixed(palette.border, palette.accent, 18)))
        .child(
            label(
                "替换时仅重建该 DIDX/DATA 对，并采用 16 字节 WEM 对齐；其他块和媒体顺序保持不变。",
                8.0,
                400,
                palette.muted,
            )
            .test_id("bnk-media-notice-text")
            .w_full()
            .line_height(px(12.0)),
        )
}

fn chunk_content(chunk: &BankChunk, palette: Palette) -> View {
    match chunk {
        BankChunk::MediaIndex(entries) => properties(
            palette,
            "Media index",
            [
                ("条目", entries.len().to_string()),
                (
                    "载荷总量",
                    ui::units(entries.iter().map(|entry| u64::from(entry.size)).sum()),
                ),
            ],
        ),
        BankChunk::MediaData(data) => properties(
            palette,
            "Media data",
            [("原始数据", format_bytes(data.len()))],
        ),
        BankChunk::Plugins(plugins) => properties(
            palette,
            "Plugins",
            std::iter::once(("插件", plugins.len().to_string())).chain(
                plugins
                    .iter()
                    .take(8)
                    .map(|plugin| ("ID", format!("{} · {}", plugin.id, plugin.library))),
            ),
        ),
        BankChunk::GameSynchronization(settings) => properties(
            palette,
            "Game synchronization",
            [
                ("State groups", settings.state_groups.len().to_string()),
                ("Switch groups", settings.switch_groups.len().to_string()),
                (
                    "Game parameters",
                    settings.game_parameters.len().to_string(),
                ),
                ("最大 voices", settings.maximum_voice_instances.to_string()),
            ],
        ),
        BankChunk::Hierarchy(objects) => properties(
            palette,
            "Hierarchy",
            [
                ("对象", objects.len().to_string()),
                (
                    "未知类型",
                    objects
                        .iter()
                        .filter(|object| object.kind == HierarchyKind::Unknown)
                        .count()
                        .to_string(),
                ),
            ],
        ),
        BankChunk::References(refs) => properties(
            palette,
            "References",
            [
                ("记录", refs.entries.len().to_string()),
                ("标记", refs.marker.to_string()),
            ],
        ),
        BankChunk::Environments(_) => {
            note(palette, "ENVS 包含 obstruction 与 occlusion 曲线设置。")
        }
        BankChunk::Platform(platform) => {
            properties(palette, "Platform", [("平台", platform.name.clone())])
        }
        BankChunk::Unknown(raw) => view()
            .gap(px(6.0))
            .child(properties(
                palette,
                "Raw chunk",
                [("原始字节", format_bytes(raw.data.len()))],
            ))
            .child(note(
                palette,
                "未知块会原样保留，实验性界面不会修改其内容。",
            )),
    }
}

fn section_card(palette: Palette, title: &'static str) -> View {
    card(palette, 15.0)
        .bg(rgb(palette.control).alpha(0.65))
        .min_w(px(0.0))
        .p(px(10.0))
        .gap(px(8.0))
        .child(
            label(title.to_ascii_uppercase(), 8.0, 850, palette.accent_text)
                .letter_spacing(px(1.04))
                .line_height(px(10.0)),
        )
}

fn properties(
    palette: Palette,
    title: &'static str,
    facts: impl IntoIterator<Item = (&'static str, String)>,
) -> View {
    let mut facts = facts.into_iter().peekable();
    let rows = std::iter::from_fn(move || {
        let (key, value) = facts.next()?;
        let separator = facts.peek().is_some();
        Some(
            view()
                .grid()
                .grid_template_columns(SharedString::from(
                    "minmax(72px, 0.65fr) minmax(0px, 1.35fr)",
                ))
                .gap(px(10.0))
                .py(px(5.0))
                .when(separator, |v| {
                    v.border_b_1().border_color(rgb(palette.border).alpha(0.68))
                })
                .child(
                    label(key, 9.0, 400, palette.faint)
                        .line_height(px(11.0))
                        .number_of_lines(1),
                )
                .child(
                    label(value, 9.0, 700, palette.ink)
                        .line_height(px(11.0))
                        .text_right()
                        .number_of_lines(1),
                ),
        )
    });
    section_card(palette, title).child(view().gap(px(2.0)).children(rows))
}

fn note(palette: Palette, text: &'static str) -> View {
    card(palette, 10.0)
        .p(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .child(icon(WARNING, palette.warning, 14.0).flex_shrink_0())
        .child(label(text, 10.0, 550, palette.muted).min_w(px(0.0)))
}

fn missing(palette: Palette) -> View {
    note(palette, "所选条目已经不存在。")
}

fn discard(state: Workspace, tab: Tab, palette: Palette) -> Dialog {
    dialog_layer("未保存的修改", move || state.discard.set(None)).child(
        card(palette, 18.0)
            .w_full()
            .max_w(px(400.0))
            .p(px(16.0))
            .gap(px(9.0))
            .test_id("bnk-discard")
            .child(label("未保存的修改", 16.0, 710, palette.ink))
            .child(label(
                format!(
                    "{} 有未保存的修改。要放弃修改并关闭吗？",
                    tab.doc.with_untracked(|doc| doc.name.clone())
                ),
                12.0,
                530,
                palette.muted,
            ))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(7.0))
                    .child(ui::action(palette, "取消", None, false, move || {
                        state.discard.set(None)
                    }))
                    .child(ui::action(palette, "放弃修改", None, true, move || {
                        state.close(tab)
                    })),
            ),
    )
}

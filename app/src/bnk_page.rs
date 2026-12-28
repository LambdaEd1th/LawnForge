use std::{collections::BTreeMap, sync::Arc};

use bnk_archive::{BankChunk, HierarchyKind};
use bnk_tool::model::*;
use nsh_base::editor;
use nsh_core::{element::ImageSrc, keymap::Keystroke, prelude::*};

mod records;

use crate::{
    bnk_workspace::{Tab, Workspace},
    file_io::with_drop,
    ui::editor::editor_styles,
    ui::panels,
    ui::workspace as ui,
    ui::{
        Palette, button, card, dialog, form::input_field, icon, icon_with_stroke, label,
        list::live_rows, mix,
    },
    ui::{
        sections::{Pane, pane_selector},
        studio,
    },
};

const BANK: &str = "M4 7h16v13H4V7M8 7V4h8v3M8 11h8M8 15h5";
const CHUNKS: &str = "M4 4h7v7H4V4M13 4h7v7h-7V4M4 13h7v7H4v-7M13 13h7v7h-7v-7";
const TREE: &str = "M12 4v5M6 14v-2h12v2M4 14h4v6H4v-6M10 14h4v6h-4v-6M16 14h4v6h-4v-6";
const AUDIO: &str =
    "M9 18V5l10-2v13M9 9l10-2M6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6M16 19a3 3 0 1 0 0-6 3 3 0 0 0 0 6";
const OPEN_BNK: &str = "M3 7h5l2 2h11v10H3V7M3 7V5h6l2 2";
const WARNING: &str = "M12 3 2 21h20L12 3M12 9v5M12 17h.01";
const APPLY: &str = "m5 12 4 4L19 6M4 4h16v16H4V4";
const PLAY: &str = "m8 5 11 7-11 7V5";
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
        .px(px(inset))
        .pt(px(if narrow { 2.0 } else { 4.0 }))
        // The narrow shell already leaves a bottom safe margin outside the
        // tool; only one more pixel belongs to the BNK host.
        .pb(px(if narrow { 6.0 } else { 10.0 }))
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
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
        .child(when(
            move || state.active.get().is_some(),
            move || tabs(state, palette, width),
        ))
        .child(
            ui::workspace_card(palette, state.io, "拖放一个或多个 BNK 以打开")
                .test_id("bnk-document-frame")
                .bg(rgb(palette.background))
                .rounded(px(0.0))
                .border(px(0.0))
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => document(state, tab, palette, width, height),
                    None => empty(state, palette),
                }))
                .child(ui::board_status(state.io, palette, "bnk-status")),
        )
        .child(dynamic(move || {
            state.discard.get().map(|tab| discard(state, tab, palette))
        }));
    with_drop(page, "bnk-workspace", state.io, move |files| {
        state.drop_files(files)
    })
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    use crate::ui::commands as bar;
    ui::tab_row(
        palette,
        each(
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
        ),
        ui::add_tab(palette, move || state.choose())
            .test_id("bnk-open-tab")
            .disabled(move || state.io.busy.get()),
    )
    .mx(px(2.0))
    .child(bar::group(state.active, move |tab, row| {
        row.child(
            bar::command(
                palette,
                "bnk-quick-check",
                nsh_core::t!("desk-validate"),
                bar::CHECK,
                bar::Action::First,
                move || state.validate(tab),
            )
            .disabled(move || state.io.busy.get()),
        )
        .child(
            bar::command(
                palette,
                "bnk-quick-save",
                nsh_core::t!("desk-rebuild"),
                "M12 3 3 8l9 5 9-5-9-5ZM3 12l9 5 9-5M3 16l9 5 9-5",
                bar::Action::Primary,
                move || state.save(tab),
            )
            .disabled(move || state.io.busy.get()),
        )
    }))
}

fn empty(state: Workspace, palette: Palette) -> View {
    use crate::ui::launch::{self, AppRoute};
    launch::landing(
        palette,
        AppRoute::Bnk,
        "bnk-empty-mark",
        view()
            .test_id("bnk-empty")
            .child(launch::title(palette, "打开 Wwise BNK").test_id("bnk-empty-heading"))
            .child(
                launch::description(
                    palette,
                    "浏览并编辑 BKHD、版本化 HIRC 结构和内嵌 WEM，再重建为新的 SoundBank。",
                )
                .test_id("bnk-empty-description"),
            )
            .child(
                view()
                    .test_id("bnk-empty-warning")
                    .w_full()
                    .max_w(px(430.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .rounded(px(16.0))
                    .bg(rgb(mix(palette.tool_surface(), palette.warning, 10)))
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(glyph(WARNING, palette.warning, 21.0))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(3.0))
                            .child(
                                label("实验性功能 · 请保留原文件备份", 13.0, 650, palette.warning)
                                    .test_id("bnk-empty-kicker"),
                            )
                            .child(label(
                                "部分插件私有数据只能保留，尚不能进行语义编辑。",
                                12.0,
                                400,
                                palette.muted,
                            )),
                    ),
            )
            .child(
                launch::action(palette, "选择 BNK", Some(OPEN_BNK), true, move || {
                    state.choose()
                })
                .mt(px(8.0))
                .test_id("bnk-open")
                .disabled(move || state.io.busy.get()),
            )
            .child(
                launch::note(palette, "也可以把一个或多个 .bnk 文件拖到这里")
                    .test_id("bnk-empty-hint"),
            ),
    )
}

fn document(state: Workspace, tab: Tab, palette: Palette, width: f32, height: Memo<f32>) -> View {
    let compact = width <= 700.0;
    let panes = view().min_h(px(0.0)).test_id("bnk-panes");
    let mode = signal(Pane::All);
    let content = view()
        .test_id("bnk-document")
        .when(!compact, |s| s.flex_1())
        .min_h(px(0.0))
        .min_w(px(0.0))
        .pb(px(8.0))
        .gap(px(9.0))
        .child(dynamic(move || banner(&tab.doc.get(), palette, compact)))
        .child(if compact {
            navigation(tab, palette, width)
                .style_when(move || mode.get() == Pane::Inspector, |s| s.hidden())
        } else {
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .flex_shrink_0()
                .child(navigation(tab, palette, width).flex_1().min_w(px(0.0)))
                .child(panels::toggle(
                    palette,
                    "bnk-toggle-details",
                    nsh_core::t!("desk-details"),
                    panels::DETAILS,
                    state.show_details,
                ))
        })
        .child(if compact {
            panes
                .gap(px(9.0))
                .child(
                    browser(tab, palette, width)
                        .style_when(move || mode.get() == Pane::Inspector, |s| s.hidden())
                        .h(move || px((height.get() * 0.58).max(360.0)))
                        .flex_shrink_0(),
                )
                .child(
                    inspector(state, tab, palette, true)
                        .style_when(move || !mode.get().shows(Pane::Inspector), |s| s.hidden())
                        .min_h(px(240.0)),
                )
        } else {
            let available = width - if width <= 720.0 { 12.0 } else { 20.0 };
            let info = panels::Panel::new("panels/bnk-details-width", 305.0, 580.0);
            let right = panels::Layout::new(
                move || available,
                if width <= 815.0 { 350.0 } else { 470.0 },
                || None,
                move || {
                    state
                        .show_details
                        .get()
                        .then(|| info.request(available * 0.38))
                },
            )
            .right(info);
            panes
                .flex_1()
                .flex_row()
                .child(browser(tab, palette, width))
                .child(right.divider(palette, "bnk-inspector-splitter"))
                .child(right.dock(inspector(state, tab, palette, false).flex_1()))
        });
    if compact {
        let scroll_ref = element_ref();
        effect(move || {
            mode.get();
            tab.section.get();
            after_answer(move || scroll_ref.scroll_to(point(px(0.0), px(0.0)), false));
        });
        view()
            .flex_1()
            .min_h(px(0.0))
            .child(view().pb(px(7.0)).child(pane_selector(
                palette,
                mode,
                [
                    (Pane::All, "bnk-view-all", "tools-all"),
                    (Pane::Content, "bnk-view-browser", "desk-browse"),
                    (Pane::Inspector, "bnk-view-properties", "desk-details"),
                ],
            )))
            .child(
                scroll()
                    .element_ref(&scroll_ref)
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(content),
            )
    } else {
        content
    }
}

fn glyph(path: &str, color: u32, size: f32) -> Svg {
    icon_with_stroke(path, color, size, 2.0)
}

fn banner(doc: &BankDocument, p: Palette, compact: bool) -> View {
    let strict = doc.parse_mode == ParseMode::Strict;
    let (ink, fill) = if strict {
        (p.on_soft, p.accent_soft)
    } else {
        (p.warning, mix(p.tool_surface(), p.warning, 13))
    };
    view()
        .test_id("bnk-banner")
        .min_h(px(48.0))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .rounded(px(18.0))
        .bg(rgb(mix(p.tool_surface(), p.warning, 7)))
        .flex_shrink_0()
        .px(px(12.0))
        .py(px(9.0))
        .child(
            view()
                .size(px(34.0))
                .flex_shrink_0()
                .rounded(px(12.0))
                .items_center()
                .justify_center()
                .bg(rgb(mix(p.tool_surface(), p.warning, 14)))
                .child(glyph(WARNING, p.warning, 19.0)),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(label(nsh_core::t!("studio-bnk-backup"), 13.0, 620, p.ink))
                .child((!compact).then(|| {
                    label(nsh_core::t!("studio-bnk-rebuild"), 12.0, 460, p.muted)
                        .line_height(px(16.0))
                })),
        )
        .child(
            view()
                .rounded_full()
                .px(px(10.0))
                .py(px(6.0))
                .flex_shrink_0()
                .bg(rgb(fill))
                .child(label(doc.parse_mode.label(), 12.0, 620, ink).test_id("bnk-parse-mode")),
        )
}

fn section_icon(section: BrowserSection) -> &'static str {
    match section {
        BrowserSection::Overview => BANK,
        BrowserSection::Chunks => CHUNKS,
        BrowserSection::Hierarchy => TREE,
        BrowserSection::Media => AUDIO,
    }
}

fn panel(p: Palette) -> View {
    studio::surface(p).overflow_hidden()
}

fn navigation(tab: Tab, p: Palette, width: f32) -> View {
    view()
        .test_id("bnk-navigation")
        .grid()
        .grid_cols(if width <= 620.0 { 2 } else { 4 })
        .gap(px(6.0))
        .flex_shrink_0()
        .children(SECTIONS.map(|section| {
            dynamic(move || {
                let count = tab.doc.with(|doc| match section {
                    BrowserSection::Overview => format!("v{}", doc.bank.version().number()),
                    BrowserSection::Chunks => doc.chunks.len().to_string(),
                    BrowserSection::Hierarchy => doc.hierarchy.len().to_string(),
                    BrowserSection::Media => doc.media.len().to_string(),
                });
                studio::category(
                    p,
                    section.label(),
                    section_icon(section),
                    count,
                    move || tab.section.get() == section,
                    move || tab.select_section(section),
                )
                .test_id("bnk-section")
            })
        }))
}

fn browser(tab: Tab, palette: Palette, width: f32) -> View {
    panel(palette)
        .when(width > 700.0, |v| v.flex_1())
        .test_id("bnk-browser")
        .child(dynamic(move || {
            let section = tab.section.get();
            if section == BrowserSection::Overview {
                view().flex_1().min_h(px(0.0)).child(
                    scroll()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(dynamic(move || overview(tab, &tab.doc.get(), palette))),
                )
            } else {
                records::list(
                    tab,
                    section,
                    palette,
                    width <= 480.0 || (700.0..=815.0).contains(&width),
                )
            }
        }))
}

fn overview(tab: Tab, doc: &BankDocument, palette: Palette) -> View {
    let mut kinds = BTreeMap::new();
    for summary in &doc.hierarchy {
        *kinds
            .entry(hierarchy_kind_label(summary.kind))
            .or_insert(0_u32) += 1;
    }
    let mut chunks = doc.chunks.iter().collect::<Vec<_>>();
    chunks.sort_by_key(|chunk| std::cmp::Reverse(chunk.size));
    let scale = chunks.first().map_or(0, |chunk| chunk.size);
    let short = || window().width.0 <= 560.0;
    view()
        .p(move || px(if short() { 13.0 } else { 18.0 }))
        .min_w(px(0.0))
        .gap(px(16.0))
        .child(studio::identity(
            palette,
            crate::navigation::AppRoute::Bnk,
            "bnk-bank-identity",
            doc.name.clone(),
            format!(
                "Wwise {}  ·  {}  ·  {}",
                doc.bank.version().number(),
                format_bytes(doc.source_bytes.len()),
                doc.parse_mode.label()
            ),
        ))
        .child(
            view()
                .test_id("bnk-overview-header")
                .grid()
                .grid_cols(2)
                .gap(px(6.0))
                .children(
                    [
                        ("Bank ID", doc.bank.header.id),
                        ("语言", doc.bank.header.language),
                    ]
                    .map(|(key, value)| {
                        view()
                            .rounded(px(14.0))
                            .bg(rgb(palette.surface))
                            .px(px(13.0))
                            .py(px(10.0))
                            .gap(px(3.0))
                            .child(label(key, 12.0, 520, palette.muted))
                            .child(label(value.to_string(), 17.0, 650, palette.ink).truncate())
                    }),
                ),
        )
        .child(studio::heading(
            palette,
            CHUNKS,
            nsh_core::t!("studio-chunk-size"),
        ))
        .child(view().test_id("bnk-overview-chunks").gap(px(4.0)).children(
            chunks.into_iter().take(8).map(|chunk| {
                let index = chunk.index;
                let title = chunk.title.clone();
                button(title.clone(), move || {
                    batch(|| {
                        tab.select_section(BrowserSection::Chunks);
                        tab.selection.set(BankSelection::Chunk(index));
                        tab.query.set(title.clone());
                    })
                })
                .test_id("bnk-overview-chunk")
                .focusable(true)
                .gap(px(10.0))
                .rounded(px(13.0))
                .px(px(10.0))
                .h(px(43.0))
                .bg(rgb(palette.surface))
                .hover(move |s| s.bg(rgb(palette.control_hover)))
                .child(
                    label(chunk.title.clone(), 13.0, 650, palette.ink)
                        .w(px(62.0))
                        .truncate(),
                )
                .child(view().flex_1().min_w(px(0.0)).child(studio::meter(
                    palette,
                    chunk.size,
                    scale,
                    palette.accent,
                )))
                .child(
                    label(ui::units(chunk.size), 12.0, 550, palette.muted)
                        .text_right()
                        .w(px(79.0))
                        .truncate(),
                )
                .child(glyph(NEXT, palette.muted, 15.0))
            }),
        ))
        .child(studio::heading(palette, TREE, "HIRC"))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .child(
                    kinds.is_empty().then(|| {
                        label("该 SoundBank 不包含 HIRC 对象。", 13.0, 440, palette.muted)
                    }),
                )
                .children(kinds.into_iter().map(|(kind, count)| {
                    studio::action(
                        palette,
                        format!("{kind}  {count}"),
                        studio::FILTER,
                        false,
                        move || {
                            batch(|| {
                                tab.select_section(BrowserSection::Hierarchy);
                                tab.query.set(kind.to_string());
                                let doc = tab.doc.get_untracked();
                                if let Some(first) = visible_rows(
                                    &doc,
                                    BrowserSection::Hierarchy,
                                    kind,
                                    tab.sort.get_untracked(),
                                    0,
                                )
                                .0
                                .first()
                                {
                                    tab.selection.set(first.selection);
                                }
                            })
                        },
                    )
                    .test_id("bnk-overview-kind")
                })),
        )
        .child(doc.strict_error.as_ref().map(|error| {
            section_card(palette, "严格解析没有通过")
                .test_id("bnk-fallback")
                .child(label(error.clone(), 11.0, 520, palette.warning))
                .child(label(
                    "当前内容以保留模式载入；未知或异常块会按原始字节保留。",
                    11.0,
                    525,
                    palette.muted,
                ))
        }))
}

fn inspector(state: Workspace, tab: Tab, palette: Palette, compact: bool) -> View {
    panel(palette)
        .test_id("bnk-inspector")
        .flex_shrink_0()
        .child(dynamic(move || {
            let (glyph, title) = match tab.selection.get() {
                BankSelection::Overview => (BANK, "SoundBank"),
                BankSelection::Chunk(_) => (CHUNKS, "数据块"),
                BankSelection::Hierarchy { .. } => (TREE, "HIRC 对象"),
                BankSelection::Media { .. } => (AUDIO, "内嵌媒体"),
            };
            studio::heading(palette, glyph, title)
                .mx(px(16.0))
                .mt(px(16.0))
                .mb(px(5.0))
        }))
        .child(if compact {
            view().child(dynamic(move || inspector_content(state, tab, palette)))
        } else {
            view().flex_1().min_h(px(0.0)).child(
                scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(dynamic(move || inspector_content(state, tab, palette))),
            )
        })
}

fn inspector_content(state: Workspace, tab: Tab, palette: Palette) -> View {
    let content = view().p(px(9.0)).gap(px(9.0));
    match tab.selection.get() {
        BankSelection::Overview => content
            // Keep the form mounted when a submission updates the bank.
            .child(dynamic(move || {
                let doc = tab.doc.get();
                studio::fact(palette,"Header 扩展",format_bytes(doc.bank.header.header_expand.len())).mx(px(8.0))
            }))
            .child(header_editor(state, tab, palette))
            .child(
                card(palette, 13.0)
                    .test_id("bnk-header-note")
                    .px(px(10.0)).py(px(9.0))
                    .bg(rgb(palette.accent_soft))
                    .border_color(rgb(mix(palette.border, palette.accent, 18)))
                    .child(label(
                        "BKHD 更改会进入当前标签的待保存状态；版本和 Header 扩展暂不允许从 GUI 修改。",
                        11.0, 400, palette.muted,
                    ).line_height(px(14.0))),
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
                .child(media_note(palette).mb(px(9.0)))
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
            .child(label(name, 11.0, 400, palette.muted))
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
                    .text_size(px(14.0))
                    .test_id(test)
                    .disabled(move || state.io.busy.get()),
            )
    };
    section_card(palette, "BKHD")
        .test_id("bnk-header-editor")
        .bg(rgb(mix(palette.control, palette.accent, 5)))
        .border_color(rgb(mix(palette.border, palette.accent, 22)))
        .gap(px(8.0))
        .child(view().h(px(0.0)).flex_shrink_0())
        .child(field("Bank ID", tab.bank_id, "bnk-bank-id"))
        .child(field("语言 / Language ID", tab.language, "bnk-language"))
        .child(
            studio::action(palette, "应用 BKHD 更改", APPLY, true, move || {
                state.edit_header(tab)
            })
            .test_id("bnk-header-apply")
            .disabled(move || state.io.busy.get()),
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
    section_card(palette, "HIRC JSON")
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
                .h(|| px((window().height.0 * 0.26).clamp(170.0, 340.0)))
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
                        .font_size(Points(13.0))
                        .line_height(Points(20.0))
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
                11.0,
                400,
                palette.faint,
            )
            .test_id("bnk-hirc-note")
            .line_height(px(14.0))
            .mt(px(-1.0)),
        )
}

fn hirc_action(
    palette: Palette,
    title: &'static str,
    primary: bool,
    action: impl Fn() + 'static,
) -> View {
    studio::action(
        palette,
        title,
        if primary { APPLY } else { studio::UNDO },
        primary,
        action,
    )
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
        .h(px(40.0))
        .px(px(9.0))
        .gap(px(7.0))
        .rounded(px(20.0))
        .border_1()
        .border_color(border)
        .bg(background)
        .hover(move |style| {
            style.bg(rgb(palette.accent_soft)).border_color(rgb(mix(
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
            label(title, 13.0, 620, ink)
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
        .border_color(rgb(mix(palette.border, palette.accent, 18)))
        .child(
            label(
                "替换时仅重建该 DIDX/DATA 对，并采用 16 字节 WEM 对齐；其他块和媒体顺序保持不变。",
                11.0,
                400,
                palette.muted,
            )
            .test_id("bnk-media-notice-text")
            .w_full()
            .line_height(px(14.0)),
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
    view()
        .min_w(px(0.0))
        .rounded(px(17.0))
        .bg(rgb(palette.surface))
        .p(px(12.0))
        .gap(px(8.0))
        .child(label(title, 14.0, 630, palette.ink))
}

fn properties(
    p: Palette,
    title: &'static str,
    facts: impl IntoIterator<Item = (&'static str, String)>,
) -> View {
    section_card(p, title).child(
        view().children(
            facts
                .into_iter()
                .map(|(key, value)| studio::fact(p, key, value)),
        ),
    )
}

fn note(palette: Palette, text: &'static str) -> View {
    card(palette, 10.0)
        .p(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .child(icon(WARNING, palette.warning, 14.0).flex_shrink_0())
        .child(label(text, 11.0, 550, palette.muted).min_w(px(0.0)))
}

fn missing(palette: Palette) -> View {
    note(palette, "所选条目已经不存在。")
}

fn discard(state: Workspace, tab: Tab, palette: Palette) -> Dialog {
    let name = tab.doc.with_untracked(|doc| doc.name.clone());
    dialog::discard(
        palette,
        "bnk-discard",
        "未保存的修改",
        format!("{name} 有未保存的修改。要放弃修改并关闭吗？"),
        "放弃修改",
        move || state.discard.set(None),
        move || state.close(tab),
    )
}

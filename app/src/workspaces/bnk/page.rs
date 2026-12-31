use lawnforge_handoff::ToolKind;
mod editing;
mod inspector;
mod overview;

use editing::{header_editor, hirc_editor, media_actions, media_note};
use inspector::inspector;
use overview::overview;

use super::workspace::{Tab, Workspace, labels::hierarchy_object_detail};
use std::{collections::BTreeMap, sync::Arc};

use bnk_tool::model::*;
use nsh_base::editor;
use nsh_core::{element::ImageSrc, keymap::Keystroke, prelude::*};
use wwise_bnk::{BankChunk, HierarchyKind};

mod links;
mod records;

use crate::{
    file_io::with_drop,
    ui::editor::editor_styles,
    ui::panels,
    ui::workspace as ui,
    ui::{
        Palette, button, card, dialog, form, icon, icon_with_stroke, label, list::live_rows, mix,
    },
    ui::{
        sections::{Pane, secondary_pane_selector},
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

pub(crate) fn page(
    state: Workspace,
    palette: Palette,
    width: Memo<f32>,
    viewport: Memo<f32>,
    height: Memo<f32>,
) -> View {
    let inset = move || {
        px(if width.get() <= 480.0 {
            5.0
        } else if width.get() <= 720.0 {
            6.0
        } else {
            10.0
        })
    };
    let narrow = computed(move || viewport.get() <= 720.0);
    let compact = computed(move || width.get() <= 700.0);
    let page = view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .gap(move || px(if narrow.get() { 7.0 } else { 10.0 }))
        .px(inset)
        .pt(move || px(if narrow.get() { 2.0 } else { 4.0 }))
        // The narrow shell already leaves a bottom safe margin outside the
        // tool; only one more pixel belongs to the BNK host.
        .pb(move || px(if narrow.get() { 6.0 } else { 10.0 }))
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
            ui::workspace_card(palette, state.io, "launch.bnk-drop")
                .test_id("bnk-document-frame")
                .bg(rgb(palette.background))
                .rounded(px(0.0))
                .border(px(0.0))
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => document(state, tab, palette, width, height, compact.get()),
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

fn tabs(state: Workspace, palette: Palette, width: Memo<f32>) -> View {
    let tab_layout = crate::ui::document_tabs::Layout::new(width);
    use crate::ui::commands as bar;
    ui::tab_row(
        palette,
        tab_layout,
        each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let tab = tab.get_untracked();
                dynamic(move || {
                    ui::file_tab(
                        palette,
                        tab_layout,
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
    use crate::ui::launch;
    launch::landing(
        palette,
        ToolKind::Bnk,
        "bnk-empty-mark",
        view()
            .test_id("bnk-empty")
            .child(
                launch::title(palette, nsh_core::t!("launch.bnk-title"))
                    .test_id("bnk-empty-heading"),
            )
            .child(
                launch::description(palette, nsh_core::t!("launch.bnk-intro"))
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
                                label(
                                    nsh_core::t!("launch.bnk-warning"),
                                    13.0,
                                    650,
                                    palette.warning,
                                )
                                .test_id("bnk-empty-kicker"),
                            )
                            .child(label(
                                nsh_core::t!("launch.bnk-limit"),
                                12.0,
                                400,
                                palette.muted,
                            )),
                    ),
            )
            .child(
                launch::action(
                    palette,
                    nsh_core::t!("launch.bnk-open"),
                    Some(OPEN_BNK),
                    true,
                    move || state.choose(),
                )
                .mt(px(8.0))
                .test_id("bnk-open")
                .disabled(move || state.io.busy.get()),
            )
            .child(
                launch::note(palette, nsh_core::t!("launch.bnk-hint")).test_id("bnk-empty-hint"),
            ),
    )
}

fn document(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    width: Memo<f32>,
    height: Memo<f32>,
    compact: bool,
) -> View {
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
                    browser(state, tab, palette, width, compact)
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
            let available = move || width.get() - if width.get() <= 720.0 { 12.0 } else { 20.0 };
            let info = panels::Panel::new("panels/bnk-details-width", 305.0, 580.0);
            let right = panels::Layout::responsive(
                available,
                move || if width.get() <= 815.0 { 350.0 } else { 470.0 },
                || None,
                move || {
                    state
                        .show_details
                        .get()
                        .then(|| info.request(available() * 0.38))
                },
            )
            .right(info);
            panes
                .flex_1()
                .flex_row()
                .child(browser(state, tab, palette, width, compact))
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
            .child(view().pb(px(7.0)).child(secondary_pane_selector(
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
                .child(
                    label(nsh_core::t!(doc.parse_mode.label_key()), 12.0, 620, ink)
                        .test_id("bnk-parse-mode"),
                ),
        )
}

fn section_label(tab: Tab, section: BrowserSection) -> String {
    if section == BrowserSection::Media
        && tab
            .index
            .with(|i| i.media.last().is_some_and(MediaSummary::streamed))
    {
        nsh_core::t!("bnk.all-media")
    } else {
        nsh_core::t!(section.label_key())
    }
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

fn navigation(tab: Tab, p: Palette, width: Memo<f32>) -> View {
    view()
        .test_id("bnk-navigation")
        .grid()
        .grid_cols(4)
        .style_when(move || width.get() <= 620.0, |s| s.grid_cols(2))
        .gap(px(6.0))
        .flex_shrink_0()
        .children(SECTIONS.map(|section| {
            dynamic(move || {
                let count = tab.index.with(|doc| match section {
                    BrowserSection::Overview => {
                        format!("v{}", tab.doc.get().bank.version().number())
                    }
                    BrowserSection::Chunks => doc.chunks.len().to_string(),
                    BrowserSection::Hierarchy => doc.hierarchy.len().to_string(),
                    BrowserSection::Media => doc.media.len().to_string(),
                });
                studio::category(
                    p,
                    section_label(tab, section),
                    section_icon(section),
                    count,
                    move || tab.section.get() == section,
                    move || tab.select_section(section),
                )
                .test_id("bnk-section")
            })
        }))
}

fn browser(state: Workspace, tab: Tab, palette: Palette, width: Memo<f32>, compact: bool) -> View {
    let phone = computed(move || {
        let w = width.get();
        w <= 480.0 || (700.0..=815.0).contains(&w)
    });
    panel(palette)
        .when(!compact, |v| v.flex_1())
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
                records::list(state, tab, section, palette, phone)
            }
        }))
}

fn section_card(palette: Palette, title: impl Into<SharedString>) -> View {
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
    title: impl Into<SharedString>,
    facts: impl IntoIterator<Item = (String, String)>,
) -> View {
    section_card(p, title).child(
        view().children(
            facts
                .into_iter()
                .map(|(key, value)| studio::fact(p, key, value)),
        ),
    )
}

fn note(palette: Palette, text: impl Into<SharedString>) -> View {
    card(palette, 10.0)
        .p(px(8.0))
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .child(icon(WARNING, palette.warning, 14.0).flex_shrink_0())
        .child(label(text, 11.0, 550, palette.muted).min_w(px(0.0)))
}

fn missing(palette: Palette) -> View {
    note(palette, nsh_core::t!("bnk.gone"))
}

fn discard(state: Workspace, tab: Tab, palette: Palette) -> Dialog {
    let name = tab.doc.with_untracked(|doc| doc.name.clone());
    dialog::discard(
        palette,
        "bnk-discard",
        nsh_core::t!("common.unsaved"),
        nsh_core::t!("common.close-unsaved", name = name),
        nsh_core::t!("common.discard"),
        move || state.discard.set(None),
        move || state.close(tab),
    )
}

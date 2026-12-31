use lawnforge_handoff::ToolKind;
mod editor;
mod encoding;

use editor::editor_card;
use encoding::{encoding, pipeline};

use super::workspace::{Confirmation, TextTab, Workspace};
use crate::ui::{sections::Sections, studio};
use compiled_text_tool::model::{SourceKind, compiled_output_name};
use compiled_text_tool::processing::HeaderVariant;
use nsh_core::{LiveRegion, element::AutoFill, keymap::Keystroke, prelude::*};

use crate::{
    file_io::with_drop,
    ui::dialog,
    ui::editor::editor_styles,
    ui::workspace::{self as ui, FILE, SETTINGS},
    ui::{Palette, button, card, icon, label},
};

const KEY: &str = "M15 11a4 4 0 1 0-4-4 4 4 0 0 0 4 4Zm-3-1-8 8v3h3v-2h2v-2l4-4";
const NEW: &str = "M6 3h8l4 4v14H6zM14 3v5h5M12 11v7M8.5 14.5h7";
const PIPE: &str = "M3 7h4c5 0 5 10 10 10h4M3 17h4c5 0 5-10 10-10h4m-3-3 3 3-3 3m0 4 3 3-3 3";

const EXPORT_TEXT: &str = "M5 4h14v16H5zM8 8h8M8 12h8M8 16h5";
const EXPORT_BINARY: &str = "M12 3v12M7 10l5 5 5-5M5 20h14";
const LOCK: &str = "M7 11V8a5 5 0 0 1 10 0v3M5 11h14v10H5z";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Desktop,
    SplitBelow,
    Compact,
    Phone,
}

impl Layout {
    fn at(viewport: f32) -> Self {
        if viewport <= 480.0 {
            Self::Phone
        } else if viewport <= 720.0 {
            Self::Compact
        } else if viewport <= 980.0 {
            Self::SplitBelow
        } else {
            Self::Desktop
        }
    }

    fn compact(self) -> bool {
        matches!(self, Self::Compact | Self::Phone)
    }
}

pub(crate) fn page(
    state: Workspace,
    shown: Memo<bool>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
) -> View {
    let sections = Sections::new();
    let layout = computed(move || Layout::at(viewport.get()));
    let panel = ui::workspace_card(Palette::current(), state.io, "launch.compiled-drop")
        .test_id("compiled-document-card")
        .relative()
        .rounded(px(0.0))
        .border(px(0.0))
        .bg(|| rgb(Palette::current().background))
        .child(when(
            move || state.active.get().is_none(),
            move || dynamic(move || empty(state, Palette::current())),
        ))
        .child(each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let tab = tab.get_untracked();
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .min_w(px(0.0))
                    .style_with(move |style| {
                        if state.active.get() == Some(tab) {
                            style.flex().flex_col()
                        } else {
                            style.hidden()
                        }
                    })
                    .child(document(sections, state, tab, layout, viewport_height))
            },
        ))
        .child(dynamic(move || {
            view()
                .test_id("compiled-status")
                .flex_shrink_0()
                .child(ui::board_status(
                    state.io,
                    Palette::current(),
                    "compiled-message",
                ))
        }))
        .child(when(
            move || shown.get() && state.io.busy.get(),
            || dynamic(|| busy_overlay(Palette::current())),
        ));
    let page = ui::frame()
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
        .style_with(move |style| {
            if shown.get() {
                style.flex().flex_col()
            } else {
                style.hidden()
            }
        })
        .capture_keys(KeyCapture::keys(
            ["cmd+o", "ctrl+o", "cmd+s", "ctrl+s"]
                .into_iter()
                .filter_map(|key| Keystroke::parse_with(key, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if shown.get() && (event.modifiers.cmd || event.modifiers.ctrl) && !event.modifiers.alt
            {
                match event.key.as_str() {
                    "o" | "O" => state.choose(),
                    "s" | "S" => {
                        if let Some(tab) = state.active.get_untracked() {
                            let compiled = tab.model.with_untracked(|m| m.encoded_current());
                            state.export(tab, compiled);
                        }
                    }
                    _ => {}
                }
            }
        })
        .child(when(
            move || !state.tabs.with(|tabs| tabs.is_empty()),
            move || {
                dynamic(move || {
                    tabs(state, Palette::current(), viewport)
                        .child(sections.text(Palette::current()))
                })
            },
        ))
        .child(panel)
        .child(dynamic(move || {
            if !shown.get() {
                return None;
            }
            state
                .confirmation
                .get()
                .map(|change| confirm(state, Palette::current(), change))
        }));
    with_drop(page, "compiled-workspace", state.io, move |files| {
        state.load(files)
    })
}

fn busy_overlay(palette: Palette) -> View {
    view()
        .test_id("compiled-busy")
        .role(AccessibilityRole::Summary)
        .accessibility_live_region(|| LiveRegion::Polite)
        .absolute()
        .inset_0()
        .z_index(8)
        .rounded(px(24.0))
        .bg(dialog::scrim())
        .items_center()
        .justify_center()
        .child(
            ui::busy_badge(palette)
                .child(
                    view()
                        .test_id("compiled-busy-spinner")
                        .accessibility_elements_hidden(true)
                        .size(px(15.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .border_2()
                        .border_color(rgb(palette.border))
                        .border_t_color(rgb(palette.accent))
                        .animation(KeyframeAnimation::new(Keyframes::Spin).duration(800.0)),
                )
                .child(
                    label(
                        nsh_core::t!("converter.compiled-busy"),
                        13.0,
                        600,
                        palette.ink,
                    )
                    .test_id("compiled-busy-label"),
                ),
        )
}

fn tabs(state: Workspace, palette: Palette, width: Memo<f32>) -> View {
    let tab_layout = crate::ui::document_tabs::Layout::new(width);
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
                        tab.model.with(|doc| doc.name.clone()),
                        state.active.get() == Some(tab),
                        (!tab.model.with(|doc| doc.encoded_current()))
                            .then_some(ui::TabChange::Pending),
                        move || state.active.set(Some(tab)),
                        move || state.request(Confirmation::Close(tab)),
                    )
                })
            },
        ),
        view()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .gap(px(1.0))
            .child(
                button(nsh_core::t!("launch.compiled-new"), move || state.blank())
                    .test_id("compiled-blank-tab")
                    .w(px(crate::ui::target_size(34.0)))
                    .h(px(crate::ui::target_size(32.0)))
                    .flex_shrink_0()
                    .focusable(true)
                    .rounded_t(px(10.0))
                    .hover(move |style| style.bg(rgb(palette.accent_soft)))
                    .focus_visible(move |style| {
                        style
                            .inset_ring(px(2.0))
                            .inset_ring_color(rgb(palette.accent_text))
                    })
                    .disabled(move || state.io.busy.get())
                    .disabled_style(|style| style.opacity(0.38))
                    .child(icon(NEW, palette.muted, 14.0)),
            )
            .child(
                ui::add_tab(palette, move || state.choose())
                    .test_id("compiled-open-tab")
                    .ml(px(3.0))
                    .disabled(move || state.io.busy.get()),
            ),
    )
}

fn empty(state: Workspace, palette: Palette) -> View {
    use crate::ui::launch;
    let busy = move || state.io.busy.get();
    let open = launch::action(
        palette,
        nsh_core::t!("desk-open"),
        Some(ui::OPEN_FOLDER),
        true,
        move || state.choose(),
    )
    .disabled(busy)
    .test_id("compiled-open");
    let new = launch::action(
        palette,
        nsh_core::t!("launch.compiled-new"),
        Some(NEW),
        false,
        move || state.blank(),
    )
    .disabled(busy)
    .test_id("compiled-blank");
    let caption = nsh_core::t!("launch.compiled-intro");
    let note = nsh_core::t!("launch.compiled-hint");
    launch::landing(
        palette,
        ToolKind::CompiledText,
        "compiled-empty-visual",
        view()
            .test_id("compiled-empty")
            .child(
                launch::title(palette, nsh_core::t!("launch.compiled-title"))
                    .test_id("compiled-empty-heading"),
            )
            .child(launch::description(palette, caption).test_id("compiled-empty-caption"))
            .child(
                launch::actions()
                    .test_id("compiled-empty-actions")
                    .child(open)
                    .child(new),
            )
            .child(launch::note(palette, note).test_id("compiled-empty-footnote")),
    )
}

fn document(
    sections: Sections,
    state: Workspace,
    tab: TextTab,
    layout: Memo<Layout>,
    height: Memo<f32>,
) -> View {
    let wide = move || layout.get() == Layout::Desktop;
    let locked = move || tab.initial.with(Option::is_none);
    // Keep the same editor instance (and its undo stack) for every layout.
    // On phones the seed and decode action precede a locked document.
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(10.0))
        .child(dynamic(move || {
            doc_heading(state, tab, Palette::current(), layout)
        }))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .test_id("compiled-document-grid")
                    .min_w(px(0.0))
                    .gap(px(10.0))
                    .style_when(move || wide() && sections.all(), |s| s.flex_row())
                    .style_when(
                        move || !wide() && locked() && sections.all(),
                        |s| s.flex_col_reverse(),
                    )
                    .child(
                        editor_card(state, tab)
                            .style_when(move || sections.secondary(), |s| s.hidden())
                            .style_when(move || wide() && sections.all(), |s| s.flex_1())
                            .h(move || {
                                px(if sections.primary() || wide() {
                                    (height.get()
                                        - if layout.get().compact() { 325.0 } else { 284.0 })
                                    .max(375.0)
                                } else if locked() {
                                    235.0
                                } else {
                                    (height.get() * 0.55).clamp(320.0, 490.0)
                                })
                            }),
                    )
                    .child(
                        view()
                            .test_id("compiled-side")
                            .min_w(px(0.0))
                            .gap(px(10.0))
                            .style_when(move || sections.primary(), |s| s.hidden())
                            .style_when(
                                move || wide() && sections.all(),
                                |s| s.w(percentage(0.31)).min_w(px(334.0)).max_w(px(445.0)),
                            )
                            .style_when(
                                move || sections.secondary() && layout.get().compact(),
                                |s| s.w_full().max_w(px(630.0)).self_center(),
                            )
                            .style_when(
                                move || {
                                    (sections.secondary() && wide())
                                        || layout.get() == Layout::SplitBelow
                                },
                                |s| s.grid().grid_cols(2),
                            )
                            .child(dynamic(move || encoding(state, tab, Palette::current())))
                            .child(dynamic(move || pipeline(tab, Palette::current()))),
                    ),
            ),
        )
}

fn doc_heading(state: Workspace, tab: TextTab, p: Palette, layout: Memo<Layout>) -> View {
    let compact = move || layout.get().compact();
    let busy = move || state.io.busy.get();
    let locked = move || tab.initial.with(Option::is_none);
    let encoded = move || tab.model.with(|m| m.encoded_current());
    studio::bar(p)
        .test_id("compiled-document-header")
        .child(dynamic(move || {
            tab.model.with(|m| {
                let size = if locked() {
                    m.source.len()
                } else {
                    tab.text.with(|t| t.len())
                };
                let status = if locked() {
                    nsh_core::t!("studio-locked")
                } else if m.encoded_current() {
                    nsh_core::t!("studio-built")
                } else {
                    nsh_core::t!("desk-edit")
                };
                studio::identity(
                    p,
                    ToolKind::CompiledText,
                    "compiled-filename",
                    m.name.clone(),
                    format!(
                        "{}  ·  {}  ·  {status}",
                        nsh_core::t!(m.kind.label_key()),
                        ui::units(size as u64)
                    ),
                )
                .style_when(move || !compact(), |s| s.flex_1())
            })
        }))
        .child(
            view()
                .test_id("compiled-export-actions")
                .flex_row()
                .gap(px(7.0))
                .flex_shrink_0()
                .child(
                    studio::action(
                        p,
                        nsh_core::t!("converter.export-text"),
                        EXPORT_TEXT,
                        false,
                        move || state.export(tab, false),
                    )
                    .test_id("compiled-save-text")
                    .disabled(move || busy() || locked())
                    .style_when(compact, |s| s.flex_1().px(px(6.0))),
                )
                .child(
                    studio::action(
                        p,
                        nsh_core::t!("converter.export-binary"),
                        EXPORT_BINARY,
                        true,
                        move || state.export(tab, true),
                    )
                    .test_id("compiled-save-encoded")
                    .disabled(move || busy() || !encoded())
                    .style_when(compact, |s| s.flex_grow(1.25).px(px(6.0))),
                ),
        )
}

fn confirm(state: Workspace, palette: Palette, change: Confirmation) -> Dialog {
    let (tab, command, confirm) = match change {
        Confirmation::Close(tab) => (
            tab,
            nsh_core::t!("common.close-tab"),
            nsh_core::t!("common.discard-close"),
        ),
        Confirmation::Reinterpret(tab, _) => (
            tab,
            nsh_core::t!("converter.switch-input"),
            nsh_core::t!("converter.discard-switch"),
        ),
    };
    let name = tab.model.with_untracked(|model| model.name.clone());
    dialog::discard(
        palette,
        "compiled-discard",
        nsh_core::t!("common.unsaved"),
        nsh_core::t!("converter.confirm", name = name, command = command),
        confirm,
        move || state.confirmation.set(None),
        move || state.confirm(change),
    )
}

#[cfg(test)]
mod layout_tests {
    use super::Layout;

    #[test]
    fn editor_and_settings_share_a_row_only_on_wide_windows() {
        for (width, expected) in [
            (390.0, Layout::Phone),
            (480.0, Layout::Phone),
            (481.0, Layout::Compact),
            (720.0, Layout::Compact),
            (721.0, Layout::SplitBelow),
            (980.0, Layout::SplitBelow),
            (981.0, Layout::Desktop),
        ] {
            assert_eq!(Layout::at(width), expected);
            assert_eq!(Layout::at(width).compact(), width <= 720.0);
        }
    }
}

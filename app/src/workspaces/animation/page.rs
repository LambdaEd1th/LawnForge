//! Shared frame and NSH editor mount for the two animation tools.
use super::workspace::{Model, Tab, Workspace};
use crate::ui::sections::Sections;
use nsh_base::editor;
use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    file_io::with_drop,
    ui::editor::editor_styles,
    ui::workspace as ui,
    ui::{Palette, dialog, label, studio},
};

pub(in crate::workspaces) const PLUS: &str = "M12 5v14M5 12h14";
pub(in crate::workspaces) const TRASH: &str = "M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13M10 11v5M14 11v5";
pub(in crate::workspaces) const CODE: &str = "M8 9l-4 3 4 3M16 9l4 3-4 3M14 5l-4 14";
pub(in crate::workspaces) const DOWNLOAD: &str = "M12 3v12M7 10l5 5 5-5M5 20h14";
const CHECK: &str = "m4 12 5 5 11-11";
pub(in crate::workspaces) const NEXT: &str = "m9 6 6 6-6 6";
pub(in crate::workspaces) const PREV: &str = "m15 6-6 6 6 6";
pub(in crate::workspaces) const VERSIONS: [(&str, &str); 4] = [
    ("pc", "PC · 32-bit"),
    ("phone32", "Mobile · 32-bit"),
    ("phone64", "Mobile · 64-bit"),
    ("console", "PS3 / Xbox 360"),
];

pub(in crate::workspaces) struct Page<D: Model, F> {
    pub test_id: &'static str,
    pub drop_hint_key: &'static str,
    pub status_id: &'static str,
    pub discard_id: &'static str,
    pub empty: fn(Workspace<D>, Palette) -> View,
    pub loaded: F,
}

/// Keep the source buffer alive while switching documents and workspaces.
pub(in crate::workspaces) fn page_in_frame<
    D: Model,
    F: Fn(Workspace<D>, Tab<D>, Sections) -> View + Copy + 'static,
>(
    state: Workspace<D>,
    shown: Memo<bool>,
    width: Memo<f32>,
    spec: Page<D, F>,
) -> View {
    let Page {
        test_id,
        drop_hint_key,
        status_id,
        discard_id,
        empty,
        loaded,
    } = spec;
    let sections = Sections::new();
    let panel = ui::workspace_card(Palette::current(), state.io, drop_hint_key)
        .test_id("animation-workspace-card")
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
                // Keep the editor mounted both when changing tabs and when leaving the
                // tool; NSH owns the buffer, selection and undo history of that tab.
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .accessibility_elements_hidden(move || state.active.get() != Some(tab))
                    .style_with(move |style| {
                        if state.active.get() == Some(tab) {
                            style.flex().flex_col()
                        } else {
                            style.hidden()
                        }
                    })
                    .child(loaded(state, tab, sections))
            },
        ))
        .child(dynamic(move || {
            ui::board_status_or(state.io, Palette::current(), status_id, move || {
                let tab = state.active.get()?;
                let name = tab.name.with(|name| name.to_string());
                Some(if tab.unsaved() {
                    format!("{name} · {}", nsh_core::t!("desk-changed"))
                } else {
                    name
                })
            })
        }));
    let page = ui::frame()
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
        .overflow_hidden()
        .accessibility_elements_hidden(move || !shown.get())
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
            if !shown.get()
                || state.discard.get_untracked().is_some()
                || !(event.modifiers.cmd || event.modifiers.ctrl)
                || event.modifiers.alt
            {
                return;
            }
            match event.key.as_str() {
                "o" | "O" => state.choose(),
                "s" | "S" => {
                    if let Some(tab) = state.active.get_untracked() {
                        state.export(tab, false);
                    }
                }
                _ => {}
            }
        })
        .child(when(
            move || !state.tabs.with(|tabs| tabs.is_empty()),
            move || {
                dynamic(move || {
                    tabs(state, Palette::current(), width)
                        .child(sections.animation(Palette::current()))
                })
            },
        ))
        .child(panel)
        .child(dynamic(move || {
            if !shown.get() {
                return None;
            }
            state
                .discard
                .get()
                .map(|tab| discard(state, tab, Palette::current(), discard_id))
        }));
    with_drop(page, test_id, state.io, move |files| {
        if shown.get_untracked() {
            state.drop_files(files);
        }
    })
}

fn tabs<D: Model>(state: Workspace<D>, palette: Palette, width: Memo<f32>) -> View {
    let tab_layout = crate::ui::document_tabs::Layout::new(width);
    ui::tab_row(
        palette,
        tab_layout,
        each(
            state.tabs,
            |tab| tab.id,
            move |entry, _| {
                let tab = entry.get_untracked();
                let name = tab.name.with(|name| name.to_string());
                dynamic(move || {
                    ui::file_tab(
                        palette,
                        tab_layout,
                        name.clone(),
                        state.active.get() == Some(tab),
                        tab.unsaved().then_some(ui::TabChange::Pending),
                        move || state.activate(tab),
                        move || state.request_close(tab),
                    )
                })
            },
        ),
        ui::add_tab(palette, move || state.choose())
            .label(nsh_core::t!("desk-open"))
            .test_id("animation-open-tab")
            .disabled(move || state.io.busy.get()),
    )
}

fn discard<D: Model>(
    state: Workspace<D>,
    tab: Tab<D>,
    palette: Palette,
    id: &'static str,
) -> Dialog {
    dialog::discard(
        palette,
        id,
        nsh_core::t!("common.discard-question"),
        tab.name
            .with(|name| nsh_core::t!("common.discard-warning", name = name)),
        nsh_core::t!("common.discard"),
        move || state.discard.set(None),
        move || state.close(tab),
    )
}

pub(in crate::workspaces) struct Source {
    pub id: &'static str,
    pub label: String,
    pub language: &'static str,
    pub title: String,
    pub hint: String,
    pub apply: String,
}

pub(in crate::workspaces) fn source<D: Model>(
    state: Workspace<D>,
    tab: Tab<D>,
    spec: Source,
) -> View {
    let Source {
        id,
        label: caption,
        language,
        title,
        hint,
        apply,
    } = spec;
    let blocked = move || state.io.busy.get() || !tab.draft_changed();
    let wrap = signal(true);
    let numbers = signal(true);
    let focused = signal(false);
    studio::surface(Palette::current())
        .bg(|| rgb(Palette::current().tool_surface()))
        .test_id(id)
        .p(px(14.0))
        .gap(px(12.0))
        .child(dynamic(move || {
            let p = Palette::current();
            studio::heading(p, CODE, title.clone())
                .child(view().flex_1())
                .child(
                    studio::toggle(
                        p,
                        nsh_core::t!("studio-numbers"),
                        studio::LINES,
                        move || numbers.get(),
                        move || numbers.update(|v| *v = !*v),
                    )
                    .test_id("animation-lines"),
                )
                .child(
                    studio::toggle(
                        p,
                        nsh_core::t!("studio-wrap"),
                        studio::WRAP,
                        move || wrap.get(),
                        move || wrap.update(|v| *v = !*v),
                    )
                    .test_id("animation-wrap"),
                )
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .rounded(px(14.0))
                .overflow_hidden()
                .p(px(8.0))
                .border_1()
                .border_color(move || {
                    let p = Palette::current();
                    rgb(if focused.get() {
                        p.accent_text
                    } else {
                        p.border
                    })
                })
                .bg(|| rgb(Palette::current().card))
                .test_id("animation-code")
                .focusable(false)
                .child(
                    editor()
                        .component_ref(&tab.editor)
                        .default_value(tab.draft.get_untracked())
                        .language(language)
                        .accessibility_label(caption)
                        .soft_wrap(move || wrap.get())
                        .line_numbers(move || numbers.get())
                        .folding(false)
                        .indent_guides(false)
                        .auto_close(false)
                        .auto_indent(false)
                        .highlighting(language == "json")
                        .font_size(Points(14.0))
                        .line_height(Points(23.0))
                        .read_only(move || state.io.busy.get())
                        .styles(move || editor_styles(Palette::current()))
                        .on_focus(move || focused.set(true))
                        .on_blur(move || focused.set(false))
                        .on_change(move |value: &SharedString| tab.draft.set(value.clone()))
                        .size_full(),
                ),
        )
        .child(dynamic(move || {
            let p = Palette::current();
            let pending = tab.draft_changed();
            view()
                .gap(px(9.0))
                .flex_shrink_0()
                .child(
                    label(
                        if pending {
                            nsh_core::t!("common.unapplied")
                        } else {
                            hint.clone()
                        },
                        12.0,
                        510,
                        if pending { p.warning } else { p.muted },
                    )
                    .number_of_lines(2),
                )
                .child(
                    view()
                        .flex_row()
                        .justify_end()
                        .gap(px(7.0))
                        .child(
                            studio::action(
                                p,
                                nsh_core::t!("common.revert"),
                                studio::UNDO,
                                false,
                                move || state.revert(tab),
                            )
                            .test_id("animation-revert-source")
                            .disabled(blocked),
                        )
                        .child(
                            studio::action(p, apply.clone(), CHECK, true, move || state.apply(tab))
                                .test_id("animation-apply-source")
                                .disabled(blocked),
                        ),
                )
        }))
}

pub(in crate::workspaces) fn symbol_button(
    palette: Palette,
    name: impl Into<SharedString>,
    glyph: &'static str,
    click: impl Fn() + 'static,
) -> View {
    studio::icon_action(palette, name, glyph, click)
}

//! The text editor's legacy bottom rail. The NSH Editor still owns all
//! matching, selection, edits and undo history.

use nsh_base::{EditorApi, EditorCommand, EditorSearchResult, checkbox, input};
use nsh_core::{keymap::When, prelude::*};

use crate::{
    i18n::RtonI18n as I18n,
    ui::{Palette, button, icon_with_stroke, label},
    workspaces::rton::workspace::{RtonTab, RtonWorkspace, Surface},
};

// The stock Editor reports at most this many matches. Its result does
// not distinguish an exact limit from additional uncounted matches.
const MATCH_LIMIT: u32 = 10_000;

#[derive(Clone, Copy)]
pub(super) struct TextFind {
    input: ElementRef,
    focus_request: Signal<u64>,
    owner: Owner,
}

impl TextFind {
    pub(super) fn new() -> Self {
        Self {
            input: element_ref(),
            focus_request: signal(0),
            owner: Owner::current(),
        }
    }

    pub(super) fn bind_shortcut(self, state: RtonWorkspace, available: Memo<bool>) {
        effect(move || {
            if !available.get()
                || state.drawer.open.get()
                || state.files_open.get()
                || state.index_open.get()
                || state.new_open.get()
                || state.pending_close.with(Option::is_some)
                || state.pending_file_removal.with(Option::is_some)
                || !state
                    .active
                    .get()
                    .is_some_and(|tab| tab.opening_mode().is_none())
            {
                return;
            }
            // On Web the Editor's native input doesn't forward raw key
            // events to ancestor views. Bind Find in the native keymap.
            on_key_with("mod+f", editing_keys(false), move |_| self.show(state));
        });
    }

    pub(super) fn show(self, state: RtonWorkspace) {
        batch(|| {
            state.search_open.set(true);
            self.focus_request
                .update(|request| *request = request.wrapping_add(1));
        });
    }

    pub(super) fn close(self, state: RtonWorkspace) {
        if !state.search_open.get_untracked() {
            return;
        }
        let tab = untracked(|| active_text(state));
        state.search_open.set(false);
        if let Some(tab) = tab {
            // Closing unmounts the input and its shortcut owner. Keep
            // the return-focus callback on the still-mounted workspace.
            self.owner.run(|| {
                after_answer(move || {
                    if !state.search_open.get_untracked()
                        && state.active.get_untracked() == Some(tab)
                        && let Some(editor) = tab.editor.api::<EditorApi>()
                    {
                        editor.focus();
                    }
                });
            });
        }
    }

    pub(super) fn panel(self, state: RtonWorkspace, palette: Palette, i18n: I18n) -> View {
        let find_focused = signal(false);
        let replace_focused = signal(false);
        effect(move || {
            let request = self.focus_request.get();
            after_answer(move || {
                if self.focus_request.get_untracked() == request
                    && state.search_open.get_untracked()
                    && !state.drawer.open.get_untracked()
                {
                    self.input.focus();
                    self.input.set_selection(
                        0,
                        state.search.with_untracked(|value| {
                            value.encode_utf16().count().min(u32::MAX as usize) as u32
                        }),
                    );
                }
            });
        });
        effect(move || {
            if find_focused.get() {
                on_key_with("shift+enter", editing_keys(true), move |_| {
                    navigate(state, EditorCommand::FindPrevious, false)
                });
            }
            if find_focused.get() || replace_focused.get() {
                on_key_with("escape", editing_keys(true), move |_| self.close(state));
            }
        });
        let empty = move || match_result(state).is_none_or(|result| result.count == 0);
        let accent = if palette.dark {
            palette.accent
        } else {
            palette.accent_text
        };
        let surface = if palette.dark {
            palette.control
        } else {
            palette.card
        };
        view()
            .test_id("rton-find-bar")
            .flex_shrink_0()
            .min_w(px(0.0))
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(8.0))
            .bg(rgb(surface))
            .border_t_1()
            .border_color(move || {
                rgb(if find_focused.get() {
                    accent
                } else {
                    palette.border
                })
            })
            .child(
                field(palette, i18n.t("editor-find-placeholder"), state.search)
                    .test_id("rton-find-query")
                    .element_ref(&self.input)
                    .auto_focus(true)
                    .select_text_on_focus(true)
                    .h(px(28.0))
                    .basis(px(180.0))
                    .bg(rgba(0))
                    .rounded(px(0.0))
                    .border(px(0.0))
                    .on_focus(move || find_focused.set(true))
                    .on_blur(move || find_focused.set(false))
                    .on_submit(move |_: &str| navigate(state, EditorCommand::FindNext, false)),
            )
            .child(
                action(palette, i18n.t("editor-previous"), move || {
                    navigate(state, EditorCommand::FindPrevious, true)
                })
                .test_id("rton-find-previous")
                .disabled(empty),
            )
            .child(
                action(palette, i18n.t("editor-next"), move || {
                    navigate(state, EditorCommand::FindNext, true)
                })
                .test_id("rton-find-next")
                .disabled(empty),
            )
            .child(case_toggle(state, palette, i18n))
            .child(
                field(palette, i18n.t("editor-replace-placeholder"), state.replace)
                    .test_id("rton-replace-query")
                    .h(px(40.0))
                    .basis(px(160.0))
                    .bg(rgb(palette.card))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(rgb(palette.faint))
                    .focus_visible(move |style| {
                        style
                            .outline(px(2.0))
                            .outline_offset(px(1.0))
                            .outline_color(rgb(accent))
                    })
                    .on_focus(move || replace_focused.set(true))
                    .on_blur(move || replace_focused.set(false))
                    .on_submit(move |_: &str| replace(state, false, false)),
            )
            .child(
                action(palette, i18n.t("editor-replace"), move || {
                    replace(state, false, true)
                })
                .test_id("rton-find-replace")
                .disabled(empty),
            )
            .child(
                action(palette, i18n.t("editor-replace-all"), move || {
                    replace(state, true, true)
                })
                .test_id("rton-find-replace-all")
                .disabled(empty),
            )
            .child(
                view()
                    .test_id("rton-find-count")
                    .h(px(28.0))
                    .flex_shrink_0()
                    .justify_center()
                    .child(dynamic(move || caption(status(state, i18n), palette.muted))),
            )
            .child(
                button(i18n.t("editor-close-search"), move || self.close(state))
                    .test_id("rton-find-close")
                    .ml(auto())
                    .size(px(28.0))
                    .flex_shrink_0()
                    .focusable(true)
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(rgba(0))
                    .hover(move |style| {
                        style
                            .bg(rgb(palette.control_hover))
                            .border_color(rgb(palette.border))
                    })
                    .child(label("×", 18.0, 400, palette.muted).line_height(px(18.0))),
            )
    }
}

fn editing_keys(for_focus: bool) -> KeyOptions {
    KeyOptions {
        when: When::Always,
        for_focus,
        ..Default::default()
    }
}

pub(super) fn active_text(state: RtonWorkspace) -> Option<RtonTab> {
    state.active.get().filter(|tab| {
        tab.opening_mode().is_none() && tab.surface.with(Surface::mode).text_format().is_some()
    })
}

pub(super) fn query(state: RtonWorkspace, tab: RtonTab, visible: bool) -> Option<(String, bool)> {
    (visible && state.search_open.get_untracked() && state.active.get_untracked() == Some(tab))
        .then(|| {
            (
                state.search.get_untracked(),
                state.match_case.get_untracked(),
            )
        })
}

pub(super) fn select_first(
    state: RtonWorkspace,
    tab: RtonTab,
    visible: Memo<bool>,
    requested: (String, bool),
) {
    after_answer(move || {
        if query(state, tab, visible.get_untracked()).as_ref() == Some(&requested)
            && let Some(editor) = tab.editor.api::<EditorApi>()
        {
            // The legacy query change highlights its first match. Let
            // the editor select and reveal that match without taking
            // keyboard focus away from the Find input.
            batch(|| {
                editor.run(EditorCommand::MoveDocumentStart);
                editor.run(EditorCommand::FindNext);
            });
        }
    });
}

fn match_result(state: RtonWorkspace) -> Option<EditorSearchResult> {
    if state.search.with(String::is_empty) {
        return None;
    }
    active_text(state).and_then(|tab| tab.matches.get())
}

fn status(state: RtonWorkspace, i18n: I18n) -> String {
    if state.search.with(String::is_empty) {
        return i18n.t("editor-type-search");
    }
    let Some(result) = match_result(state).filter(|result| result.count != 0) else {
        return i18n.t("editor-no-matches");
    };
    let total = if result.count == MATCH_LIMIT {
        format!("{}+", result.count)
    } else {
        result.count.to_string()
    };
    result.current.map_or_else(
        || i18n.t_args("editor-matches", &[("count", total.clone())]),
        |index| {
            i18n.t_args(
                "editor-current-match",
                &[
                    ("current", (index + 1).to_string()),
                    ("total", total.clone()),
                ],
            )
        },
    )
}

fn navigate(state: RtonWorkspace, command: EditorCommand, focus_editor: bool) {
    if match_result(state).is_some_and(|result| result.count > 0)
        && let Some(editor) = active_text(state).and_then(|tab| tab.editor.api::<EditorApi>())
    {
        editor.run(command);
        if focus_editor {
            editor.focus();
        }
    }
}

fn replace(state: RtonWorkspace, all: bool, focus_editor: bool) {
    if let Some(result) = match_result(state).filter(|result| result.count > 0)
        && let Some(editor) = active_text(state).and_then(|tab| tab.editor.api::<EditorApi>())
    {
        if all {
            editor.replace_all(state.replace.get());
        } else {
            if result.current.is_none() {
                editor.run(EditorCommand::FindNext);
            }
            editor.replace(state.replace.get());
        }
        if focus_editor {
            editor.focus();
        }
    }
}

fn field(palette: Palette, title: String, value: Signal<String>) -> Input {
    input()
        .label(title.clone())
        .placeholder(title)
        .submit_behavior(SubmitBehavior::Submit)
        .value(move || value.get())
        .on_change(move |value_: &str| value.set(value_.to_owned()))
        .min_w(px(110.0))
        .max_w(px(260.0))
        .flex_grow(1.0)
        .flex_shrink(1.0)
        .px(px(8.0))
        .text_color(rgb(palette.ink))
        .placeholder_color(rgb(palette.faint))
        .text_size(px(13.0))
        .line_height(px(26.0))
}

fn action(palette: Palette, title: String, run: impl Fn() + 'static) -> View {
    let border = rgba(if palette.dark { 0x94a3b83d } else { 0x334f4c33 });
    button(title.clone(), run)
        .focusable(true)
        .h(px(28.0))
        .flex_shrink_0()
        .px(px(10.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(border)
        .bg(rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        }))
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .disabled_style(|style| style.opacity(0.48).cursor(Cursor::NotAllowed))
        .child(caption(title, palette.ink))
}

fn case_toggle(state: RtonWorkspace, palette: Palette, i18n: I18n) -> impl IntoElement {
    let title = i18n.t("editor-case");
    checkbox()
        .test_id("rton-find-case")
        .accessibility_label(title.clone())
        .checked(move || state.match_case.get())
        .on_change(move |checked: &bool| state.match_case.set(*checked))
        .h(px(28.0))
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .flex_shrink_0()
        .cursor(Cursor::Pointer)
        .indicator_class(format!(
            "border-[#{0:06x}] checked:border-[#{1:06x}] checked:bg-[#{1:06x}]",
            palette.faint, palette.accent,
        ))
        .indicator_style(|style| {
            style
                .size(px(14.0))
                .rounded(px(3.0))
                .border_1()
                .items_center()
                .justify_center()
        })
        .indicator(when(
            move || state.match_case.get(),
            move || {
                icon_with_stroke(
                    "m5 12 4 4L19 6",
                    if palette.dark { 0x151618 } else { 0xffffff },
                    11.0,
                    2.5,
                )
            },
        ))
        .child(caption(title, palette.muted))
}

fn caption(value: String, ink: u32) -> Text {
    label(value, 13.0, 400, ink)
        .line_height(px(13.0))
        .number_of_lines(1)
}

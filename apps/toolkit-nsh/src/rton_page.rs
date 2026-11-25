use nsh_base::{
    EditorApi, EditorCommand, EditorContextMenuEvent, EditorSearch, EditorSearchResult,
    EditorSelection, EditorStyles, MenuEvent, MenuItemElement, ToggleElement, editor, input, menu,
    menu_item, toggle,
};
use nsh_core::{
    element::{Style, StyleRefinement},
    keymap::Keystroke,
    prelude::*,
};
use rton_editor_core::{TextFormat, WorkerEditorMode};

use crate::{
    i18n::RtonI18n as I18n,
    rton_workspace::{RtonTab, RtonWorkspace, Surface, mode_name, text_mode},
    sheet_motion::LEGACY_SPRING,
    ui::{Palette, button, card, icon, label},
};

mod editor_menu;
mod files;
mod inspector;
mod tabs;

const FORMATS: [TextFormat; 3] = [TextFormat::Json, TextFormat::Yaml, TextFormat::Toml];
const EDITOR_MODES: [WorkerEditorMode; 4] = [
    WorkerEditorMode::RtonHex,
    WorkerEditorMode::Json,
    WorkerEditorMode::Yaml,
    WorkerEditorMode::Toml,
];
const FOLDER: &str =
    "M3 19h15a2 2 0 0 0 2-1.5l2-7H7l-2 7M3 19V6a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v2";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";

pub(crate) fn rton_page(
    state: RtonWorkspace,
    shown: Memo<bool>,
    width: Memo<f32>,
    locale: Signal<&'static str>,
) -> View {
    let localize = move || I18n::new(locale.get());
    let file_panel = files::Panel::new();
    effect(move || {
        if shown.get()
            && !state.files_open.get()
            && !state.new_open.get()
            && !state.drawer.open.get_untracked()
            && let Some(tab) = state.active.get()
            && tab.opening_mode().is_none()
            && tab
                .surface
                .with(|surface| surface.mode().text_format().is_some())
        {
            after_answer(move || {
                if shown.get()
                    && state.active.get() == Some(tab)
                    && !state.drawer.open.get_untracked()
                    && tab.opening_mode().is_none()
                    && let Some(api) = tab.editor.api::<EditorApi>()
                {
                    api.focus();
                }
            });
        }
    });
    #[cfg(target_arch = "wasm32")]
    watch_drops(state, locale);
    let page = view()
        .test_id("rton-workspace")
        .element_ref(&state.drawer.content_ref())
        .style_with(move |style| {
            if shown.get() {
                style.flex().flex_col()
            } else {
                style.hidden()
            }
        })
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .mx(move || px(if width.get() <= 720.0 { 0.0 } else { -12.0 }))
        .pl(move || {
            let width = width.get();
            state
                .drawer
                .content_padding(width, if width <= 720.0 { 8.0 } else { 22.0 }, 0.0)
        })
        .pr(move || px(if width.get() <= 720.0 { 8.0 } else { 22.0 }))
        .pb(px(10.0))
        .gap(px(9.0))
        .capture_keys(KeyCapture::keys(
            ["ctrl+s", "cmd+s", "ctrl+f", "cmd+f"]
                .into_iter()
                .filter_map(|key| Keystroke::parse_with(key, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            // Escape on the unsaved-changes Modal goes through its cancel
            // event. Clearing here would cut the modal's exit short.
            if state.pending_close.get_untracked().is_some() {
                return;
            }
            if state.pending_file_removal.get_untracked().is_some() {
                if event.key.as_str() == "Escape" {
                    state.pending_file_removal.set(None);
                }
                return;
            }
            let command = (event.modifiers.cmd || event.modifiers.ctrl) && !event.modifiers.alt;
            match event.key.as_str() {
                "s" | "S" if command => state.save(None, localize()),
                "f" | "F" if command => state.search_open.set(true),
                "Escape" => {
                    if state.files_open.get() {
                        state.files_open.set(false);
                    } else if state.index_open.get() {
                        state.index_open.set(false);
                    } else if state.drawer.open.get() {
                        state.drawer.dismiss();
                    } else if state.new_open.get() {
                        state.new_open.set(false);
                    } else {
                        state.search_open.set(false);
                    }
                }
                _ => {}
            }
        })
        .child(dynamic(move || {
            tabs::strip(state, Palette::current(), localize(), width.get())
        }))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .overflow_hidden()
                .rounded(px(16.0))
                .border_1()
                .bg(move || rgb(Palette::current().card))
                .border_color(move || rgb(Palette::current().border))
                .child(when(
                    move || state.active.get().is_none(),
                    move || dynamic(move || empty_stage(state, Palette::current(), localize())),
                ))
                .child(when(
                    move || {
                        state.search_open.get()
                            && state.active.get().is_some_and(|tab| {
                                tab.opening_mode().is_none()
                                    && tab.surface.with(Surface::mode).text_format().is_some()
                            })
                    },
                    move || {
                        dynamic(move || {
                            search_bar(state, Palette::current(), localize(), width.get())
                        })
                    },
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
                            .child(dynamic(move || {
                                if let Some(target) = tab.opening_mode() {
                                    return conversion_stage(
                                        target,
                                        Palette::current(),
                                        localize(),
                                    )
                                    .into_element();
                                }
                                match tab.surface.get() {
                                    Surface::Text { initial, format } => {
                                        text_editor(state, tab, shown, locale, initial, format)
                                            .into_element()
                                    }
                                    Surface::Bytes(_) => crate::rton_hex::surface(
                                        tab,
                                        width,
                                        locale,
                                        state.search_open,
                                        computed(move || {
                                            shown.get() && state.active.get() == Some(tab)
                                        }),
                                    )
                                    .into_element(),
                                }
                            }))
                    },
                ))
                .child(when(
                    move || {
                        state
                            .status
                            .with(|status| status.as_ref().is_some_and(|(_, error)| *error))
                    },
                    move || {
                        view()
                            .absolute()
                            .bottom(px(8.0))
                            .right(px(8.0))
                            .left(px(8.0))
                            .pointer_events(PointerEvents::None)
                            .child(dynamic(move || {
                                state.status.get().map(|(message, _)| {
                                    let palette = Palette::current();
                                    card(palette, 8.0).p(px(8.0)).child(label(
                                        message,
                                        12.0,
                                        600,
                                        palette.error,
                                    ))
                                })
                            }))
                    },
                )),
        )
        .child(when(
            move || shown.get(),
            move || {
                dynamic(move || {
                    state
                        .drawer
                        .overlay(Palette::current(), width.get(), move || {
                            tool_controls(state, Palette::current(), localize())
                                .child(status_bar(state, locale))
                        })
                })
            },
        ))
        .child(when(
            move || shown.get() && state.files_open.get(),
            move || files::panel(state, file_panel, width, locale),
        ))
        .child(when(
            move || shown.get() && state.index_open.get(),
            move || inspector::panel(state, width, locale),
        ))
        .child(dynamic(move || {
            state
                .pending_close
                .get()
                .map(|tab| discard_dialog(state, tab, Palette::current(), localize()))
        }))
        .child(when(
            move || state.hover_drop.get(),
            move || {
                view()
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::None)
                    .bg(move || rgba((Palette::current().accent_soft << 8) | 0xee))
                    .items_center()
                    .justify_center()
                    .child(dynamic(move || {
                        label(
                            localize().t("drop-title"),
                            17.0,
                            720,
                            Palette::current().accent_text,
                        )
                    }))
            },
        ));
    #[cfg(not(target_arch = "wasm32"))]
    let page = page
        .on_file_drag_enter(move || state.hover_drop.set(!state.busy.get()))
        .on_file_drag_leave(move || state.hover_drop.set(false))
        .on_file_drop(move |event: &FileDropEvent| state.drop_native(event, localize()));
    page
}

#[cfg(target_arch = "wasm32")]
fn watch_drops(state: RtonWorkspace, locale: Signal<&'static str>) {
    use crate::browser_files::{FileDrag, drops};
    use futures_util::StreamExt;

    if let Ok(mut incoming) = drops("[data-testid='rton-workspace']", true) {
        drop(spawn(async move {
            while let Some(event) = incoming.next().await {
                match event {
                    FileDrag::Hovered(value) => state.hover_drop.set(value && !state.busy.get()),
                    FileDrag::Dropped(files) => state.drop_browser(files, I18n::new(locale.get())),
                }
            }
        }));
    }
}

fn empty_stage(state: RtonWorkspace, palette: Palette, i18n: I18n) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .px(px(22.0))
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .child(
            button(i18n.t("toolbar-open"), move || state.choose(false, i18n))
                .test_id("rton-open-empty")
                .w(px(56.0))
                .h(px(56.0))
                .rounded(px(19.0))
                .bg(rgb(palette.accent_soft))
                .border_1()
                .border_color(rgb(palette.accent_text))
                .child(icon(FOLDER, palette.accent_text, 23.0)),
        )
        .child(label(i18n.t("drop-title"), 17.0, 700, palette.ink).text_center())
        .child(
            label(
                i18n.t_args(
                    "drop-subtitle",
                    &[(
                        "hint",
                        ".rton / .json / .yaml / .yml / .toml / RTON bytes".to_owned(),
                    )],
                ),
                12.0,
                500,
                palette.muted,
            )
            .text_center(),
        )
        .child(
            view()
                .flex_row()
                .gap(px(5.0))
                .children(["RTON", "JSON", "YAML", "TOML"].map(|name| {
                    card(palette, 9.0)
                        .bg(rgb(palette.control))
                        .px(px(11.0))
                        .py(px(6.0))
                        .child(label(name, 11.0, 630, palette.muted))
                })),
        )
}

fn conversion_stage(target: WorkerEditorMode, palette: Palette, i18n: I18n) -> View {
    view()
        .test_id("rton-opening-conversion")
        .accessibility_state(AccessibilityState {
            busy: true,
            ..Default::default()
        })
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .px(px(18.0))
        .gap(px(5.0))
        .child(
            label(
                i18n.t_args(
                    "editor-converting-title",
                    &[("mode", mode_name(target).into())],
                ),
                16.0,
                700,
                palette.ink,
            )
            .text_center(),
        )
        .child(
            label(
                i18n.t("editor-converting-subtitle"),
                12.0,
                500,
                palette.muted,
            )
            .text_center(),
        )
}

fn text_editor(
    state: RtonWorkspace,
    tab: RtonTab,
    shown: Memo<bool>,
    locale: Signal<&'static str>,
    initial: SharedString,
    format: TextFormat,
) -> View {
    let visible = computed(move || shown.get() && state.active.get() == Some(tab));
    let edit_menu = editor_menu::EditMenu::new(visible);
    let label_ = move || {
        Some(SharedString::from(
            I18n::new(locale.get()).t("editor-code-label"),
        ))
    };
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .relative()
        .element_ref(&edit_menu.editor_frame)
        .test_id(&format!("rton-code-editor-{}", tab.id))
        .child(
            editor()
                .component_ref(&tab.editor)
                // Only the initial surface is supplied. Text changes must never
                // become a controlled value or a key on this editor instance.
                .default_value(initial)
                .language(SharedString::from(format.extension()))
                .accessibility_label(label_)
                .soft_wrap(move || state.wrap.get())
                .auto_close(false)
                .auto_indent(false)
                .folding(false)
                .indent_guides(false)
                .highlighting(false)
                .font_size(Points(13.0))
                .line_height(Points(21.0))
                .styles(move || editor_styles(Palette::current()))
                .search(move || {
                    state.search_open.get().then(|| {
                        let mut search = EditorSearch::new(state.search.get());
                        search.case_sensitive = state.match_case.get();
                        search
                    })
                })
                .on_change(move |text: &SharedString| {
                    edit_menu.edited();
                    tab.changed(text);
                })
                .on_selection_change(move |selections: &Vec<EditorSelection>| {
                    let next = selections.last().copied();
                    let moved = tab.selection.get_untracked() != next;
                    if moved {
                        tab.selection.set(next);
                    }
                    edit_menu.selection_changed(tab, selections, moved);
                })
                .on_context_menu(move |event: &EditorContextMenuEvent| edit_menu.show(tab, event))
                .on_search_change(move |result: &EditorSearchResult| {
                    tab.matches.set(Some(result.clone()))
                })
                .on_find_with_selection(move |value: &String| {
                    state.search.set(value.clone());
                    state.search_open.set(true);
                })
                .size_full(),
        )
        .child(edit_menu.popup(tab, locale))
}

pub(super) fn editor_styles(palette: Palette) -> EditorStyles {
    let mut styles = EditorStyles::default();
    styles.gutter = Some(Style::from(StyleRefinement::default().bg(rgb(palette.card))).into());
    styles.line_number =
        Some(Style::from(StyleRefinement::default().text_color(rgb(palette.faint))).into());
    styles.content = Some(
        Style::from(
            StyleRefinement::default()
                .bg(rgb(palette.card))
                .text_color(rgb(palette.ink)),
        )
        .into(),
    );
    styles.active_line =
        Some(Style::from(StyleRefinement::default().bg(rgb(palette.surface))).into());
    styles.selection =
        Some(Style::from(StyleRefinement::default().bg(rgba((palette.accent << 8) | 0x42))).into());
    styles.caret =
        Some(Style::from(StyleRefinement::default().bg(rgb(palette.accent_text))).into());
    styles
}

fn status_bar(state: RtonWorkspace, locale: Signal<&'static str>) -> View {
    view()
        .h(px(29.0))
        .flex_shrink_0()
        .px(px(10.0))
        .flex_row()
        .items_center()
        .justify_between()
        .border_t_1()
        .border_color(move || rgb(Palette::current().border))
        .child(dynamic(move || {
            let palette = Palette::current();
            let i18n = I18n::new(locale.get());
            let (message, error) = state
                .status
                .get()
                .unwrap_or_else(|| (i18n.t("status-ready"), false));
            label(
                message,
                11.0,
                520,
                if error { palette.error } else { palette.muted },
            )
            .test_id("rton-status")
            .number_of_lines(1)
        }))
        .child(dynamic(move || {
            state
                .active
                .get()
                .and_then(|tab| tab.selection.get())
                .map(|selection| {
                    let point = selection.head;
                    label(
                        I18n::new(locale.get()).t_args(
                            "editor-caret-position",
                            &[
                                ("line", (point.line + 1).to_string()),
                                ("column", (point.column + 1).to_string()),
                            ],
                        ),
                        11.0,
                        520,
                        Palette::current().muted,
                    )
                    .test_id("rton-caret")
                    .flex_shrink_0()
                })
        }))
}

fn field(palette: Palette, hint: String, value: Signal<String>) -> Input {
    input()
        .placeholder(hint.clone())
        .label(hint)
        .value(move || value.get())
        .on_change(move |input: &str| value.set(input.to_owned()))
        .h(px(32.0))
        .min_w(px(72.0))
        .px(px(8.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .text_color(rgb(palette.ink))
        .text_size(px(12.0))
}

fn search_bar(state: RtonWorkspace, palette: Palette, i18n: I18n, width: f32) -> View {
    let navigate = move |command| {
        if let Some(tab) = state.active.get() {
            tab.command(command);
        }
    };
    let replace = move |all| {
        if let Some(api) = state
            .active
            .get()
            .and_then(|tab| tab.editor.api::<EditorApi>())
        {
            if all {
                api.replace_all(state.replace.get());
            } else {
                api.replace(state.replace.get());
            }
            api.focus();
        }
    };
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(5.0))
        .px(px(8.0))
        .py(px(6.0))
        .test_id("rton-find-bar")
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            field(palette, i18n.t("editor-find-placeholder"), state.search)
                .w(px(if width > 720.0 { 174.0 } else { 106.0 }))
                .on_submit(move |_: &str| navigate(EditorCommand::FindNext)),
        )
        .child(control(
            palette,
            i18n.t("editor-previous"),
            false,
            move || navigate(EditorCommand::FindPrevious),
        ))
        .child(control(palette, i18n.t("editor-next"), false, move || {
            navigate(EditorCommand::FindNext)
        }))
        .child(
            control(palette, i18n.t("editor-case"), false, move || {
                state.match_case.update(|value| *value = !*value)
            })
            .bg(move || {
                rgb(if state.match_case.get() {
                    palette.accent_soft
                } else {
                    palette.control
                })
            }),
        )
        .child(dynamic(move || {
            let count = state
                .active
                .get()
                .and_then(|tab| tab.matches.get())
                .map_or(0, |result| result.count);
            label(
                i18n.t_args("editor-matches", &[("count", count.to_string())]),
                11.0,
                550,
                palette.muted,
            )
            .test_id("rton-find-count")
        }))
        .child(
            field(palette, i18n.t("editor-replace-placeholder"), state.replace)
                .w(px(if width > 720.0 { 143.0 } else { 100.0 })),
        )
        .child(control(
            palette,
            i18n.t("editor-replace"),
            false,
            move || replace(false),
        ))
        .child(control(
            palette,
            i18n.t("editor-replace-all"),
            false,
            move || replace(true),
        ))
        .child(control(
            palette,
            i18n.t("editor-close-search"),
            false,
            move || state.search_open.set(false),
        ))
}

fn control(
    palette: Palette,
    title: impl Into<SharedString>,
    primary: bool,
    action: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), action)
        .focusable(true)
        .h(px(32.0))
        .flex_shrink_0()
        .rounded(px(8.0))
        .px(px(10.0))
        .border_1()
        .border_color(rgb(if primary {
            palette.accent
        } else {
            palette.border
        }))
        .bg(rgb(if primary {
            palette.accent
        } else {
            palette.control
        }))
        .hover(|style| style.opacity(0.85))
        .child(
            label(
                title,
                12.0,
                630,
                if primary { 0x062d2a } else { palette.ink },
            )
            .number_of_lines(1),
        )
}

fn toggle_control(
    palette: Palette,
    title: impl Into<SharedString>,
    pressed: impl Fn() -> bool + Copy + 'static,
    action: impl Fn() + 'static,
) -> ToggleElement {
    let title = title.into();
    toggle()
        .pressed(pressed)
        .on_change(move |_: &bool| action())
        .accessibility_label(title.clone())
        .items_center()
        .justify_center()
        .h(px(32.0))
        .flex_shrink_0()
        .rounded(px(8.0))
        .px(px(10.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(move || {
            rgb(if pressed() {
                palette.accent_soft
            } else {
                palette.control
            })
        })
        .hover(|style| style.opacity(0.85))
        .child(label(title, 12.0, 630, palette.ink).number_of_lines(1))
}

fn tool_controls(state: RtonWorkspace, palette: Palette, i18n: I18n) -> View {
    let no_tab = move || {
        state.busy.get()
            || state
                .active
                .get()
                .is_none_or(|tab| tab.opening_mode().is_some())
    };
    view()
        .gap(px(9.0))
        .child(label(
            i18n.t("toolbar-group-file"),
            12.0,
            700,
            palette.muted,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(5.0))
                .child(
                    control(palette, i18n.t("toolbar-open"), true, move || {
                        state.choose(false, i18n)
                    })
                    .test_id("rton-open")
                    .disabled(move || state.busy.get()),
                )
                .child(
                    control(palette, i18n.t("toolbar-folder"), false, move || {
                        state.choose(true, i18n)
                    })
                    .disabled(move || state.busy.get()),
                )
                .child(control(
                    palette,
                    i18n.t("file-list-title"),
                    false,
                    move || {
                        state.drawer.open.set(false);
                        state.files_open.set(true);
                    },
                ))
                .child(
                    control(palette, i18n.t("toolbar-save-source"), true, move || {
                        state.save(None, i18n)
                    })
                    .test_id("rton-save")
                    .disabled(no_tab),
                ),
        )
        .child(label(
            i18n.t("toolbar-group-edit"),
            12.0,
            700,
            palette.muted,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(5.0))
                .child(
                    control(palette, i18n.t("toolbar-undo"), false, move || {
                        if let Some(tab) = state.active.get() {
                            tab.command(EditorCommand::Undo);
                        }
                    })
                    .test_id("rton-undo")
                    .disabled(move || state.active.get().is_none_or(|tab| !tab.undo.get())),
                )
                .child(
                    control(palette, i18n.t("toolbar-redo"), false, move || {
                        if let Some(tab) = state.active.get() {
                            tab.command(EditorCommand::Redo);
                        }
                    })
                    .test_id("rton-redo")
                    .disabled(move || state.active.get().is_none_or(|tab| !tab.redo.get())),
                )
                .child(
                    control(palette, i18n.t("toolbar-validate"), false, move || {
                        state.validate(i18n)
                    })
                    .disabled(no_tab),
                ),
        )
        .child(label(
            i18n.t("toolbar-group-text-export"),
            12.0,
            700,
            palette.muted,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(5.0))
                .children(FORMATS.map(|format| {
                    control(palette, format.label(), false, move || {
                        state.save(Some(text_mode(format)), i18n);
                    })
                    .test_id(&format!("rton-export-{}", format.extension()))
                    .disabled(no_tab)
                })),
        )
        .child(label(
            i18n.t("toolbar-group-rton-export"),
            12.0,
            700,
            palette.muted,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(5.0))
                .child(
                    control(palette, "RTON", true, move || {
                        state.save(Some(WorkerEditorMode::RtonHex), i18n)
                    })
                    .test_id("rton-export-binary")
                    .disabled(no_tab),
                )
                .child(
                    toggle_control(
                        palette,
                        i18n.t("toolbar-compact"),
                        move || state.compact.get(),
                        move || state.toggle_compact(i18n),
                    )
                    .test_id("rton-compact")
                    .disabled(move || state.busy.get()),
                )
                .child(
                    toggle_control(
                        palette,
                        i18n.t("toolbar-encrypted"),
                        move || state.encrypted.get(),
                        move || state.encrypted.update(|value| *value = !*value),
                    )
                    .test_id("rton-encrypted")
                    .disabled(move || state.busy.get()),
                ),
        )
        .child(label(
            i18n.t("toolbar-group-preferences"),
            12.0,
            700,
            palette.muted,
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(5.0))
                .child(
                    toggle_control(
                        palette,
                        i18n.t("toolbar-wrap"),
                        move || state.wrap.get(),
                        move || state.toggle_wrap(),
                    )
                    .test_id("rton-wrap"),
                )
                .child(
                    control(palette, i18n.t("toolbar-search"), false, move || {
                        state.search_open.update(|value| *value = !*value);
                        state.drawer.open.set(false);
                    })
                    .test_id("rton-find"),
                )
                .child(
                    control(palette, i18n.t("panel-inspector"), false, move || {
                        state.index_open.set(true);
                        state.drawer.open.set(false);
                    })
                    .test_id("rton-inspector")
                    .disabled(no_tab),
                ),
        )
}

fn new_menu(
    state: RtonWorkspace,
    palette: Palette,
    i18n: I18n,
    glyph: &'static str,
) -> impl IntoElement {
    let choice = |title: String| -> MenuItemElement {
        menu_item()
            .h(px(32.0))
            .w_full()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .px(px(10.0))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.control))
            .hover(|style| style.opacity(0.85))
            .child(label(title, 12.0, 630, palette.ink).number_of_lines(1))
    };
    menu()
        .open(move || Some(state.new_open.get()))
        .on_open_change(move |event: &MenuEvent| {
            if let MenuEvent::OpenChange(open, _) = event {
                state.new_open.set(*open);
            }
        })
        .trigger(
            view()
                .test_id("rton-new-menu")
                .role(AccessibilityRole::Button)
                .label(i18n.t("toolbar-group-file"))
                .w(px(24.0))
                .h(px(32.0))
                .focusable(true)
                .cursor(Cursor::Pointer)
                .items_center()
                .justify_center()
                .disabled(move || state.busy.get())
                .child(icon(glyph, palette.muted, 12.0)),
        )
        .popup_style(|style| {
            style
                .w(px(218.0))
                .p(px(8.0))
                .gap(px(5.0))
                .rounded(px(28.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgba((palette.card << 8) | 0xc2))
                .backdrop_blur(px(20.0))
                .backdrop_saturate(1.7)
                .shadow_sm()
        })
        .child(
            choice(i18n.t("toolbar-open"))
                .test_id("rton-open-menu")
                .on_select(move || state.choose(false, i18n)),
        )
        .children(FORMATS.map(|format| {
            choice(i18n.t_args("tabs-new-file", &[("format", format.label().to_owned())]))
                .test_id(&format!("rton-new-{}", format.extension()))
                .on_select(move || state.new_document(format, i18n))
        }))
}

fn discard_dialog(
    state: RtonWorkspace,
    tab: RtonTab,
    palette: Palette,
    i18n: I18n,
) -> impl IntoElement {
    let title = i18n.t("unsaved-changes-title");
    let cancel_button = element_ref();
    let closing = signal(false);
    let fade = animated_value(1.0);
    let entrance = motion().entering(
        MotionSpec::new(KeyframeTiming::new(220.0).easing(LEGACY_SPRING))
            .values(MotionChannel::Opacity, [0.0, 1.0])
            .values(MotionChannel::TranslateY, [14.0, 0.0])
            .values(MotionChannel::Scale, [0.975, 1.0]),
    );
    let close = move |discard: bool| {
        if closing.get_untracked() || state.pending_close.get_untracked() != Some(tab) {
            return;
        }
        closing.set(true);
        let finish = move || {
            if state.pending_close.get_untracked() != Some(tab) {
                return;
            }
            if discard {
                state.close(tab);
            } else {
                state.pending_close.set(None);
            }
        };
        if reduce_motion() {
            finish();
        } else {
            let end = fade.timing(0.0, 150.0, Easing::EASE);
            // The task belongs to this modal's lifetime. Replacing its pending
            // tab cancels this exit instead of applying a stale discard.
            drop(spawn(async move {
                end.await;
                finish();
            }));
        }
    };
    nsh_core::element::modal()
        .animation(ModalAnimation::None)
        .pointer_events(PointerEvents::Auto)
        .role(AccessibilityRole::AlertDialog)
        .label(title.clone())
        // Let the platform report the Escape, but leave the modal mounted
        // while its own opacity is animated.
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .on_cancel(move || close(false))
        .on_open(move || cancel_button.focus())
        .child(
            view()
                .test_id("rton-unsaved-layer")
                .absolute()
                .inset_0()
                .bind_opacity(&fade)
                .items_center()
                .justify_center()
                .px(px(12.0))
                .child(
                    view()
                        .test_id("rton-unsaved-backdrop")
                        .absolute()
                        .inset_0()
                        .bg(rgba(0x00000066))
                        .focusable(false)
                        .on_press(move || close(false)),
                )
                .child(
                    card(palette, 20.0)
                        .test_id("rton-unsaved-dialog")
                        .bind_motion(&entrance)
                        .max_w(px(420.0))
                        .p(px(20.0))
                        .gap(px(10.0))
                        .child(label(title, 16.0, 720, palette.ink))
                        .child(label(
                            i18n.t_args("unsaved-changes-description", &[("name", tab.name.get())]),
                            13.0,
                            550,
                            palette.muted,
                        ))
                        .child(
                            view()
                                .flex_row()
                                .gap(px(6.0))
                                .justify_end()
                                .child(
                                    control(
                                        palette,
                                        i18n.t("unsaved-changes-cancel"),
                                        false,
                                        move || close(false),
                                    )
                                    .element_ref(&cancel_button)
                                    .disabled(move || closing.get()),
                                )
                                .child(
                                    control(
                                        palette,
                                        i18n.t("unsaved-changes-discard"),
                                        true,
                                        move || close(true),
                                    )
                                    .disabled(move || closing.get()),
                                ),
                        ),
                ),
        )
}

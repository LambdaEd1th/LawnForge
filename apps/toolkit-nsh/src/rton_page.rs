use nsh_base::{
    EditorApi, EditorCommand, EditorSearch, EditorSearchResult, EditorSelection, EditorStyles,
    editor, input,
};
use nsh_core::{
    element::{Style, StyleRefinement},
    keymap::Keystroke,
    prelude::*,
};
use rton_editor_core::{TextFormat, WorkerEditorMode, format_bytes};
use rton_tool::file_paths;

use crate::{
    i18n::RtonI18n as I18n,
    rton_workspace::{RtonTab, RtonWorkspace, Surface, mode_name, text_mode},
    ui::{Palette, button, card, icon, island, label},
};

const FORMATS: [TextFormat; 3] = [TextFormat::Json, TextFormat::Yaml, TextFormat::Toml];
const FOLDER: &str =
    "M3 19h15a2 2 0 0 0 2-1.5l2-7H7l-2 7M3 19V6a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v2";
const PLUS: &str = "M12 5v14m-7-7h14";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";

pub(crate) fn rton_page(
    state: RtonWorkspace,
    shown: Memo<bool>,
    width: Memo<f32>,
    locale: Signal<&'static str>,
) -> View {
    let localize = move || I18n::new(locale.get());
    effect(move || {
        if shown.get()
            && !state.files_open.get()
            && !state.new_open.get()
            && !state.drawer.open.get_untracked()
            && let Some(tab) = state.active.get()
        {
            after_answer(move || {
                if shown.get()
                    && state.active.get() == Some(tab)
                    && !state.drawer.open.get_untracked()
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
            let command = (event.modifiers.cmd || event.modifiers.ctrl) && !event.modifiers.alt;
            match event.key.as_str() {
                "s" | "S" if command => state.save(None, localize()),
                "f" | "F" if command => state.search_open.set(true),
                "Escape" => {
                    if state.pending_close.get().is_some() {
                        state.pending_close.set(None);
                    } else if state.files_open.get() {
                        state.files_open.set(false);
                    } else if state.index_open.get() {
                        state.index_open.set(false);
                    } else if state.drawer.open.get() {
                        state.drawer.open.set(false);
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
            tabs(state, Palette::current(), localize(), width.get())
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
                                tab.surface.with(Surface::mode).text_format().is_some()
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
                            .child(dynamic(move || match tab.surface.get() {
                                Surface::Text { initial, format } => {
                                    text_editor(state, tab, locale, initial, format).into_element()
                                }
                                Surface::Bytes(bytes) => hex_preview(bytes).into_element(),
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
            move || state.new_open.get(),
            move || dynamic(move || new_menu(state, Palette::current(), localize())),
        ))
        .child(when(
            move || state.files_open.get(),
            move || file_sheet(state, width, locale),
        ))
        .child(when(
            move || state.index_open.get(),
            move || {
                dynamic(move || index_sheet(state, Palette::current(), localize(), width.get()))
            },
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

fn tabs(state: RtonWorkspace, palette: Palette, i18n: I18n, width: f32) -> View {
    view()
        .h(px(38.0))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            scroll()
                .horizontal()
                .h_full()
                .w_full()
                .min_w(px(0.0))
                .role(AccessibilityRole::Tablist)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(each(
                            state.tabs,
                            |tab| tab.id,
                            move |tab, _| {
                                let tab = tab.get_untracked();
                                let name = file_paths::leaf_display_name(&tab.name.get_untracked());
                                card(palette, 10.0)
                                    .w(px((width * 0.22).clamp(150.0, 260.0)))
                                    .h(px(32.0))
                                    .flex_shrink_0()
                                    .flex_row()
                                    .items_center()
                                    .px(px(8.0))
                                    .bg(move || {
                                        rgb(if state.active.get() == Some(tab) {
                                            palette.control_hover
                                        } else {
                                            palette.control
                                        })
                                    })
                                    .child(
                                        button(name.clone(), move || state.activate(tab))
                                            .role(AccessibilityRole::Tab)
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .justify_start()
                                            .h_full()
                                            .px(px(4.0))
                                            .child(
                                                view()
                                                    .w(px(6.0))
                                                    .h(px(6.0))
                                                    .rounded(px(3.0))
                                                    .flex_shrink_0()
                                                    .bg(move || {
                                                        rgb(
                                                            if state.active.get() == Some(tab)
                                                                || tab.dirty.get()
                                                            {
                                                                palette.accent
                                                            } else {
                                                                palette.faint
                                                            },
                                                        )
                                                    }),
                                            )
                                            .child(
                                                label(name.clone(), 12.0, 600, palette.ink)
                                                    .number_of_lines(1),
                                            ),
                                    )
                                    .child(
                                        button(
                                            format!("{} {name}", i18n.t("title-close-tab")),
                                            move || state.request_close(tab),
                                        )
                                        .w(px(24.0))
                                        .h(px(28.0))
                                        .child(icon(
                                            CLOSE,
                                            palette.muted,
                                            12.0,
                                        )),
                                    )
                                    .child(when(
                                        move || state.active.get() == Some(tab),
                                        move || {
                                            view()
                                                .absolute()
                                                .left(px(12.0))
                                                .right(px(12.0))
                                                .bottom(px(0.0))
                                                .h(px(2.0))
                                                .rounded(px(1.0))
                                                .bg(rgb(palette.accent))
                                                .pointer_events(PointerEvents::None)
                                        },
                                    ))
                            },
                        ))
                        .child(
                            button(i18n.t("toolbar-open"), move || {
                                state.new_open.update(|open| *open = !*open)
                            })
                            .test_id("rton-new")
                            .w(px(32.0))
                            .h(px(32.0))
                            .focusable(true)
                            .child(icon(PLUS, palette.muted, 15.0)),
                        ),
                ),
        )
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

fn text_editor(
    state: RtonWorkspace,
    tab: RtonTab,
    locale: Signal<&'static str>,
    initial: SharedString,
    format: TextFormat,
) -> View {
    let label_ = move || {
        Some(SharedString::from(
            I18n::new(locale.get()).t("editor-code-label"),
        ))
    };
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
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
                .on_change(move |text: &SharedString| tab.changed(text))
                .on_selection_change(move |selections: &Vec<EditorSelection>| {
                    tab.selection.set(selections.last().copied())
                })
                .on_search_change(move |result: &EditorSearchResult| {
                    tab.matches.set(Some(result.clone()))
                })
                .on_find_with_selection(move |value: &String| {
                    state.search.set(value.clone());
                    state.search_open.set(true);
                })
                .size_full(),
        )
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

fn hex_preview(bytes: std::sync::Arc<[u8]>) -> VirtualList {
    let rows = bytes.len().div_ceil(16);
    virtual_list(rows, move |position| {
        let offset = position.index().saturating_mul(16);
        let row = &bytes[offset..(offset + 16).min(bytes.len())];
        let hex = row
            .iter()
            .map(|value| format!("{value:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        let ascii = row
            .iter()
            .map(|&value| {
                if (0x20..=0x7e).contains(&value) {
                    value as char
                } else {
                    '·'
                }
            })
            .collect::<String>();
        let palette = Palette::current();
        view()
            .h(px(24.0))
            .px(px(12.0))
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .child(
                label(format!("{offset:08X}"), 11.0, 650, palette.faint).font_family("monospace"),
            )
            .child(label(format!("{hex:<47}"), 12.0, 530, palette.ink).font_family("monospace"))
            .child(label(ascii, 12.0, 530, palette.muted).font_family("monospace"))
    })
    .estimated_item_size(Points(24.0))
    .flex_1()
    .min_h(px(0.0))
    .test_id("rton-hex")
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

fn tool_controls(state: RtonWorkspace, palette: Palette, i18n: I18n) -> View {
    let no_tab = move || state.active.get().is_none() || state.busy.get();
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
            i18n.t("toolbar-group-format"),
            12.0,
            700,
            palette.muted,
        ))
        .child(
            view().flex_row().flex_wrap().gap(px(5.0)).children(
                [
                    WorkerEditorMode::RtonHex,
                    WorkerEditorMode::Json,
                    WorkerEditorMode::Yaml,
                    WorkerEditorMode::Toml,
                ]
                .map(|target| {
                    let extension = target.text_format().map_or("rton", TextFormat::extension);
                    control(palette, mode_name(target), false, move || {
                        state.switch(target, i18n)
                    })
                    .bg(move || {
                        rgb(
                            if state
                                .active
                                .get()
                                .is_some_and(|tab| tab.surface.with(Surface::mode) == target)
                            {
                                palette.accent_soft
                            } else {
                                palette.control
                            },
                        )
                    })
                    .test_id(&format!("rton-mode-{extension}"))
                    .disabled(no_tab)
                }),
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
                    control(palette, i18n.t("toolbar-compact"), false, move || {
                        state.compact.update(|value| *value = !*value)
                    })
                    .bg(move || {
                        rgb(if state.compact.get() {
                            palette.accent_soft
                        } else {
                            palette.control
                        })
                    }),
                )
                .child(
                    control(palette, i18n.t("toolbar-encrypted"), false, move || {
                        state.encrypted.update(|value| *value = !*value)
                    })
                    .bg(move || {
                        rgb(if state.encrypted.get() {
                            palette.accent_soft
                        } else {
                            palette.control
                        })
                    }),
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
                    control(palette, i18n.t("toolbar-wrap"), false, move || {
                        state.wrap.update(|value| *value = !*value)
                    })
                    .test_id("rton-wrap")
                    .bg(move || {
                        rgb(if state.wrap.get() {
                            palette.accent_soft
                        } else {
                            palette.control
                        })
                    }),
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
                    .disabled(no_tab),
                ),
        )
}

fn new_menu(state: RtonWorkspace, palette: Palette, i18n: I18n) -> View {
    view()
        .absolute()
        .inset_0()
        .child(
            view()
                .absolute()
                .inset_0()
                .on_press(move || state.new_open.set(false)),
        )
        .child(
            island(palette)
                .absolute()
                .top(px(39.0))
                .left(px(29.0))
                .p(px(8.0))
                .gap(px(5.0))
                .w(px(218.0))
                .child(control(palette, i18n.t("toolbar-open"), false, move || {
                    state.new_open.set(false);
                    state.choose(false, i18n);
                }))
                .children(FORMATS.map(|format| {
                    control(
                        palette,
                        i18n.t_args("tabs-new-file", &[("format", format.label().to_owned())]),
                        false,
                        move || state.new_document(format, i18n),
                    )
                    .test_id(&format!("rton-new-{}", format.extension()))
                })),
        )
}

fn sheet(
    palette: Palette,
    width: f32,
    start: bool,
    title: String,
    close: Signal<bool>,
    i18n: I18n,
    body: impl IntoElement,
) -> View {
    let panel = island(palette)
        .absolute()
        .top(px(10.0))
        .bottom(px(12.0))
        .w(px((width - 30.0).clamp(220.0, 300.0)))
        .when(start, |view| view.left(px(14.0)))
        .when(!start, |view| view.right(px(14.0)))
        .p(px(12.0))
        .gap(px(9.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(label(title, 15.0, 700, palette.ink))
                .child(
                    button(i18n.t("toolbar-close-menu"), move || close.set(false))
                        .test_id(if start {
                            "rton-close-files"
                        } else {
                            "rton-close-index"
                        })
                        .w(px(28.0))
                        .h(px(28.0))
                        .focusable(true)
                        .child(icon(CLOSE, palette.muted, 14.0)),
                ),
        )
        .child(body);
    view()
        .absolute()
        .inset_0()
        .child(
            view()
                .absolute()
                .inset_0()
                .bg(rgba(0x00000035))
                .on_press(move || close.set(false)),
        )
        .child(panel)
}

fn file_sheet(
    state: RtonWorkspace,
    width: Memo<f32>,
    locale: Signal<&'static str>,
) -> impl IntoElement {
    let query = signal(String::new());
    let visible = computed(move || {
        let needle = query.get().to_lowercase();
        state.files.with(|files| {
            files
                .iter()
                .filter(|file| file.name.to_lowercase().contains(&needle))
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    dynamic(move || {
        let palette = Palette::current();
        let i18n = I18n::new(locale.get());
        let body = view()
            .flex_1()
            .min_h(px(0.0))
            .gap(px(7.0))
            .child(field(palette, i18n.t("file-list-search-placeholder"), query).w_full())
            .child(
                virtual_list(
                    move || visible.with(Vec::len),
                    move |position| {
                        let file = visible.with(|files| files.get(position.index()).cloned());
                        file.map(|file| {
                            let name = file.name.clone();
                            let detail = format!(
                                "{} · {}",
                                file_paths::loadable_file_kind_label(&name),
                                format_bytes(file.size as usize)
                            );
                            button(name.clone(), move || state.open_file(file.clone(), i18n))
                                .h(px(48.0))
                                .px(px(8.0))
                                .rounded(px(8.0))
                                .w_full()
                                .justify_start()
                                .bg(rgb(palette.control))
                                .disabled(move || state.busy.get())
                                .child(
                                    view()
                                        .min_w(px(0.0))
                                        .gap(px(2.0))
                                        .child(
                                            label(name, 12.0, 650, palette.ink).number_of_lines(1),
                                        )
                                        .child(label(detail, 10.0, 520, palette.muted)),
                                )
                        })
                        .unwrap_or_else(view)
                    },
                )
                .estimated_item_size(Points(48.0))
                .flex_1()
                .min_h(px(0.0))
                .test_id("rton-files"),
            );
        sheet(
            palette,
            width.get(),
            true,
            i18n.t("panel-files"),
            state.files_open,
            i18n,
            body,
        )
    })
}

fn index_sheet(state: RtonWorkspace, palette: Palette, i18n: I18n, width: f32) -> View {
    let index = state.active.get().and_then(|tab| tab.index.get());
    let body = view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(8.0))
        .child(index.as_ref().map(|index| {
            label(
                format!("{}: {}", i18n.t("stats-nodes"), index.stats.nodes),
                12.0,
                700,
                palette.ink,
            )
            .test_id("rton-index-count")
        }))
        .child(index.map(|index| {
            virtual_list(index.rows.rows.len(), move |position| {
                index
                    .rows
                    .rows
                    .get(position.index())
                    .map(|row| {
                        view()
                            .h(px(30.0))
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .pl(px(5.0 + (row.depth.min(8) * 8) as f32))
                            .child(
                                label(row.label.clone(), 12.0, 650, palette.ink).number_of_lines(1),
                            )
                            .child(
                                label(row.preview.clone(), 10.0, 550, palette.muted)
                                    .number_of_lines(1),
                            )
                    })
                    .unwrap_or_else(view)
            })
            .estimated_item_size(Points(30.0))
            .flex_1()
            .min_h(px(0.0))
        }));
    sheet(
        palette,
        width,
        false,
        i18n.t("panel-inspector"),
        state.index_open,
        i18n,
        body,
    )
}

fn discard_dialog(
    state: RtonWorkspace,
    tab: RtonTab,
    palette: Palette,
    i18n: I18n,
) -> impl IntoElement {
    nsh_core::element::modal()
        .animation(ModalAnimation::None)
        .close_on_escape(true)
        .on_cancel(move || state.pending_close.set(None))
        .bg(rgba(0x00000066))
        .items_center()
        .justify_center()
        .px(px(12.0))
        .child(
            card(palette, 20.0)
                .max_w(px(420.0))
                .p(px(20.0))
                .gap(px(10.0))
                .child(label(
                    i18n.t("unsaved-changes-title"),
                    16.0,
                    720,
                    palette.ink,
                ))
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
                        .child(control(
                            palette,
                            i18n.t("unsaved-changes-cancel"),
                            false,
                            move || state.pending_close.set(None),
                        ))
                        .child(control(
                            palette,
                            i18n.t("unsaved-changes-discard"),
                            true,
                            move || state.close(tab),
                        )),
                ),
        )
}

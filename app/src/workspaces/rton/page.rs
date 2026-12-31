use super::{
    INLINE_WIDTH, short_window,
    splitter::{DOCK_MIN, Pane, Panels},
};
use crate::ui::file_menu;
use lawnforge_handoff::ToolKind;
use nsh_base::{
    EditorApi, EditorContextMenuEvent, EditorSearch, EditorSearchResult, EditorSelection, editor,
};
use nsh_core::{keymap::Keystroke, prelude::*};
use rton_editor_core::{TextFormat, WorkerEditorMode};

use crate::{
    i18n::RtonI18n as I18n,
    ui::{
        Palette, button, card,
        editor::editor_scrollbars,
        expressive::{self, Edge},
        icon, label, studio, workspace,
    },
    workspaces::rton::workspace::{RtonTab, RtonWorkspace, Surface, mode_name},
};

mod desk;
mod dock;
mod files;
mod find;
mod inspector;
mod tabs;
mod text_style;
mod unsaved;

pub(super) const IDENTITY_MIN_WIDTH: f32 = 935.0;
const FORMATS: [TextFormat; 3] = [TextFormat::Json, TextFormat::Yaml, TextFormat::Toml];
const CLOSE: &str = "m6 6 12 12M18 6 6 18";

fn sheet_header_card(palette: Palette) -> View {
    view()
        .rounded(px(20.0))
        .flex_shrink_0()
        .bg(rgb(palette.control))
        .p(px(13.0))
}

pub(crate) fn rton_page(
    state: RtonWorkspace,
    shown: Memo<bool>,
    shortcuts: Memo<bool>,
    frame: crate::ui::panels::Frame,
    viewport: Memo<f32>,
    height: Memo<f32>,
    locale: Signal<&'static str>,
) -> View {
    let localize = move || I18n::new(locale.get());
    let width = frame.width;
    let file_panel = files::Panel::new();
    let text_find = find::TextFind::new();
    text_find.bind_shortcut(state, shortcuts);
    let narrow = computed(move || viewport.get() <= 720.0);
    let confirmation_compact = computed(move || width.get() <= 640.0);
    let inset = move || if narrow.get() { 6.0 } else { 10.0 };
    let area = frame.padded(inset);
    // In a short workspace, Find temporarily occupies the document
    // action strip's space. Closing it restores the controls without
    // unmounting the editor or either search field.
    let bytes = computed(move || {
        state.active.get().is_some_and(|tab| {
            tab.opening_mode().is_none() && tab.surface.with(|s| matches!(s, Surface::Bytes(_)))
        })
    });
    let has_bytes = computed(move || {
        bytes.get()
            && state.active.get().is_some_and(|tab| {
                tab.hex
                    .current
                    .with(|doc| doc.as_ref().is_some_and(|data| !data.is_empty()))
            })
    });
    // Use the shell's single viewport snapshot for both axes. Removing
    // the inspector input inside ResizeObserver interrupts WebKit delivery.
    let wide = computed(move || area.widest() >= DOCK_MIN && height.get() >= 560.0);
    let files = dock::Dock::new(wide, state.files_sheet_open, false);
    let inspector = dock::Dock::new(
        computed(move || {
            wide.get()
                && state.active.get().is_some_and(|tab| {
                    tab.opening_mode().is_none()
                        && tab.surface.with(|s| s.mode().text_format().is_some())
                })
        }),
        state.inspector_sheet_open,
        true,
    );
    let panels = Panels::new(
        area,
        computed(move || files.docked()),
        computed(move || {
            if inspector.docked() {
                Some(Pane::Inspector)
            } else if has_bytes.get() && viewport.get() > 900.0 {
                Some(Pane::Bytes)
            } else {
                None
            }
        }),
    );
    let finding_text =
        computed(move || state.search_open.get() && find::active_text(state).is_some());
    let finding =
        computed(move || finding_text.get() || (has_bytes.get() && state.search_open.get()));
    let short = move || (bytes.get() || finding_text.get()) && short_window();
    let compact_find = move || {
        finding.get()
            && height.get()
                < if panels.workspace.get() < INLINE_WIDTH {
                    590.0
                } else {
                    500.0
                }
    };
    effect(move || {
        if shown.get()
            && !state.files_sheet_open.get()
            && !state.new_open.get()
            && let Some(tab) = state.active.get()
            && tab.opening_mode().is_none()
            && tab
                .surface
                .with(|surface| surface.mode().text_format().is_some())
        {
            after_answer(move || {
                if shown.get()
                    && state.active.get() == Some(tab)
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
    // Text and bytes each dock Find below the editor and its right panel.
    // The file list keeps its full height when Find opens or closes.
    let editor_body = view()
        .test_id("rton-editor-body")
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .flex_row()
        .child(
            view()
                .test_id("rton-workspace-card")
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .overflow_hidden()
                .rounded(px(22.0))
                .bg(move || {
                    rgb(if state.active.get().is_some() {
                        Palette::current().tool_surface()
                    } else {
                        Palette::current().background
                    })
                })
                .child(when(
                    move || state.active.get().is_none(),
                    move || {
                        dynamic(move || {
                            empty_stage(
                                state,
                                Palette::current(),
                                localize(),
                                files,
                                panels.workspace,
                            )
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
                                    Surface::Text { initial, format } => text_editor(
                                        state, tab, shown, locale, initial, format, text_find,
                                    )
                                    .into_element(),
                                    Surface::Bytes(_) => super::hex::surface(
                                        tab,
                                        panels,
                                        viewport,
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
                    move || state.hover_drop.get(),
                    move || {
                        dynamic(move || {
                            crate::ui::workspace::drop_indicator(
                                Palette::current(),
                                localize().t("drop-title"),
                            )
                        })
                    },
                )),
        )
        .child(when(
            move || shown.get() && inspector.docked(),
            move || {
                dynamic(move || {
                    panels.inspector.handle(
                        Palette::current(),
                        "rton-inspector-splitter",
                        localize().t("inspector-resize"),
                    )
                })
            },
        ))
        .child(when(
            move || shown.get() && inspector.docked(),
            move || {
                dynamic(move || {
                    state.active.get().map(|tab| {
                        panels.inspector.dock(
                            inspector::dock(
                                state,
                                tab,
                                Palette::current(),
                                localize(),
                                inspector.pinned,
                            )
                            .flex_1(),
                        )
                    })
                })
            },
        ));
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
        .px(move || px(inset()))
        .pt(move || px(if narrow.get() { 2.0 } else { 4.0 }))
        .pb(move || px(if narrow.get() { 6.0 } else { 10.0 }))
        .gap(move || px(if narrow.get() { 7.0 } else { 10.0 }))
        .style_when(short, |s| s.gap(px(4.0)).py(px(2.0)))
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
        .capture_keys(KeyCapture::keys(
            ["ctrl+s", "cmd+s"]
                .into_iter()
                .filter_map(|key| Keystroke::parse_with(key, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            // Escape on the unsaved-changes Dialog goes through its cancel
            // event. Clearing here would cut the modal's exit short.
            if state.pending_close.get_untracked().is_some()
                || state.pending_file_removal.get_untracked().is_some()
            {
                return;
            }
            let command = (event.modifiers.cmd || event.modifiers.ctrl) && !event.modifiers.alt;
            match event.key.as_str() {
                "s" | "S" if command => state.save(None, localize()),
                "Escape" => {
                    if state.files_sheet_open.get() {
                        state.files_sheet_open.set(false);
                    } else if state.inspector_sheet_open.get() {
                        state.inspector_sheet_open.set(false);
                    } else if state.new_open.get() {
                        state.new_open.set(false);
                    } else {
                        text_find.close(state);
                    }
                }
                _ => {}
            }
        })
        .child(when(
            move || state.active.get().is_some(),
            move || {
                dynamic(move || {
                    tabs::strip(state, Palette::current(), localize(), viewport).style_when(
                        move || compact_find() && height.get() < 370.0,
                        |s| s.hidden(),
                    )
                })
            },
        ))
        .child(dynamic(move || {
            state.active.get().map(|tab| {
                desk::tools(
                    state,
                    tab,
                    Palette::current(),
                    localize(),
                    text_find,
                    desk::Layout {
                        area,
                        files,
                        inspector,
                    },
                )
                .style_when(compact_find, |s| s.hidden())
            })
        }))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .flex_row()
                .child(when(
                    move || shown.get() && files.docked(),
                    move || {
                        panels
                            .files
                            .dock(files::dock(state, file_panel, locale, files.pinned))
                    },
                ))
                .child(when(
                    move || shown.get() && files.docked(),
                    move || {
                        dynamic(move || {
                            panels.files.handle(
                                Palette::current(),
                                "rton-files-splitter",
                                localize().t("file-list-resize"),
                            )
                        })
                    },
                ))
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .min_w(px(0.0))
                        .child(editor_body)
                        .child(when(
                            move || finding_text.get(),
                            move || {
                                dynamic(move || {
                                    text_find.panel(
                                        state,
                                        panels.workspace,
                                        Palette::current(),
                                        localize(),
                                    )
                                })
                            },
                        )),
                ),
        )
        .child(dynamic(move || {
            let tab = state.active.get();
            (tab.is_some()
                || state
                    .status
                    .with(|s| s.as_ref().is_some_and(|(_, error)| *error)))
            .then(|| {
                desk::status(state, tab, Palette::current(), localize())
                    .style_when(short, |s| s.min_h(px(24.0)).py(px(2.0)))
                    .style_when(
                        move || {
                            short()
                                && (finding.get()
                                    || (panels.workspace.get() < INLINE_WIDTH
                                        && height.get() < 360.0))
                                && !state
                                    .status
                                    .with(|s| s.as_ref().is_some_and(|(_, error)| *error))
                        },
                        |s| s.hidden(),
                    )
            })
        }))
        .child(when(
            move || shown.get() && files.sheet_open(),
            move || files::sheet(state, file_panel, width, locale),
        ))
        .child(when(
            move || shown.get() && inspector.sheet_open(),
            move || inspector::sheet(state, width, locale),
        ))
        .child(dynamic(move || {
            state.pending_file_removal.get().map(|keys| {
                let i18n = localize();
                let name = untracked(|| state.file_list(i18n))
                    .into_iter()
                    .find(|item| item.dirty && keys.contains(&item.key))
                    .map(|item| item.path)
                    .unwrap_or_default();
                unsaved::dialog(
                    state,
                    unsaved::Request::Files(keys),
                    name,
                    Palette::current(),
                    i18n,
                    confirmation_compact,
                )
            })
        }))
        .child(dynamic(move || {
            state.pending_close.get().map(|tab| {
                unsaved::dialog(
                    state,
                    unsaved::Request::Tab(tab.id),
                    tab.name.get(),
                    Palette::current(),
                    localize(),
                    confirmation_compact,
                )
            })
        }));
    #[cfg(not(target_arch = "wasm32"))]
    let page = page
        .on_file_drag_enter(move || state.hover_drop.set(!state.busy.get()))
        .on_file_drag_leave(move || state.hover_drop.set(false))
        .on_file_drop(move |event: &FileDropEvent| state.drop_native(event, localize()));
    page
}

#[cfg(target_arch = "wasm32")]
fn watch_drops(state: RtonWorkspace, locale: Signal<&'static str>) {
    use crate::platform::files::web::{FileDrag, drops};
    use futures_util::StreamExt;

    if let Ok(mut incoming) = drops("rton-workspace", true) {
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

fn empty_stage(
    state: RtonWorkspace,
    palette: Palette,
    i18n: I18n,
    files: dock::Dock,
    workspace_width: Memo<f32>,
) -> View {
    use crate::ui::launch;
    let landscape = || window().height.0 < 460.0 && window().width.0 >= 360.0;
    launch::landing_in(
        palette,
        ToolKind::Rton,
        "rton-empty-stage-icon",
        move || {
            if files.docked() {
                workspace_width.get()
            } else {
                window().width.0
            }
        },
        view()
            .child(launch::title(palette, i18n.t("drop-title")).test_id("rton-empty-stage-title"))
            .child(launch::description(
                palette,
                i18n.t_args(
                    "drop-subtitle",
                    &[(
                        "hint",
                        ".rton / .json / .yaml / .yml / .toml / RTON bytes".to_owned(),
                    )],
                ),
            ))
            .child(
                launch::actions()
                    .test_id("rton-empty-actions")
                    .child(
                        view()
                            .gap(px(8.0))
                            .style_when(landscape, |s| s.flex_row())
                            .child(
                                launch::action(
                                    palette,
                                    i18n.t("toolbar-open"),
                                    Some(crate::ui::workspace::OPEN_FOLDER),
                                    true,
                                    move || state.choose(false, i18n),
                                )
                                .test_id("rton-open-empty")
                                .style_when(landscape, |s| s.flex_1().min_w(px(0.0)).px(px(10.0)))
                                .disabled(move || state.busy.get()),
                            )
                            .child(
                                launch::action(
                                    palette,
                                    i18n.t("toolbar-folder"),
                                    Some(crate::ui::workspace::FOLDER),
                                    false,
                                    move || state.choose(true, i18n),
                                )
                                .test_id("rton-open-folder-empty")
                                .style_when(landscape, |s| s.flex_1().min_w(px(0.0)).px(px(10.0)))
                                .disabled(move || state.busy.get()),
                            ),
                    )
                    .child(when(
                        move || state.has_indexed_files() && !files.docked(),
                        move || {
                            launch::action(
                                palette,
                                i18n.t("file-list-title"),
                                Some(crate::ui::commands::LIST),
                                false,
                                move || files.toggle(),
                            )
                            .test_id("rton-toggle-files")
                        },
                    ))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                Edge::First.shape(
                                    launch::action(
                                        palette,
                                        nsh_core::t!("desk-new-title"),
                                        Some(workspace::FILE),
                                        false,
                                        move || state.new_default_document(i18n),
                                    )
                                    .flex_1()
                                    .test_id("rton-new")
                                    .disabled(move || state.busy.get()),
                                    52.0,
                                ),
                            )
                            .child(new_menu(state, palette, i18n, false)),
                    ),
            )
            .child(
                view()
                    .test_id("rton-empty-formats")
                    .w_full()
                    .gap(px(6.0))
                    .mt(px(4.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(label(
                                nsh_core::t!("desk-default-format"),
                                12.0,
                                580,
                                palette.muted,
                            ))
                            .child(desk::wrap(state, palette, i18n)),
                    )
                    .child(desk::formats(state, palette, i18n, || true).w_full()),
            ),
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
    text_find: find::TextFind,
) -> View {
    let visible = computed(move || shown.get() && state.active.get() == Some(tab));
    let edit_menu = crate::ui::editor::EditMenu::editable(visible, tab.editor);
    let scrollbars = editor_scrollbars();
    let last_query = stored(None::<(String, bool)>);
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
        // Editor handles pointer selection itself. Keep its IME input focused
        // when the Web host receives a press on the painted code above it.
        .focusable(false)
        .mt(px(8.0))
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
                .scroll_beyond_last_line(false)
                .auto_close(false)
                .auto_indent(false)
                .folding(false)
                .indent_guides(false)
                .highlighting(true)
                .font_family(Some(SharedString::from(super::MONO_FONT_FAMILY)))
                .font_size(Points(13.0))
                .line_height(Points(21.0))
                .styles(move || text_style::editor(Palette::current()))
                .search(move || {
                    (visible.get() && state.search_open.get()).then(|| {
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
                    edit_menu.selection_changed(selections, moved);
                })
                .on_context_menu(move |event: &EditorContextMenuEvent| edit_menu.show(event))
                .on_focus(move || edit_menu.editor_focused.set(true))
                .on_blur(move || edit_menu.editor_focused.set(false))
                .on_search_change(move |result: &EditorSearchResult| {
                    tab.matches.set(Some(result.clone()));
                    let next = find::query(state, tab, visible.get_untracked());
                    let changed = last_query.replace(next.clone()) != next;
                    if changed
                        && result.count > 0
                        && result.current != Some(0)
                        && let Some(next) = next
                    {
                        find::select_first(state, tab, visible, next);
                    }
                })
                .on_find_with_selection(move |value: &String| {
                    state.search.set(value.clone());
                    text_find.show(state);
                })
                .size_full(),
        )
        .child(scrollbars)
        .child(edit_menu.popup(locale))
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

fn new_menu(state: RtonWorkspace, palette: Palette, i18n: I18n, loaded: bool) -> impl IntoElement {
    let height = if loaded {
        crate::ui::target_size(32.0)
    } else {
        52.0
    };
    let trigger = Edge::Last.shape(
        button(
            nsh_core::t!(if loaded { "desk-file" } else { "desk-new" }),
            || {},
        )
        .test_id("rton-new-menu")
        .h(move || {
            px(if !loaded && window().height.0 < 460.0 {
                44.0
            } else {
                height
            })
        })
        .w(px(if loaded {
            crate::ui::target_size(30.0)
        } else {
            48.0
        }))
        .flex_shrink_0()
        .bg(rgb(if loaded {
            palette.accent_soft
        } else {
            palette.control
        }))
        .hover(move |s| s.bg(rgb(crate::ui::mix(palette.accent_soft, palette.accent, 16))))
        .focusable(true)
        .disabled(move || state.busy.get())
        .child(expressive::arrow(palette.on_soft, move || {
            state.new_open.get()
        })),
        height,
    );
    let mut actions = file_menu::anchored(palette, state.new_open, trigger);
    if loaded {
        actions = actions
            .child(
                file_menu::item(
                    palette,
                    nsh_core::t!("desk-open"),
                    workspace::OPEN_FOLDER,
                    move || state.choose(false, i18n),
                )
                .test_id("rton-open-menu"),
            )
            .child(
                file_menu::item(
                    palette,
                    nsh_core::t!("desk-folder"),
                    workspace::FOLDER,
                    move || state.choose(true, i18n),
                )
                .test_id("rton-folder-menu"),
            )
            .child(file_menu::divider(palette));
    }
    actions.children(FORMATS.map(|format| {
        file_menu::item(
            palette,
            i18n.t_args("tabs-new-file", &[("format", format.label().to_owned())]),
            match format {
                TextFormat::Json => "M9 3H7v6l-3 3 3 3v6h2M15 3h2v6l3 3-3 3v6h-2",
                TextFormat::Yaml => "M4 5h10M8 12h12M8 19h9M4 12h.1M4 19h.1",
                TextFormat::Toml => "M8 3H4v18h4M16 3h4v18h-4M9 10h6m-6 4h6",
            },
            move || state.new_document(format, i18n),
        )
        .test_id(&format!("rton-new-{}", format.extension()))
    }))
}

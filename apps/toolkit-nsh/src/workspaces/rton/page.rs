use nsh_base::{
    EditorApi, EditorContextMenuEvent, EditorSearch, EditorSearchResult, EditorSelection,
    MenuEvent, MenuItemElement, editor, menu, menu_item,
};
use nsh_core::{keymap::Keystroke, prelude::*};
use rton_editor_core::{TextFormat, WorkerEditorMode};

use crate::{
    i18n::RtonI18n as I18n,
    ui::{
        Palette, button, card,
        editor::editor_scrollbars,
        icon, label,
        workspace::{centered_landing, document_shadow, stage_folder, stage_formats},
    },
    workspaces::rton::workspace::{RtonTab, RtonWorkspace, Surface, mode_name},
};

mod drawer;
mod editor_menu;
mod files;
mod find;
mod inspector;
mod tabs;
mod text_style;
mod unsaved;

const FORMATS: [TextFormat; 3] = [TextFormat::Json, TextFormat::Yaml, TextFormat::Toml];
const CLOSE: &str = "m6 6 12 12M18 6 6 18";

fn sheet_header_card(palette: Palette) -> View {
    card(palette, 16.0)
        .flex_shrink_0()
        .bg(rgb(palette.control).alpha(0.78))
        .shadow([BoxShadow {
            offset_y: px(1.0),
            color: rgb(0xffffff).alpha(0.42).into(),
            inset: true,
            ..Default::default()
        }])
        .p(px(12.0))
}

pub(crate) fn rton_page(
    state: RtonWorkspace,
    shown: Memo<bool>,
    shortcuts: Memo<bool>,
    width: Memo<f32>,
    locale: Signal<&'static str>,
) -> View {
    let localize = move || I18n::new(locale.get());
    let file_panel = files::Panel::new();
    let text_find = find::TextFind::new();
    text_find.bind_shortcut(state, shortcuts);
    let viewport = computed(move || window().width.0);
    let narrow = computed(move || viewport.get() <= 720.0);
    let confirmation_compact = computed(move || width.get() <= 640.0);
    let inset = move || {
        if narrow.get() {
            6.0
        } else if viewport.get() <= 1200.0 {
            10.0
        } else {
            22.0
        }
    };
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
        .mx(move || px(crate::ui::workspace::drawer_margin(viewport.get())))
        .pl(move || state.drawer.content_padding(width.get(), inset(), 0.0))
        .pr(move || px(inset()))
        .pt(move || px(if narrow.get() { 2.0 } else { 4.0 }))
        .pb(move || px(if narrow.get() { 6.0 } else { 10.0 }))
        .gap(move || px(if narrow.get() { 7.0 } else { 10.0 }))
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
                    if state.files_open.get() {
                        state.files_open.set(false);
                    } else if state.index_open.get() {
                        state.index_open.set(false);
                    } else if state.drawer.open.get() {
                        state.drawer.dismiss();
                    } else if state.new_open.get() {
                        state.new_open.set(false);
                    } else {
                        text_find.close(state);
                    }
                }
                _ => {}
            }
        })
        .child(dynamic(move || {
            tabs::strip(state, Palette::current(), localize(), viewport.get())
        }))
        .child(
            view()
                .test_id("rton-workspace-card")
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .overflow_hidden()
                .rounded(px(16.0))
                .border_1()
                .p(move || px(if width.get() <= 640.0 { 6.0 } else { 0.0 }))
                .bg(move || rgb(Palette::current().card))
                .border_color(move || rgb(Palette::current().border))
                .style_with(|style| style.shadow(document_shadow(Palette::current().dark)))
                .child(when(
                    move || state.active.get().is_none(),
                    move || {
                        dynamic(move || {
                            empty_stage(state, Palette::current(), localize(), width.get() <= 640.0)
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
                                        width,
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
                    move || state.search_open.get() && find::active_text(state).is_some(),
                    move || dynamic(move || text_find.panel(state, Palette::current(), localize())),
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
                    let host_width = if viewport.get() <= 1200.0 {
                        viewport.get()
                    } else {
                        width.get() + 12.0
                    };
                    state
                        .drawer
                        .overlay(Palette::current(), width.get(), move || {
                            drawer::content(
                                state,
                                Palette::current(),
                                localize(),
                                host_width,
                                text_find,
                            )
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

fn empty_stage(state: RtonWorkspace, palette: Palette, i18n: I18n, compact: bool) -> View {
    let open = button(i18n.t("toolbar-open"), move || state.choose(false, i18n))
        .test_id("rton-open-empty")
        .focusable(true)
        .disabled(move || state.busy.get());
    centered_landing(
        view()
            .p(px(28.0))
            .gap(px(9.0))
            .child(stage_folder(open, palette, 24.0))
            .child(
                label(i18n.t("drop-title"), 18.0, 850, palette.ink)
                    .test_id("rton-empty-stage-title")
                    .letter_spacing(px(-0.36))
                    .line_height(px(27.0))
                    .text_center(),
            )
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
                    400,
                    if palette.dark {
                        0x94a3b8
                    } else {
                        palette.muted
                    },
                )
                .w_full()
                .max_w(px(470.0))
                .line_height(px(19.2))
                .text_center(),
            )
            .child(
                (!compact).then(|| stage_formats(palette, "RTON").test_id("rton-empty-formats")),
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
    let edit_menu = editor_menu::EditMenu::new(visible, tab);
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
                .classes(text_style::editor_classes())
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
                    edit_menu.selection_changed(tab, selections, moved);
                })
                .on_context_menu(move |event: &EditorContextMenuEvent| edit_menu.show(tab, event))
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
        .child(edit_menu.popup(tab, locale))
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

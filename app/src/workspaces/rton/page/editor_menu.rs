use nsh_base::{
    ContextMenuEvents, EditorApi, EditorCommand, EditorContextMenuEvent, EditorSelection,
    OpenChangeReason,
};
use nsh_core::{keymap::When, prelude::*};

use crate::{
    i18n::RtonI18n as I18n,
    ui::{Palette, file_menu},
    workspaces::rton::workspace::RtonTab,
};

#[derive(Clone, Copy)]
pub(super) struct EditMenu {
    pub(super) editor_frame: ElementRef,
    pub(super) editor_focused: Signal<bool>,
    visible: Memo<bool>,
    open: Signal<bool>,
    point: Signal<Point<Points>>,
    has_selection: Signal<bool>,
    request: Stored<u64>,
}

impl EditMenu {
    pub(super) fn new(visible: Memo<bool>, tab: RtonTab) -> Self {
        let menu = Self {
            editor_frame: element_ref(),
            editor_focused: signal(false),
            visible,
            open: signal(false),
            point: signal(Point::default()),
            has_selection: signal(false),
            request: stored(0),
        };
        effect(move || {
            if !visible.get() && menu.open.get_untracked() {
                menu.open.set(false);
            }
        });
        // NSH's menu now takes printable keys for typeahead even when an
        // outside text field has focus. While the editor keeps the caret,
        // send the first typed character through its normal undoable edit.
        // Focus in the menu itself keeps NSH's typeahead and navigation.
        effect(move || {
            if menu.open.get() && menu.editor_focused.get() && visible.get() {
                // NSH rebinds typeahead when focus leaves the popup. Install
                // the editor binding after that commit: the newest one wins.
                // This effect owns it, so moving into the menu releases it.
                after_answer(move || {
                    on_key_char(
                        KeyOptions {
                            when: When::Always,
                            ..Default::default()
                        },
                        move |text| {
                            if let Some(api) = tab.editor.api::<EditorApi>() {
                                menu.open.set(false);
                                type_from_menu(&api, text);
                            }
                        },
                    );
                });
            }
        });
        menu
    }

    pub(super) fn selection_changed(
        self,
        tab: RtonTab,
        selections: &[EditorSelection],
        moved: bool,
    ) {
        self.has_selection.set(has_text_selection(selections));
        if moved && self.open.get_untracked() {
            self.close_and_refocus(tab);
        }
    }

    pub(super) fn edited(self) {
        if self.open.get_untracked() {
            self.open.set(false);
        }
    }

    pub(super) fn show(self, tab: RtonTab, event: &EditorContextMenuEvent) {
        let (x, y) = (event.x, event.y);
        let request = self.request.get().wrapping_add(1);
        self.request.replace(request);
        // The editor handles the secondary click/hold itself and reports its
        // coordinates without moving the selection. Re-anchor a stock menu to
        // that point instead of competing with the editor's gesture handler.
        spawn(async move {
            let Some(frame) = self.editor_frame.measure().await else {
                return;
            };
            if !self.visible.get_untracked() || self.request.get() != request {
                return;
            }
            self.point.set(point(x - frame.page.x, y - frame.page.y));
            let Some(api) = tab.editor.api::<EditorApi>() else {
                return;
            };
            let offset = api.scroll_offset();
            self.open.set(true);
            // The stock Editor exposes its offset, but no scroll event.
            // Check only for the lifetime of this menu opening, so wheel,
            // scrollbar and programmatic scrolling all retire the popup.
            loop {
                next_frame().await;
                if !self.open.get_untracked()
                    || !self.visible.get_untracked()
                    || self.request.get() != request
                {
                    break;
                }
                let Some(api) = tab.editor.api::<EditorApi>() else {
                    break;
                };
                if api.scroll_offset() != offset {
                    self.close_and_refocus(tab);
                    break;
                }
            }
        });
    }

    fn close_and_refocus(self, tab: RtonTab) {
        let request = self.request.get();
        self.open.set(false);
        after_answer(move || {
            if self.visible.get_untracked()
                && self.request.get() == request
                && let Some(api) = tab.editor.api::<EditorApi>()
            {
                api.focus();
            }
        });
    }

    fn keep_editor_focus(self, tab: RtonTab) {
        if !is_desktop() {
            return;
        }
        let request = self.request.get();
        // NSH focuses the first item on a programmatic opening. This was a
        // pointer opening reported by the Editor, so hand focus back to its
        // input after the menu lays out. NSH's popup still handles arrow
        // entry, Escape and choosing menu items; typing uses the real input.
        drop(spawn(async move {
            next_frame().await;
            if self.open.get_untracked()
                && self.visible.get_untracked()
                && self.request.get() == request
                && let Some(api) = tab.editor.api::<EditorApi>()
            {
                api.focus();
            }
        }));
    }

    pub(super) fn popup(self, tab: RtonTab, locale: Signal<&'static str>) -> impl IntoElement {
        dynamic(move || {
            let palette = Palette::current();
            let i18n = I18n::new(locale.get());
            let item = |id, title, glyph, command, needs_selection| {
                file_menu::item(palette, i18n.t(title), glyph, move || {
                    if let Some(api) = tab.editor.api::<EditorApi>()
                        && (!needs_selection || has_text_selection(&api.selections()))
                    {
                        // Release menu focus before the command: it can
                        // edit synchronously or return after a clipboard
                        // request, and stock closing starts after Select.
                        self.close_and_refocus(tab);
                        api.focus();
                        api.run(command);
                    }
                })
                .test_id(id)
                // Don't let delayed menu focus retake the keyboard after closing.
                .disabled(move || {
                    !self.open.get() || (needs_selection && !self.has_selection.get())
                })
            };
            file_menu::context(palette)
                .open(move || Some(self.open.get() && self.visible.get()))
                .trigger(view().size(px(1.0)).pointer_events(PointerEvents::None))
                .on_open(move || self.keep_editor_focus(tab))
                .on_open_change(move |event: &ContextMenuEvents| {
                    if let ContextMenuEvents::OpenChange(false, reason) = event {
                        if matches!(reason, OpenChangeReason::Select | OpenChangeReason::Cancel) {
                            self.close_and_refocus(tab);
                        } else {
                            self.open.set(false);
                        }
                    }
                })
                .child(item(
                    "rton-text-copy",
                    "editor-context-copy",
                    file_menu::COPY,
                    EditorCommand::Copy,
                    true,
                ))
                .child(item(
                    "rton-text-cut",
                    "editor-context-cut",
                    file_menu::CUT,
                    EditorCommand::Cut,
                    true,
                ))
                .child(item(
                    "rton-text-paste",
                    "editor-context-paste",
                    file_menu::PASTE,
                    EditorCommand::Paste,
                    false,
                ))
                .child(file_menu::divider(palette))
                .child(item(
                    "rton-text-select-all",
                    "editor-context-select-all",
                    file_menu::SELECT_ALL,
                    EditorCommand::SelectAll,
                    false,
                ))
                .absolute()
                // The menu is portalled outside this 1pt layout anchor. The
                // anchor itself must not intercept a second click at the same spot.
                .pointer_events(PointerEvents::None)
                .left(move || px(self.point.get().x.0))
                .top(move || px(self.point.get().y.0))
        })
    }
}

fn type_from_menu(api: &EditorApi, text: &str) {
    api.insert(text.to_owned());
    // NSH follows a selection through a replacement. Collapse it at the end
    // of the inserted text so the next key appends, even for a reversed range.
    let mut selections = api.selections();
    if has_text_selection(&selections) {
        for range in &mut selections {
            *range = EditorSelection::caret(range.anchor.max(range.head));
        }
        api.set_selections(selections);
    }
}

fn has_text_selection(selections: &[EditorSelection]) -> bool {
    selections
        .iter()
        .any(|selection| selection.anchor != selection.head)
}

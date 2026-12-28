use nsh_base::{ContextMenuEvents, OpenChangeReason};
use nsh_core::prelude::*;

use crate::{
    i18n::RtonI18n as I18n,
    ui::{Palette, file_menu},
};

use super::{Grid, Lane};

const CUT: &str =
    "M8 8 21 21M8 16l13-13M9 6a3 3 0 1 1-6 0 3 3 0 1 1 6 0ZM9 18a3 3 0 1 1-6 0 3 3 0 1 1 6 0Z";
const PASTE: &str = "M9 5H5v16h14V5h-4M9 3h6v4H9zM9 12h6m-6 4h4";
const SELECT_ALL: &str =
    "M3 7V3h4M17 3h4v4m0 10v4h-4M7 21H3v-4M3 11v2M21 11v2M11 3h2M11 21h2M8 8h8v8H8z";

#[derive(Clone, Copy)]
pub(super) struct EditMenu {
    active: Memo<bool>,
    open: Signal<bool>,
    anchor: Signal<Point<Points>>,
}

impl EditMenu {
    pub(super) fn new(active: Memo<bool>) -> Self {
        let menu = Self {
            active,
            open: signal(false),
            anchor: signal(Point::default()),
        };
        effect(move || {
            if !active.get() && menu.open.get_untracked() {
                menu.open.set(false);
            }
        });
        menu
    }

    pub(super) fn show(self, grid: Grid, offset: usize, lane: Lane, at: Point<Points>) {
        let len = grid.len();
        if !self.active.get_untracked() || offset >= len {
            return;
        }
        grid.pending.set(None);
        grid.cursor
            .update(|cursor| *cursor = cursor.context_target(offset, lane, len));
        spawn(async move {
            if let Some(frame) = grid.focus.measure().await
                && self.active.get_untracked()
            {
                self.anchor
                    .set(point(at.x - frame.page.x, at.y - frame.page.y));
                self.open.set(true);
            }
        });
    }

    /// Returns whether the gesture belonged to the menu, not the grid.
    pub(super) fn dismiss(self, focus: ElementRef) -> bool {
        if !self.open.get_untracked() {
            return false;
        }
        self.open.set(false);
        focus.focus();
        true
    }

    pub(super) fn backdrop(self, focus: ElementRef) -> impl IntoElement {
        let desktop = is_desktop();
        // Keep the legacy input shield under the stock popup. Otherwise NSH
        // dismisses on mouse-down and the same click also edits the grid.
        // Touch menus already have their own backdrop.
        when(
            move || desktop && self.open.get() && self.active.get(),
            move || {
                overlay()
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::Auto)
                    .focusable(false)
                    .accessibility_elements_hidden(true)
                    .test_id("rton-hex-menu-backdrop")
                    .on_press(move || {
                        self.dismiss(focus);
                    })
                    .on_context_menu(move |_: &ContextMenuEvent| {
                        self.dismiss(focus);
                    })
                    .on_wheel(move |_: &WheelEvent| {
                        self.dismiss(focus);
                    })
            },
        )
    }

    pub(super) fn popup(self, grid: Grid, locale: Signal<&'static str>) -> impl IntoElement {
        let desktop = is_desktop();
        dynamic(move || {
            let palette = Palette::current();
            let i18n = I18n::new(locale.get());
            let choice = |id, title, glyph, action: fn(Grid)| {
                file_menu::item(palette, i18n.t(title), glyph, move || action(grid)).test_id(id)
            };
            file_menu::context(palette)
                .open(move || Some(self.open.get() && self.active.get()))
                // Desktop's shield must receive both buttons. Otherwise the
                // popup consumes a secondary press before it reaches us.
                .close_on_press_outside(!desktop)
                .trigger(view().size(px(1.0)).pointer_events(PointerEvents::None))
                .on_open_change(move |event: &ContextMenuEvents| {
                    if let ContextMenuEvents::OpenChange(false, reason) = event {
                        self.open.set(false);
                        if matches!(
                            reason,
                            OpenChangeReason::Select
                                | OpenChangeReason::Cancel
                                | OpenChangeReason::PressOutside
                                | OpenChangeReason::BackdropPress
                        ) {
                            after_answer(move || {
                                if self.active.get_untracked() {
                                    grid.focus.focus();
                                }
                            });
                        }
                    }
                })
                .child(choice(
                    "rton-hex-copy",
                    "editor-context-copy",
                    file_menu::COPY,
                    |grid| grid.copy(false),
                ))
                .child(choice("rton-hex-cut", "editor-context-cut", CUT, |grid| {
                    grid.copy(true)
                }))
                .child(choice(
                    "rton-hex-paste",
                    "editor-context-paste",
                    PASTE,
                    Grid::paste,
                ))
                .child(file_menu::divider(palette))
                .child(choice(
                    "rton-hex-select-all",
                    "editor-context-select-all",
                    SELECT_ALL,
                    Grid::select_all,
                ))
                // A single portal serves all virtualized cells. The inert
                // anchor cannot swallow another right-click at the same point.
                .absolute()
                .pointer_events(PointerEvents::None)
                .left(move || px(self.anchor.get().x.0))
                .top(move || px(self.anchor.get().y.0))
        })
    }
}

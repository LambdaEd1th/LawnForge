use nsh_base::{ContextMenuEvents, OpenChangeReason, context_menu, menu_item, menu_separator};
use nsh_core::prelude::*;

use crate::{
    i18n::RtonI18n as I18n,
    ui::{Palette, label},
};

use super::{Grid, Lane};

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
            let choice = |id, title, action: fn(Grid)| {
                menu_item()
                    .test_id(id)
                    .accessibility_label(i18n.t(title))
                    .h(px(28.0))
                    .justify_center()
                    .px(px(8.0))
                    .rounded(px(6.0))
                    .hover(move |style| style.bg(rgb(palette.accent_soft)))
                    .focus(move |style| style.bg(rgb(palette.accent_soft)))
                    .child(label(i18n.t(title), 12.0, 550, palette.ink))
                    .on_select(move || action(grid))
            };
            context_menu()
                .open(move || Some(self.open.get() && self.active.get()))
                .trigger(view().size(px(1.0)).pointer_events(PointerEvents::None))
                .on_open_change(move |event: &ContextMenuEvents| {
                    if let ContextMenuEvents::OpenChange(false, reason) = event {
                        // On desktop the backdrop finishes this gesture. Do
                        // not unmount it before a right-click is delivered.
                        if desktop && *reason == OpenChangeReason::PressOutside {
                            return;
                        }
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
                .popup_style(move |style| {
                    style
                        .min_w(px(142.0))
                        .p(px(4.0))
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                        .shadow_md()
                        .transition_opacity()
                        .duration(120.0)
                        .ease_in()
                })
                .popup_ending_style(|style| style.opacity(0.0))
                .child(choice("rton-hex-copy", "editor-context-copy", |grid| {
                    grid.copy(false)
                }))
                .child(choice("rton-hex-cut", "editor-context-cut", |grid| {
                    grid.copy(true)
                }))
                .child(choice(
                    "rton-hex-paste",
                    "editor-context-paste",
                    Grid::paste,
                ))
                .child(
                    menu_separator()
                        .h(px(1.0))
                        .my(px(3.0))
                        .bg(rgb(palette.border)),
                )
                .child(choice(
                    "rton-hex-select-all",
                    "editor-context-select-all",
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

//! A pinned side panel yields to the editor on small windows. Opening its
//! sheet explicitly and then widening the window restores the same content.
use nsh_core::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct Dock {
    dockable: Memo<bool>,
    pub pinned: Signal<bool>,
    sheet: Signal<bool>,
}

impl Dock {
    pub fn new(dockable: Memo<bool>, sheet: Signal<bool>, initially_pinned: bool) -> Self {
        let pinned = signal(initially_pinned);
        effect(move || {
            if dockable.get() && sheet.get() {
                after_answer(move || {
                    if dockable.get_untracked() && sheet.get_untracked() {
                        batch(|| {
                            pinned.set(true);
                            sheet.set(false);
                        });
                    }
                });
            }
        });
        Self {
            dockable,
            pinned,
            sheet,
        }
    }

    pub fn docked(self) -> bool {
        self.dockable.get() && self.pinned.get()
    }

    pub fn sheet_open(self) -> bool {
        !self.dockable.get() && self.sheet.get()
    }

    pub fn toggle(self) {
        if self.dockable.get_untracked() {
            self.pinned.update(|open| *open = !*open);
        } else {
            self.sheet.set(true);
        }
    }
}

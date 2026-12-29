use std::sync::Arc;

use lawnforge_browser::{BrowserSort, BrowserSortKey, SelectableRow, Selection};
use nsh_base::CheckboxElement;
use nsh_core::{Checked, keymap::Keystroke, prelude::*, t};

use crate::ui::{Palette, button, checked, expressive, icon, icons, label, tooltip};

/// Most browsers only need a signal. Physical RSB entries also coordinate
/// the preview and lock selection during an edit.
pub(crate) trait SelectionStore<K: Ord + Clone + 'static>: Copy + 'static {
    const ROLE: AccessibilityRole = AccessibilityRole::Button;

    fn state(self) -> Signal<Selection<K>>;

    fn locked(self) -> bool {
        false
    }

    fn change(self, apply: impl FnOnce(&mut Selection<K>)) {
        self.state().update(apply);
    }
}

impl<K: Ord + Clone + 'static> SelectionStore<K> for Signal<Selection<K>> {
    fn state(self) -> Self {
        self
    }
}

/// The full filtered result, independent of the virtual list's visible window.
pub(crate) struct SelectionList<
    R: SelectableRow + 'static,
    S = Signal<Selection<<R as SelectableRow>::Key>>,
> {
    pub items: Memo<Arc<Vec<R>>>,
    pub selection: S,
    pub clicks: Signal<super::Clicks<R::Key>>,
}

impl<R: SelectableRow, S: Copy> Copy for SelectionList<R, S> {}
impl<R: SelectableRow, S: Copy> Clone for SelectionList<R, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: SelectableRow, S: SelectionStore<R::Key>> SelectionList<R, S> {
    fn select_all(self) {
        self.clicks.set(Default::default());
        self.selection
            .change(|s| *s = self.items.with_untracked(|rows| Selection::all(rows)));
    }

    fn clear(self) {
        self.clicks.set(Default::default());
        self.selection.change(|s| *s = Selection::default());
    }

    /// Mount below search inputs so the editor retains its own Select All.
    pub fn region(self, body: View) -> View {
        body.role(AccessibilityRole::Region)
            .label(t!("studio-entries"))
            .focusable(true)
            .capture_keys(KeyCapture::keys(
                ["ctrl+a", "cmd+a", "escape"]
                    .into_iter()
                    .filter_map(|key| Keystroke::parse_with(key, false).ok()),
            ))
            .on_key_down(move |event: &KeyEvent| {
                if !event.modifiers.alt
                    && (event.modifiers.ctrl || event.modifiers.cmd)
                    && event.key.as_str().eq_ignore_ascii_case("a")
                {
                    self.select_all();
                } else if event.key.as_str() == "Escape" {
                    self.clear();
                }
            })
    }

    pub fn master(self, p: Palette) -> CheckboxElement {
        let status = computed(move || {
            let n = self
                .selection
                .state()
                .with(|selection| selection.targets.len());
            if n == 0 {
                Checked::False
            } else if n == self.items.with(|items| items.len()) {
                Checked::True
            } else {
                Checked::Mixed
            }
        });
        check(
            p,
            t!("archive-select-all"),
            move || status.get(),
            move |value| {
                if value {
                    self.select_all()
                } else {
                    self.clear()
                }
            },
        )
        .disabled(move || self.selection.locked() || self.items.with(|rows| rows.is_empty()))
        .test_id("archive-select-all")
    }

    pub fn grid_header(
        self,
        palette: Palette,
        sort: Signal<BrowserSort>,
        id: &'static str,
    ) -> View {
        super::table_header(view(), palette, id)
            .flex_row()
            .items_center()
            .pr(px(17.0))
            .pl(px(if is_desktop() { 17.0 } else { 8.0 }))
            .gap(px(8.0))
            .child(self.master(palette))
            .child(label(t!("studio-sort"), 12.0, 500, palette.muted).truncate())
            .children(
                [
                    (t!("archive-name"), BrowserSortKey::Name),
                    (t!("archive-type"), BrowserSortKey::Type),
                    (t!("archive-size"), BrowserSortKey::Size),
                ]
                .map(|(title, key)| {
                    super::sort_button(palette, sort, title, key, false, move || {
                        self.clicks.set(Default::default())
                    })
                    .flex_1()
                    .justify_center()
                    .rounded(px(11.0))
                    .style_when(
                        move || sort.get().key == key,
                        move |s| s.bg(rgb(palette.accent_soft)),
                    )
                    .hover(move |s| s.bg(rgb(palette.control_hover)))
                }),
            )
    }

    pub fn counter(
        self,
        p: Palette,
        narrow: impl Fn() -> bool + Copy + 'static,
    ) -> impl IntoElement {
        let count = computed(move || {
            self.selection
                .state()
                .with(|selection| selection.targets.len())
        });
        when(
            move || count.get() != 0,
            move || {
                let clear = t!("archive-clear-selection");
                button(clear.clone(), move || self.clear())
                    .disabled(move || self.selection.locked())
                    .test_id("archive-clear-selection")
                    .tooltip(tooltip(clear))
                    .focusable(true)
                    .rounded_full()
                    .h(px(crate::ui::target_size(34.0)))
                    .min_w(px(crate::ui::target_size(0.0)))
                    .flex_shrink_0()
                    .gap(px(5.0))
                    .px(px(10.0))
                    .bg(rgb(p.accent_soft))
                    .hover(move |s| s.bg(rgb(crate::ui::mix(p.accent_soft, p.accent, 15))))
                    .child(dynamic(move || {
                        let count = count.get();
                        let text = if narrow() {
                            count.to_string()
                        } else {
                            t!("archive-selected", count = count)
                        };
                        label(text, 12.0, 650, p.on_soft)
                            .tabular_nums()
                            .test_id("archive-selection-count")
                    }))
                    .child(icon(icons::CLOSE, p.on_soft, 14.0))
            },
        )
    }

    pub fn checkbox(
        self,
        p: Palette,
        name: &str,
        id: &'static str,
        index: usize,
        key: &R::Key,
    ) -> CheckboxElement {
        let target = key.clone();
        let marked = target.clone();
        check(
            p,
            t!("archive-select-item", name = name),
            move || checked(self.selection.state().with(|s| s.targets.contains(&marked))),
            move |_| {
                self.items.with_untracked(|rows| {
                    // A stale event must never affect a new item occupying the same slot.
                    if rows.get(index).is_some_and(|row| row.target() == &target) {
                        self.clicks.set(Default::default());
                        self.selection
                            .change(|s| s.select(rows, index, true, false));
                    }
                })
            },
        )
        .disabled(move || self.selection.locked())
        .test_id(id)
    }

    pub fn bind(
        self,
        row: View,
        index: usize,
        key: R::Key,
        open: impl Fn() + Clone + 'static,
    ) -> View {
        let selected = key.clone();
        let down = key.clone();
        let pressed = key.clone();
        let activate = open.clone();
        // Enter on the nested checkbox bubbles to this row too.
        let focused = stored(false);
        let control = element_ref();
        row.role(S::ROLE)
            .element_ref(&control)
            .on_focus(move || {
                focused.replace(true);
            })
            .on_blur(move || {
                focused.replace(false);
            })
            .accessibility_state(move || {
                let active = self
                    .selection
                    .state()
                    .with(|s| s.targets.contains(&selected));
                AccessibilityState {
                    selected: active,
                    pressed: (S::ROLE == AccessibilityRole::Button).then(|| checked(active)),
                    ..Default::default()
                }
            })
            .on_press_down(move |event: &PressEvent| {
                if !self.selection.locked() {
                    self.clicks
                        .update(|clicks| clicks.begin(down.clone(), event));
                }
            })
            .on_press(move |event: &PressEvent| {
                if self.selection.locked() {
                    return;
                }
                if event.clicks > 0 {
                    control.focus_in_place();
                }
                let mut enter = false;
                self.items.with_untracked(|rows| {
                    if rows.get(index).is_some_and(|row| row.target() == &pressed) {
                        let toggle = event.modifiers.cmd || event.modifiers.ctrl;
                        let range = event.modifiers.shift;
                        if toggle || range || event.clicks == 0 {
                            self.clicks.set(Default::default());
                        } else {
                            self.clicks
                                .update(|clicks| enter = clicks.press(&pressed, event.clicks));
                        }
                        self.selection.change(|s| {
                            enter &= s.only() == Some(&pressed);
                            s.select(rows, index, toggle, range);
                        });
                    }
                });
                if enter {
                    activate();
                }
            })
            .on_key_down(move |event: &KeyEvent| {
                if event.key.as_str() == "Enter"
                    && !event.repeat
                    && focused.get()
                    && !self.selection.locked()
                    && self.items.with_untracked(|rows| {
                        rows.get(index).is_some_and(|row| row.target() == &key)
                    })
                {
                    self.clicks.set(Default::default());
                    open();
                }
            })
    }
}

fn check(
    p: Palette,
    name: String,
    state: impl Fn() -> Checked + 'static,
    change: impl Fn(bool) + 'static,
) -> CheckboxElement {
    // AppKit does not move keyboard focus to a button on a pointer press.
    // Keep list shortcuts local without scrolling a partially visible row.
    let control = element_ref();
    expressive::selection_box(p, state)
        // Reserve a real cell on touch. Slop would compete with the row's
        // own activation target and the sort buttons in the header.
        .when(!is_desktop(), |v| {
            v.size(px(crate::ui::TOUCH_TARGET))
                .hit_slop(Edges::all(px(0.0)))
        })
        .element_ref(&control)
        .accessibility_label(SharedString::from(name))
        .on_change(move |value: &bool| {
            control.focus_in_place();
            change(*value);
        })
}

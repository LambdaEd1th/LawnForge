use std::sync::Arc;

use nsh_base::{CheckboxElement, checkbox};
use nsh_core::{Checked, keymap::Keystroke, prelude::*, t};
use rsb_tool::view_model::{BrowserSort, BrowserSortKey, SelectableRow, Selection};

use crate::ui::{Palette, button, checked, icon, icons, label, tooltip};

/// Most browsers only need a signal. Physical RSB entries also coordinate
/// the preview and pointer sequence, and lock selection during an edit.
pub(crate) trait SelectionStore<K: Ord + Clone + 'static>: Copy + 'static {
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
}

impl<R: SelectableRow, S: Copy> Copy for SelectionList<R, S> {}
impl<R: SelectableRow, S: Copy> Clone for SelectionList<R, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: SelectableRow, S: SelectionStore<R::Key>> SelectionList<R, S> {
    fn select_all(self) {
        self.selection
            .change(|s| *s = self.items.with_untracked(|rows| Selection::all(rows)));
    }

    fn clear(self) {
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
            .px(px(17.0))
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
                        self.selection.change(Selection::clear_press)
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
                    .h(px(34.0))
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
        let pressed = key.clone();
        let activate = open.clone();
        // Enter on the nested checkbox bubbles to this row too.
        let focused = stored(false);
        let control = element_ref();
        row.role(AccessibilityRole::Button)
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
                    pressed: Some(checked(active)),
                    ..Default::default()
                }
            })
            .on_press(move |event: &PressEvent| {
                if event.clicks > 0 {
                    control.focus_in_place();
                }
                let mut enter = false;
                self.items.with_untracked(|rows| {
                    if rows.get(index).is_some_and(|row| row.target() == &pressed) {
                        self.selection.change(|s| {
                            enter = s.press(
                                rows,
                                index,
                                event.clicks,
                                event.modifiers.cmd || event.modifiers.ctrl,
                                event.modifiers.shift,
                            );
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
                    && self.items.with_untracked(|rows| {
                        rows.get(index).is_some_and(|row| row.target() == &key)
                    })
                {
                    self.selection.change(Selection::clear_press);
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
    let state = computed(state);
    // AppKit does not move keyboard focus to a button on a pointer press.
    // Keep list shortcuts local without scrolling a partially visible row.
    let control = element_ref();
    checkbox()
        .element_ref(&control)
        .accessibility_label(SharedString::from(name))
        .checked(move || state.get() == Checked::True)
        .indeterminate(move || state.get() == Checked::Mixed)
        .on_change(move |value: &bool| {
            control.focus_in_place();
            change(*value);
        })
        .hit_slop(Edges::all(px(7.0)))
        .w(px(18.0))
        .h(px(18.0))
        .flex_shrink_0()
        .cursor(Cursor::Pointer)
        .items_center()
        .justify_center()
        .rounded(px(5.0))
        .border(px(1.5))
        .border_color(move || {
            rgb(if state.get() == Checked::False {
                p.faint
            } else {
                p.accent
            })
        })
        .bg(move || {
            if state.get() == Checked::False {
                rgba(0)
            } else {
                rgb(p.accent)
            }
        })
        .disabled_style(|s| s.opacity(0.4))
        .indicator(dynamic(move || {
            let glyph = match state.get() {
                Checked::False => return None,
                Checked::True => icons::CHECK,
                Checked::Mixed => "M5 12h14",
            };
            Some(icon(glyph, Palette::ON_ACCENT, 14.0))
        }))
}

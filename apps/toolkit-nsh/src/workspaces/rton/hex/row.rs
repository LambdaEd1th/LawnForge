//! Rebind the byte data and selection on recycled NSH rows, not the views.
use nsh_core::{
    element::{Position, Rgba},
    prelude::*,
};
use rton_editor_core::{ByteDocument, ByteRead};

use super::{ASCII, CELL, Grid, Lane, MAX_COLUMNS, OFFSET, ROW, Selection, ascii, mono_text};
use crate::ui::Palette;

#[derive(Clone, Copy, PartialEq, Eq)]
struct RowBytes {
    base: usize,
    count: usize,
    bytes: [u8; MAX_COLUMNS],
}

impl RowBytes {
    fn read(document: Option<&ByteDocument>, index: usize, columns: usize) -> Self {
        let base = index.saturating_mul(columns);
        let mut bytes = [0; MAX_COLUMNS];
        let count = document.map_or(0, |doc| {
            let count = columns.min(doc.len().saturating_sub(base));
            if count == 0 {
                0
            } else {
                doc.copy_range_to(base, &mut bytes[..count]).unwrap_or(0)
            }
        });
        Self { base, count, bytes }
    }

    fn at(self, column: usize) -> Option<(usize, u8)> {
        (column < self.count).then(|| (self.base + column, self.bytes[column]))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Highlight {
    None,
    Selected,
    RangeCaret,
}

/// Equality is in row-local coordinates, so moving the caret does not notify
/// cells of unaffected rows. A context-click can move the caret within a range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RowSelection {
    selected: Option<(usize, usize)>,
    range_caret: Option<usize>,
    pending: Option<(usize, u8)>,
}

impl RowSelection {
    fn project(row: RowBytes, len: usize, selection: Selection, pending: Option<u8>) -> Self {
        let range = selection.range(len);
        let row_end = row.base + row.count;
        let start = range.start.max(row.base);
        let end = range.end.min(row_end);
        let caret = selection.caret;
        Self {
            selected: (start < end).then(|| (start - row.base, end - row.base)),
            range_caret: (range.len() > 1 && (start..end).contains(&caret))
                .then(|| caret - row.base),
            pending: pending.and_then(|digit| {
                (row.base..row_end)
                    .contains(&caret)
                    .then(|| (caret - row.base, digit))
            }),
        }
    }

    fn highlight(self, column: usize) -> Highlight {
        if self.range_caret == Some(column) {
            Highlight::RangeCaret
        } else if self
            .selected
            .is_some_and(|(start, end)| (start..end).contains(&column))
        {
            Highlight::Selected
        } else {
            Highlight::None
        }
    }

    fn digit(self, column: usize) -> Option<u8> {
        self.pending
            .filter(|(at, _)| *at == column)
            .map(|(_, digit)| digit)
    }
}

#[derive(Clone, Copy)]
struct CellState {
    byte: Memo<Option<(usize, u8)>>,
    highlight: Memo<Highlight>,
    pending: Memo<Option<u8>>,
    found: Memo<bool>,
}

pub(super) fn line(grid: Grid, position: Position) -> View {
    let address = computed(move || position.index().saturating_mul(grid.columns.get()));
    let bytes = computed(move || {
        grid.tab
            .hex
            .current
            .with(|doc| RowBytes::read(doc.as_ref(), position.index(), grid.columns.get()))
    });
    let selection = computed(move || {
        RowSelection::project(
            bytes.get(),
            grid.length.get(),
            grid.cursor.get(),
            grid.pending.get(),
        )
    });

    view()
        .h(px(ROW))
        .px(px(12.0))
        .flex_row()
        .items_center()
        .gap(px(9.0))
        .bg(move || {
            if position.index().is_multiple_of(2) {
                rgba(0)
            } else {
                rgb(Palette::current().surface)
            }
        })
        .child(
            mono_text(
                move || SharedString::from(format!("{:08X}", address.get())),
                || rgb(Palette::current().faint),
                11.0,
            )
            .w(px(OFFSET)),
        )
        // Only a change in the number of columns changes the view structure.
        .child(dynamic(move || {
            let columns = grid.columns.get();
            let mut hex = Vec::with_capacity(columns);
            let mut ascii = Vec::with_capacity(columns);
            for column in 0..columns {
                let byte = computed(move || bytes.get().at(column));
                let state = CellState {
                    byte,
                    highlight: computed(move || selection.get().highlight(column)),
                    pending: computed(move || selection.get().digit(column)),
                    found: computed(move || {
                        byte.get()
                            .is_some_and(|(offset, _)| grid.find.contains(offset))
                    }),
                };
                hex.push(cell(grid, state, Lane::Hex));
                ascii.push(cell(grid, state, Lane::Ascii));
            }
            [
                view().flex_row().children(hex),
                view().flex_row().children(ascii),
            ]
        }))
}

fn cell(grid: Grid, state: CellState, lane: Lane) -> View {
    let valid = computed(move || state.byte.get().is_some());
    let title = computed(move || {
        state
            .byte
            .get()
            .map(|(_, byte)| match lane {
                Lane::Hex => SharedString::from(format!("{byte:02X}")),
                Lane::Ascii => SharedString::from(ascii(byte).to_string()),
            })
            .unwrap_or_default()
    });
    let caption = move || {
        if lane == Lane::Hex
            && let Some(digit) = state.pending.get()
        {
            return SharedString::from(format!("{digit:X}_"));
        }
        title.get()
    };

    view()
        .role(AccessibilityRole::Button)
        .accessible(move || valid.get())
        .optional_label(move || {
            state
                .byte
                .get()
                .map(|(offset, _)| SharedString::from(format!("{offset:08X}: {}", title.get())))
        })
        .pointer_events(move || {
            if valid.get() {
                PointerEvents::Auto
            } else {
                PointerEvents::None
            }
        })
        .items_center()
        .justify_center()
        .test_id(if lane == Lane::Hex {
            "rton-hex-byte"
        } else {
            "rton-ascii-byte"
        })
        .w(px(if lane == Lane::Hex { CELL } else { ASCII }))
        .h(px(20.0))
        .rounded(px(3.0))
        .flex_shrink_0()
        .bg(move || background(state, lane, false))
        .hover(move |style| style.bg(move || background(state, lane, true)))
        .when(lane == Lane::Hex, |cell| {
            cell.inset_ring(move || {
                px(if state.highlight.get() == Highlight::RangeCaret {
                    1.0
                } else {
                    0.0
                })
            })
            .inset_ring_color(|| {
                let palette = Palette::current();
                rgb(if palette.dark {
                    palette.accent
                } else {
                    palette.accent_text
                })
            })
        })
        // A recycled cell resolves the offset at activation, not at creation.
        .on_press_down(move |event: &PressEvent| {
            if let Some((offset, _)) = state.byte.get_untracked()
                && !grid.menu.dismiss(grid.focus)
            {
                grid.go(offset, lane, event.modifiers.shift, false);
                grid.focus.focus();
            }
        })
        .on_press(move |event: &PressEvent| {
            // Accessibility activation has no pointer-down. Ordinary release
            // must not overwrite a range the user just dragged out.
            if event.clicks == 0
                && let Some((offset, _)) = state.byte.get_untracked()
                && !grid.menu.dismiss(grid.focus)
            {
                grid.go(offset, lane, event.modifiers.shift, false);
                grid.focus.focus();
            }
        })
        .on_mouse_enter(move |event: &MouseEvent| {
            if event.pressed_button == Some(MouseButton::Left)
                && let Some((offset, _)) = state.byte.get_untracked()
            {
                grid.go(offset, lane, true, false);
            }
        })
        .on_context_menu(move |event: &ContextMenuEvent| {
            if let Some((offset, _)) = state.byte.get_untracked()
                && !grid.menu.dismiss(grid.focus)
            {
                grid.menu.show(grid, offset, lane, event.page_position);
            }
        })
        .child(mono_text(
            caption,
            move || foreground(state.highlight.get(), lane),
            12.0,
        ))
}

fn background(state: CellState, lane: Lane, hovered: bool) -> Rgba {
    let palette = Palette::current();
    match state.highlight.get() {
        Highlight::RangeCaret => rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        })
        .blend(rgb(palette.accent).alpha(if lane == Lane::Hex { 0.30 } else { 0.34 })),
        Highlight::Selected => rgb(palette.accent_soft),
        Highlight::None if hovered && state.byte.get().is_some() => rgb(palette.control_hover),
        Highlight::None if state.found.get() => rgba((palette.warning << 8) | 0x30),
        Highlight::None => rgba(0),
    }
}

fn foreground(highlight: Highlight, lane: Lane) -> Rgba {
    let palette = Palette::current();
    if highlight == Highlight::None {
        rgb(if lane == Lane::Hex {
            palette.ink
        } else {
            palette.muted
        })
    } else if palette.dark {
        rgb(palette.accent_text)
    } else {
        // Darken the original light-theme teal for small glyphs on mint.
        rgb(palette.accent_text).blend(rgb(palette.ink).alpha(0.25))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn row_rebinds_absolute_addresses_and_clears_short_tail() {
        let document = ByteDocument::from_arc(Arc::from(*b"abcdefghij"));
        assert_eq!(RowBytes::read(Some(&document), 0, 4).at(3), Some((3, b'd')));
        let recycled = RowBytes::read(Some(&document), 2, 4);
        assert_eq!(recycled.at(0), Some((8, b'i')));
        assert_eq!(recycled.at(1), Some((9, b'j')));
        assert_eq!(recycled.at(2), None);
        assert_eq!(RowBytes::read(Some(&document), 2, 5).at(0), None);
    }

    #[test]
    fn selection_projects_caret_and_pending_digit_only_to_affected_rows() {
        let document = ByteDocument::from_arc(Arc::from(*b"abcdefghij"));
        let project = |index, selection, digit| {
            RowSelection::project(
                RowBytes::read(Some(&document), index, 4),
                document.len(),
                selection,
                digit,
            )
        };
        let range = Selection::new(5, 2, Lane::Hex);
        let left = project(0, range, Some(0xd));
        assert_eq!(left.highlight(1), Highlight::None);
        assert_eq!(left.highlight(2), Highlight::RangeCaret);
        assert_eq!(left.highlight(3), Highlight::Selected);
        assert_eq!(left.digit(2), Some(0xd));
        let moved = range.context_target(4, Lane::Ascii, document.len());
        let right = project(1, moved, None);
        assert_eq!(right.highlight(0), Highlight::RangeCaret);
        assert_eq!(right.highlight(1), Highlight::Selected);
        assert_eq!(right.highlight(2), Highlight::None);
        assert_eq!(project(2, range, Some(0xd)), project(2, moved, None));
        assert_eq!(project(2, moved, None), RowSelection::default());
        let last = project(2, Selection::new(99, 101, Lane::Ascii), None);
        assert_eq!(last.highlight(1), Highlight::Selected);
        assert_eq!(last.highlight(2), Highlight::None);
    }
}

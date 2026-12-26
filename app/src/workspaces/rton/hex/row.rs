//! Rebind the byte data and selection on recycled NSH rows, not the views.
use std::ops::Range;

use nsh_core::{
    element::{Position, StyleRefinement},
    prelude::*,
};
use rton_editor_core::{ByteDocument, ByteRead, HexSearchMatch};

use super::{
    ASCII_GAP, CELL_HEIGHT, Grid, HEX_GAP, LANE_GAP, Lane, MAX_COLUMNS, ROW, ROW_PADDING,
    Selection, ascii,
    colors::{self, Highlight, Hit},
    hex_mono,
};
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

/// A selection or one search match, clipped to the row and its neighbours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RowSpan {
    start: usize,
    end: usize,
    before: usize,
    after: usize,
}

impl RowSpan {
    fn project(row: RowBytes, range: Range<usize>) -> Self {
        let row_end = row.base + row.count;
        let start = range.start.max(row.base);
        let end = range.end.min(row_end);
        if start >= end {
            return Self::default();
        }
        Self {
            start: start - row.base,
            end: end - row.base,
            before: row.base.saturating_sub(range.start).min(MAX_COLUMNS),
            after: range.end.saturating_sub(row_end).min(MAX_COLUMNS),
        }
    }

    fn contains(self, column: usize) -> bool {
        (self.start..self.end).contains(&column)
    }

    fn joins(self, column: usize, columns: usize) -> Joins {
        if !self.contains(column) {
            return Joins::default();
        }
        Joins {
            left: column > self.start,
            right: column + 1 < self.end,
            above: self.before >= columns - column,
            below: self.after > column,
        }
    }
}

/// Equality is in row-local coordinates, so moving the caret does not notify
/// cells of unaffected rows. A context-click can move the caret within a range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RowSelection {
    span: RowSpan,
    caret: Option<usize>,
    block: bool,
    focused_lane: Option<Lane>,
    pending: Option<(usize, u8)>,
}

impl RowSelection {
    fn project(
        row: RowBytes,
        len: usize,
        selection: Selection,
        pending: Option<u8>,
        focused: bool,
    ) -> Self {
        let range = selection.range(len);
        let block = range.len() > 1;
        let span = RowSpan::project(row, range);
        if span.start == span.end {
            return Self::default();
        }
        let caret = selection
            .caret
            .checked_sub(row.base)
            .filter(|&col| span.contains(col));
        Self {
            span,
            caret,
            block,
            focused_lane: (focused && caret.is_some()).then_some(selection.lane),
            pending: caret.zip(pending),
        }
    }

    fn highlight(self, column: usize) -> Highlight {
        if self.caret == Some(column) {
            if self.block {
                Highlight::RangeCaret
            } else {
                Highlight::Caret
            }
        } else if self.span.contains(column) {
            Highlight::Block
        } else {
            Highlight::None
        }
    }

    fn focused_lane(self, column: usize) -> Option<Lane> {
        if self.caret == Some(column) {
            self.focused_lane
        } else {
            None
        }
    }

    fn digit(self, column: usize) -> Option<u8> {
        self.pending
            .filter(|(at, _)| *at == column)
            .map(|(_, digit)| digit)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Joins {
    left: bool,
    right: bool,
    above: bool,
    below: bool,
}

impl Joins {
    fn union(self, other: Self) -> Self {
        Self {
            left: self.left || other.left,
            right: self.right || other.right,
            above: self.above || other.above,
            below: self.below || other.below,
        }
    }

    fn apply(self, mut style: StyleRefinement, lane: Lane, width: f32) -> StyleRefinement {
        if self == Self::default() {
            return style;
        }

        // Split shared gaps on whole pixels (the ASCII gap is only 1px).
        // Negative margins keep the grid pitch; padding keeps the glyph in
        // its original slot, including the space of any removed Hex border.
        let gap = if lane == Lane::Hex {
            HEX_GAP
        } else {
            ASCII_GAP
        };
        let border = if lane == Lane::Hex { 1.0 } else { 0.0 };
        let half = (gap * 0.5).floor();
        let vertical = (ROW - CELL_HEIGHT) * 0.5;
        let left = if self.left { half } else { 0.0 };
        let right = if self.right { gap - half } else { 0.0 };
        let top = if self.above { vertical } else { 0.0 };
        let bottom = if self.below { vertical } else { 0.0 };
        let zero = px(0.0);
        if self.left {
            style = style
                .ml(px(-left))
                .pl(px(left + border))
                .border_l(zero)
                .rounded_l(zero);
        }
        if self.right {
            style = style
                .mr(px(-right))
                .pr(px(right + border))
                .border_r(zero)
                .rounded_r(zero);
        }
        if self.above {
            style = style
                .mt(px(-top))
                .pt(px(top + border))
                .border_t(zero)
                .rounded_t(zero);
        }
        if self.below {
            style = style
                .mb(px(-bottom))
                .pb(px(bottom + border))
                .border_b(zero)
                .rounded_b(zero);
        }
        style
            .w(px(width + left + right))
            .h(px(CELL_HEIGHT + top + bottom))
    }
}

// Matches are sorted and non-overlapping. Seek once per visible row and
// project each match separately, even when two matches touch.
fn row_hits(
    row: RowBytes,
    columns: usize,
    matches: &[HexSearchMatch],
) -> [Option<Joins>; MAX_COLUMNS] {
    let mut hits = [None; MAX_COLUMNS];
    let first = matches.partition_point(|hit| hit.offset + hit.length <= row.base);
    for hit in &matches[first..] {
        if hit.offset >= row.base + row.count {
            break;
        }
        let span = RowSpan::project(row, hit.offset..hit.offset + hit.length);
        for (column, slot) in hits.iter_mut().enumerate().take(span.end).skip(span.start) {
            *slot = Some(span.joins(column, columns));
        }
    }
    hits
}

#[derive(Clone, Copy)]
struct CellState {
    byte: Memo<Option<(usize, u8)>>,
    highlight: Memo<Highlight>,
    joins: Memo<Joins>,
    pending: Memo<Option<u8>>,
    focused_lane: Memo<Option<Lane>>,
    hit: Memo<Hit>,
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
            grid.focused.get(),
        )
    });
    // The current hit only invalidates the rows it previously or newly
    // intersects. Ordinary hit lookup stays bound to the search answer.
    let hits = computed(move || {
        grid.find.with_matches(|matches| {
            if matches.is_empty() {
                [None; MAX_COLUMNS]
            } else {
                row_hits(bytes.get(), grid.columns.get(), matches)
            }
        })
    });
    let current = computed(move || {
        let row = bytes.get();
        let (start, end) = grid.current_hit.get()?;
        let start = start.max(row.base);
        let end = end.min(row.base + row.count);
        (start < end).then(|| (start - row.base, end - row.base))
    });

    view()
        .test_id("rton-hex-row")
        .h(px(ROW))
        .px(px(ROW_PADDING))
        .flex_row()
        .items_center()
        .gap(px(LANE_GAP))
        .bg(move || {
            if position.index().is_multiple_of(2) {
                rgba(0)
            } else {
                rgba((Palette::current().control << 8) | 0x5c)
            }
        })
        .child(offset_button(grid, address))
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
                    joins: computed(move || {
                        let selected = selection.get().span.joins(column, columns);
                        hits.with(|hits| selected.union(hits[column].unwrap_or_default()))
                    }),
                    pending: computed(move || selection.get().digit(column)),
                    focused_lane: computed(move || selection.get().focused_lane(column)),
                    hit: computed(move || {
                        if current.get().is_some_and(|(l, r)| (l..r).contains(&column)) {
                            Hit::Current
                        } else if hits.with(|hits| hits[column].is_some()) {
                            Hit::Match
                        } else {
                            Hit::None
                        }
                    }),
                };
                hex.push(cell(grid, state, Lane::Hex, column));
                ascii.push(cell(grid, state, Lane::Ascii, column));
            }
            [
                view()
                    .flex_row()
                    .flex_shrink_0()
                    .gap(px(HEX_GAP))
                    .children(hex),
                view()
                    .flex_row()
                    .flex_shrink_0()
                    .gap(px(ASCII_GAP))
                    .children(ascii),
            ]
        }))
}

fn offset_button(grid: Grid, address: Memo<usize>) -> View {
    let title = move || {
        SharedString::from(format!(
            "{:0width$X}",
            address.get(),
            width = grid.digits.get()
        ))
    };
    view()
        .test_id("rton-hex-row-offset")
        .role(AccessibilityRole::Button)
        .label(move || SharedString::from(format!("Offset {}", title())))
        .focusable(true)
        .cursor(Cursor::Pointer)
        .w(move || px(grid.offset_width()))
        .h(px(CELL_HEIGHT))
        .flex_shrink_0()
        .justify_center()
        .border_1()
        .border_color(rgba(0))
        .rounded(px(4.0))
        .group()
        .hover(|style| {
            style
                .border_color(|| colors::strong_border(Palette::current()))
                .bg(|| rgb(colors::surface_raised(Palette::current())))
        })
        .focus_visible(|style| {
            style
                .border_color(|| colors::strong_border(Palette::current()))
                .bg(|| rgb(colors::surface_raised(Palette::current())))
        })
        .on_press(move || {
            if !grid.menu.dismiss(grid.focus) {
                grid.go(address.get_untracked(), Lane::Hex, false, false);
                grid.focus.focus();
            }
        })
        .child(
            hex_mono(title, || rgb(Palette::current().faint))
                .text_right()
                .group_hover(|style| style.text_color(|| rgb(Palette::current().accent_text))),
        )
}

fn cell(grid: Grid, state: CellState, lane: Lane, column: usize) -> View {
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
            return SharedString::from(format!("{digit:X}"));
        }
        title.get()
    };
    let focused = move || state.focused_lane.get() == Some(lane);
    let cell_paint = move |hovered| {
        colors::cell(
            Palette::current(),
            lane,
            state.highlight.get(),
            state.hit.get(),
            focused(),
            hovered && valid.get(),
        )
    };
    let paint = computed(move || cell_paint(false));
    let hover = computed(move || cell_paint(true));
    let width = grid.cell_width(lane, column);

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
        .w(px(width))
        .h(px(CELL_HEIGHT))
        .rounded(px(if lane == Lane::Hex { 4.0 } else { 3.0 }))
        .flex_shrink_0()
        .group()
        .bg(move || paint.get().fill)
        .hover(move |style| style.bg(move || hover.get().fill))
        .style_when(
            move || {
                focused()
                    && state.highlight.get() == Highlight::Caret
                    && state.hit.get() == Hit::None
            },
            |style| style.outline(px(2.0)),
        )
        .outline_offset(px(1.0))
        .outline_color(|| colors::focus_ring(Palette::current()))
        .when(lane == Lane::Hex, |cell| {
            cell.border_1()
                .border_color(move || paint.get().edge)
                .hover(move |style| {
                    style
                        .bg(move || hover.get().fill)
                        .border_color(move || hover.get().edge)
                })
        })
        .style_with(move |style| state.joins.get().apply(style, lane, width))
        // A recycled cell resolves the offset at activation, not at creation.
        .on_press_down(move |event: &PressEvent| {
            if let Some((offset, _)) = state.byte.get_untracked()
                && !grid.menu.dismiss(grid.focus)
            {
                grid.pointer_selecting.set(true);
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
            // A splitter/scrollbar drag may cross these cells. Only a
            // primary press that was accepted by a byte extends the range.
            if grid.pointer_selecting.get_untracked()
                && event.pressed_button == Some(MouseButton::Left)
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
        .child(
            hex_mono(caption, move || paint.get().ink)
                .group_hover(move |style| style.text_color(move || hover.get().ink)),
        )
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
    fn selection_joins_only_adjacent_selected_bytes_in_both_grid_widths() {
        for columns in [super::super::COMPACT_COLUMNS, MAX_COLUMNS] {
            let len = 2 * columns + 3;
            let document = ByteDocument::from_arc(vec![0; len].into());
            for (anchor, head) in [(1, 1), (columns - 1, columns), (2, len - 1), (len - 2, 3)] {
                let selection = Selection::new(anchor, head, Lane::Hex);
                let range = selection.range(len);
                for index in 0..3 {
                    let row = RowBytes::read(Some(&document), index, columns);
                    let selected = RowSelection::project(row, len, selection, None, false);
                    for col in 0..columns {
                        let at = row.base + col;
                        let both = |other| range.contains(&at) && range.contains(&other);
                        let expected = Joins {
                            left: col > 0 && both(at - 1),
                            right: col + 1 < columns && both(at + 1),
                            above: index > 0 && both(at - columns),
                            below: both(at + columns),
                        };
                        assert_eq!(
                            selected.span.joins(col, columns),
                            expected,
                            "{range:?}, byte {at}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn search_joins_stop_at_the_match_boundary_even_for_touching_hits() {
        for columns in [super::super::COMPACT_COLUMNS, MAX_COLUMNS] {
            let length = columns + 2;
            let matches = [2, 2 + length].map(|offset| HexSearchMatch { offset, length });
            let document = ByteDocument::from_arc(vec![0; 2 + 2 * length].into());
            let hits = |index| {
                row_hits(
                    RowBytes::read(Some(&document), index, columns),
                    columns,
                    &matches,
                )
            };
            let [first, middle, last] = [0, 1, 2].map(hits);
            assert_eq!(first[1], None);
            assert!(first[2].unwrap().below && middle[2].unwrap().above);
            assert!(middle[3].unwrap().left && !middle[3].unwrap().right);
            assert!(!middle[4].unwrap().left && middle[4].unwrap().right);
            assert!(!first[4].unwrap().below && !middle[4].unwrap().above);
            assert!(middle[4].unwrap().below && last[4].unwrap().above);
            assert_eq!(last[6], None);
            assert_eq!(hits(3), [None; MAX_COLUMNS]);
        }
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
                true,
            )
        };
        let range = Selection::new(5, 2, Lane::Hex);
        let left = project(0, range, Some(0xd));
        assert_eq!(left.highlight(1), Highlight::None);
        assert_eq!(left.highlight(2), Highlight::RangeCaret);
        assert_eq!(left.highlight(3), Highlight::Block);
        assert_eq!(left.digit(2), Some(0xd));
        assert!(left.focused_lane(2) == Some(Lane::Hex));
        let moved = range.context_target(4, Lane::Ascii, document.len());
        let right = project(1, moved, None);
        assert_eq!(right.highlight(0), Highlight::RangeCaret);
        assert_eq!(right.highlight(1), Highlight::Block);
        assert_eq!(right.highlight(2), Highlight::None);
        assert_eq!(project(2, range, Some(0xd)), project(2, moved, None));
        assert_eq!(project(2, moved, None), RowSelection::default());
        let last = project(2, Selection::new(99, 101, Lane::Ascii), None);
        assert_eq!(last.highlight(1), Highlight::Block);
        assert_eq!(last.highlight(2), Highlight::None);
    }
}

//! Rebind the byte data and selection on recycled NSH rows, not the views.
use std::ops::Range;

use nsh_core::{
    element::{Position, StyleRefinement},
    prelude::*,
};
#[cfg(test)]
use rton_editor_core::ByteDocument;
use rton_editor_core::{ByteRead, HexSearchMatch};

use super::{
    CELL_HEIGHT, Grid, Lane, MAX_COLUMNS, ROW, Selection, Tracks, ascii,
    colors::{self, Highlight, Hit},
    hex_mono,
};
use crate::ui::{self, Palette};

#[derive(Clone, Copy, PartialEq, Eq)]
struct RowBytes {
    base: usize,
    count: usize,
    bytes: [u8; MAX_COLUMNS],
}

impl RowBytes {
    fn read(document: Option<&(impl ByteRead + ?Sized)>, index: usize, columns: usize) -> Self {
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

    fn apply(
        self,
        mut style: StyleRefinement,
        lane: Lane,
        column: usize,
        tracks: Tracks,
    ) -> StyleRefinement {
        // Split even a one-pixel gap on whole pixels. Margins preserve
        // the pitch while padding keeps the glyph in its original slot.
        let gap = tracks.gap(lane, column);
        let width = tracks.cell(lane, column);
        let vertical = (ROW - CELL_HEIGHT) * 0.5;
        let left = if self.left { (gap * 0.5).floor() } else { 0.0 };
        let right = if self.right {
            (tracks.gap(lane, column + 1) * 0.5).ceil()
        } else {
            0.0
        };
        style = style.ml(px(gap - left));
        let top = if self.above { vertical } else { 0.0 };
        let bottom = if self.below { vertical } else { 0.0 };
        let zero = px(0.0);
        if self.left {
            style = style.pl(px(left)).rounded_l(zero);
        }
        if self.right {
            style = style.mr(px(-right)).pr(px(right)).rounded_r(zero);
        }
        if self.above {
            style = style.mt(px(-top)).pt(px(top)).rounded_t(zero);
        }
        if self.below {
            style = style.mb(px(-bottom)).pb(px(bottom)).rounded_b(zero);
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
        let (index, columns) = (position.index(), grid.columns.get());
        match grid.source {
            super::Source::Editor(tab) => tab
                .get()
                .hex
                .current
                .with(|doc| RowBytes::read(doc.as_ref(), index, columns)),
            super::Source::Preview(data) => {
                data.with(|data| RowBytes::read(Some(data.as_ref().as_ref()), index, columns))
            }
        }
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
        let Some(find) = grid.find else {
            return [None; MAX_COLUMNS];
        };
        find.with_matches(|matches| {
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
        .px(move || px(grid.tracks.get().pad))
        .flex_row()
        .items_center()
        .gap(move || px(grid.tracks.get().gutter))
        .bg(move || {
            let p = Palette::current();
            rgb(if selection.get().caret.is_some() {
                ui::mix(p.tool_surface(), p.accent, 6)
            } else {
                p.tool_surface()
            })
        })
        .child(offset_button(grid, address, selection))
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
                view().flex_row().flex_shrink_0().children(hex),
                view().flex_row().flex_shrink_0().children(ascii),
            ]
        }))
}

fn offset_button(grid: Grid, address: Memo<usize>, selection: Memo<RowSelection>) -> View {
    let active = move || selection.get().caret.is_some();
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
        .label(move || SharedString::from(format!("{} {}", grid.offset_label.get(), title())))
        .focusable(true)
        .cursor(Cursor::Pointer)
        .w(move || px(grid.tracks.get().address))
        .h(px(CELL_HEIGHT))
        .flex_shrink_0()
        .justify_center()
        .rounded(px(10.0))
        .group()
        .style_when(active, |s| s.bg(|| rgb(Palette::current().accent_soft)))
        .hover(|s| s.bg(|| rgb(Palette::current().control_hover)))
        .focus_visible(|s| {
            s.outline(px(2.0))
                .outline_color(|| rgb(Palette::current().accent_text))
        })
        .on_press(move || {
            if !grid.menu.dismiss(grid.focus) {
                grid.go(address.get_untracked(), Lane::Hex, false, false);
                grid.focus.focus();
            }
        })
        .child(
            hex_mono(title, move || {
                let p = Palette::current();
                rgb(if active() { p.on_soft } else { p.muted })
            })
            .text_center()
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
            state.byte.get().is_some_and(|(_, value)| match lane {
                Lane::Hex => value == 0,
                Lane::Ascii => !(0x20..=0x7e).contains(&value),
            }),
        )
    };
    let paint = computed(move || cell_paint(false));
    let hover = computed(move || cell_paint(true));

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
        .rounded(px(if lane == Lane::Hex { 9.0 } else { 5.0 }))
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
        .outline_offset(px(0.0))
        .outline_color(|| rgb(Palette::current().accent_text))
        .style_with(move |style| {
            state
                .joins
                .get()
                .apply(style, lane, column, grid.tracks.get())
        })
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
    fn selection_joins_only_adjacent_selected_bytes_in_all_grid_widths() {
        for columns in [
            super::super::NARROW_COLUMNS,
            super::super::COMPACT_COLUMNS,
            MAX_COLUMNS,
        ] {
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
        for columns in [
            super::super::NARROW_COLUMNS,
            super::super::COMPACT_COLUMNS,
            MAX_COLUMNS,
        ] {
            // Exercise every alignment. The boundary between consecutive
            // hits can fall in the middle of a row or exactly on a wrap.
            for start in 0..columns {
                let length = columns + 2;
                let end = start + 2 * length;
                let spans = [start..start + length, start + length..end];
                let matches = spans.clone().map(|span| HexSearchMatch {
                    offset: span.start,
                    length: span.len(),
                });
                let document = ByteDocument::from_arc(vec![0; end].into());
                for index in 0..=end.div_ceil(columns) {
                    let row = RowBytes::read(Some(&document), index, columns);
                    let hits = row_hits(row, columns, &matches);
                    for (col, hit) in hits.iter().enumerate().take(columns) {
                        let at = row.base + col;
                        let expected = spans.iter().find(|s| s.contains(&at)).map(|s| Joins {
                            left: col > 0 && s.contains(&(at - 1)),
                            right: col + 1 < columns && s.contains(&(at + 1)),
                            above: index > 0 && s.contains(&(at - columns)),
                            below: s.contains(&(at + columns)),
                        });
                        assert_eq!(*hit, expected, "{columns} columns, {spans:?}, byte {at}");
                    }
                    assert!(hits[columns..].iter().all(Option::is_none));
                }
            }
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

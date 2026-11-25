use std::{fmt, ops::Range, sync::Arc};

use crate::ByteRead;

/// A persistent byte snapshot backed by shared source slices. Cloning and
/// equality are constant time: only handles to the same snapshot compare
/// equal. Splices build a new piece table without copying unchanged bytes.
#[derive(Clone)]
pub struct ByteDocument(Arc<Snapshot>);

#[derive(Default)]
struct Snapshot {
    pieces: Vec<Piece>,
    len: usize,
}

struct Piece {
    bytes: Arc<[u8]>,
    source: Range<usize>,
    /// Exclusive end in the document, not in the piece's source.
    end: usize,
}

impl Piece {
    fn start(&self) -> usize {
        self.end - self.source.len()
    }

    fn clip(&self, range: Range<usize>) -> Range<usize> {
        let from = self.source.start + range.start.saturating_sub(self.start());
        let to = self.source.end - self.end.saturating_sub(range.end);
        from..to
    }
}

impl Snapshot {
    fn push(&mut self, bytes: Arc<[u8]>, source: Range<usize>) {
        if source.is_empty() {
            return;
        }
        self.len += source.len();
        if let Some(last) = self.pieces.last_mut()
            && last.source.end == source.start
            && Arc::ptr_eq(&last.bytes, &bytes)
        {
            last.source.end = source.end;
            last.end = self.len;
        } else {
            self.pieces.push(Piece {
                bytes,
                source,
                end: self.len,
            });
        }
    }

    fn piece_index(&self, offset: usize) -> usize {
        self.pieces.partition_point(|piece| piece.end <= offset)
    }

    fn spans(&self, range: Range<usize>) -> impl Iterator<Item = (&Arc<[u8]>, Range<usize>)> {
        self.pieces[self.piece_index(range.start)..]
            .iter()
            .take_while(move |piece| piece.start() < range.end)
            .map(move |piece| (&piece.bytes, piece.clip(range.clone())))
    }

    fn slices(&self, range: Range<usize>) -> impl Iterator<Item = &[u8]> {
        self.spans(range).map(|(bytes, source)| &bytes[source])
    }
}

/// A monotonic cursor over source pieces, for editing many sorted matches.
#[derive(Clone, Copy)]
struct PieceCursor<'a> {
    remaining: &'a [Piece],
    offset: usize,
}

impl<'a> PieceCursor<'a> {
    fn spans_to(&mut self, end: usize) -> impl Iterator<Item = (&'a Arc<[u8]>, Range<usize>)> {
        std::iter::from_fn(move || {
            if self.offset >= end {
                return None;
            }
            let (piece, rest) = self.remaining.split_first()?;
            let start = self.offset;
            self.offset = piece.end.min(end);
            if self.offset == piece.end {
                self.remaining = rest;
            }
            Some((&piece.bytes, piece.clip(start..end)))
        })
    }

    fn append_to(&mut self, end: usize, output: &mut Snapshot) {
        for (bytes, source) in self.spans_to(end) {
            output.push(bytes.clone(), source);
        }
    }

    fn skip_to(&mut self, end: usize) {
        while let Some((piece, rest)) = self.remaining.split_first()
            && piece.end <= end
        {
            self.remaining = rest;
        }
        self.offset = end;
    }
}

fn matches_spans<'a>(
    mut spans: impl Iterator<Item = (&'a Arc<[u8]>, Range<usize>)>,
    mut data: &[u8],
) -> bool {
    spans.all(|(bytes, source)| {
        let (head, tail) = data.split_at(source.len());
        data = tail;
        head == &bytes[source]
    })
}

impl ByteDocument {
    /// Starts a document without copying `bytes`.
    pub fn from_arc(bytes: Arc<[u8]>) -> Self {
        let mut snapshot = Snapshot::default();
        let count = bytes.len();
        snapshot.push(bytes, 0..count);
        Self(Arc::new(snapshot))
    }

    pub fn len(&self) -> usize {
        self.0.len
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Replaces the half-open range with `data`. Use an empty range to
    /// insert, or empty data to delete. Returns `None` for an invalid
    /// range, an unrepresentable new length, or identical replacement bytes.
    pub fn splice(&self, range: Range<usize>, data: Arc<[u8]>) -> Option<Self> {
        if range.start > range.end || range.end > self.len() {
            return None;
        }
        let new_len = (self.len() - range.len()).checked_add(data.len())?;
        if new_len > isize::MAX as usize
            || (range.len() == data.len() && self.matches_bytes_at(range.start, &data))
        {
            return None;
        }

        let mut snapshot = Snapshot {
            pieces: Vec::with_capacity(self.0.pieces.len() + 2),
            len: 0,
        };
        for (bytes, source) in self.0.spans(0..range.start) {
            snapshot.push(bytes.clone(), source);
        }
        let count = data.len();
        snapshot.push(data, 0..count);
        for (bytes, source) in self.0.spans(range.end..self.len()) {
            snapshot.push(bytes.clone(), source);
        }
        debug_assert_eq!(snapshot.len, new_len);
        Some(Self(Arc::new(snapshot)))
    }

    /// Replaces ascending, nonoverlapping half-open ranges in the original
    /// snapshot with the same `data`. Returns `None` if a range or the
    /// resulting length is invalid, or if all replacements are no-ops.
    /// The output is built in one forward pass; all edits share `data`.
    pub fn replace_ranges(
        &self,
        ranges: impl IntoIterator<Item = Range<usize>>,
        data: Arc<[u8]>,
    ) -> Option<Self> {
        let mut cursor = PieceCursor {
            remaining: &self.0.pieces,
            offset: 0,
        };
        let mut output = Snapshot::default();
        let mut changed = false;
        for range in ranges {
            if range.start < cursor.offset || range.start > range.end || range.end > self.len() {
                return None;
            }
            let next_len = output
                .len
                .checked_add(range.start - cursor.offset)?
                .checked_add(data.len())?;
            if next_len > isize::MAX as usize {
                return None;
            }
            cursor.append_to(range.start, &mut output);
            let mut lookahead = cursor;
            if range.len() == data.len() && matches_spans(lookahead.spans_to(range.end), &data) {
                cursor.append_to(range.end, &mut output);
            } else {
                cursor.skip_to(range.end);
                output.push(data.clone(), 0..data.len());
                changed = true;
            }
        }
        if !changed || output.len.checked_add(self.len() - cursor.offset)? > isize::MAX as usize {
            return None;
        }
        cursor.append_to(self.len(), &mut output);
        Some(Self(Arc::new(output)))
    }

    /// Visits the shared byte slices in document order without flattening.
    pub fn byte_slices(&self) -> impl Iterator<Item = &[u8]> {
        self.0.slices(0..self.len())
    }

    /// Materializes the complete snapshot for a save or Worker boundary.
    pub fn to_vec(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.len());
        for slice in self.byte_slices() {
            bytes.extend_from_slice(slice);
        }
        bytes
    }
}

impl ByteRead for ByteDocument {
    fn len(&self) -> usize {
        self.len()
    }

    fn byte_at(&self, offset: usize) -> Option<u8> {
        let piece = self.0.pieces.get(self.0.piece_index(offset))?;
        Some(piece.bytes[piece.source.start + offset - piece.start()])
    }

    fn range_to_vec(&self, start: usize, end: usize) -> Option<Vec<u8>> {
        if start > end || end > self.len() {
            return None;
        }
        let mut bytes = Vec::with_capacity(end - start);
        for slice in self.0.slices(start..end) {
            bytes.extend_from_slice(slice);
        }
        Some(bytes)
    }

    fn copy_range_to(&self, start: usize, output: &mut [u8]) -> Option<usize> {
        let end = start.checked_add(output.len())?;
        if end > self.len() {
            return None;
        }
        let mut remaining = output;
        for slice in self.0.slices(start..end) {
            let (head, tail) = remaining.split_at_mut(slice.len());
            head.copy_from_slice(slice);
            remaining = tail;
        }
        Some(end - start)
    }

    fn matches_bytes_at(&self, offset: usize, pattern: &[u8]) -> bool {
        let Some(end) = offset.checked_add(pattern.len()) else {
            return false;
        };
        if end > self.len() {
            return false;
        }
        matches_spans(self.0.spans(offset..end), pattern)
    }
}

impl PartialEq for ByteDocument {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ByteDocument {}

impl fmt::Debug for ByteDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ByteDocument")
            .field("len", &self.len())
            .field("pieces", &self.0.pieces.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_large_sources_and_keeps_snapshot_identity() {
        let large: Arc<[u8]> = vec![0xa5; 8 * 1024 * 1024].into();
        let insert: Arc<[u8]> = Arc::from([0x11, 0x22]);
        let original = ByteDocument::from_arc(large.clone());
        let prior = original.clone();
        let mid = large.len() / 2;
        let edited = original.splice(mid..mid, insert.clone()).unwrap();
        let [prefix, patch, suffix] = edited.0.pieces.as_slice() else {
            panic!("expected three pieces");
        };
        assert!(Arc::ptr_eq(&prefix.bytes, &large));
        assert!(Arc::ptr_eq(&patch.bytes, &insert));
        assert!(Arc::ptr_eq(&suffix.bytes, &large));
        assert_eq!(
            edited.read_array::<4>(mid - 1),
            Some([0xa5, 0x11, 0x22, 0xa5])
        );
        assert_eq!(prior.read_array::<4>(mid - 1), Some([0xa5; 4]));
        assert_eq!(prior, original);
        assert_ne!(edited, prior);

        let reverted = edited.splice(mid..mid + 2, Arc::from([])).unwrap();
        assert_eq!(reverted.0.pieces.len(), 1);
        assert!(Arc::ptr_eq(&reverted.0.pieces[0].bytes, &large));
        assert!(reverted.matches_bytes_at(0, &large));
        assert_ne!(reverted, prior, "equal content is not the same snapshot");
    }

    #[test]
    fn checks_ranges_and_rejects_no_ops() {
        let original = ByteDocument::from_arc(Arc::from(*b"ABCD"));
        assert!(
            original
                .splice(Range { start: 3, end: 2 }, Arc::from([]))
                .is_none()
        );
        assert!(original.splice(4..usize::MAX, Arc::from([1])).is_none());
        assert!(original.splice(4..4, Arc::from([])).is_none());
        assert!(original.splice(1..3, Arc::from(*b"BC")).is_none());

        let empty = original.splice(0..4, Arc::from([])).unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.range_to_vec(0, 0), Some(Vec::new()));
        assert_eq!(empty.copy_range_to(0, &mut []), Some(0));
        assert_eq!(empty.copy_range_to(1, &mut []), None);
        assert_eq!(empty.byte_at(0), None);
        assert_eq!(
            empty.splice(0..0, Arc::from(*b"AB")).unwrap().to_vec(),
            b"AB"
        );

        let added = original.splice(4..4, Arc::from(*b"EF")).unwrap();
        assert!(added.splice(3..5, Arc::from(*b"DE")).is_none());
        assert_eq!(added.range_to_vec(4, 4), Some(Vec::new()));
        assert_eq!(added.range_to_vec(3, 7), None);
        let mut unchanged = [0xff; 3];
        assert_eq!(added.copy_range_to(4, &mut unchanged), None);
        assert_eq!(unchanged, [0xff; 3]);
    }

    #[test]
    fn replaces_many_length_changing_ranges_with_one_shared_patch() {
        let pairs = 12_000;
        let source: Arc<[u8]> = b"x_".repeat(pairs).into();
        let document = ByteDocument::from_arc(source.clone());
        let patch: Arc<[u8]> = Arc::from(*b"YZ");
        let replaced = document
            .replace_ranges(
                (0..pairs).map(|index| index * 2..index * 2 + 1),
                patch.clone(),
            )
            .unwrap();
        assert_eq!(replaced.len(), pairs * 3);
        assert_eq!(replaced.to_vec(), b"YZ_".repeat(pairs));
        assert_eq!(document.read_array::<4>(0), Some(*b"x_x_"));
        assert_eq!(replaced.0.pieces.len(), pairs * 2);
        for [inserted, untouched] in replaced.0.pieces.as_chunks::<2>().0 {
            assert!(Arc::ptr_eq(&inserted.bytes, &patch));
            assert!(Arc::ptr_eq(&untouched.bytes, &source));
        }

        // Ranges use the input coordinates even when later matches straddle
        // previously inserted or adjacent pieces.
        let deleted = replaced
            .replace_ranges([1..4, 4..6], Arc::from([]))
            .unwrap();
        assert_eq!(deleted.read_array::<4>(0), Some(*b"YYZ_"));
        assert_eq!(deleted.len(), pairs * 3 - 5);
        let inserted = deleted
            .replace_ranges([0..0, 0..0], Arc::from(*b"+"))
            .unwrap();
        assert_eq!(inserted.read_array::<4>(0), Some(*b"++YY"));
    }

    #[test]
    fn batch_validates_every_range_and_preserves_unchanged_spans() {
        let source: Arc<[u8]> = Arc::from(*b"aaBBcc");
        let document = ByteDocument::from_arc(source.clone());
        let patch: Arc<[u8]> = Arc::from(*b"aa");
        assert!(document.replace_ranges([], patch.clone()).is_none());
        assert!(
            document
                .replace_ranges(std::iter::once(0..2), patch.clone())
                .is_none()
        );
        assert!(
            document
                .replace_ranges([2..3, 1..2], patch.clone())
                .is_none()
        );
        assert!(
            document
                .replace_ranges([0..3, 2..4], patch.clone())
                .is_none()
        );
        assert!(
            document
                .replace_ranges([1..2, 5..7], patch.clone())
                .is_none()
        );
        assert!(
            document
                .replace_ranges(std::iter::once(Range { start: 4, end: 3 }), patch.clone())
                .is_none()
        );
        assert_eq!(document.to_vec(), b"aaBBcc");

        let edited = document
            .replace_ranges([0..2, 4..6], patch.clone())
            .unwrap();
        assert_eq!(edited.to_vec(), b"aaBBaa");
        assert_eq!(edited.0.pieces.len(), 2);
        assert!(Arc::ptr_eq(&edited.0.pieces[0].bytes, &source));
        assert!(Arc::ptr_eq(&edited.0.pieces[1].bytes, &patch));
        assert!(
            edited
                .replace_ranges(std::iter::once(3..5), Arc::from(*b"Ba"))
                .is_none()
        );
    }

    #[test]
    fn matches_flat_edits_and_incremental_row_reads() {
        let mut flat: Vec<u8> = (0..64).collect();
        let mut document = ByteDocument::from_arc(Arc::from(flat.as_slice()));
        let mut state = 0x1234_abcd_u32;
        let mut draw = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as usize
        };
        for _ in 0..400 {
            let start = draw() % (flat.len() + 1);
            let end = start + draw() % (flat.len() - start + 1).min(12);
            let data: Arc<[u8]> = (0..draw() % 12)
                .map(|_| draw() as u8)
                .collect::<Vec<_>>()
                .into();
            let range = start..end;
            let previous = document.clone();
            let edited = document.splice(range.clone(), data.clone());
            if flat[range.clone()] == *data {
                assert!(edited.is_none());
            } else {
                document = edited.unwrap();
                assert_ne!(document, previous);
                assert_eq!(previous.to_vec(), flat);
                flat.splice(range, data.iter().copied());
            }

            assert_eq!(document.to_vec(), flat);
            for (row, expected) in flat.chunks(16).enumerate() {
                let offset = row * 16;
                let mut buffer = [0; 16];
                assert_eq!(
                    document.copy_range_to(offset, &mut buffer[..expected.len()]),
                    Some(expected.len())
                );
                assert_eq!(&buffer[..expected.len()], expected);
                assert_eq!(document.byte_at(offset), expected.first().copied());
            }
        }
    }
}

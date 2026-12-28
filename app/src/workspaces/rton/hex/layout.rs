//! One set of pixel boundaries for the sticky header and all recycled rows.
use super::{COMPACT_COLUMNS, Lane, MAX_COLUMNS, NARROW_COLUMNS};

const GROUP: usize = 4;
const HEX_GAP: f32 = 2.0;
const ASCII_GAP: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Tracks {
    pub columns: usize,
    pub pad: f32,
    pub address: f32,
    pub gutter: f32,
    pub width: f32,
    group_gap: f32,
    hex: f32,
    ascii: f32,
}

impl Tracks {
    fn minimum(columns: usize, digits: usize, ch: f32) -> Self {
        let mut tracks = Self {
            columns,
            pad: 8.0,
            address: (digits as f32 * ch).ceil() + 12.0,
            gutter: 8.0,
            width: 0.0,
            group_gap: 6.0,
            hex: ch * 2.0 + 4.0,
            ascii: ch,
        };
        let n = columns as f32;
        tracks.width = 2.0 * (tracks.pad + tracks.gutter)
            + tracks.address
            + (n * tracks.hex).round()
            + (n * tracks.ascii).round()
            + (n - 1.0) * (HEX_GAP + ASCII_GAP)
            + (columns / GROUP - 1) as f32 * tracks.group_gap;
        tracks
    }

    pub fn new(width: f32, digits: usize, ch: f32) -> Self {
        let mut tracks = [MAX_COLUMNS, COMPACT_COLUMNS]
            .into_iter()
            .map(|n| Self::minimum(n, digits, ch))
            .find(|tracks| tracks.width <= width)
            .unwrap_or_else(|| Self::minimum(NARROW_COLUMNS, digits, ch));

        // Bound the reading distance on very wide displays. Within that
        // limit give most spare space to the primary (two-digit) lane.
        let width = width.floor().max(tracks.width);
        let surplus = width - tracks.width;
        let spare = surplus.min(660.0);
        let pad = (spare * 0.07).floor().min(10.0);
        let gutter = (spare * 0.10).floor().min(16.0);
        let group = (spare * 0.05).floor().min(8.0);
        let slots = spare - 2.0 * (pad + gutter) - (tracks.columns / GROUP - 1) as f32 * group;
        let n = tracks.columns as f32;
        let ascii = (slots * 0.24).round().min(n * 7.0);
        tracks.hex = ((tracks.hex * n).round() + slots - ascii) / n;
        tracks.ascii = ((tracks.ascii * n).round() + ascii) / n;
        tracks.pad += pad + ((surplus - spare) * 0.5).floor();
        tracks.gutter += gutter;
        tracks.group_gap += group;
        tracks.width = width;
        tracks
    }

    pub fn gap(self, lane: Lane, column: usize) -> f32 {
        if column == 0 || column >= self.columns {
            return 0.0;
        }
        match lane {
            Lane::Hex if column.is_multiple_of(GROUP) => HEX_GAP + self.group_gap,
            Lane::Hex => HEX_GAP,
            Lane::Ascii => ASCII_GAP,
        }
    }

    pub fn cell(self, lane: Lane, column: usize) -> f32 {
        let slot = match lane {
            Lane::Hex => self.hex,
            Lane::Ascii => self.ascii,
        };
        // Round successive edges, never accumulate a per-glyph rounding error.
        (slot * (column + 1) as f32).round() - (slot * column as f32).round()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_lanes_fit_at_each_column_boundary() {
        for (width, columns) in [(308.0, 4), (378.0, 8), (660.0, 16), (f32::NAN, 4)] {
            assert_eq!(Tracks::new(width, 8, 7.8).columns, columns);
        }
        for n in [8, 16] {
            let needed = Tracks::minimum(n, 8, 7.8).width;
            assert_eq!(Tracks::new(needed, 8, 7.8).columns, n);
            assert_eq!(Tracks::new(needed - 0.1, 8, 7.8).columns, n / 2);
            assert_eq!(Tracks::new(needed, 9, 7.8).columns, n / 2);
        }
    }

    #[test]
    fn snapped_cells_and_group_gaps_fill_the_visible_row() {
        for ch in [7.2246, 7.83, 8.013, 9.287] {
            for width in 185..=2400 {
                let t = Tracks::new(width as f32, 8, ch);
                let mut used = t.address + 2.0 * (t.gutter + t.pad);
                for lane in [Lane::Hex, Lane::Ascii] {
                    for column in 0..t.columns {
                        used += t.cell(lane, column) + t.gap(lane, column);
                    }
                }
                assert!((0.0..=1.0).contains(&(t.width - used)), "{t:?}");
                assert!(t.width >= width as f32);
            }
        }
    }
}

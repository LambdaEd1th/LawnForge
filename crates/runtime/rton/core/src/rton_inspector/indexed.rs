//! Indexed offsets refer to the first byte of data, after the tag and u32 length.
use std::ops::Range;

use super::primitives::{STRING_PREVIEW_CHARS, decode_latin1, read_u32, trim_preview};
use crate::ByteRead;

pub(super) struct IndexedString {
    pub wide: bool,
    pub data: Range<usize>,
    pub referenced_data_offset: Option<usize>,
    pub end: usize,
}

impl IndexedString {
    pub fn read(bytes: &impl ByteRead, offset: usize) -> Option<Self> {
        let tag = bytes.byte_at(offset)?;
        if !matches!(tag, 0xb0..=0xb7) {
            return None;
        }
        let wide = tag & 2 != 0;
        let byte_len_or_offset = read_u32(bytes, offset.checked_add(1)?)? as usize;
        let referenced_data_offset = (tag & 1 != 0).then_some(byte_len_or_offset);
        let start = offset.checked_add(5)?;
        let size = if referenced_data_offset.is_some() {
            0
        } else {
            byte_len_or_offset
        };
        if wide && !size.is_multiple_of(4) {
            return None;
        }
        let data = start..start.checked_add(size)?;
        let end = data.end.checked_add(if tag & 4 != 0 { 4 } else { 0 })?;
        (end <= bytes.len()).then_some(Self {
            wide,
            data,
            referenced_data_offset,
            end,
        })
    }

    pub fn resolve(&self, bytes: &impl ByteRead) -> Option<Self> {
        let offset = self.referenced_data_offset?.checked_sub(5)?;
        let definition = Self::read(bytes, offset)?;
        (definition.referenced_data_offset.is_none()
            && self.wide == definition.wide
            && definition.end <= self.data.start - 5)
            .then_some(definition)
    }

    pub fn encoding(&self) -> &'static str {
        if self.wide { "UTF-32LE" } else { "Latin-1" }
    }

    pub fn preview(&self, bytes: &impl ByteRead) -> Option<String> {
        let range = self.data.clone();
        let wide = self.wide;
        let budget = (STRING_PREVIEW_CHARS + 1) * if wide { 4 } else { 1 };
        let end = range.end.min(range.start.saturating_add(budget));
        let mut data = bytes.range_to_vec(range.start, end)?;
        let text = if wide {
            if end == range.end && data.ends_with(&[0; 4]) {
                data.truncate(data.len() - 4);
            }
            data.as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(u32::from_le_bytes)
                .map(|ch| char::from_u32(ch).unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
        } else {
            if end == range.end && data.last() == Some(&0) {
                data.pop();
            }
            decode_latin1(&data)
        };
        Some(trim_preview(&text))
    }
}

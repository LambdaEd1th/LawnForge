//! A single structural walk for navigation, frame boundaries and the bounded
//! string index. Offsets always refer to the visible byte snapshot.
use serde_rton::FileVersion;
use std::ops::Range;

use super::{
    indexed::IndexedString,
    primitives::{
        format_inspector_offset, has_rton_header, is_footer_at, read_u32, safe_length, varint,
    },
};
use crate::ByteRead;

pub(super) const MAX_NESTING: usize = 256;

type Record<'a> = dyn FnMut(u8, Range<usize>) + 'a;

pub(super) struct Walker<'a, B> {
    bytes: &'a B,
    version: Option<FileVersion>,
    limit: usize,
    active: usize,
    record: Option<&'a mut Record<'a>>,
}

impl<'a, B: ByteRead> Walker<'a, B> {
    fn new(bytes: &'a B) -> Self {
        Self {
            bytes,
            version: None,
            limit: bytes.len(),
            active: 0,
            record: None,
        }
    }

    pub fn framed(bytes: &'a B) -> Result<(Self, usize), String> {
        let header = bytes.read_array::<8>(0).ok_or("Missing RTON header")?;
        let version = FileVersion::from_header(&header).map_err(|e| e.to_string())?;
        let mut walker = Self::new(bytes);
        walker.version = Some(version);
        let start = version
            .root_members_offset(walker.byte(8)?)
            .map_err(|e| e.to_string())?;
        Ok((walker, start))
    }

    pub fn scan(bytes: &'a B, limit: usize, record: &'a mut Record<'a>) -> Option<(usize, String)> {
        let (mut walker, mut cursor) = if has_rton_header(bytes) {
            match Self::framed(bytes) {
                Ok(frame) => frame,
                Err(error) => return Some((8, error)),
            }
        } else {
            (Self::new(bytes), 0)
        };
        walker.limit = limit.min(bytes.len());
        walker.record = Some(record);
        if walker.version.is_some() {
            return walker
                .object(cursor, 0, None)
                .err()
                .map(|error| (walker.active, error));
        }
        // A raw selection can still be inspected without a file header.
        while cursor < walker.limit && !is_footer_at(bytes, cursor) {
            match walker.skip(cursor, 0) {
                Ok(end) => cursor = end,
                Err(error) => return Some((walker.active, error)),
            }
        }
        None
    }

    fn scanning_done(&self, pos: usize) -> bool {
        self.record.is_some() && pos >= self.limit
    }

    fn byte(&self, at: usize) -> Result<u8, String> {
        self.bytes
            .byte_at(at)
            .ok_or_else(|| "Unexpected end of RTON bytes".into())
    }

    fn fixed(&self, at: usize, n: usize) -> Result<usize, String> {
        at.checked_add(n)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| "Unexpected end of RTON bytes".into())
    }

    fn word(&self, at: usize) -> Result<usize, String> {
        read_u32(self.bytes, at)
            .map(|n| n as usize)
            .ok_or_else(|| "Unexpected end of RTON u32".into())
    }

    fn number(&self, at: usize) -> Result<(u128, usize), String> {
        varint(self.bytes, at).ok_or_else(|| "Unexpected end of RTON varint".into())
    }

    pub fn skip(&mut self, at: usize, depth: usize) -> Result<usize, String> {
        self.active = at;
        if depth > MAX_NESTING {
            return Err("RTON value nesting is too deep".into());
        }
        let tag = self.byte(at)?;
        let pos = at + 1;
        match tag {
            0x00..=0x02
            | 0x09
            | 0x0b
            | 0x11
            | 0x13
            | 0x21
            | 0x23
            | 0x27
            | 0x41
            | 0x43
            | 0x47
            | 0x84 => Ok(pos),
            0xfe | 0xff if depth == 0 && self.version.is_none() => Ok(pos),
            0x08 | 0x0a | 0xbc => self.fixed(pos, 1),
            0x10 | 0x12 => self.fixed(pos, 2),
            0x20 | 0x22 | 0x26 => self.fixed(pos, 4),
            0x40 | 0x42 | 0x46 => self.fixed(pos, 8),
            0x24 | 0x25 | 0x28 | 0x44 | 0x45 | 0x48 | 0x91 | 0x93 => Ok(self.number(pos)?.1),
            0x81 | 0x82 | 0x90 | 0x92 => self.string(pos, tag),
            0x83 | 0xba => self.rtid(pos),
            0x85 | 0xb8 => self.object(pos, depth + 1, None),
            0x86 | 0xb9 => self.array(pos, depth + 1, tag == 0xb9, None),
            0x87 => {
                let end = self.string(self.fixed(pos, 1)?, 0x81)?;
                let (size, data) = self.number(end)?;
                self.fixed(data, safe_length(size)?)
            }
            0xb0..=0xb7 => self.indexed_string(at, tag),
            0xbb => {
                let end = match self.byte(pos)? {
                    tag @ (0xb0 | 0xb1) => self.indexed_string(pos, tag)?,
                    _ => pos + 1,
                };
                let size = self.word(end)?;
                self.fixed(end + 4, size)
            }
            _ => Err(format!(
                "Unknown RTON tag 0x{tag:02X} at offset {}",
                format_inspector_offset(at)
            )),
        }
    }

    fn indexed_string(&mut self, at: usize, tag: u8) -> Result<usize, String> {
        let field = IndexedString::read(self.bytes, at).ok_or("Invalid indexed string")?;
        if field.referenced_data_offset.is_none()
            && field.data.end <= self.limit
            && let Some(record) = &mut self.record
        {
            record(tag, field.data);
        }
        Ok(field.end)
    }

    fn string(&mut self, at: usize, tag: u8) -> Result<usize, String> {
        let (count, start) = self.number(at)?;
        let count = safe_length(count)?;
        let (start, end) = if matches!(tag, 0x82 | 0x92) {
            let (_, data) = self.number(start)?;
            (data, skip_utf8_units(self.bytes, data, count, self.limit)?)
        } else {
            (start, self.fixed(start, count)?)
        };
        if matches!(tag, 0x90 | 0x92)
            && end <= self.limit
            && let Some(record) = &mut self.record
        {
            record(tag, start..end);
        }
        Ok(end)
    }

    fn rtid(&mut self, at: usize) -> Result<usize, String> {
        let kind = self.byte(at)?;
        let pos = at + 1;
        match kind {
            0 => Ok(pos),
            1 | 2 => {
                let pos = if kind == 2 {
                    self.string(pos, 0x82)?
                } else {
                    pos
                };
                let (_, generation_offset) = self.number(pos)?;
                let (_, stamp_offset) = self.number(generation_offset)?;
                self.fixed(stamp_offset, 4)
            }
            3 => {
                let alias_offset = self.string(pos, 0x82)?;
                self.string(alias_offset, 0x82)
            }
            _ => Err(format!("Unknown RTID subtag 0x{kind:02X}")),
        }
    }

    /// Stop at the selected value, or after the whole object for a full skip.
    pub fn object(
        &mut self,
        mut at: usize,
        depth: usize,
        target: Option<usize>,
    ) -> Result<usize, String> {
        let mut index = 0usize;
        while !self.scanning_done(at) {
            self.active = at;
            let key = self.byte(at)?;
            if key == 0xff {
                return if target.is_none() {
                    Ok(at + 1)
                } else {
                    Err("No such object entry".into())
                };
            }
            if self.version.is_some_and(|version| !version.is_key_tag(key)) {
                return Err(format!(
                    "Expected a string key at byte {at}, found tag {key:#04x}"
                ));
            }
            at = self.skip(at, depth)?;
            if target == Some(index) || self.scanning_done(at) {
                return Ok(at);
            }
            at = self.skip(at, depth)?;
            index += 1;
        }
        Ok(at)
    }

    pub fn array(
        &mut self,
        at: usize,
        depth: usize,
        indexed: bool,
        target: Option<usize>,
    ) -> Result<usize, String> {
        if self.byte(at)? != 0xfd {
            return Err("Missing RTON array capacity tag".into());
        }
        let (capacity, table, mut pos) = if indexed {
            let capacity = self.word(at + 1)?;
            let table = at + 5;
            let size = capacity
                .checked_add(1)
                .and_then(|n| n.checked_mul(4))
                .ok_or("RTON range is too large")?;
            (capacity, Some(table), self.fixed(table, size)?)
        } else {
            let (count, start) = self.number(at + 1)?;
            (safe_length(count)?, None, start)
        };
        if let Some(i) = target {
            if i >= capacity {
                return Err("No such array element".into());
            }
            if let Some(t) = table {
                // A nonzero final *used* slot can also be the end marker of
                // a short array. Require an adjacent bound for direct access.
                // Even a direct lookup must not jump into a full Indexed
                // array whose terminal offset lacks its own FE.
                let end = self.word(t + capacity * 4)?;
                if end != 0 && (end <= pos || self.byte(end - 1)? != 0xfe) {
                    return Err("Missing RTON array end tag".into());
                }
                let start = self.word(t + i * 4)?;
                let next = self.word(t + (i + 1) * 4)?;
                if start >= pos
                    && start < next
                    && next <= self.bytes.len()
                    && (i != 0 || start == pos)
                {
                    return Ok(start);
                }
            }
        }
        let mut index = 0;
        loop {
            if self.scanning_done(pos) {
                return Ok(pos);
            }
            if self.byte(pos)? == 0xfe {
                if target.is_some() {
                    return Err("No such array element".into());
                }
                pos += 1;
                if let Some(t) = table {
                    self.check_offset(t + index * 4, pos)?;
                    for unused in index + 1..=capacity {
                        if self.word(t + unused * 4)? != 0 {
                            return Err("Nonzero unused indexed array offset".into());
                        }
                    }
                }
                return Ok(pos);
            }
            if index == capacity {
                return Err("Missing RTON array end tag".into());
            }
            if let Some(t) = table {
                self.check_offset(t + index * 4, pos)?;
            }
            if target == Some(index) {
                return Ok(pos);
            }
            pos = self.skip(pos, depth)?;
            index += 1;
        }
    }

    fn check_offset(&self, slot: usize, actual: usize) -> Result<(), String> {
        let expected = self.word(slot)?;
        if expected == 0 || expected == actual {
            Ok(())
        } else {
            Err("Invalid indexed RTON array offset".into())
        }
    }
}

/// Skip the declared number of wire units, including for RTID strings.
/// A paired surrogate representation takes two units for one scalar.
/// Broken UTF-8 stays inspectable as replacement characters.
pub(super) fn skip_utf8_units(
    bytes: &impl ByteRead,
    mut pos: usize,
    wire_unit_count: usize,
    limit: usize,
) -> Result<usize, String> {
    for _ in 0..wire_unit_count {
        if pos >= limit && limit < bytes.len() {
            return Ok(limit + 1);
        }
        let lead = bytes.byte_at(pos).ok_or("Unexpected end of RTON bytes")?;
        let width = match lead {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 1,
        };
        pos += 1;
        for _ in 1..width {
            if !matches!(bytes.byte_at(pos), Some(0x80..=0xbf)) {
                break;
            }
            pos += 1;
        }
    }
    Ok(pos)
}

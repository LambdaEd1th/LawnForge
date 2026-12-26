use super::payload::{read_string_payload, read_string_preview};
use super::primitives::{
    byte_to_hex, decode_latin1, decode_utf8, format_inspector_offset, has_rton_header,
    is_footer_at, is_printable_ascii, read_rton_varint, safe_length, trim_preview,
};
use super::types::{
    RtonAsciiRun, RtonStringInfo, RtonStringMode, RtonStringTables, RtonVarintInfo,
};
use crate::ByteRead;

const RTON_ASCII_RUN_LIMIT: usize = 96;
const MAX_NESTING: usize = 256;

#[derive(Clone, Copy)]
struct Tables<'a> {
    counts: (usize, usize),
    limited: bool,
    error: Option<&'a str>,
    preview: &'a dyn Fn(RtonStringTableKind, usize) -> Option<String>,
}

pub fn inspect_rton_string_info(
    bytes: &impl ByteRead,
    offset: usize,
    tables: Option<&RtonStringTables>,
) -> Option<RtonStringInfo> {
    let preview = |kind, index: usize| {
        let tables = tables?;
        let values = match kind {
            RtonStringTableKind::Ascii => &tables.ascii,
            RtonStringTableKind::Utf8 => &tables.utf8,
        };
        values.get(index).map(String::as_str).map(trim_preview)
    };
    let context = tables.map(|tables| Tables {
        counts: (tables.ascii.len(), tables.utf8.len()),
        limited: tables.limited,
        error: tables.error.as_deref(),
        preview: &preview,
    });
    inspect_with_tables(bytes, offset, context)
}

fn inspect_with_tables(
    bytes: &impl ByteRead,
    offset: usize,
    tables: Option<Tables<'_>>,
) -> Option<RtonStringInfo> {
    let tag = bytes.byte_at(offset)?;
    let payload_offset = offset.checked_add(1)?;
    let ascii_definition = matches!(tag, 0x90 | 0xb0 | 0xb4);
    let utf8_definition = matches!(tag, 0x92 | 0xb2 | 0xb6);
    let ascii_reference = matches!(tag, 0x91 | 0xb1 | 0xb5);
    let utf8_reference = matches!(tag, 0x93 | 0xb3 | 0xb7);
    let ascii_direct = tag == 0x81;
    let utf8_direct = tag == 0x82;

    if ascii_direct || ascii_definition || utf8_direct || utf8_definition {
        let utf8 = utf8_direct || utf8_definition;
        return match read_string_payload(bytes, payload_offset, utf8).and_then(|parsed| {
            let text = read_string_preview(bytes, parsed.range.clone(), utf8)
                .ok_or_else(|| "Unexpected end of RTON bytes".to_string())?;
            Ok((parsed, text))
        }) {
            Ok((parsed, text)) => {
                let table = if ascii_definition {
                    Some("ASCII")
                } else if utf8_definition {
                    Some("UTF-8")
                } else {
                    None
                };
                let index = match table {
                    Some("ASCII") if tables.is_some_and(|tables| !tables.limited) => {
                        tables.map(|tables| tables.counts.0.to_string())
                    }
                    Some("UTF-8") if tables.is_some_and(|tables| !tables.limited) => {
                        tables.map(|tables| tables.counts.1.to_string())
                    }
                    _ => None,
                };
                Some(RtonStringInfo {
                    mode: if ascii_direct || utf8_direct {
                        RtonStringMode::Direct
                    } else {
                        RtonStringMode::Definition
                    },
                    encoding: if utf8_direct || utf8_definition {
                        "UTF-8"
                    } else {
                        "ASCII"
                    },
                    table,
                    index,
                    length: parsed.length.map(|value| value.to_string()),
                    byte_length: Some(parsed.byte_length.to_string()),
                    text: Some(text),
                    resolved_text: None,
                    scan_limited: tables.is_some_and(|tables| tables.limited),
                    scan_error: tables.and_then(|tables| tables.error.map(str::to_owned)),
                })
            }
            Err(error) => Some(RtonStringInfo {
                mode: if ascii_direct || utf8_direct {
                    RtonStringMode::Direct
                } else {
                    RtonStringMode::Definition
                },
                encoding: if utf8_direct || utf8_definition {
                    "UTF-8"
                } else {
                    "ASCII"
                },
                table: if ascii_direct || utf8_direct {
                    None
                } else if utf8_definition {
                    Some("UTF-8")
                } else {
                    Some("ASCII")
                },
                index: None,
                length: None,
                byte_length: None,
                text: None,
                resolved_text: None,
                scan_limited: tables.is_some_and(|tables| tables.limited),
                scan_error: Some(error),
            }),
        };
    }

    if ascii_reference || utf8_reference {
        let table = if ascii_reference { "ASCII" } else { "UTF-8" };
        return match read_rton_varint(bytes, payload_offset) {
            Some(index) => {
                let resolved_text = safe_length(index.raw_value).ok().and_then(|numeric_index| {
                    let kind = if ascii_reference {
                        RtonStringTableKind::Ascii
                    } else {
                        RtonStringTableKind::Utf8
                    };
                    (tables?.preview)(kind, numeric_index)
                });
                Some(RtonStringInfo {
                    mode: RtonStringMode::Reference,
                    encoding: table,
                    table: Some(table),
                    index: Some(index.value),
                    length: None,
                    byte_length: None,
                    text: None,
                    resolved_text,
                    scan_limited: tables.is_some_and(|tables| tables.limited),
                    scan_error: tables.and_then(|tables| tables.error.map(str::to_owned)),
                })
            }
            None => Some(RtonStringInfo {
                mode: RtonStringMode::Reference,
                encoding: table,
                table: Some(table),
                index: None,
                length: None,
                byte_length: None,
                text: None,
                resolved_text: None,
                scan_limited: tables.is_some_and(|tables| tables.limited),
                scan_error: Some("Unexpected end of RTON varint".to_string()),
            }),
        };
    }

    None
}

pub fn maybe_collect_string_tables(
    bytes: &impl ByteRead,
    target_offset: usize,
) -> Option<RtonStringTables> {
    if target_offset == 0 {
        return Some(RtonStringTables {
            ascii: Vec::new(),
            utf8: Vec::new(),
            limited: false,
            error: None,
        });
    }
    if target_offset > RtonStringTableIndex::SCAN_LIMIT {
        return Some(RtonStringTables {
            ascii: Vec::new(),
            utf8: Vec::new(),
            limited: true,
            error: None,
        });
    }

    let index = RtonStringTableScanner::new(bytes, target_offset).scan();
    let full_strings = |entries: &[Definition], utf8: bool| {
        entries
            .iter()
            .filter_map(|entry| bytes.range_to_vec(entry.start as usize, entry.end as usize))
            .map(|bytes| {
                if utf8 {
                    decode_utf8(&bytes)
                } else {
                    decode_latin1(&bytes)
                }
            })
            .collect()
    };
    Some(RtonStringTables {
        ascii: full_strings(&index.ascii, false),
        utf8: full_strings(&index.utf8, true),
        limited: false,
        error: index.stopped.map(|(_, error)| error),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RtonStringTableKind {
    Ascii,
    Utf8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Definition {
    // Ends are bounded by the 768 KiB prefix. Store only source spans, not
    // decoded strings, to keep one index cheap even with many definitions.
    start: u32,
    end: u32,
}

/// String inspector facts at one byte in a document snapshot.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RtonStringInspection {
    pub info: Option<RtonStringInfo>,
    pub counts: Option<(usize, usize)>,
    pub limited: bool,
    pub error: Option<String>,
}

/// A reusable, bounded string table index. Rebuild when the byte snapshot
/// changes; moving the caret only partitions the indexed definition spans.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RtonStringTableIndex {
    ascii: Vec<Definition>,
    utf8: Vec<Definition>,
    stopped: Option<(usize, String)>,
}

impl RtonStringTableIndex {
    pub const SCAN_LIMIT: usize = 768 * 1024;

    pub fn needs_tables(byte: u8) -> bool {
        matches!(byte, 0x90..=0x93 | 0xb0..=0xb7)
    }

    pub fn build(bytes: &impl ByteRead) -> Self {
        RtonStringTableScanner::new(bytes, bytes.len().min(Self::SCAN_LIMIT)).scan()
    }

    /// Inspect a byte from the same immutable snapshot used to build this index.
    /// Offsets above `SCAN_LIMIT` report local details without back-scanning.
    pub fn inspect_at(&self, bytes: &impl ByteRead, offset: usize) -> RtonStringInspection {
        if !bytes.byte_at(offset).is_some_and(Self::needs_tables) {
            return RtonStringInspection {
                info: inspect_with_tables(bytes, offset, None),
                ..Default::default()
            };
        }
        let limited = offset > Self::SCAN_LIMIT;
        let count = |entries: &[Definition]| {
            if limited {
                0
            } else {
                entries.partition_point(|entry| entry.end as usize <= offset)
            }
        };
        let counts = (count(&self.ascii), count(&self.utf8));
        let error = self
            .stopped
            .as_ref()
            .and_then(|(at, message)| (!limited && *at < offset).then_some(message.as_str()));
        let preview = |kind, index: usize| {
            let (entries, count, utf8) = match kind {
                RtonStringTableKind::Ascii => (&self.ascii, counts.0, false),
                RtonStringTableKind::Utf8 => (&self.utf8, counts.1, true),
            };
            let entry = entries[..count].get(index)?;
            read_string_preview(bytes, entry.start as usize..entry.end as usize, utf8)
        };
        let context = Tables {
            counts,
            limited,
            error,
            preview: &preview,
        };
        RtonStringInspection {
            info: inspect_with_tables(bytes, offset, Some(context)),
            counts: (!limited).then_some(counts),
            limited,
            error: error.map(str::to_owned),
        }
    }
}

struct RtonStringTableScanner<'a, B: ByteRead> {
    bytes: &'a B,
    target_offset: usize,
    ascii: Vec<Definition>,
    utf8: Vec<Definition>,
    active_offset: usize,
}

impl<'a, B: ByteRead> RtonStringTableScanner<'a, B> {
    fn new(bytes: &'a B, target_offset: usize) -> Self {
        Self {
            bytes,
            target_offset,
            ascii: Vec::new(),
            utf8: Vec::new(),
            active_offset: 0,
        }
    }

    fn scan(mut self) -> RtonStringTableIndex {
        let result = self.scan_inner();
        RtonStringTableIndex {
            ascii: self.ascii,
            utf8: self.utf8,
            stopped: result.err().map(|error| (self.active_offset, error)),
        }
    }

    fn scan_inner(&mut self) -> Result<(), String> {
        let mut cursor = if has_rton_header(self.bytes) { 8 } else { 0 };
        while cursor < self.target_offset
            && cursor < self.bytes.len()
            && !is_footer_at(self.bytes, cursor)
        {
            let next = self.scan_value(cursor, 0)?;
            if next <= cursor {
                return Err("RTON scanner did not advance".to_string());
            }
            cursor = next;
        }
        Ok(())
    }

    fn scan_value(&mut self, offset: usize, depth: usize) -> Result<usize, String> {
        if offset >= self.target_offset {
            return Ok(offset);
        }

        self.active_offset = offset;
        if depth > MAX_NESTING {
            return Err("RTON value nesting is too deep".into());
        }
        let tag = self.byte_at(offset)?;
        let cursor = offset + 1;
        match tag {
            0x00 | 0x01 | 0x02 | 0x09 | 0x0b | 0x11 | 0x13 | 0x21 | 0x23 | 0x27 | 0x41 | 0x43
            | 0x47 | 0x84 | 0xfe | 0xff => Ok(cursor),
            0x08 | 0x0a | 0xbc => self.advance_fixed(cursor, 1),
            0x10 | 0x12 => self.advance_fixed(cursor, 2),
            0x20 | 0x22 | 0x26 => self.advance_fixed(cursor, 4),
            0x40 | 0x42 | 0x46 => self.advance_fixed(cursor, 8),
            0x24 | 0x25 | 0x28 | 0x29 | 0x44 | 0x45 | 0x48 | 0x49 | 0x91 | 0x93 | 0xb1 | 0xb3
            | 0xb5 | 0xb7 | 0xfd => Ok(self.read_varint(cursor)?.next_offset),
            0x81 => self.skip_string(cursor, false, None),
            0x82 => self.skip_string(cursor, true, None),
            0x90 | 0xb0 | 0xb4 => self.skip_string(cursor, false, Some(RtonStringTableKind::Ascii)),
            0x92 | 0xb2 | 0xb6 => self.skip_string(cursor, true, Some(RtonStringTableKind::Utf8)),
            0x83 | 0xba => self.skip_rtid(cursor),
            0x85 | 0xb8 => self.scan_object(cursor, depth + 1),
            0x86 | 0xb9 => self.scan_array(cursor, depth + 1),
            0x87 => {
                let cursor = self.advance_fixed(cursor, 1)?;
                let cursor = self.skip_string(cursor, false, None)?;
                Ok(self.read_varint(cursor)?.next_offset)
            }
            0xbb => {
                let length = self.read_varint(cursor)?;
                let byte_length = safe_length(length.raw_value)?;
                length
                    .next_offset
                    .checked_add(byte_length)
                    .ok_or_else(|| "RTON length is too large".to_string())
            }
            _ => Err(format!(
                "Unknown RTON tag 0x{} at offset {}",
                byte_to_hex(tag),
                format_inspector_offset(offset)
            )),
        }
    }

    fn scan_object(&mut self, offset: usize, depth: usize) -> Result<usize, String> {
        let mut cursor = offset;
        while cursor < self.bytes.len() && cursor < self.target_offset {
            if self.byte_at(cursor)? == 0xff || is_footer_at(self.bytes, cursor) {
                return Ok(cursor + 1);
            }
            cursor = self.scan_value(cursor, depth)?;
            if cursor >= self.target_offset {
                return Ok(cursor);
            }
            cursor = self.scan_value(cursor, depth)?;
        }
        Ok(cursor)
    }

    fn scan_array(&mut self, offset: usize, depth: usize) -> Result<usize, String> {
        let mut cursor = offset;
        if self.byte_at(cursor)? != 0xfd {
            return Err("Missing RTON array capacity tag".to_string());
        }
        let capacity = self.read_varint(cursor + 1)?;
        cursor = capacity.next_offset;
        let count = safe_length(capacity.raw_value)?.min(1_000_000);
        for _ in 0..count {
            if cursor >= self.bytes.len() || cursor >= self.target_offset {
                return Ok(cursor);
            }
            if self.byte_at(cursor)? == 0xfe {
                return Ok(cursor + 1);
            }
            cursor = self.scan_value(cursor, depth)?;
        }
        if cursor < self.bytes.len() && self.byte_at(cursor)? == 0xfe {
            Ok(cursor + 1)
        } else {
            Ok(cursor)
        }
    }

    fn skip_rtid(&mut self, offset: usize) -> Result<usize, String> {
        let sub_tag = self.byte_at(offset)?;
        let mut cursor = offset + 1;
        match sub_tag {
            0x00 => Ok(cursor),
            0x01 => {
                cursor = self.read_varint(cursor)?.next_offset;
                cursor = self.read_varint(cursor)?.next_offset;
                self.advance_fixed(cursor, 4)
            }
            0x02 => {
                cursor = self.skip_string(cursor, true, None)?;
                cursor = self.read_varint(cursor)?.next_offset;
                cursor = self.read_varint(cursor)?.next_offset;
                self.advance_fixed(cursor, 4)
            }
            0x03 => {
                cursor = self.skip_string(cursor, true, None)?;
                self.skip_string(cursor, true, None)
            }
            _ => Err(format!("Unknown RTID subtag 0x{}", byte_to_hex(sub_tag))),
        }
    }

    fn skip_string(
        &mut self,
        offset: usize,
        utf8: bool,
        table: Option<RtonStringTableKind>,
    ) -> Result<usize, String> {
        let parsed = read_string_payload(self.bytes, offset, utf8)?;
        if parsed.range.end <= self.target_offset {
            let definition = Definition {
                start: parsed.range.start as u32,
                end: parsed.range.end as u32,
            };
            match table {
                Some(RtonStringTableKind::Ascii) => self.ascii.push(definition),
                Some(RtonStringTableKind::Utf8) => self.utf8.push(definition),
                None => {}
            }
        }
        Ok(parsed.range.end)
    }

    fn read_varint(&self, offset: usize) -> Result<RtonVarintInfo, String> {
        read_rton_varint(self.bytes, offset)
            .ok_or_else(|| "Unexpected end of RTON varint".to_string())
    }

    fn advance_fixed(&self, offset: usize, length: usize) -> Result<usize, String> {
        let end = offset
            .checked_add(length)
            .ok_or_else(|| "RTON range is too large".to_string())?;
        if end > self.bytes.len() {
            Err("Unexpected end of RTON bytes".to_string())
        } else {
            Ok(end)
        }
    }

    fn byte_at(&self, offset: usize) -> Result<u8, String> {
        self.bytes
            .byte_at(offset)
            .ok_or_else(|| "Unexpected end of RTON bytes".to_string())
    }
}

pub fn inspect_ascii_run(bytes: &impl ByteRead, offset: usize) -> Option<RtonAsciiRun> {
    if bytes.is_empty() || !bytes.byte_at(offset).is_some_and(is_printable_ascii) {
        return None;
    }
    let mut start = offset;
    while start > 0
        && offset - start < RTON_ASCII_RUN_LIMIT / 2
        && bytes.byte_at(start - 1).is_some_and(is_printable_ascii)
    {
        start -= 1;
    }
    let mut end = offset + 1;
    while end < bytes.len()
        && end - offset < RTON_ASCII_RUN_LIMIT / 2
        && bytes.byte_at(end).is_some_and(is_printable_ascii)
    {
        end += 1;
    }
    let text_bytes = bytes.range_to_vec(start, end)?;
    Some(RtonAsciiRun {
        text: decode_latin1(&text_bytes),
        start,
        end,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::{inspect_rton_payload, rton_tag_info};

    #[test]
    fn index_matches_prefix_counts_and_keeps_local_errors_separate() {
        let bytes =
            *b"RTON\x01\0\0\0\x90\x02ab\x91\0\x92\x03\x03\xe2(\xa1\x93\0\x91\x09\x7f\x91\0\x93\x80";
        let index = RtonStringTableIndex::build(&bytes);
        for offset in [8, 12, 14, 20, 22, 25, 27] {
            let legacy = maybe_collect_string_tables(&bytes, offset).unwrap();
            let indexed = index.inspect_at(&bytes, offset);
            assert_eq!(
                indexed.counts,
                Some((legacy.ascii.len(), legacy.utf8.len()))
            );
            assert_eq!(indexed.error, legacy.error);
            assert_eq!(
                indexed.info,
                inspect_rton_string_info(&bytes, offset, Some(&legacy))
            );
        }
        assert_eq!(index.inspect_at(&bytes, 8).counts, Some((0, 0)));
        assert_eq!(index.inspect_at(&bytes, 14).counts, Some((1, 0)));
        assert_eq!(index.inspect_at(&bytes, 20).counts, Some((1, 1)));
        assert_eq!(
            index
                .inspect_at(&bytes, 20)
                .info
                .unwrap()
                .resolved_text
                .as_deref(),
            Some("�(�")
        );
        assert_eq!(
            index.inspect_at(&bytes, 22).info.unwrap().resolved_text,
            None
        );
        assert_eq!(
            index
                .inspect_at(&bytes, 25)
                .info
                .unwrap()
                .resolved_text
                .as_deref(),
            Some("ab")
        );
        assert!(index.inspect_at(&bytes, 22).error.is_none());
        assert!(index.inspect_at(&bytes, 25).error.unwrap().contains("0x7F"));
        assert_eq!(
            index
                .inspect_at(&bytes, 27)
                .info
                .unwrap()
                .scan_error
                .as_deref(),
            Some("Unexpected end of RTON varint")
        );
    }

    struct MeasuredReads {
        bytes: Vec<u8>,
        largest: Cell<usize>,
    }

    impl ByteRead for MeasuredReads {
        fn len(&self) -> usize {
            self.bytes.len()
        }

        fn byte_at(&self, offset: usize) -> Option<u8> {
            self.bytes.get(offset).copied()
        }

        fn range_to_vec(&self, start: usize, end: usize) -> Option<Vec<u8>> {
            self.largest.set(self.largest.get().max(end - start));
            self.bytes.get(start..end).map(<[u8]>::to_vec)
        }
    }

    #[test]
    fn long_local_strings_and_deep_offsets_do_not_copy_the_payload() {
        let mut bytes = vec![0x82, 0x80, 0x80, 0x40, 0x80, 0x80, 0x40];
        bytes.resize(bytes.len() + 1024 * 1024, b'a');
        let deep = bytes.len();
        bytes.extend([0x91, 0]);
        let data = MeasuredReads {
            bytes,
            largest: Cell::new(0),
        };
        let index = RtonStringTableIndex::build(&data);
        assert!(data.largest.get() <= 10, "index only reads string lengths");
        let preview = format!("{}...", "a".repeat(96));
        assert_eq!(
            index.inspect_at(&data, 0).info.unwrap().text.as_deref(),
            Some(preview.as_str())
        );
        assert_eq!(
            inspect_rton_payload(&data, 0, 0x82, rton_tag_info(0x82))
                .unwrap()
                .value,
            preview
        );
        assert!(
            data.largest.get() <= 388,
            "local previews have a fixed byte budget"
        );
        let limited = index.inspect_at(&data, deep);
        assert!(limited.limited);
        assert!(limited.counts.is_none());
        assert!(limited.info.unwrap().scan_limited);
    }

    #[test]
    fn malformed_nesting_stops_before_exhausting_the_stack() {
        let mut bytes = vec![0x85; MAX_NESTING + 3];
        let offset = bytes.len();
        bytes.extend([0x91, 0]);
        let index = RtonStringTableIndex::build(&bytes);
        assert_eq!(
            index.inspect_at(&bytes, offset).error.as_deref(),
            Some("RTON value nesting is too deep")
        );
    }
}

use super::indexed::IndexedString;
use super::payload::{read_string_payload, read_string_preview};
use super::primitives::{decode_latin1, is_printable_ascii, safe_length, varint};
use super::types::{RtonAsciiRun, RtonStringInfo, RtonStringLocation, RtonStringMode};
use super::walker::Walker;
use crate::ByteRead;
use serde_rton::RtonTag;

const RTON_ASCII_RUN_LIMIT: usize = 96;
#[cfg(test)]
use super::walker::MAX_NESTING;

#[derive(Clone, Copy)]
struct Tables<'a> {
    counts: (usize, usize),
    limited: bool,
    error: Option<&'a str>,
    definitions: &'a Definitions,
}

impl Tables<'_> {
    fn preview(&self, bytes: &impl ByteRead, wide: bool, index: usize) -> Option<String> {
        let (entries, count) = if wide {
            (&self.definitions.wide, self.counts.1)
        } else {
            (&self.definitions.narrow, self.counts.0)
        };
        let entry = entries[..count].get(index)?;
        read_string_preview(bytes, entry.start as usize..entry.end as usize, wide)
    }
}

fn inspect_with_tables(
    bytes: &impl ByteRead,
    offset: usize,
    tables: Option<Tables<'_>>,
) -> Option<RtonStringInfo> {
    let tag = bytes.byte_at(offset)?;
    let payload_offset = offset.checked_add(1)?;
    if matches!(tag, 0xb0..=0xb7) {
        let field = IndexedString::read(bytes, offset)?;
        let encoding = field.encoding();
        let mut info = RtonStringInfo {
            mode: RtonStringMode::Definition,
            encoding,
            table: Some(encoding),
            location: Some(RtonStringLocation::DataOffset(
                field.referenced_data_offset.unwrap_or(field.data.start),
            )),
            length: None,
            byte_length: None,
            text: None,
            resolved_text: None,
            scan_limited: tables.is_some_and(|tables| tables.limited),
            scan_error: tables.and_then(|tables| tables.error.map(str::to_owned)),
        };
        if field.referenced_data_offset.is_some() {
            info.mode = RtonStringMode::Reference;
            info.resolved_text = field.resolve(bytes).and_then(|value| value.preview(bytes));
        } else {
            info.byte_length = Some(field.data.len().to_string());
            info.text = field.preview(bytes);
        }
        return Some(info);
    }
    let (mode, wide) = match RtonTag::try_from(tag).ok()? {
        RtonTag::StringLatin1Direct => (RtonStringMode::Direct, false),
        RtonTag::StringWideDirect => (RtonStringMode::Direct, true),
        RtonTag::StringLatin1Definition => (RtonStringMode::Definition, false),
        RtonTag::StringWideDefinition => (RtonStringMode::Definition, true),
        RtonTag::StringLatin1Reference => (RtonStringMode::Reference, false),
        RtonTag::StringWideReference => (RtonStringMode::Reference, true),
        _ => return None,
    };
    let encoding = if wide { "UTF-8" } else { "Latin-1" };
    let mut info = RtonStringInfo {
        mode,
        encoding,
        table: (mode != RtonStringMode::Direct).then_some(encoding),
        location: None,
        length: None,
        byte_length: None,
        text: None,
        resolved_text: None,
        scan_limited: tables.is_some_and(|tables| tables.limited),
        scan_error: tables.and_then(|tables| tables.error.map(str::to_owned)),
    };
    if mode == RtonStringMode::Reference {
        if let Some((table_index, _)) = varint(bytes, payload_offset) {
            info.resolved_text = safe_length(table_index)
                .ok()
                .and_then(|i| tables?.preview(bytes, wide, i));
            info.location = Some(RtonStringLocation::TableIndex(table_index));
        } else {
            info.scan_error = Some("Unexpected end of RTON varint".into());
        }
        return Some(info);
    }

    match read_string_payload(bytes, payload_offset, wide) {
        Ok(parsed) => {
            if let Some(text) = read_string_preview(bytes, parsed.range, wide) {
                if mode == RtonStringMode::Definition
                    && let Some(tables) = tables.filter(|t| !t.limited)
                {
                    let count = if wide {
                        tables.counts.1
                    } else {
                        tables.counts.0
                    };
                    info.location = Some(RtonStringLocation::TableIndex(count as u128));
                }
                info.length = parsed.length.map(|value| value.to_string());
                info.byte_length = Some(parsed.byte_length.to_string());
                info.text = Some(text);
            } else {
                info.scan_error = Some("Unexpected end of RTON bytes".into());
            }
        }
        Err(error) => info.scan_error = Some(error),
    }
    Some(info)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Definition {
    // Ends are bounded by the 768 KiB prefix. Store only source spans, not
    // decoded strings, to keep one index cheap even with many definitions.
    start: u32,
    end: u32,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Definitions {
    narrow: Vec<Definition>,
    wide: Vec<Definition>,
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
    // Indexed references are absolute byte offsets. Their definitions
    // must never shift the ordinal indexes of standard strings.
    standard: Definitions,
    indexed: Definitions,
    stopped: Option<(usize, String)>,
}

impl RtonStringTableIndex {
    pub const SCAN_LIMIT: usize = 768 * 1024;

    pub fn needs_tables(byte: u8) -> bool {
        matches!(byte, 0x90..=0x93 | 0xb0..=0xb7)
    }

    pub fn build(bytes: &impl ByteRead) -> Self {
        let mut index = Self::default();
        index.stopped = Walker::scan(bytes, Self::SCAN_LIMIT, &mut |tag, range| {
            let table = match tag {
                0x90 => &mut index.standard.narrow,
                0x92 => &mut index.standard.wide,
                0xb0 | 0xb4 => &mut index.indexed.narrow,
                _ => &mut index.indexed.wide,
            };
            table.push(Definition {
                start: range.start as u32,
                end: range.end as u32,
            });
        });
        index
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
        let tables = if matches!(bytes.byte_at(offset), Some(0xb0..=0xb7)) {
            &self.indexed
        } else {
            &self.standard
        };
        let counts = (count(&tables.narrow), count(&tables.wide));
        let error = self
            .stopped
            .as_ref()
            .and_then(|(at, message)| (!limited && *at < offset).then_some(message.as_str()));
        let context = Tables {
            counts,
            limited,
            error,
            definitions: tables,
        };
        RtonStringInspection {
            info: inspect_with_tables(bytes, offset, Some(context)),
            counts: (!limited).then_some(counts),
            limited,
            error: error.map(str::to_owned),
        }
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
        assert_eq!(index.inspect_at(&bytes, 12).counts, Some((1, 0)));
        for at in [22, 25, 27] {
            assert_eq!(index.inspect_at(&bytes, at).counts, Some((1, 1)));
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

use std::ops::Range;

use super::cursor::RtonCursor;
use super::indexed::IndexedString;
use super::primitives::{
    STRING_PREVIEW_CHARS, byte_to_hex, bytes_to_spaced_hex, decode_latin1, decode_utf8,
    offset_range, read_f32, read_f64, read_i8, read_i16, read_i32, read_i64, read_rton_varint,
    read_u16, read_u32, read_u64, safe_length, trim_preview,
};
use super::types::{ParsedStringPayload, RtonPayloadInfo, RtonTagInfo};
use crate::ByteRead;

pub fn inspect_special_region(bytes: &impl ByteRead, offset: usize) -> Option<String> {
    const FILE_HEADER: &[u8] = b"RTON";
    const FILE_FOOTER: &[u8] = b"DONE";
    if bytes.starts_with_bytes(FILE_HEADER) && offset < 4 {
        return Some("RTON header magic".to_string());
    }
    if bytes.starts_with_bytes(FILE_HEADER) && (4..8).contains(&offset) && bytes.len() >= 8 {
        let version = u32::from_le_bytes([
            bytes.byte_at(4)?,
            bytes.byte_at(5)?,
            bytes.byte_at(6)?,
            bytes.byte_at(7)?,
        ]);
        return Some(format!("RTON version {version}"));
    }
    if bytes.ends_with_bytes(FILE_FOOTER) && offset >= bytes.len().saturating_sub(4) {
        return Some("RTON footer DONE".to_string());
    }
    None
}

pub fn inspect_rton_payload(
    bytes: &impl ByteRead,
    offset: usize,
    tag_byte: u8,
    tag: Option<RtonTagInfo>,
) -> Option<RtonPayloadInfo> {
    tag?;
    let payload_offset = offset.checked_add(1)?;
    match tag_byte {
        0x00 => Some(scalar_payload("bool", "false")),
        0x01 => Some(scalar_payload("bool", "true")),
        0x02 => Some(scalar_payload("literal", "*")),
        0x09 | 0x0b | 0x11 | 0x13 | 0x21 | 0x23 | 0x27 | 0x41 | 0x43 | 0x47 => {
            Some(scalar_payload("value", "0"))
        }
        0x08 => fixed_payload(
            bytes,
            payload_offset,
            1,
            "i8",
            read_i8(bytes, payload_offset)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string()),
        ),
        0x0a | 0xbc => fixed_payload(
            bytes,
            payload_offset,
            1,
            if tag_byte == 0xbc { "bool byte" } else { "u8" },
            bytes
                .byte_at(payload_offset)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string()),
        ),
        0x10 => fixed_payload(
            bytes,
            payload_offset,
            2,
            "i16le",
            read_i16(bytes, payload_offset)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string()),
        ),
        0x12 => fixed_payload(
            bytes,
            payload_offset,
            2,
            "u16le",
            read_u16(bytes, payload_offset)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string()),
        ),
        0x20 => fixed_payload(
            bytes,
            payload_offset,
            4,
            "i32le",
            read_i32(bytes, payload_offset)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string()),
        ),
        0x22 => fixed_payload(
            bytes,
            payload_offset,
            4,
            "f32le",
            read_f32(bytes, payload_offset)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string()),
        ),
        0x26 => fixed_payload(
            bytes,
            payload_offset,
            4,
            "u32le",
            read_u32(bytes, payload_offset)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string()),
        ),
        0x40 => fixed_payload(
            bytes,
            payload_offset,
            8,
            "i64le",
            read_i64(bytes, payload_offset)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string()),
        ),
        0x42 => fixed_payload(
            bytes,
            payload_offset,
            8,
            "f64le",
            read_f64(bytes, payload_offset)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string()),
        ),
        0x46 => fixed_payload(
            bytes,
            payload_offset,
            8,
            "u64le",
            read_u64(bytes, payload_offset)
                .map(|value| value.to_string())
                .unwrap_or_else(|| "?".to_string()),
        ),
        0xfd if offset > 0 && bytes.byte_at(offset - 1) == Some(0xb9) => {
            indexed_capacity(bytes, offset)
        }
        0x24 | 0x25 | 0x28 | 0x44 | 0x45 | 0x48 | 0x91 | 0x93 | 0xfd => {
            varint_payload(bytes, payload_offset, tag_byte)
        }
        0x81 | 0x90 => string_payload(bytes, payload_offset, false),
        0x82 | 0x92 => string_payload(bytes, payload_offset, true),
        0xb0..=0xb7 => {
            let field = IndexedString::read(bytes, offset)?;
            if let Some(data_offset) = field.referenced_data_offset {
                return fixed_payload(
                    bytes,
                    payload_offset,
                    4,
                    "data offset",
                    data_offset.to_string(),
                );
            }
            Some(RtonPayloadInfo {
                label: format!("{} string", field.encoding()),
                value: field.preview(bytes)?,
                bytes: None,
                range: Some(offset_range(payload_offset, field.end)),
            })
        }
        0x86 => inspect_array_capacity_payload(bytes, payload_offset),
        0xb9 => indexed_capacity(bytes, payload_offset),
        0x83 | 0xba => inspect_rtid_payload(bytes, payload_offset),
        0x84 => Some(scalar_payload("rtid", "RTID(0)")),
        0x87 | 0xbb => {
            let (start, length, end) = if tag_byte == 0xbb {
                let start = match bytes.byte_at(payload_offset)? {
                    0xb0 | 0xb1 => IndexedString::read(bytes, payload_offset)?.end,
                    _ => payload_offset + 1,
                };
                (start, read_u32(bytes, start)?.to_string(), start + 4)
            } else {
                let start = read_string_payload(bytes, payload_offset + 1, false)
                    .ok()?
                    .range
                    .end;
                let raw = read_rton_varint(bytes, start)?;
                (start, raw.value, raw.next_offset)
            };
            fixed_payload(bytes, start, end - start, "binary length", length)
        }
        _ => None,
    }
}

fn indexed_capacity(bytes: &impl ByteRead, offset: usize) -> Option<RtonPayloadInfo> {
    if bytes.byte_at(offset)? != 0xfd {
        return None;
    }
    let capacity = read_u32(bytes, offset + 1)?;
    fixed_payload(bytes, offset, 5, "capacity", capacity.to_string())
}

fn inspect_array_capacity_payload(bytes: &impl ByteRead, offset: usize) -> Option<RtonPayloadInfo> {
    if bytes.byte_at(offset)? != 0xfd {
        return None;
    }
    let capacity = read_rton_varint(bytes, offset + 1)?;
    Some(RtonPayloadInfo {
        label: "capacity".to_string(),
        value: capacity.value.clone(),
        bytes: Some(format!("FD {}", capacity.bytes)),
        range: Some(offset_range(offset, capacity.next_offset)),
    })
}

fn inspect_rtid_payload(bytes: &impl ByteRead, offset: usize) -> Option<RtonPayloadInfo> {
    let sub_tag = bytes.byte_at(offset)?;
    let name = match serde_rton::RtidPayloadTag::try_from(sub_tag) {
        Ok(tag) => format!("{tag:?}"),
        Err(_) => "Unknown".into(),
    };
    Some(RtonPayloadInfo {
        label: "rtid subtag".to_string(),
        value: format!("{name} (0x{})", byte_to_hex(sub_tag)),
        bytes: Some(byte_to_hex(sub_tag)),
        range: Some(offset_range(offset, offset + 1)),
    })
}

fn string_payload(bytes: &impl ByteRead, offset: usize, wide: bool) -> Option<RtonPayloadInfo> {
    let parsed = read_string_payload(bytes, offset, wide).ok()?;
    let end = parsed.range.end;
    Some(RtonPayloadInfo {
        label: if wide {
            "wide string"
        } else {
            "Latin-1 string"
        }
        .to_string(),
        value: read_string_preview(bytes, parsed.range, wide)?,
        bytes: None,
        range: Some(offset_range(offset, end)),
    })
}

fn varint_payload(bytes: &impl ByteRead, offset: usize, tag: u8) -> Option<RtonPayloadInfo> {
    use serde_rton::RtonTag::*;
    let varint = read_rton_varint(bytes, offset)?;
    // The separate VarInt section still shows the unsigned bits and ZigZag interpretation.
    let (label, value) = match serde_rton::RtonTag::try_from(tag).ok()? {
        I32RawVarInt => (
            "varint",
            (u32::try_from(varint.raw_value).ok()? as i32).to_string(),
        ),
        I64RawVarInt => (
            "varint",
            (u64::try_from(varint.raw_value).ok()? as i64).to_string(),
        ),
        I32ZigZagVarInt | I64ZigZagVarInt => ("varint", varint.zigzag),
        U32VarInt | U64VarInt | ArrayCapacity => ("varint", varint.value),
        StringLatin1Reference | StringWideReference => ("table index", varint.value),
        _ => return None,
    };
    Some(RtonPayloadInfo {
        label: label.into(),
        value,
        bytes: Some(varint.bytes),
        range: Some(offset_range(offset, varint.next_offset)),
    })
}

fn scalar_payload(label: &str, value: &str) -> RtonPayloadInfo {
    RtonPayloadInfo {
        label: label.to_string(),
        value: value.to_string(),
        bytes: None,
        range: None,
    }
}

fn fixed_payload(
    bytes: &impl ByteRead,
    offset: usize,
    length: usize,
    label: &str,
    value: String,
) -> Option<RtonPayloadInfo> {
    let end = offset.checked_add(length)?;
    if end > bytes.len() {
        return None;
    }
    Some(RtonPayloadInfo {
        label: label.to_string(),
        value,
        bytes: Some(bytes_to_spaced_hex(bytes, offset, end)),
        range: Some(offset_range(offset, end)),
    })
}

pub(crate) fn read_string_payload(
    bytes: &impl ByteRead,
    offset: usize,
    wide: bool,
) -> Result<ParsedStringPayload, String> {
    let mut cursor = RtonCursor::new(bytes, offset);
    if !wide {
        let length = cursor.read_varint("Unexpected end of string length")?;
        let byte_count = safe_length(length.raw_value)?;
        return Ok(ParsedStringPayload {
            length: Some(length.raw_value),
            byte_length: length.raw_value,
            range: cursor.read_range(byte_count)?,
        });
    }

    let wire_unit_count = cursor.read_varint("Unexpected end of UTF-8 unit count")?;
    let byte_length = cursor.read_varint("Unexpected end of UTF-8 byte length")?;
    // Follow wire units when scanning the preview. Keep the declared byte
    // length visible even if it disagrees with the consumed bytes.
    let start = byte_length.next_offset;
    let units = safe_length(wire_unit_count.raw_value)?;
    let end = if units <= STRING_PREVIEW_CHARS + 1 {
        super::walker::skip_utf8_units(bytes, start, units, bytes.len())?
    } else {
        // A local hover must not scan a large payload. Only the leading
        // characters are decoded below. Report its declared full span.
        cursor.read_range(safe_length(byte_length.raw_value)?)?.end
    };
    Ok(ParsedStringPayload {
        length: Some(wire_unit_count.raw_value),
        byte_length: byte_length.raw_value,
        range: start..end,
    })
}

pub(crate) fn read_string_preview(
    bytes: &impl ByteRead,
    range: Range<usize>,
    wide: bool,
) -> Option<String> {
    // Allow one extra character to preserve the ellipsis. This prefix also
    // covers the first 96 characters when UTF-8 is malformed or multibyte.
    let budget = (STRING_PREVIEW_CHARS + 1) * if wide { 4 } else { 1 };
    let end = range.end.min(range.start.saturating_add(budget));
    let mut data = bytes.range_to_vec(range.start, end)?;
    let text = if wide {
        // A valid surrogate pair occupies six bytes. Read a bounded
        // extension only when the initial preview may contain a pair.
        if end < range.end && data.contains(&0xed) {
            let extended = range
                .end
                .min(range.start.saturating_add(6 * (STRING_PREVIEW_CHARS + 1)));
            data.extend(bytes.range_to_vec(end, extended)?);
        }
        decode_utf8(&data)
    } else {
        decode_latin1(&data)
    };
    Some(trim_preview(&text))
}

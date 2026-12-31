use serde_rton::{RtonTag, tags::FILE_FOOTER};

use super::{
    primitives::is_footer_at,
    walker::{MAX_NESTING, Walker},
};
use crate::{ByteRead, ValuePathSegment, parse_value_path_segments};

pub(crate) fn framed_rton_start(bytes: &impl ByteRead) -> Option<usize> {
    Walker::framed(bytes).ok().map(|(_, start)| start)
}

/// Locate the actual footer, even for payloads containing embedded DONE.
pub(crate) fn framed_rton_end(bytes: &impl ByteRead) -> Option<usize> {
    let (mut walker, first_entry) = Walker::framed(bytes).ok()?;
    let footer = walker.object(first_entry, 0, None).ok()?;
    is_footer_at(bytes, footer).then(|| footer + FILE_FOOTER.len())
}

/// Locate a path in a complete RTON frame. Raw Hex previews use the
/// bounded string index and do not infer object structure from the first byte.
pub fn locate_rton_value_offset(bytes: &impl ByteRead, path: &str) -> Option<usize> {
    let segments = parse_value_path_segments(path)?;
    if segments.len() > MAX_NESTING {
        return None;
    }
    let (mut walker, first) = Walker::framed(bytes).ok()?;
    let mut offset = 8;
    for (depth, segment) in segments.into_iter().enumerate() {
        let tag = bytes.byte_at(offset)?;
        offset = match segment {
            ValuePathSegment::Object(index) if depth == 0 || matches!(tag, 0x85 | 0xb8) => {
                let entry = if depth == 0 { first } else { offset + 1 };
                walker.object(entry, depth, Some(index)).ok()?
            }
            ValuePathSegment::Array(index) if matches!(tag, 0x86 | 0xb9) => walker
                .array(offset + 1, depth, tag == 0xb9, Some(index))
                .ok()?,
            _ => return None,
        };
        let byte = bytes.byte_at(offset)?;
        if byte >= 0xfd || RtonTag::try_from(byte).is_err() {
            return None;
        }
    }
    Some(offset)
}

use serde_rton::{Value, decrypt_data, encrypt_data, from_reader, to_bytes, to_indexed_bytes};
use std::io::{Read, Seek, SeekFrom};

use crate::{BinaryEncoding, CoreError, DecodedDocument, EncodeOptions, Result};

pub const ENCRYPTED_RTON_PREFIX: &[u8] = &[0x10, 0x00];
pub(crate) const RTON_CBC_BLOCK_LEN: usize = 24;
const RTON_DONE_MARKER: &[u8] = b"DONE";

pub fn decode_rton_bytes(bytes: &[u8]) -> Result<DecodedDocument> {
    decode_rton_reader(std::io::Cursor::new(bytes))
}

pub fn decrypt_rton_bytes_if_needed(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    if bytes.starts_with(ENCRYPTED_RTON_PREFIX) {
        let mut plain = decrypt_data(bytes).map_err(|error| CoreError::Rton(error.to_string()))?;
        truncate_decrypted_rton_padding(&mut plain)?;
        Ok(Some(plain))
    } else {
        Ok(None)
    }
}

/// Returns the original plaintext RTON frame for Hex editing, without
/// canonicalizing or re-encoding it. Unrecognized or opaque sources should
/// keep displaying the original bytes.
pub fn open_encrypted_rton_hex(bytes: &[u8]) -> Option<Vec<u8>> {
    let payload = bytes.strip_prefix(ENCRYPTED_RTON_PREFIX)?;
    // The existing wrapper uses Rijndael-192 CBC (24-byte blocks).
    if payload.is_empty() || !payload.len().is_multiple_of(RTON_CBC_BLOCK_LEN) {
        return None;
    }
    let mut plaintext = decrypt_data(bytes).ok()?;
    let end = crate::rton_inspector::framed_rton_end(&plaintext).or_else(|| {
        // A user can intentionally save malformed interior bytes in Hex mode
        // and reopen them for repair. Only fall back when a recognizable
        // header and terminal object/footer survive, with at most one
        // normal block of zero padding. This is not a parse/index success.
        let first_entry = crate::rton_inspector::framed_rton_start(&plaintext)?;
        let end = plaintext.iter().rposition(|&byte| byte != 0)? + 1;
        let padded = end.div_ceil(RTON_CBC_BLOCK_LEN) * RTON_CBC_BLOCK_LEN;
        (padded == payload.len() && plaintext.get(first_entry..end)?.ends_with(b"\xffDONE"))
            .then_some(end)
    })?;
    plaintext.truncate(end);
    Some(plaintext)
}

/// Wraps the exact edited Hex bytes, including edits that no longer parse.
pub fn wrap_rton_hex(bytes: &[u8]) -> Result<Vec<u8>> {
    encrypt_data(bytes).map_err(|error| CoreError::Rton(error.to_string()))
}

fn truncate_decrypted_rton_padding(bytes: &mut Vec<u8>) -> Result<()> {
    if let Some(index) = bytes
        .windows(RTON_DONE_MARKER.len())
        .rposition(|window| window == RTON_DONE_MARKER)
    {
        bytes.truncate(index + RTON_DONE_MARKER.len());
        return Ok(());
    }

    let logical_len = {
        let mut cursor = std::io::Cursor::new(&bytes);
        from_reader::<_, Value>(&mut cursor).map_err(|error| CoreError::Rton(error.to_string()))?;
        usize::try_from(cursor.position())
            .map_err(|_| CoreError::Rton("RTON input is too large".into()))?
    };
    bytes.truncate(logical_len);
    Ok(())
}

pub fn decode_rton_reader<R>(mut reader: R) -> Result<DecodedDocument>
where
    R: Read + Seek,
{
    let io_error = |e: std::io::Error| CoreError::Rton(e.to_string());
    let start = reader.stream_position().map_err(io_error)?;
    let end = reader.seek(SeekFrom::End(0)).map_err(io_error)?;
    let byte_len = end
        .checked_sub(start)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| CoreError::Rton("Invalid RTON input size".into()))?;
    reader.seek(SeekFrom::Start(start)).map_err(io_error)?;
    let mut header = [0; 8];
    let size = byte_len.min(header.len());
    reader.read_exact(&mut header[..size]).map_err(io_error)?;
    reader.seek(SeekFrom::Start(start)).map_err(io_error)?;

    let (value, encrypted_source, encoding_source) = if header[..size]
        .starts_with(ENCRYPTED_RTON_PREFIX)
    {
        let mut bytes = Vec::with_capacity(byte_len);
        reader
            .read_to_end(&mut bytes)
            .map_err(|error| CoreError::Rton(error.to_string()))?;
        let plain = decrypt_data(&bytes).map_err(|error| CoreError::Rton(error.to_string()))?;
        let encoding_source = detect_rton_binary_encoding(&plain);
        (
            from_reader::<_, Value>(std::io::Cursor::new(plain))
                .map_err(|error| CoreError::Rton(error.to_string()))?,
            true,
            encoding_source,
        )
    } else {
        let encoding_source = detect_rton_binary_encoding(&header[..size]);
        (
            from_reader::<_, Value>(reader).map_err(|error| CoreError::Rton(error.to_string()))?,
            false,
            encoding_source,
        )
    };

    Ok(DecodedDocument::new_with_source_encoding(
        value,
        encrypted_source,
        encoding_source,
        Some(byte_len),
    ))
}

pub fn detect_rton_binary_encoding(bytes: &[u8]) -> BinaryEncoding {
    match serde_rton::FileVersion::from_header(bytes) {
        Ok(serde_rton::FileVersion::Indexed) => BinaryEncoding::Indexed,
        _ => BinaryEncoding::Standard,
    }
}

pub(super) fn source_frame(bytes: &[u8]) -> Result<serde_rton::Frame> {
    let plain = decrypt_rton_bytes_if_needed(bytes)?;
    serde_rton::Frame::from_bytes(plain.as_deref().unwrap_or(bytes))
        .map_err(|error| CoreError::Rton(error.to_string()))
}

/// Only an unedited Indexed conversion carries spare array slots. Edited
/// documents retain string table provenance while rebuilding array counts.
pub(super) fn encode_frame(
    frame: &serde_rton::Frame,
    edited: Option<&Value>,
    options: EncodeOptions,
) -> Result<Vec<u8>> {
    if let Some(value) = edited {
        require_object(value)?;
    }
    let output = match (options.encoding, edited) {
        (BinaryEncoding::Indexed, None) => frame.to_indexed(),
        (encoding, value) => frame.encode_edited(
            value.unwrap_or(frame.value()),
            match encoding {
                BinaryEncoding::Standard => serde_rton::FileVersion::Standard,
                BinaryEncoding::Indexed => serde_rton::FileVersion::Indexed,
            },
        ),
    };
    finish_encoding(output, options)
}

fn require_object(value: &Value) -> Result<()> {
    if matches!(value, Value::Object(_)) {
        Ok(())
    } else {
        Err(CoreError::Rton(
            "RTON requires an object at the root".into(),
        ))
    }
}

pub fn encode_rton_bytes(value: &Value, options: EncodeOptions) -> Result<Vec<u8>> {
    require_object(value)?;
    let output = match options.encoding {
        BinaryEncoding::Standard => to_bytes(value),
        BinaryEncoding::Indexed => to_indexed_bytes(value),
    };
    finish_encoding(output, options)
}

fn finish_encoding(output: serde_rton::Result<Vec<u8>>, options: EncodeOptions) -> Result<Vec<u8>> {
    let bytes = output.map_err(|error| CoreError::Rton(error.to_string()))?;
    if options.encrypted {
        wrap_rton_hex(&bytes)
    } else {
        Ok(bytes)
    }
}

pub fn decode_hex_rton(text: &str) -> Result<DecodedDocument> {
    let bytes = hex_to_bytes(text)?;
    decode_rton_bytes(&bytes)
}

pub fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(3));
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            if index.is_multiple_of(16) {
                out.push('\n');
            } else {
                out.push(' ');
            }
        }
        out.push_str(&format!("{byte:02X}"));
    }
    out
}

pub fn hex_to_bytes(text: &str) -> Result<Vec<u8>> {
    let filtered: String = text.chars().filter(|ch| ch.is_ascii_hexdigit()).collect();
    Ok(hex::decode(filtered)?)
}

pub fn format_bytes(bytes: usize) -> String {
    const UNITS: &[&str] = &["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

//! Classify the source once and keep the parsed RIFF table for conversion.
use super::{Operation, Result, WorkerError, codec_error, extension};
use std::io::Cursor;
use wwise_wem::{AacContainer, WemCodec, WemReader, is_ogg_opus};

pub(super) type Reader<'a> = WemReader<Cursor<&'a [u8]>>;

pub(super) enum Input<'a> {
    Wem(Box<Reader<'a>>),
    Wav,
    Ogg,
    Opus,
    Aac,
}

pub(super) fn detect<'a>(name: &str, data: &'a [u8]) -> Result<Input<'a>> {
    let ext = extension(name).unwrap_or_default().to_ascii_lowercase();
    let read = || WemReader::new(Cursor::new(data)).map_err(codec_error(Operation::Read, "WEM"));
    if ext == "wem" {
        return Ok(Input::Wem(Box::new(read()?)));
    }
    if data.starts_with(b"OggS") || matches!(ext.as_str(), "ogg" | "oga" | "opus") {
        return Ok(if is_ogg_opus(data) {
            Input::Opus
        } else {
            Input::Ogg
        });
    }
    if (data.starts_with(b"RIFF") || data.starts_with(b"RIFX")) && data.get(8..12) == Some(b"WAVE")
    {
        let reader = read()?;
        let meta = reader.metadata();
        // Ordinary WAV also uses tag 2 for Microsoft ADPCM.
        let wwise = match meta.codec {
            WemCodec::Vorbis | WemCodec::PtAdpcm | WemCodec::Aac => true,
            WemCodec::ImaAdpcm => meta.channels.checked_mul(36) == Some(meta.block_align),
            codec => codec.is_opus(),
        };
        return Ok(if wwise {
            Input::Wem(Box::new(reader))
        } else {
            Input::Wav
        });
    }
    if ext == "wav" {
        return Ok(Input::Wav);
    }
    if matches!(ext.as_str(), "aac" | "m4a" | "mp4") || AacContainer::detect(data).is_some() {
        return Ok(Input::Aac);
    }
    Err(WorkerError::UnknownFormat)
}

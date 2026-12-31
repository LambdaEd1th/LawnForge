//! Preview and export paths for a parsed Wwise stream.
use super::{
    AudioInfo, AudioWarning, Availability, ConvertedAudio, ExportTarget, Operation, PreparedAudio,
    Result, SourceFormat, WorkerError, aac_mime, codec_error, input::Reader,
};
use std::io::Cursor;
use wwise_wem::{
    AacContainer, CodebookLibrary, OpusWemDecoder, VorbisOptions, VorbisWemDecoder, WemCodec,
    WemDecodeOptions, WemResult,
};

fn describe(codec: WemCodec) -> Result<(&'static str, ExportTarget)> {
    use ExportTarget::*;
    Ok(match codec {
        WemCodec::Pcm | WemCodec::ExtensiblePcm => ("PCM", Wav),
        WemCodec::FloatPcm => ("IEEE Float PCM", Wav),
        WemCodec::Vorbis => ("Wwise Vorbis", Ogg),
        WemCodec::ImaAdpcm => ("Wwise IMA ADPCM", Wav),
        WemCodec::PtAdpcm => ("Wwise PTADPCM", Wav),
        WemCodec::Opus => ("Wwise Opus", Opus),
        WemCodec::OpusNx => ("Switch Opus", Opus),
        WemCodec::OpusOgg => ("Ogg Opus", Opus),
        WemCodec::Aac => ("AAC", Aac),
        other => return Err(WorkerError::UnsupportedCodec(other.format_tag())),
    })
}

pub(super) fn prepare(mut reader: Reader<'_>, data: &[u8]) -> Result<PreparedAudio> {
    let meta = reader.metadata();
    let (codec, preferred) = describe(meta.codec)?;
    let adts = meta.codec == WemCodec::Aac
        && AacContainer::detect(&data[meta.data_offset as usize..][..meta.data_size as usize])
            == Some(AacContainer::Adts);
    let mut info = AudioInfo {
        format: SourceFormat::Wem,
        codec: codec.into(),
        preferred,
        pcm_bits: None,
        channels: Some(meta.channels),
        sample_rate: Some(meta.playback_rate()),
        byte_size: meta.file_size,
        availability: Availability::Full,
        adts,
    };
    let warning = meta.is_prefetch().then_some(AudioWarning::Prefetch);
    match wav(&reader) {
        Ok(playback) => Ok(PreparedAudio {
            info,
            playback,
            playback_mime: "audio/wav".into(),
            warning,
        }),
        Err(error) if meta.codec == WemCodec::Aac => {
            info.availability = Availability::ExtractOnly;
            let playback = aac(&mut reader)?;
            Ok(PreparedAudio {
                info,
                playback,
                playback_mime: aac_mime(adts).into(),
                warning: warning
                    .or_else(|| Some(AudioWarning::DirectAacPlayback(error.to_string()))),
            })
        }
        Err(e) => Err(e),
    }
}

pub(super) fn convert(
    mut reader: Reader<'_>,
    stem: &str,
    target: ExportTarget,
) -> Result<ConvertedAudio> {
    let (_, preferred) = describe(reader.metadata().codec)?;
    let target = if target == ExportTarget::Automatic {
        preferred
    } else {
        target
    };
    let (ext, mime, data) = match target {
        ExportTarget::Wav => ("wav", "audio/wav", wav(&reader)?),
        ExportTarget::Opus if target == preferred => {
            let mut data = Vec::new();
            OpusWemDecoder::from_reader(reader)
                .and_then(|d| d.decode_to_ogg(&mut data))
                .map_err(codec_error(Operation::Extract, "Opus"))?;
            ("opus", "audio/ogg", data)
        }
        ExportTarget::Ogg if target == preferred => {
            let data = with_codebooks(|books| {
                let mut data = Vec::new();
                VorbisWemDecoder::from_reader(
                    reader.clone(),
                    VorbisOptions::new().with_codebooks(books),
                )?
                .decode_to_ogg(&mut data)?;
                Ok(data)
            })
            .map_err(codec_error(Operation::Decode, "Vorbis WEM"))?;
            ("ogg", "audio/ogg", data)
        }
        ExportTarget::Ogg => return Err(WorkerError::VorbisOnly),
        ExportTarget::Aac if target == preferred => {
            let data = aac(&mut reader)?;
            let adts = AacContainer::detect(&data) == Some(AacContainer::Adts);
            (if adts { "aac" } else { "m4a" }, aac_mime(adts), data)
        }
        _ => return Err(WorkerError::IncompatibleTarget),
    };
    Ok(ConvertedAudio {
        name: format!("{stem}.{ext}"),
        mime: mime.into(),
        data,
    })
}

fn aac(reader: &mut Reader<'_>) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(reader.metadata().data_size as usize);
    reader
        .extract_aac(&mut out)
        .map_err(codec_error(Operation::Extract, "AAC"))?;
    Ok(out)
}

/// Try PvZ2 first, preserving its diagnostic if neither library matches.
fn with_codebooks<T>(run: impl Fn(CodebookLibrary) -> WemResult<T>) -> WemResult<T> {
    run(CodebookLibrary::aotuv_603())
        .or_else(|first| run(CodebookLibrary::standard()).map_err(|_| first))
}

fn wav(reader: &Reader<'_>) -> Result<Vec<u8>> {
    // Cloning a cursor over a borrowed slice copies its position, not the payload.
    let decode = |options| {
        let mut output = Vec::new();
        reader
            .clone()
            .decode_to_wav(Cursor::new(&mut output), &options)?;
        Ok(output)
    };
    if reader.metadata().codec == WemCodec::Vorbis {
        with_codebooks(|books| decode(WemDecodeOptions::new().with_vorbis_codebooks(books)))
    } else {
        decode(WemDecodeOptions::new().without_vorbis_codebooks())
    }
    .map_err(codec_error(Operation::Decode, "WEM"))
}

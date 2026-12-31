//! Synchronous conversion shared by native jobs and the Web Worker.
mod input;
#[cfg(test)]
mod tests;
mod wem;

use input::{Input, detect};
use ogg::PacketReader;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, io::Cursor};
use thiserror::Error;
pub use wwise_wem::is_ogg_opus;
use wwise_wem::{
    AacContainer, AacWemEncoder, AdpcmFormat, AdpcmWemEncoder, OpusWemDecoder, PcmWemEncoder,
    VorbisWemEncoder, encode_ogg_opus_to_wem, encode_wav_to_opus_wem, probe_aac_metadata,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFormat {
    Wem,
    Wav,
    Ogg,
    Opus,
    Aac,
    Mp4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportTarget {
    Automatic,
    Wav,
    Ogg,
    Opus,
    Aac,
    PcmWem,
    PtAdpcmWem,
    ImaAdpcmWem,
    OpusWem,
    VorbisWem,
    AacWem,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Availability {
    Full,
    PreviewOnly,
    ExtractOnly,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioInfo {
    pub availability: Availability,
    pub adts: bool,
    pub format: SourceFormat,
    pub codec: String,
    pub preferred: ExportTarget,
    pub pcm_bits: Option<u16>,
    pub channels: Option<u16>,
    pub sample_rate: Option<u32>,
    pub byte_size: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrepareRequest {
    pub name: String,
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PreparedAudio {
    pub info: AudioInfo,
    #[serde(with = "serde_bytes")]
    pub playback: Vec<u8>,
    pub playback_mime: String,
    pub warning: Option<AudioWarning>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConvertRequest {
    pub name: String,
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
    pub target: ExportTarget,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConvertedAudio {
    pub name: String,
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
    pub mime: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum AudioWarning {
    Prefetch,
    PreviewOnly,
    AacMetadataUnavailable,
    DirectAacPlayback(String),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Operation {
    Read,
    Decode,
    Extract,
    Encode,
    Initialize,
}

#[derive(Debug, Error, Serialize, Deserialize)]
pub enum WorkerError {
    #[error("unrecognized audio format")]
    UnknownFormat,
    #[error("incompatible export target")]
    IncompatibleTarget,
    #[error("Ogg export requires a Vorbis WEM")]
    VorbisOnly,
    #[error("expected Ogg Vorbis or Ogg Opus")]
    UnsupportedOgg,
    #[error("Ogg contains no audio packets")]
    EmptyOgg,
    #[error("unsupported WEM codec 0x{0:04X}")]
    UnsupportedCodec(u16),
    #[error("{format} {operation:?} failed: {detail}")]
    Codec {
        operation: Operation,
        format: String,
        detail: String,
    },
}

pub type Result<T> = std::result::Result<T, WorkerError>;

pub fn prepare(request: PrepareRequest) -> Result<PreparedAudio> {
    prepare_source(&request.name, Cow::Owned(request.data))
}

pub(crate) fn prepare_source(name: &str, data: Cow<'_, [u8]>) -> Result<PreparedAudio> {
    match detect(name, &data)? {
        Input::Wem(reader) => wem::prepare(*reader, &data),
        Input::Wav => {
            let info = inspect_wav(&data)?;
            let warning = (info.availability == Availability::PreviewOnly)
                .then_some(AudioWarning::PreviewOnly);
            Ok(PreparedAudio {
                info,
                playback: data.into_owned(),
                playback_mime: "audio/wav".into(),
                warning,
            })
        }
        Input::Ogg => Ok(PreparedAudio {
            info: inspect_ogg(&data)?,
            playback: data.into_owned(),
            playback_mime: "audio/ogg".into(),
            warning: None,
        }),
        Input::Opus => {
            let decoder = OpusWemDecoder::from_ogg(Cursor::new(data.as_ref()))
                .map_err(codec_error(Operation::Read, "Opus"))?;
            let info = AudioInfo {
                format: SourceFormat::Opus,
                codec: "Opus".into(),
                preferred: ExportTarget::OpusWem,
                pcm_bits: None,
                channels: Some(decoder.channels()),
                sample_rate: Some(48_000),
                byte_size: data.len() as u64,
                availability: Availability::Full,
                adts: false,
            };
            let mut playback = Vec::new();
            decoder
                .decode_to_wav(Cursor::new(&mut playback))
                .map_err(codec_error(Operation::Decode, "Opus"))?;
            Ok(PreparedAudio {
                info,
                playback,
                playback_mime: "audio/wav".into(),
                warning: None,
            })
        }
        Input::Aac => {
            let metadata = probe_aac_metadata(Cursor::new(data.as_ref()), extension(name)).ok();
            let adts = match AacContainer::detect(&data) {
                Some(container) => container == AacContainer::Adts,
                None => extension(name).is_some_and(|ext| ext.eq_ignore_ascii_case("aac")),
            };
            Ok(PreparedAudio {
                info: AudioInfo {
                    format: if metadata.is_some() || adts {
                        SourceFormat::Aac
                    } else {
                        SourceFormat::Mp4
                    },
                    codec: if metadata.is_some() || adts {
                        "AAC"
                    } else {
                        "MP4"
                    }
                    .into(),
                    preferred: ExportTarget::AacWem,
                    pcm_bits: None,
                    channels: metadata.map(|m| m.channels),
                    sample_rate: metadata.map(|m| m.sample_rate),
                    byte_size: data.len() as u64,
                    adts,
                    availability: if metadata.is_some() {
                        Availability::Full
                    } else {
                        Availability::PreviewOnly
                    },
                },
                playback: data.into_owned(),
                playback_mime: aac_mime(adts).into(),
                warning: metadata
                    .is_none()
                    .then_some(AudioWarning::AacMetadataUnavailable),
            })
        }
    }
}

pub fn convert(request: ConvertRequest) -> Result<ConvertedAudio> {
    convert_source(&request.name, &request.data, request.target)
}

pub(crate) fn convert_source(
    name: &str,
    data: &[u8],
    target: ExportTarget,
) -> Result<ConvertedAudio> {
    let stem = file_stem(name);
    let source = match detect(name, data)? {
        Input::Wem(reader) => return wem::convert(*reader, &stem, target),
        Input::Wav => SourceFormat::Wav,
        Input::Aac => SourceFormat::Aac,
        Input::Ogg => SourceFormat::Ogg,
        Input::Opus => SourceFormat::Opus,
    };
    let target = match (target, source) {
        (ExportTarget::Automatic, SourceFormat::Wav) => ExportTarget::PcmWem,
        (ExportTarget::Automatic, SourceFormat::Ogg) => ExportTarget::VorbisWem,
        (ExportTarget::Automatic, SourceFormat::Opus) => ExportTarget::OpusWem,
        (ExportTarget::Automatic, SourceFormat::Aac) => ExportTarget::AacWem,
        _ => target,
    };
    let (name, mime, data) = match target {
        ExportTarget::Wav if source == SourceFormat::Opus => {
            let mut output = Vec::new();
            OpusWemDecoder::from_ogg(Cursor::new(data))
                .and_then(|decoder| decoder.decode_to_wav(Cursor::new(&mut output)))
                .map_err(codec_error(Operation::Decode, "Opus"))?;
            (format!("{stem}.wav"), "audio/wav", output)
        }
        ExportTarget::PcmWem if source == SourceFormat::Wav => {
            let mut output = Vec::new();
            PcmWemEncoder::new(Cursor::new(data))
                .map_err(codec_error(Operation::Read, "WAV"))?
                .encode(&mut output)
                .map_err(codec_error(Operation::Encode, "PCM WEM"))?;
            (format!("{stem}.wem"), "application/octet-stream", output)
        }
        ExportTarget::PtAdpcmWem | ExportTarget::ImaAdpcmWem if source == SourceFormat::Wav => {
            let format = if target == ExportTarget::PtAdpcmWem {
                AdpcmFormat::PtAdpcm
            } else {
                AdpcmFormat::Ima
            };
            let mut output = Vec::new();
            AdpcmWemEncoder::with_format(Cursor::new(data), format)
                .map_err(codec_error(Operation::Read, "WAV"))?
                .encode(&mut output)
                .map_err(codec_error(Operation::Encode, "ADPCM WEM"))?;
            (format!("{stem}.wem"), "application/octet-stream", output)
        }
        ExportTarget::OpusWem if matches!(source, SourceFormat::Opus | SourceFormat::Wav) => {
            let mut output = Vec::new();
            let input = Cursor::new(data);
            if source == SourceFormat::Opus {
                encode_ogg_opus_to_wem(input, &mut output)
            } else {
                encode_wav_to_opus_wem(input, Cursor::new(&mut output))
            }
            .map_err(codec_error(Operation::Encode, "Opus WEM"))?;
            (format!("{stem}.wem"), "application/octet-stream", output)
        }
        ExportTarget::VorbisWem if source == SourceFormat::Ogg => {
            let data = VorbisWemEncoder::new(Cursor::new(data))
                .encode_to_vec()
                .map_err(codec_error(Operation::Encode, "Vorbis WEM"))?;
            (format!("{stem}.wem"), "application/octet-stream", data)
        }
        ExportTarget::AacWem if source == SourceFormat::Aac => {
            let metadata = probe_aac_metadata(Cursor::new(data), extension(name))
                .map_err(codec_error(Operation::Read, "AAC"))?;
            let mut output = Vec::new();
            AacWemEncoder::new(Cursor::new(data), metadata)
                .map_err(codec_error(Operation::Initialize, "AAC WEM"))?
                .encode(&mut output)
                .map_err(codec_error(Operation::Encode, "AAC WEM"))?;
            (format!("{stem}.wem"), "application/octet-stream", output)
        }
        _ => {
            return Err(WorkerError::IncompatibleTarget);
        }
    };
    Ok(ConvertedAudio {
        name,
        data,
        mime: mime.to_string(),
    })
}

fn inspect_wav(data: &[u8]) -> Result<AudioInfo> {
    let reader =
        hound::WavReader::new(Cursor::new(data)).map_err(codec_error(Operation::Read, "WAV"))?;
    let spec = reader.spec();
    let integer = spec.sample_format == hound::SampleFormat::Int;
    let kind = if integer { "PCM" } else { "Float PCM" };
    Ok(AudioInfo {
        availability: if integer && matches!(spec.bits_per_sample, 8 | 16 | 24 | 32) {
            Availability::Full
        } else {
            Availability::PreviewOnly
        },
        adts: false,
        format: SourceFormat::Wav,
        codec: format!("{kind} {}-bit", spec.bits_per_sample),
        preferred: ExportTarget::PcmWem,
        pcm_bits: Some(spec.bits_per_sample),
        channels: Some(spec.channels),
        sample_rate: Some(spec.sample_rate),
        byte_size: data.len() as u64,
    })
}

fn inspect_ogg(data: &[u8]) -> Result<AudioInfo> {
    let mut packets = PacketReader::new(Cursor::new(data));
    let packet = packets
        .read_packet()
        .map_err(codec_error(Operation::Read, "Ogg"))?
        .ok_or(WorkerError::EmptyOgg)?;
    if packet.data.len() < 16 || !packet.data.starts_with(b"\x01vorbis") {
        return Err(WorkerError::UnsupportedOgg);
    }
    let channels = u16::from(packet.data[11]);
    let sample_rate = u32::from_le_bytes([
        packet.data[12],
        packet.data[13],
        packet.data[14],
        packet.data[15],
    ]);
    Ok(AudioInfo {
        availability: Availability::Full,
        adts: false,
        format: SourceFormat::Ogg,
        codec: "Vorbis".to_string(),
        preferred: ExportTarget::VorbisWem,
        pcm_bits: None,
        channels: Some(channels),
        sample_rate: Some(sample_rate),
        byte_size: data.len() as u64,
    })
}

fn extension(name: &str) -> Option<&str> {
    name.rsplit_once('.').map(|(_, extension)| extension)
}

/// Exports that are byte-for-byte identical to the decoded preview.
pub fn wav_preview_name(name: &str, info: &AudioInfo, target: ExportTarget) -> Option<String> {
    let wav = target == ExportTarget::Wav
        || (target == ExportTarget::Automatic && info.preferred == ExportTarget::Wav);
    (wav && info.availability == Availability::Full
        && matches!(info.format, SourceFormat::Wem | SourceFormat::Opus))
    .then(|| format!("{}.wav", file_stem(name)))
}

fn file_stem(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(stem, _)| stem)
        .filter(|stem| !stem.is_empty())
        .unwrap_or("audio")
        .to_string()
}

fn aac_mime(adts: bool) -> &'static str {
    if adts { "audio/aac" } else { "audio/mp4" }
}

fn codec_error<E: std::fmt::Display>(
    operation: Operation,
    format: &'static str,
) -> impl FnOnce(E) -> WorkerError + Clone {
    move |error| WorkerError::Codec {
        operation,
        format: format.into(),
        detail: error.to_string(),
    }
}

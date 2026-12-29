//! Shared export choices and metadata labels for both LawnForge frontends.
use wem_audio_worker::{AudioInfo, ExportTarget, SourceFormat};

pub fn available_targets(audio: &AudioInfo) -> &'static [ExportTarget] {
    use ExportTarget::*;
    match audio.format {
        SourceFormat::Wem if codec_is_vorbis(&audio.codec) => &[Automatic, Wav, Ogg],
        SourceFormat::Wem if audio.codec.eq_ignore_ascii_case("AAC") => &[Automatic, Wav, Aac],
        SourceFormat::Wem => &[Automatic, Wav],
        SourceFormat::Wav => &[Automatic, PcmWem, AdpcmWem],
        SourceFormat::Ogg => &[Automatic, VorbisWem],
        SourceFormat::Aac => &[Automatic, AacWem],
    }
}

pub fn target_short(target: ExportTarget, audio: &AudioInfo) -> &'static str {
    match target {
        ExportTarget::Automatic => match audio.format {
            SourceFormat::Wem if codec_is_vorbis(&audio.codec) => "OGG",
            SourceFormat::Wem if audio.codec.eq_ignore_ascii_case("AAC") => "M4A",
            SourceFormat::Wem => "WAV",
            SourceFormat::Wav | SourceFormat::Ogg | SourceFormat::Aac => "WEM",
        },
        ExportTarget::Wav => "WAV",
        ExportTarget::Ogg => "OGG",
        ExportTarget::Aac => "M4A",
        ExportTarget::PcmWem
        | ExportTarget::AdpcmWem
        | ExportTarget::VorbisWem
        | ExportTarget::AacWem => "WEM",
    }
}

pub const fn format_label(format: SourceFormat) -> &'static str {
    match format {
        SourceFormat::Wem => "Wwise WEM",
        SourceFormat::Wav => "WAV Audio",
        SourceFormat::Ogg => "Ogg Vorbis",
        SourceFormat::Aac => "AAC Audio",
    }
}

pub const fn format_short(format: SourceFormat) -> &'static str {
    match format {
        SourceFormat::Wem => "WEM",
        SourceFormat::Wav => "WAV",
        SourceFormat::Ogg => "OGG",
        SourceFormat::Aac => "AAC",
    }
}

pub fn sample_rate_label(sample_rate: u32) -> String {
    if sample_rate.is_multiple_of(1_000) {
        format!("{} kHz", sample_rate / 1_000)
    } else {
        format!("{:.1} kHz", sample_rate as f64 / 1_000.0)
    }
}

fn codec_is_vorbis(codec: &str) -> bool {
    codec.to_ascii_lowercase().contains("vorbis")
}

//! Shared export choices and metadata labels for both LawnForge frontends.
use crate::codec::{AudioInfo, Availability, ExportTarget, SourceFormat};

pub fn available_targets(audio: &AudioInfo) -> &'static [ExportTarget] {
    use ExportTarget::*;
    match audio.availability {
        Availability::PreviewOnly => return &[],
        Availability::ExtractOnly => return &[Automatic, Aac],
        Availability::Full => {}
    }
    match audio.format {
        SourceFormat::Wem => match audio.preferred {
            Ogg => &[Automatic, Wav, Ogg],
            Opus => &[Automatic, Wav, Opus],
            Aac => &[Automatic, Wav, Aac],
            _ => &[Automatic, Wav],
        },
        SourceFormat::Wav
            if audio.pcm_bits == Some(16) && matches!(audio.channels, Some(1..=255)) =>
        {
            if matches!(audio.channels, Some(1 | 2))
                && matches!(audio.sample_rate, Some(1_000..=384_000))
            {
                &[Automatic, PcmWem, PtAdpcmWem, ImaAdpcmWem, OpusWem]
            } else {
                &[Automatic, PcmWem, PtAdpcmWem, ImaAdpcmWem]
            }
        }
        SourceFormat::Wav => &[Automatic, PcmWem],
        SourceFormat::Ogg => &[Automatic, VorbisWem],
        SourceFormat::Opus => &[Automatic, OpusWem, Wav],
        SourceFormat::Aac => &[Automatic, AacWem],
        SourceFormat::Mp4 => &[],
    }
}

pub fn target_short(target: ExportTarget, audio: &AudioInfo) -> &'static str {
    if audio.availability == Availability::PreviewOnly {
        return "—";
    }
    let output = if target == ExportTarget::Automatic {
        audio.preferred
    } else {
        target
    };
    match output {
        ExportTarget::Wav => "WAV",
        ExportTarget::Ogg => "OGG",
        ExportTarget::Opus => "OPUS",
        ExportTarget::Aac if audio.adts => "AAC",
        ExportTarget::Aac => "M4A",
        _ => "WEM",
    }
}

pub const fn format_label(format: SourceFormat) -> &'static str {
    match format {
        SourceFormat::Wem => "Wwise WEM",
        SourceFormat::Wav => "WAV Audio",
        SourceFormat::Ogg => "Ogg Vorbis",
        SourceFormat::Opus => "Ogg Opus",
        SourceFormat::Aac => "AAC Audio",
        SourceFormat::Mp4 => "MP4 Audio",
    }
}

pub const fn format_short(format: SourceFormat) -> &'static str {
    match format {
        SourceFormat::Wem => "WEM",
        SourceFormat::Wav => "WAV",
        SourceFormat::Ogg => "OGG",
        SourceFormat::Opus => "OPUS",
        SourceFormat::Aac => "AAC",
        SourceFormat::Mp4 => "MP4",
    }
}

pub fn sample_rate_label(sample_rate: u32) -> String {
    if sample_rate.is_multiple_of(1_000) {
        format!("{} kHz", sample_rate / 1_000)
    } else {
        format!("{:.1} kHz", sample_rate as f64 / 1_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ExportTarget::*;

    #[test]
    fn only_offers_compatible_encoders_and_uses_the_typed_wem_target() {
        let mut audio = AudioInfo {
            availability: Availability::Full,
            adts: false,
            format: SourceFormat::Wav,
            codec: String::new(),
            preferred: PcmWem,
            pcm_bits: Some(16),
            channels: Some(2),
            sample_rate: Some(44_100),
            byte_size: 0,
        };
        assert_eq!(
            available_targets(&audio),
            [Automatic, PcmWem, PtAdpcmWem, ImaAdpcmWem, OpusWem]
        );
        audio.channels = Some(6);
        assert_eq!(
            available_targets(&audio),
            [Automatic, PcmWem, PtAdpcmWem, ImaAdpcmWem]
        );
        audio.pcm_bits = Some(24);
        assert_eq!(available_targets(&audio), [Automatic, PcmWem]);
        audio.format = SourceFormat::Wem;
        audio.preferred = Opus;
        assert_eq!(available_targets(&audio), [Automatic, Wav, Opus]);
        assert_eq!(target_short(Automatic, &audio), "OPUS");
        audio.format = SourceFormat::Opus;
        audio.preferred = OpusWem;
        assert_eq!(available_targets(&audio), [Automatic, OpusWem, Wav]);
        assert_eq!(target_short(Automatic, &audio), "WEM");
    }
}

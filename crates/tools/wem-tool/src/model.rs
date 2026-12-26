//! Shared export choices and metadata labels for both LawnForge frontends.
use wem_audio_worker::{AudioInfo, ExportTarget, SourceFormat};

#[derive(Clone, Copy)]
pub struct TargetOption {
    pub target: ExportTarget,
    pub label: &'static str,
    pub detail: &'static str,
}

pub fn available_targets(audio: &AudioInfo) -> Vec<TargetOption> {
    match audio.format {
        SourceFormat::Wem => {
            let mut targets = vec![
                TargetOption {
                    target: ExportTarget::Automatic,
                    label: "自动（对应音频格式）",
                    detail: "根据 WEM 内部编码选择最合适的开放格式。",
                },
                TargetOption {
                    target: ExportTarget::Wav,
                    label: "WAV 音频",
                    detail: "解码为兼容性最好的 PCM WAV，适合播放与后期处理。",
                },
            ];
            if codec_is_vorbis(&audio.codec) {
                targets.push(TargetOption {
                    target: ExportTarget::Ogg,
                    label: "Ogg Vorbis",
                    detail: "恢复原始 Vorbis 音频流，不经过有损重编码。",
                });
            }
            if audio.codec.eq_ignore_ascii_case("AAC") {
                targets.push(TargetOption {
                    target: ExportTarget::Aac,
                    label: "M4A / AAC",
                    detail: "提取 WEM 中的 AAC 音频，不经过有损重编码。",
                });
            }
            targets
        }
        SourceFormat::Wav => vec![
            TargetOption {
                target: ExportTarget::Automatic,
                label: "自动（PCM WEM）",
                detail: "保留 PCM 采样并封装为 WEM，质量无损、体积较大。",
            },
            TargetOption {
                target: ExportTarget::PcmWem,
                label: "PCM WEM",
                detail: "保留 PCM 采样并封装为 WEM，质量无损、体积较大。",
            },
            TargetOption {
                target: ExportTarget::AdpcmWem,
                label: "ADPCM WEM",
                detail: "编码为 IMA ADPCM WEM，在质量与体积之间取得平衡。",
            },
        ],
        SourceFormat::Ogg => vec![
            TargetOption {
                target: ExportTarget::Automatic,
                label: "自动（Vorbis WEM）",
                detail: "将 Ogg Vorbis 音频无损重封装为 WEM。",
            },
            TargetOption {
                target: ExportTarget::VorbisWem,
                label: "Vorbis WEM",
                detail: "将 Ogg Vorbis 音频无损重封装为 WEM。",
            },
        ],
        SourceFormat::Aac => vec![
            TargetOption {
                target: ExportTarget::Automatic,
                label: "自动（AAC WEM）",
                detail: "探测 AAC 参数并将音频流封装为 WEM。",
            },
            TargetOption {
                target: ExportTarget::AacWem,
                label: "AAC WEM",
                detail: "探测 AAC 参数并将音频流封装为 WEM。",
            },
        ],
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

pub fn channel_label(channels: u16) -> String {
    match channels {
        1 => "单声道".to_string(),
        2 => "立体声".to_string(),
        channels => format!("{channels} 声道"),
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

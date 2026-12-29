use super::{file, rebuild};
use crate::test_support::change_pitch_wav;
use pak_archive::{EncodeOptions, PakArchive, PakEntry};
use std::{fs, path::PathBuf};

#[test]
fn write_audio_fixtures_when_requested() {
    use bnk_archive::{
        BankChunk, BankHeader, BankVersion, Event, HierarchyBody, HierarchyKind, HierarchyObject,
        MediaIndexEntry, SoundBank,
    };
    use std::io::Cursor;
    use wem_tool::processing::{ConvertRequest, ExportTarget};

    let Some(dir) = std::env::var_os("NSH_AUDIO_FIXTURE_DIR").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let mut wav = Vec::new();
    let mut writer = hound::WavWriter::new(
        Cursor::new(&mut wav),
        hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for frame in 0..16_000 {
        writer
            .write_sample(if frame % 40 < 20 {
                1_800_i16
            } else {
                -1_800_i16
            })
            .unwrap();
    }
    writer.finalize().unwrap();
    fs::write(dir.join("fixture.wav"), &wav).unwrap();
    let wire = pollster::block_on(wem_tool::processing::convert_audio(ConvertRequest {
        name: "fixture.wav".into(),
        data: wav,
        target: ExportTarget::PcmWem,
    }))
    .unwrap()
    .data;
    let bank = SoundBank {
        header: BankHeader {
            version: BankVersion::V140,
            id: 7,
            language: 2,
            header_expand: vec![11, 10, 3, 0],
        },
        chunks: vec![
            BankChunk::MediaIndex(vec![MediaIndexEntry {
                id: 99,
                offset: 0,
                size: wire.len() as u32,
            }]),
            BankChunk::MediaData(wire.clone()),
            BankChunk::Hierarchy(vec![HierarchyObject {
                kind: HierarchyKind::Event,
                type_code: 4,
                id: 42,
                body: HierarchyBody::Event(Event { actions: vec![800] }),
            }]),
        ],
    };
    bank.validate_twinning_compatibility().unwrap();
    let bank = bnk_archive::to_bytes(&bank).unwrap();
    fs::write(dir.join("fixture.bnk"), &bank).unwrap();
    let pak = PakArchive::new(
        EncodeOptions::default(),
        vec![PakEntry::new("pak-audio.wem", wire.clone())],
    )
    .unwrap();
    fs::write(dir.join("audio.pak"), pak_archive::to_bytes(&pak).unwrap()).unwrap();
    if let Some(base) = std::env::var_os("NSH_ARCHIVE_RSB_BASE") {
        let nested = rebuild(
            &fs::read(base).unwrap(),
            "Audio_Common",
            vec![
                file("audio/rsb-audio.wem", wire),
                file("audio/rsb-bank.bnk", bank),
            ],
        );
        fs::write(dir.join("audio.rsb"), nested).unwrap();
    }
}

/// Feed real Wwise containers through the browser file picker, decoder and
/// visualizer without requiring any game assets or external codec tools.
#[test]
fn write_wem_waveform_fixtures_when_requested() {
    use wem_tool::processing::{ConvertRequest, ExportTarget};

    let Some(dir) = std::env::var_os("NSH_AUDIO_FIXTURE_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let wav = change_pitch_wav(70_400); // 4.4 s, like the compressed test clips.
    for (stem, target) in [
        ("two-tone-pcm", ExportTarget::PcmWem),
        ("two-tone-adpcm", ExportTarget::AdpcmWem),
    ] {
        let encoded = pollster::block_on(wem_tool::processing::convert_audio(ConvertRequest {
            name: format!("{stem}.wav"),
            data: wav.clone(),
            target,
        }))
        .unwrap();
        std::fs::write(dir.join(encoded.name), encoded.data).unwrap();
    }
}

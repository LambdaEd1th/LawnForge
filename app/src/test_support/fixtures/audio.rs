use super::{file, rebuild};
use crate::test_support::change_pitch_wav;
use pak_archive::{EncodeOptions, PakArchive, PakEntry};
use std::{fs, path::PathBuf};
use wem_tool::processing::{ConvertRequest, ConvertedAudio, ExportTarget};

fn convert(name: &str, data: Vec<u8>, target: ExportTarget) -> ConvertedAudio {
    pollster::block_on(wem_tool::processing::convert_audio(ConvertRequest {
        name: name.into(),
        data,
        target,
    }))
    .unwrap()
}

pub(super) fn pcm_wem(wav: Vec<u8>) -> Vec<u8> {
    convert("fixture.wav", wav, ExportTarget::PcmWem).data
}

pub(super) fn bank_with_wem(wire: &[u8]) -> Vec<u8> {
    use wwise_bnk::{
        BankChunk, BankHeader, BankVersion, Event, HierarchyBody, HierarchyKind, HierarchyObject,
        MediaIndexEntry, SoundBank,
    };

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
            BankChunk::MediaData(wire.to_vec()),
            BankChunk::Hierarchy(vec![HierarchyObject {
                kind: HierarchyKind::Event,
                type_code: 4,
                id: 42,
                body: HierarchyBody::Event(Event { actions: vec![800] }),
            }]),
        ],
    };
    bank.validate_twinning_compatibility().unwrap();
    wwise_bnk::to_bytes(&bank).unwrap()
}

// Sound objects and their prefetched audio deliberately live in separate banks.
// A third packet contains the two original external streams.
fn linked_banks(base: &[u8], dir: &std::path::Path, wire: Vec<u8>) {
    use wwise_bnk::{
        AudioSourceSetting, AudioSourceType, BankChunk, BankHeader, BankVersion, HierarchyBody,
        HierarchyFields, HierarchyKind, HierarchyObject, SoundBank, SoundHierarchyObject,
    };
    const PREFIX: usize = 512;
    let media = bank_with_wem(&wire[..PREFIX]);
    let sound = |id, resource, source_type, size| HierarchyObject {
        kind: HierarchyKind::Sound,
        type_code: 2,
        id,
        body: HierarchyBody::Sound(SoundHierarchyObject {
            source: AudioSourceSetting {
                plugin: 0x0001_0001,
                source_type,
                resource,
                source: None,
                resource_offset: None,
                resource_size: Some(size),
                flags: 0,
                plugin_reserved: None,
            },
            // Empty effect, property, positioning and RTPC fields in Wwise 140.
            settings: HierarchyFields::from_opaque_bytes(vec![0; 32]),
        }),
    };
    let objects = wwise_bnk::to_bytes(&SoundBank {
        header: BankHeader {
            version: BankVersion::V140,
            id: 8,
            language: 2,
            header_expand: vec![],
        },
        chunks: vec![BankChunk::Hierarchy(vec![
            sound(721, 99, AudioSourceType::Prefetched, PREFIX as u32),
            sound(722, 501, AudioSourceType::Streamed, 0),
        ])],
    })
    .unwrap();
    let links = bnk_tool::processing::read_links(&objects).unwrap();
    assert_eq!(links.sources.len(), 2);
    fs::write(dir.join("media.bnk"), &media).unwrap();
    fs::write(dir.join("sources.bnk"), &objects).unwrap();
    fs::write(dir.join("99.wem"), &wire).unwrap();
    let banks = rebuild(
        base,
        "Banks_Common",
        vec![file("media.bnk", media), file("sources.bnk", objects)],
    );
    let archive = rebuild(
        &banks,
        "Streams_Common",
        vec![
            file("STREAMINGWAVES/99.WEM", wire.clone()),
            file("STREAMINGWAVES/501.WEM", wire),
        ],
    );
    fs::write(dir.join("linked.rsb"), archive).unwrap();
}

#[test]
fn write_audio_fixtures_when_requested() {
    use std::io::Cursor;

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
    let pcm = pcm_wem(wav.clone());
    fs::write(dir.join("fixture.bnk"), bank_with_wem(&pcm)).unwrap();
    let pt = convert("fixture.wav", wav.clone(), ExportTarget::PtAdpcmWem);
    let ima = convert("fixture.wav", wav.clone(), ExportTarget::ImaAdpcmWem);
    let opus = convert("fixture.wav", wav, ExportTarget::OpusWem);
    let bank = bank_with_wem(&opus.data);
    let ogg = convert(&opus.name, opus.data, ExportTarget::Opus);
    let pak = PakArchive::new(
        EncodeOptions::default(),
        vec![
            PakEntry::new("pak-audio.wem", pt.data),
            PakEntry::new("preview.opus", ogg.data),
        ],
    )
    .unwrap();
    fs::write(dir.join("audio.pak"), pak_archive::to_bytes(&pak).unwrap()).unwrap();
    if let Some(base) = std::env::var_os("NSH_ARCHIVE_RSB_BASE") {
        let base = fs::read(base).unwrap();
        linked_banks(&base, &dir, pcm);
        let nested = rebuild(
            &base,
            "Audio_Common",
            vec![
                file("audio/rsb-audio.wem", ima.data),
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
    let Some(dir) = std::env::var_os("NSH_AUDIO_FIXTURE_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let wav = change_pitch_wav(70_400); // 4.4 s, like the compressed test clips.
    for (stem, target) in [
        ("two-tone-pcm", ExportTarget::PcmWem),
        ("two-tone-ptadpcm", ExportTarget::PtAdpcmWem),
        ("two-tone-ima", ExportTarget::ImaAdpcmWem),
        ("two-tone-opus", ExportTarget::OpusWem),
    ] {
        let encoded = convert(&format!("{stem}.wav"), wav.clone(), target);
        std::fs::write(dir.join(encoded.name), encoded.data).unwrap();
    }
}

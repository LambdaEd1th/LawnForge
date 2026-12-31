use super::*;

fn source_wav() -> Vec<u8> {
    let mut output = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(
            &mut output,
            hound::WavSpec {
                channels: 1,
                sample_rate: 22_050,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for sample in 0_i16..128 {
            writer.write_sample(sample.saturating_mul(64)).unwrap();
        }
        writer.finalize().unwrap();
    }
    output.into_inner()
}

#[test]
fn wav_pcm_wem_wav_flow_is_playable() {
    let source = source_wav();
    let wem = convert(ConvertRequest {
        name: "sample.wav".to_string(),
        data: source,
        target: ExportTarget::PcmWem,
    })
    .unwrap();
    assert_eq!(wem.name, "sample.wem");
    let prepared = prepare(PrepareRequest {
        name: wem.name,
        data: wem.data,
    })
    .unwrap();
    assert_eq!(prepared.info.format, SourceFormat::Wem);
    assert_eq!(prepared.info.sample_rate, Some(22_050));
    assert!(prepared.playback.starts_with(b"RIFF"));
}

#[test]
fn adpcm_targets_are_identified_and_played_separately() {
    for (target, tag, codec) in [
        (ExportTarget::PtAdpcmWem, 0x8311u16, "Wwise PTADPCM"),
        (ExportTarget::ImaAdpcmWem, 0x0002, "Wwise IMA ADPCM"),
    ] {
        let wem = convert(ConvertRequest {
            name: "sample.wav".into(),
            data: source_wav(),
            target,
        })
        .unwrap();
        assert_eq!(wem.data[20..22], tag.to_le_bytes());
        assert!(matches!(detect("entry", &wem.data).unwrap(), Input::Wem(_)));
        let prepared = prepare(PrepareRequest {
            name: wem.name,
            data: wem.data,
        })
        .unwrap();
        assert_eq!(prepared.info.codec, codec);
        assert_eq!(prepared.info.preferred, ExportTarget::Wav);
        let wav = hound::WavReader::new(prepared.playback.as_slice()).unwrap();
        assert_eq!(wav.duration(), 128);
    }
}

#[test]
fn opus_wem_plays_and_exports_without_reencoding_ogg_packets() {
    let wem = convert(ConvertRequest {
        name: "sample.wav".into(),
        data: source_wav(),
        target: ExportTarget::OpusWem,
    })
    .unwrap();
    let raw = prepare(PrepareRequest {
        name: wem.name.clone(),
        data: wem.data.clone(),
    })
    .unwrap();
    assert_eq!(raw.info.preferred, ExportTarget::Opus);
    assert_eq!(raw.info.sample_rate, Some(48_000));
    let opus = convert(ConvertRequest {
        name: wem.name,
        data: wem.data,
        target: ExportTarget::Automatic,
    })
    .unwrap();
    assert_eq!(opus.name, "sample.opus");
    assert!(is_ogg_opus(&opus.data));
    assert!(!is_ogg_opus(&opus.data[..30]));
    for name in ["sample.opus", "sample.OGG", "sample.oga", "entry"] {
        let prepared = prepare(PrepareRequest {
            name: name.into(),
            data: opus.data.clone(),
        })
        .unwrap();
        assert_eq!(prepared.info.format, SourceFormat::Opus);
        assert_eq!(prepared.info.preferred, ExportTarget::OpusWem);
        assert_eq!(prepared.playback, raw.playback);
    }
    let wrapped = convert(ConvertRequest {
        name: opus.name,
        data: opus.data.clone(),
        target: ExportTarget::Automatic,
    })
    .unwrap();
    assert_eq!(wrapped.data[20..22], 0x3040u16.to_le_bytes());
    let restored = convert(ConvertRequest {
        name: wrapped.name,
        data: wrapped.data,
        target: ExportTarget::Opus,
    })
    .unwrap();
    assert_eq!(restored.data, opus.data);
}

#[test]
fn rejects_incompatible_output_target() {
    let error = convert(ConvertRequest {
        name: "sample.wav".to_string(),
        data: source_wav(),
        target: ExportTarget::VorbisWem,
    })
    .unwrap_err();
    assert!(matches!(error, WorkerError::IncompatibleTarget));
}

#[test]
fn float_wav_previews_without_offering_integer_encoders() {
    let mut data = Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(
        &mut data,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    writer.write_sample(0.25_f32).unwrap();
    writer.finalize().unwrap();
    let raw = data.into_inner();
    let preview = prepare_source("float.wav", Cow::Borrowed(&raw)).unwrap();
    assert_eq!(preview.playback, raw);
    assert!(matches!(preview.warning, Some(AudioWarning::PreviewOnly)));
    assert!(crate::model::available_targets(&preview.info).is_empty());
    assert_eq!(
        crate::model::target_short(ExportTarget::Automatic, &preview.info),
        "—"
    );
    assert!(wav_preview_name("float.wav", &preview.info, ExportTarget::Wav).is_none());
    let wem = prepare_source("float.wem", Cow::Borrowed(&raw)).unwrap();
    assert_eq!(wem.info.codec, "IEEE Float PCM");
    assert_eq!(
        hound::WavReader::new(&wem.playback[..])
            .unwrap()
            .samples::<f32>()
            .next()
            .unwrap()
            .unwrap(),
        0.25
    );
}

#[test]
fn prefetch_preview_and_automatic_wav_agree() {
    let mut wem = convert_source("sample.wav", &source_wav(), ExportTarget::PcmWem)
        .unwrap()
        .data;
    wem.truncate(wem.len() - 31);
    let name = "123.prefetch.wem";
    let preview = prepare_source(name, Cow::Borrowed(&wem)).unwrap();
    assert!(matches!(preview.warning, Some(AudioWarning::Prefetch)));
    let wav = convert_source(name, &wem, ExportTarget::Automatic).unwrap();
    assert_eq!(wav.data, preview.playback);
    assert_eq!(wav.name, "123.prefetch.wav");
    assert_eq!(
        wav_preview_name(name, &preview.info, ExportTarget::Automatic),
        Some(wav.name)
    );
    assert!(wav_preview_name(name, &preview.info, ExportTarget::Opus).is_none());
}

#[test]
fn adts_retains_its_container_and_mime_through_wem() {
    // One synthetic 48 kHz stereo silent AAC-LC frame, repeated for probing.
    let bytes = [
        0xff, 0xf1, 0x4c, 0x80, 0x01, 0xbf, 0xfc, 0x21, 0x10, 0x04, 0x60, 0x8c, 0x1c,
    ]
    .repeat(12);
    let src = prepare_source("clip", Cow::Borrowed(&bytes)).unwrap();
    assert_eq!(src.playback_mime, "audio/aac");
    assert_eq!(src.info.availability, Availability::Full);
    let wem = convert_source("clip.aac", &bytes, ExportTarget::Automatic).unwrap();
    let preview = prepare_source(&wem.name, Cow::Borrowed(&wem.data)).unwrap();
    assert_eq!(preview.playback_mime, "audio/wav");
    assert_eq!(
        crate::model::target_short(ExportTarget::Automatic, &preview.info),
        "AAC"
    );
    assert!(wav_preview_name(&wem.name, &preview.info, ExportTarget::Automatic).is_none());
    assert_eq!(
        wav_preview_name(&wem.name, &preview.info, ExportTarget::Wav).as_deref(),
        Some("clip.wav")
    );
    let output = convert_source(&wem.name, &wem.data, ExportTarget::Automatic).unwrap();
    assert_eq!(output.name, "clip.aac");
    assert_eq!(output.mime, "audio/aac");
    assert_eq!(output.data, bytes);
}

#[test]
fn failed_aac_probe_or_decode_does_not_offer_unavailable_targets() {
    let bytes = b"\x00\x00\x00\x18ftypM4A ";
    let preview = prepare_source("test.m4a", Cow::Borrowed(bytes)).unwrap();
    assert_eq!(preview.info.format, SourceFormat::Mp4);
    assert!(crate::model::available_targets(&preview.info).is_empty());
    assert!(convert_source("test.m4a", bytes, ExportTarget::Automatic).is_err());

    let metadata = wwise_wem::AacMetadata {
        channels: 2,
        sample_rate: 48_000,
        average_bytes_per_second: 12800,
    };
    let mut wem = Vec::new();
    AacWemEncoder::new(Cursor::new(bytes), metadata)
        .unwrap()
        .encode(&mut wem)
        .unwrap();
    let preview = prepare_source("test.wem", Cow::Borrowed(&wem)).unwrap();
    assert_eq!(preview.info.availability, Availability::ExtractOnly);
    assert_eq!(
        crate::model::available_targets(&preview.info),
        [ExportTarget::Automatic, ExportTarget::Aac]
    );
    assert!(wav_preview_name("test.wem", &preview.info, ExportTarget::Wav).is_none());
    assert_eq!(
        convert_source("test.wem", &wem, ExportTarget::Automatic)
            .unwrap()
            .data,
        bytes
    );
}

#[test]
#[ignore = "requires WWISE_WEM_VORBIS_SAMPLE"]
fn previews_and_exports_local_wwise_vorbis() {
    let path = std::env::var_os("WWISE_WEM_VORBIS_SAMPLE").expect("set WWISE_WEM_VORBIS_SAMPLE");
    let data = std::fs::read(path).expect("read WWISE_WEM_VORBIS_SAMPLE");
    let preview = prepare_source("clip.wem", Cow::Borrowed(&data)).unwrap();
    assert_eq!(preview.info.preferred, ExportTarget::Ogg);
    assert!(preview.playback.starts_with(b"RIFF"));
    assert_eq!(
        preview.playback,
        convert_source("clip.wem", &data, ExportTarget::Wav)
            .unwrap()
            .data
    );
    let export = convert_source("clip.wem", &data, ExportTarget::Automatic).unwrap();
    assert!(export.data.starts_with(b"OggS"));
}

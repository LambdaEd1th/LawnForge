//! Archive codecs, optional original PAK bytes and DZip sessions.
mod pak;

use std::io::{Cursor, Write};

use dzip_tool::processing::ArchiveWorker as DzipWorker;
use lawnforge_archive::{self as wire, ZipRequest, decode, encode};
use serde_bytes::ByteBuf;

#[derive(Default)]
pub struct ArchiveWorker {
    dzip: DzipWorker,
    pak: pak::Originals,
}

pub fn process(worker: &mut ArchiveWorker, kind: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    if let Some((task @ (wire::OPEN_PAK | wire::SAVE_PAK), id)) = kind.split_once('/') {
        let id = id.parse::<u64>().map_err(|e| e.to_string())?;
        return worker.pak.process(task, Some(id), data);
    }
    match kind {
        wire::OPEN_PAK | wire::SAVE_PAK | wire::CLOSE_PAK => worker.pak.process(kind, None, data),
        wire::INDEX_BNK => wire::encode_positional(&bnk_tool::processing::read_links(data)?),
        wire::OPEN_BNK => encode(&bnk_tool::processing::decode_owned(data)?),
        wire::SAVE_BNK => wwise_bnk::to_bytes(&decode(data)?).map_err(|e| e.to_string()),
        wire::DZIP => worker.dzip.process(data),
        wire::ZIP => write_zip(decode(data)?),
        _ => Err(format!("Unknown archive task: {kind}")),
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn archive_task(kind: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    use std::cell::RefCell;
    thread_local! {
        static SERVICE: RefCell<ArchiveWorker> = RefCell::new(ArchiveWorker::default());
    }
    SERVICE.with(|service| process(&mut service.borrow_mut(), kind, data))
}

fn write_zip(request: ZipRequest<ByteBuf>) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let method = if request.deflate {
        zip::CompressionMethod::Deflated
    } else {
        zip::CompressionMethod::Stored
    };
    let options = zip::write::SimpleFileOptions::default().compression_method(method);
    for (name, bytes) in request.entries {
        if let Some(bytes) = bytes {
            zip.start_file(name, options).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
        } else {
            zip.add_directory(name, options)
                .map_err(|e| e.to_string())?;
        }
    }
    zip.finish()
        .map(Cursor::into_inner)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pak_archive::{EncodeOptions, PakArchive, PakCompression, PakEntry, PakFormat};

    #[test]
    fn pak_worker_preserves_raw_paths_and_timestamps() {
        for format in [
            PakFormat::pc(PakCompression::None),
            PakFormat::pc(PakCompression::Zlib),
            PakFormat::plain(PakCompression::None),
            PakFormat::xbox360(PakCompression::None),
            PakFormat::xbox360_xctd(),
            PakFormat::plain(PakCompression::Zlib),
            PakFormat::xbox360(PakCompression::Zlib),
        ] {
            let archive = PakArchive::new(
                EncodeOptions {
                    format,
                    ..Default::default()
                },
                vec![
                    PakEntry::new(vec![0xff, b'a'], vec![3, 4, 5])
                        .with_popcap_time(116_444_736_000_000_001),
                ],
            )
            .unwrap();
            let input = pak_archive::to_bytes(&archive).unwrap();
            let mut worker = ArchiveWorker::default();
            let model = process(&mut worker, wire::OPEN_PAK, &input).unwrap();
            let received: PakArchive = decode(&model).unwrap();
            assert_eq!(received, pak_archive::from_bytes(&input).unwrap());
            // The UI sends named fields on save, even if the format changed.
            let output = process(&mut worker, wire::SAVE_PAK, &encode(&received).unwrap()).unwrap();
            assert_eq!(input, output);
        }
    }

    #[test]
    fn ps3_pak_edits_keep_raw_and_zlib_methods_across_worker_messages() {
        let archive = PakArchive::new(
            EncodeOptions {
                format: PakFormat::ps3(PakCompression::Zlib),
                ..Default::default()
            },
            vec![
                PakEntry::new(r"sounds\clip", b"raw")
                    .with_ps3_compression(PakCompression::None)
                    .with_popcap_time(116_444_736_000_000_001),
                PakEntry::new(r"images\file.ptx", b"z"),
            ],
        )
        .unwrap();
        let mut worker = ArchiveWorker::default();
        let input = pak_archive::to_bytes(&archive).unwrap();
        let mut received: PakArchive =
            decode(&process(&mut worker, wire::OPEN_PAK, &input).unwrap()).unwrap();
        assert_eq!(received, pak_archive::from_bytes(&input).unwrap());
        received.replace_entry_data(0, b"edited").unwrap();
        received.rename_entry(1, r"images\new.ptx").unwrap();
        let saved = process(&mut worker, wire::SAVE_PAK, &encode(&received).unwrap()).unwrap();
        assert_eq!(pak_archive::from_bytes(&saved).unwrap(), received);
    }

    #[test]
    fn bnk_worker_preserves_both_strict_and_lossless_chunks() {
        use bnk_tool::processing::DecodedBank;

        let mut bytes = b"BKHD\x0c\0\0\0\x8c\0\0\0\x07\0\0\0\0\0\0\0".to_vec();
        let mut worker = ArchiveWorker::default();
        for permissive in [false, true] {
            if permissive {
                // An unrecognized DIDX layout must survive the fallback parser.
                bytes.extend_from_slice(b"DIDX\x01\0\0\0\xff");
            }
            let result = process(&mut worker, wire::OPEN_BNK, &bytes).unwrap();
            let decoded: DecodedBank = decode(&result).unwrap();
            assert_eq!(decoded.permissive, permissive);
            assert_eq!(decoded.strict_error.is_some(), permissive);
            let output =
                process(&mut worker, wire::SAVE_BNK, &encode(&decoded.bank).unwrap()).unwrap();
            assert_eq!(output, bytes);
        }
    }

    #[test]
    fn bnk_index_carries_references_without_returning_the_audio() {
        use wwise_bnk::{AudioSourceType, media::BankLinks};
        let mut bytes = b"BKHD\x0c\0\0\0\x8c\0\0\0\x07\0\0\0\0\0\0\0".to_vec();
        bytes.extend(b"DIDX\x0c\0\0\0\x63\0\0\0\0\0\0\0\0\x02\0\0DATA\0\x02\0\0");
        bytes.extend([0; 512]);
        // Wwise 140 Sound #721, PCM prefetch of media #99 with empty settings.
        bytes.extend(b"HIRC\x3b\0\0\0\x01\0\0\0\x02\x32\0\0\0\xd1\x02\0\0");
        bytes.extend(b"\x01\0\x01\0\x01\x63\0\0\0\0\x02\0\0\0");
        bytes.extend([0; 32]);
        let output = process(&mut ArchiveWorker::default(), wire::INDEX_BNK, &bytes).unwrap();
        let links: BankLinks = decode(&output).unwrap();
        assert_eq!(
            links,
            BankLinks::new(&wwise_bnk::from_bytes(&bytes).unwrap())
        );
        assert_eq!(links.media[0].entry.size, 512);
        assert_eq!(links.sources[0].source_type, AudioSourceType::Prefetched);
        assert!(output.len() < 512);
    }

    #[test]
    fn zip_worker_distinguishes_empty_files_and_directories() {
        let request = ZipRequest {
            deflate: true,
            entries: vec![
                ("dir".into(), None),
                ("empty".into(), Some(serde_bytes::Bytes::new(&[]))),
            ],
        };
        let output = process(
            &mut ArchiveWorker::default(),
            wire::ZIP,
            &encode(&request).unwrap(),
        )
        .unwrap();
        // ZIP is still an export format, but the PAK opener must reject it.
        assert!(process(&mut ArchiveWorker::default(), wire::OPEN_PAK, &output).is_err());
        let mut zip = zip::ZipArchive::new(Cursor::new(output)).unwrap();
        assert!(zip.by_index(0).unwrap().is_dir());
        assert!(zip.by_index(1).unwrap().is_file());
    }
}

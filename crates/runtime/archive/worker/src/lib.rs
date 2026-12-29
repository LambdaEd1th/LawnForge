//! The worker owns archive codecs and DZip sessions, not shell state.
use std::io::{Cursor, Write};

use dzip_tool::processing::ArchiveWorker;
use lawnforge_archive::{self as wire, ZipRequest, decode, encode};
use serde_bytes::ByteBuf;

pub fn process(worker: &mut ArchiveWorker, kind: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    match kind {
        wire::OPEN_PAK => {
            let archive = pak_archive::from_bytes(data).map_err(|e| e.to_string())?;
            match archive.options().format {
                pak_archive::PakFormat::Flat { .. } => wire::encode_positional(&archive),
                pak_archive::PakFormat::TvZip { .. } => encode(&archive),
            }
        }
        wire::SAVE_PAK => pak_archive::to_bytes(&decode(data)?).map_err(|e| e.to_string()),
        wire::OPEN_BNK => encode(&bnk_tool::processing::decode_owned(data)?),
        wire::SAVE_BNK => bnk_archive::to_bytes(&decode(data)?).map_err(|e| e.to_string()),
        wire::DZIP => worker.process(data),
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
    use pak_archive::{
        EncodeOptions, PakArchive, PakCompression, PakEntry, PakFormat, ZipCompression,
    };

    #[test]
    fn pak_worker_preserves_raw_paths_timestamps_and_zip_metadata() {
        for format in [
            PakFormat::pc(PakCompression::None),
            PakFormat::pc(PakCompression::Zlib),
            PakFormat::plain(PakCompression::None),
            PakFormat::xbox360(PakCompression::None),
            PakFormat::TvZip {
                compression: ZipCompression::Stored,
            },
        ] {
            let pc = matches!(format, PakFormat::Flat { .. });
            let entries = if pc {
                vec![
                    PakEntry::new(vec![0xff, b'a'], vec![3, 4, 5])
                        .with_popcap_time(116_444_736_000_000_001),
                ]
            } else {
                vec![
                    PakEntry::directory("empty/"),
                    PakEntry::new("data/leaf.txt", vec![0; 42]),
                ]
            };
            let mut archive = PakArchive::new(
                EncodeOptions {
                    format,
                    ..Default::default()
                },
                entries,
            )
            .unwrap();
            if !pc {
                archive.set_zip_comment(b"ZIP comment".to_vec()).unwrap();
            }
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
        let mut zip = zip::ZipArchive::new(Cursor::new(output)).unwrap();
        assert!(zip.by_index(0).unwrap().is_dir());
        assert!(zip.by_index(1).unwrap().is_file());
    }
}

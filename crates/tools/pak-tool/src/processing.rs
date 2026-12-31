//! Original compressed data stays outside the editable archive and its wire
//! representation. A missing original always allows an ordinary save.

use pak_archive::PakArchive;
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
pub use desktop::{Source, open_bytes, open_path, save};
#[cfg(target_arch = "wasm32")]
pub use web::{Source, open_bytes, save};

pub struct Opened {
    pub archive: PakArchive,
    pub source: Option<Arc<Source>>,
}

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;
    use pak_archive::{
        RepackReport, Result, from_bytes, from_seekable_reader, to_path_atomic_reusing,
    };
    use std::{
        borrow::Cow,
        fs::File,
        io::{BufReader, Read},
        path::{Path, PathBuf},
    };

    pub enum Source {
        File { path: PathBuf, length: u64 },
        Bytes(Arc<Vec<u8>>),
    }

    impl Source {
        // Read the file only while saving. The format library compares the
        // decoded bytes even if another program replaced it at the same path.
        fn original(&self) -> Option<Cow<'_, [u8]>> {
            match self {
                Self::Bytes(bytes) => Some(Cow::Borrowed(bytes.as_slice())),
                Self::File { path, length } => {
                    let file = File::open(path).ok()?;
                    if file.metadata().ok()?.len() != *length {
                        return None;
                    }
                    let size = usize::try_from(*length).ok()?;
                    let mut bytes = Vec::new();
                    bytes.try_reserve_exact(size).ok()?;
                    file.take(*length).read_to_end(&mut bytes).ok()?;
                    (bytes.len() == size).then_some(Cow::Owned(bytes))
                }
            }
        }
    }

    pub fn open_path(path: PathBuf) -> Result<Opened> {
        let file = File::open(&path)?;
        let length = file.metadata()?.len();
        let archive = from_seekable_reader(BufReader::with_capacity(64 * 1024, file))?;
        let source = archive
            .can_reuse_compression()
            .then(|| Arc::new(Source::File { path, length }));
        Ok(Opened { archive, source })
    }

    pub fn open_bytes(bytes: Arc<Vec<u8>>) -> Result<Opened> {
        let archive = from_bytes(&bytes)?;
        let source = archive
            .can_reuse_compression()
            .then(|| Arc::new(Source::Bytes(bytes)));
        Ok(Opened { archive, source })
    }

    pub fn save(
        archive: &PakArchive,
        source: Option<&Source>,
        path: impl AsRef<Path>,
    ) -> Result<RepackReport> {
        let original = source
            .filter(|_| archive.can_reuse_compression())
            .and_then(Source::original);
        to_path_atomic_reusing(archive, original.as_deref().unwrap_or_default(), path)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use pak_archive::{EncodeOptions, PakCompression, PakEntry, PakFormat, Reuse, to_bytes};

        fn packed() -> Vec<u8> {
            let archive = PakArchive::new(
                EncodeOptions {
                    format: PakFormat::pc(PakCompression::Zlib),
                    ..Default::default()
                },
                vec![
                    PakEntry::new("first", vec![1; 256]),
                    PakEntry::new("second", vec![2; 256]),
                ],
            )
            .unwrap();
            to_bytes(&archive).unwrap()
        }

        #[test]
        fn save_in_place_reuses_verified_bytes_and_missing_files_still_save() {
            let file =
                std::env::temp_dir().join(format!("lawnforge-pak-{}.pak", std::process::id()));
            std::fs::write(&file, packed()).unwrap();
            let mut doc = open_path(file.clone()).unwrap();
            doc.archive.set_entry_data(0, vec![3; 256]).unwrap();
            let result = save(&doc.archive, doc.source.as_deref(), &file).unwrap();
            assert_eq!(result.reuse, Reuse::Zlib { copied_entries: 1 });
            assert_eq!(open_path(file.clone()).unwrap().archive, doc.archive);
            std::fs::remove_file(&file).unwrap();
            let result = save(&doc.archive, doc.source.as_deref(), &file).unwrap();
            assert_eq!(result.reuse, Reuse::FullRebuild);
            assert_eq!(open_path(file.clone()).unwrap().archive, doc.archive);
            std::fs::remove_file(file).unwrap();
        }

        #[test]
        fn handoffs_share_only_potentially_reusable_originals() {
            let bytes = Arc::new(packed());
            let doc = open_bytes(bytes.clone()).unwrap();
            assert_eq!(Arc::strong_count(&bytes), 2);
            drop(doc);
            assert_eq!(Arc::strong_count(&bytes), 1);
            let raw = PakArchive::empty(EncodeOptions::default());
            let doc = open_bytes(Arc::new(to_bytes(&raw).unwrap())).unwrap();
            assert!(doc.source.is_none());
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use lawnforge_archive as wire;
    use std::cell::Cell;

    // IDs originate in the UI. A worker restart clears the cache without
    // reassigning a still-open tab's ID to another document.
    thread_local! {
        static NEXT_ID: Cell<u64> = const { Cell::new(1) };
    }

    pub struct Source(u64);

    impl Drop for Source {
        fn drop(&mut self) {
            let id = self.0;
            if id != 0 {
                wasm_bindgen_futures::spawn_local(async move {
                    let _ = wire::request(wire::CLOSE_PAK, id.to_le_bytes()).await;
                });
            }
        }
    }

    pub async fn open_bytes(bytes: Vec<u8>) -> Result<Opened, String> {
        let id = NEXT_ID.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        });
        // Dropping a pending open also queues cleanup behind the worker job.
        let mut source = Source(id);
        let kind = wire::pak_session_kind(wire::OPEN_PAK, id);
        let result = wire::open::<PakArchive>(&kind, bytes).await;
        if !result.as_ref().is_ok_and(PakArchive::can_reuse_compression) {
            source.0 = 0;
        }
        Ok(Opened {
            archive: result?,
            source: (source.0 != 0).then(|| Arc::new(source)),
        })
    }

    pub async fn save(archive: &PakArchive, source: Option<&Source>) -> Result<Vec<u8>, String> {
        match source {
            Some(source) => {
                wire::save(&wire::pak_session_kind(wire::SAVE_PAK, source.0), archive).await
            }
            None => wire::save(wire::SAVE_PAK, archive).await,
        }
    }
}

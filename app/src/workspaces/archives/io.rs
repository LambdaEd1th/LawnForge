#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::{path::PathBuf, sync::Arc};

#[cfg(not(target_arch = "wasm32"))]
use crate::platform::files::choose_directory;
use crate::platform::files::{self, Input, NamedFile};
use dzip_tool::{model::NamedBytes, processing};
#[cfg(not(target_arch = "wasm32"))]
use nsh_core::prelude::*;
use pak_archive::{PakArchive, PakEntryKind};

use super::model::{Document, dzip_main, dzip_volume};
use crate::i18n::{Message, message};

impl From<NamedFile> for NamedBytes {
    fn from(NamedFile { name, bytes }: NamedFile) -> Self {
        Self { name, bytes }
    }
}

pub(super) async fn open_pak(input: Input) -> Result<Document, String> {
    let name = input.name();
    #[cfg(not(target_arch = "wasm32"))]
    let document = {
        let filename = name.clone();
        blocking(move || {
            let archive = match input {
                Input::Selected(path) => {
                    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
                    pak_archive::from_seekable_reader(std::io::BufReader::new(file))
                }
                Input::Extracted(file) => pak_archive::from_bytes(&file.bytes),
            };
            // Catalog construction is proportional to the entry count. Keep
            // it on the same background thread as decoding.
            archive
                .map(|archive| Document::pak(filename, archive))
                .map_err(|error| error.to_string())
        })
        .await
        .map_err(|error| error.to_string())?
    };
    #[cfg(target_arch = "wasm32")]
    let document = async {
        let file = input.bytes().await?;
        let archive: PakArchive =
            lawnforge_archive::open(lawnforge_archive::OPEN_PAK, file.bytes).await?;
        if archive.len() > super::model::Kind::Pak.page_size() {
            // Give the browser a chance to paint between deserializing
            // a large reply and building the directory tree.
            nsh_core::prelude::timer(std::time::Duration::from_millis(1)).await;
        }
        Ok::<_, String>(Document::pak(name.clone(), archive))
    }
    .await;
    document.map_err(|error| nsh_core::t!("common.open-failed", name = name, error = error))
}

pub(super) async fn open_dzip(files: Vec<Input>) -> Result<Document, String> {
    let main_count = files.iter().filter(|file| dzip_main(&file.name())).count();
    if main_count != 1 {
        return Err(if main_count == 0 {
            nsh_core::t!("archive.select-main")
        } else {
            nsh_core::t!("archive.one-main")
        });
    }
    let mut main = None::<NamedBytes>;
    let mut auxiliary = Vec::new();
    for input in files {
        let name = input.name();
        if dzip_main(&name) {
            main = Some(input.bytes().await?.into());
        } else if dzip_volume(&name) {
            auxiliary.push(NamedBytes::from(input.bytes().await?));
        }
    }
    let main = main.ok_or_else(|| nsh_core::t!("archive.missing-main"))?;
    auxiliary.sort_by_key(|file| file.name.to_ascii_lowercase());
    processing::open_archive(main.name.clone(), main.bytes, auxiliary)
        .await
        .map(|summary| Document::dzip(summary, None))
        .map_err(|error| nsh_core::t!("common.open-failed", name = main.name, error = error))
}

pub(super) async fn save_pak(name: &str, archive: Arc<PakArchive>) -> Result<bool, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dialog = FileDialog::new()
            .file_name(name)
            .filter(FileFilter::new("PopCap PAK", ["pak", "zip"]));
        let Some(path) = dialog.save_file().await? else {
            return Ok(false);
        };
        blocking(move || {
            pak_archive::to_path_atomic(&archive, path)
                .map(|_| true)
                .map_err(|error| error.to_string())
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(target_arch = "wasm32")]
    {
        let bytes = lawnforge_archive::save(lawnforge_archive::SAVE_PAK, archive.as_ref()).await?;
        crate::platform::files::web::download(name, &bytes).map(|()| true)
    }
}

pub(super) async fn save_volumes(volumes: Vec<NamedBytes>) -> Result<Option<String>, String> {
    let main_name = volumes
        .first()
        .ok_or_else(|| nsh_core::t!("archive.no-volumes"))?
        .name
        .clone();
    if volumes.len() == 1 {
        let volume = volumes
            .into_iter()
            .next()
            .ok_or_else(|| nsh_core::t!("archive.no-main"))?;
        let saved =
            files::save_file(&main_name, "DZip Archive", &["dz", "dzip"], volume.bytes).await?;
        return Ok(saved.then_some(main_name));
    }
    #[cfg(target_arch = "wasm32")]
    {
        let name = format!("{}-volumes.zip", stem(&main_name));
        let bytes = write_zip(&Files::Dzip(volumes), false).await?;
        crate::platform::files::web::download(&name, &bytes)?;
        Ok(Some(name))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(root) = choose_directory(&nsh_core::t!("archive.save-directory")).await? else {
            return Ok(None);
        };
        let display = root.to_string_lossy().into_owned();
        blocking(move || write_directory(root, &Files::Dzip(volumes)))
            .await
            .map_err(|error| error.to_string())?
            .map_err(Message::resolve)?;
        Ok(Some(display))
    }
}

pub(super) enum Files {
    Pak(Arc<PakArchive>, Vec<usize>),
    Dzip(Vec<NamedBytes>),
}

type ExportEntry<'a> = (PathBuf, Option<&'a [u8]>);

impl Files {
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Pak(_, ids) => ids.is_empty(),
            Self::Dzip(files) => files.is_empty(),
        }
    }

    fn entries(&self) -> Result<Vec<ExportEntry<'_>>, Message> {
        use std::collections::BTreeSet;

        let entries = match self {
            Self::Pak(archive, ids) => {
                ids.iter()
                    .map(|id| {
                        let entry = archive
                            .entry_at(*id)
                            .ok_or(message!("archive.missing-entry"))?;
                        let path = entry.path().to_safe_relative_path().map_err(|error| {
                            message!("archive.invalid-path", path = entry.path(), error = error)
                        })?;
                        // Export legacy ZIP symlinks as target-text files, never links.
                        Ok((
                            path,
                            (entry.kind() != PakEntryKind::Directory).then(|| entry.data()),
                        ))
                    })
                    .collect::<Result<Vec<_>, Message>>()?
            }
            Self::Dzip(files) => files
                .iter()
                .map(|entry| {
                    let path = dzip::path::resolve_relative_path(&entry.name).map_err(|error| {
                        message!("archive.invalid-path", path = entry.name, error = error)
                    })?;
                    Ok((path, Some(entry.bytes.as_slice())))
                })
                .collect::<Result<Vec<_>, Message>>()?,
        };
        let mut names = BTreeSet::new();
        for (path, _) in &entries {
            if !names.insert(path) {
                return Err(message!("archive.duplicate-output", path = path.display()));
            }
        }
        Ok(entries)
    }
}

pub(super) async fn extract(archive_name: &str, files: Files) -> Result<Option<String>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let (name, deflate) = match files {
            Files::Pak(..) => (format!("{}-extracted.zip", stem(archive_name)), true),
            Files::Dzip(_) => ("dzip-extracted.zip".to_string(), false),
        };
        let bytes = write_zip(&files, deflate).await?;
        crate::platform::files::web::download(&name, &bytes)?;
        Ok(Some(nsh_core::t!("archive.packed", name = name)))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(root) = choose_directory(&nsh_core::t!(
            "archive.extract-title",
            archive_name = archive_name
        ))
        .await?
        else {
            return Ok(None);
        };
        let display = root.to_string_lossy().into_owned();
        let count = blocking(move || write_directory(root, &files))
            .await
            .map_err(|error| error.to_string())?
            .map_err(Message::resolve)?;
        Ok(Some(nsh_core::t!(
            "archive.extracted",
            count = count,
            display = display
        )))
    }
}

#[cfg(target_arch = "wasm32")]
fn stem(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(name, _)| name)
}

#[cfg(target_arch = "wasm32")]
async fn write_zip(files: &Files, deflate: bool) -> Result<Vec<u8>, String> {
    use lawnforge_archive::{ZIP, ZipRequest, save};

    let entries = files.entries().map_err(Message::resolve)?;
    let total = entries
        .iter()
        .filter_map(|(_, bytes)| *bytes)
        .fold(0usize, |acc, bytes| acc.saturating_add(bytes.len()));
    if total > lawnforge_archive::export::MAX_EXPORT_BYTES {
        return Err(nsh_core::t!("archive.browser-limit"));
    }
    let entries = entries
        .into_iter()
        .map(|(path, bytes)| {
            let name = path.to_string_lossy().replace('\\', "/");
            (name, bytes.map(serde_bytes::Bytes::new))
        })
        .collect();
    save(ZIP, &ZipRequest { deflate, entries }).await
}

#[cfg(not(target_arch = "wasm32"))]
fn write_directory(root: PathBuf, files: &Files) -> Result<usize, Message> {
    let entries = files.entries()?;
    let root = root.canonicalize().map_err(|error| error.to_string())?;
    let mut written = 0;
    for (path, bytes) in entries {
        let target = safe_target(&root, &path, bytes.is_none())?;
        if let Some(bytes) = bytes {
            lawnforge_archive::export::write_atomic(&target, bytes)?;
            written += 1;
        }
    }
    Ok(written)
}

#[cfg(not(target_arch = "wasm32"))]
fn safe_target(root: &Path, relative: &Path, directory: bool) -> Result<PathBuf, Message> {
    use std::{io::ErrorKind, path::Component};
    let mut target = root.to_path_buf();
    let mut components = relative.components().peekable();
    while let Some(part) = components.next() {
        let Component::Normal(part) = part else {
            return Err(message!("archive.unsafe-path", path = relative.display()));
        };
        target.push(part);
        let needs_dir = components.peek().is_some() || directory;
        match target.symlink_metadata() {
            Ok(meta) if meta.is_symlink() => {
                return Err(message!("archive.symlink", path = target.display()));
            }
            Ok(meta) if meta.is_dir() == needs_dir => {
                if needs_dir
                    && !target
                        .canonicalize()
                        .map_err(|e| e.to_string())?
                        .starts_with(root)
                {
                    return Err(message!("archive.outside", path = target.display()));
                }
            }
            Ok(_) => return Err(message!("archive.conflict", path = target.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                if needs_dir {
                    std::fs::create_dir(&target).map_err(|error| {
                        message!(
                            "archive.create-error",
                            path = target.display(),
                            error = error
                        )
                    })?;
                }
            }
            Err(error) => {
                return Err(message!(
                    "archive.access-error",
                    path = target.display(),
                    error = error
                ));
            }
        }
    }
    Ok(target)
}

#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::sync::Arc;

use lawnforge_archive::export::Entries;

#[cfg(not(target_arch = "wasm32"))]
use crate::platform::files::choose_directory;
use crate::platform::files::{self, Input, NamedFile};
use dzip_tool::{model::NamedBytes, processing};
#[cfg(not(target_arch = "wasm32"))]
use nsh_core::prelude::*;
use pak_archive::PakArchive;
use pak_tool::processing as pak_io;

use super::model::{Document, dzip_main, dzip_volume};
use crate::i18n::{Message, message};

impl From<NamedFile> for NamedBytes {
    fn from(NamedFile { name, bytes }: NamedFile) -> Self {
        Self { name, bytes }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn read_pak(input: Input) -> pak_archive::Result<pak_io::Opened> {
    match input {
        Input::Selected(path) => pak_io::open_path(path),
        Input::Extracted(file) => pak_io::open_bytes(file.bytes),
    }
}

pub(super) async fn open_pak(input: Input) -> Result<Document, String> {
    let name = input.name();
    #[cfg(not(target_arch = "wasm32"))]
    let document = {
        let filename = name.clone();
        blocking(move || {
            // Keep catalog construction on the decoding thread.
            read_pak(input)
                .map(|opened| Document::opened_pak(filename, opened))
                .map_err(|error| error.to_string())
        })
        .await
        .map_err(|error| error.to_string())?
    };
    #[cfg(target_arch = "wasm32")]
    let document = async {
        let file = input.bytes().await?;
        let opened = pak_io::open_bytes(file.bytes).await?;
        if opened.archive.len() > super::model::Kind::Pak.page_size() {
            // Give the browser a chance to paint between deserializing
            // a large reply and building the directory tree.
            nsh_core::prelude::timer(std::time::Duration::from_millis(1)).await;
        }
        Ok::<_, String>(Document::opened_pak(name.clone(), opened))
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

pub(super) async fn save_pak(
    name: &str,
    archive: Arc<PakArchive>,
    source: Option<Arc<pak_io::Source>>,
) -> Result<bool, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let dialog = FileDialog::new()
            .file_name(name)
            .filter(FileFilter::new("PopCap PAK", ["pak"]));
        let Some(path) = dialog.save_file().await? else {
            return Ok(false);
        };
        blocking(move || {
            pak_io::save(&archive, source.as_deref(), path)
                .map(|_| true)
                .map_err(|error| error.to_string())
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(target_arch = "wasm32")]
    {
        let bytes = pak_io::save(&archive, source.as_deref()).await?;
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

impl Files {
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Pak(_, ids) => ids.is_empty(),
            Self::Dzip(files) => files.is_empty(),
        }
    }

    fn entries(&self) -> Result<Entries<'_>, Message> {
        let entries = match self {
            Self::Pak(archive, ids) => ids
                .iter()
                .map(|id| {
                    let entry = archive
                        .entry_at(*id)
                        .ok_or(message!("archive.missing-entry"))?;
                    let path = entry.path().to_safe_relative_path().map_err(|error| {
                        message!("archive.invalid-path", path = entry.path(), error = error)
                    })?;
                    Ok((path, entry.data()))
                })
                .collect::<Result<Vec<_>, Message>>()?,
            Self::Dzip(files) => files
                .iter()
                .map(|entry| {
                    let path = dzip::path::resolve_relative_path(&entry.name).map_err(|error| {
                        message!("archive.invalid-path", path = entry.name, error = error)
                    })?;
                    Ok((path, entry.bytes.as_slice()))
                })
                .collect::<Result<Vec<_>, Message>>()?,
        };
        Entries::new(entries)
            .map_err(|path| message!("archive.duplicate-output", path = path.display()))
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
    use lawnforge_archive::{ZIP, save};
    let request = files
        .entries()
        .map_err(Message::resolve)?
        .into_zip(deflate)
        .ok_or_else(|| nsh_core::t!("archive.browser-limit"))?;
    save(ZIP, &request).await
}

#[cfg(not(target_arch = "wasm32"))]
fn write_directory(root: PathBuf, files: &Files) -> Result<usize, Message> {
    use lawnforge_archive::export::{Directory, DirectoryLinks, ExistingFile};
    let entries = files.entries()?;
    let output = Directory::open(&root, ExistingFile::Replace, DirectoryLinks::Reject)?;
    entries.write_to(&output).map_err(Message::from)
}

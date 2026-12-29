//! Whole-file reads, saves and picker handles for ordinary documents.
//! Large archives use their own range-based or streaming paths.
#[cfg(target_arch = "wasm32")]
pub(crate) mod web;

#[cfg(not(target_arch = "wasm32"))]
use crate::i18n::{Message, message};
use lawnforge_handoff::ToolFile;
#[cfg(not(target_arch = "wasm32"))]
use nsh_core::prelude::*;

#[cfg(target_arch = "wasm32")]
pub(crate) fn pick_files(
    accept: &'static str,
    multiple: bool,
) -> impl Future<Output = Result<Vec<SelectedFile>, String>> + 'static {
    // Open the browser picker synchronously, in the original user gesture.
    let selection = web::pick_selection(accept, false, multiple);
    async move { Ok(selection?.await) }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn pick_files(
    _accept: &'static str,
    multiple: bool,
) -> Result<Vec<SelectedFile>, String> {
    let dialog = FileDialog::new();
    if multiple {
        dialog.open_files().await
    } else {
        Ok(dialog.open_file().await?.into_iter().collect())
    }
}

#[cfg(target_arch = "wasm32")]
pub type SelectedFile = web_sys::File;
#[cfg(not(target_arch = "wasm32"))]
pub type SelectedFile = std::path::PathBuf;

/// An opened document can come from the picker or an in-memory tool handoff.
pub(crate) enum Input {
    Selected(SelectedFile),
    Extracted(ToolFile),
}

pub(crate) struct NamedFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

impl Input {
    pub fn name(&self) -> String {
        match self {
            Self::Extracted(file) => file.leaf_name().to_owned(),
            #[cfg(target_arch = "wasm32")]
            Self::Selected(file) => file.name(),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Selected(path) => path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }
    }

    pub async fn bytes(self) -> Result<NamedFile, String> {
        match self {
            Self::Selected(file) => {
                let (name, bytes) = read_file(file).await?;
                Ok(NamedFile { name, bytes })
            }
            Self::Extracted(file) => {
                let name = file.leaf_name().to_owned();
                let (_, bytes) = file.into_bytes();
                Ok(NamedFile { name, bytes })
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn choose_directory(title: &str) -> Result<Option<std::path::PathBuf>, String> {
    FileDialog::new().title(title).open_folder().await
}

#[cfg(target_arch = "wasm32")]
pub async fn read_file(file: SelectedFile) -> Result<(String, Vec<u8>), String> {
    const MAX_INPUT_BYTES: f64 = 512.0 * 1024.0 * 1024.0;
    let name = file.name();
    if file.size() > MAX_INPUT_BYTES {
        return Err(nsh_core::t!("common.too-large", name = name));
    }
    let bytes = web::read_bytes(&file).await.map_err(super::js_error)?;
    Ok((name, bytes))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn read_file(path: SelectedFile) -> Result<(String, Vec<u8>), String> {
    blocking(move || read_path(path))
        .await
        .map_err(|error| error.to_string())?
        .map_err(Message::resolve)
}

/// Used by both single-file picks and batch reads on the blocking pool.
/// Translation needs the UI runtime, which is unavailable on that pool.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_path(path: SelectedFile) -> Result<(String, Vec<u8>), Message> {
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned();
    let data = std::fs::read(path)
        .map_err(|error| message!("common.unreadable", name = name, error = error))?;
    Ok((name, data))
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn save_small_file(
    name: &str,
    bytes: std::sync::Arc<Vec<u8>>,
) -> Result<bool, String> {
    web::download(name, &bytes).map(|()| true)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn save_small_file(
    name: &str,
    bytes: std::sync::Arc<Vec<u8>>,
) -> Result<bool, String> {
    let dialog = FileDialog::new().file_name(name);
    let Some(path) = dialog.save_file().await? else {
        return Ok(false);
    };
    blocking(move || write_path(&path, &bytes))
        .await
        .map_err(|error| error.to_string())?
        .map(|()| true)
}

#[cfg(target_arch = "wasm32")]
pub async fn save_file(
    name: &str,
    _: &str,
    _: &[&str],
    data: impl AsRef<[u8]>,
) -> Result<bool, String> {
    web::download(name, data.as_ref()).map(|()| true)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn save_file(
    name: &str,
    title: &str,
    extensions: &[&str],
    data: impl AsRef<[u8]> + Send + 'static,
) -> Result<bool, String> {
    let mut dialog = FileDialog::new().file_name(name);
    if !extensions.is_empty() {
        dialog = dialog.filter(FileFilter::new(title, extensions.iter().copied()));
    }
    let Some(path) = dialog.save_file().await? else {
        return Ok(false);
    };
    blocking(move || write_path(&path, data.as_ref()))
        .await
        .map_err(|error| error.to_string())?
        .map(|()| true)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_path(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    use lawnforge_archive::export::{document_target, write_atomic};
    write_atomic(&document_target(path)?, bytes)
}

#[cfg(all(test, unix, not(target_arch = "wasm32")))]
#[test]
fn saving_a_selected_link_updates_its_target_and_preserves_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("original");
    let link = dir.path().join("selected");
    std::os::unix::fs::symlink("original", &link).unwrap();
    assert!(write_path(&link, b"missing").is_err());
    assert!(link.is_symlink());
    std::fs::write(&target, b"old").unwrap();
    write_path(&link, b"new").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"new");
    assert!(link.is_symlink());
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn missing_file_errors_can_be_created_without_a_ui_runtime() {
    let path = std::path::Path::new(file!()).join("missing.pak");
    let Err(Message::Localized("common.unreadable", args)) = read_path(path) else {
        panic!("expected a deferred file error");
    };
    assert!(
        args.iter()
            .any(|(key, value)| *key == "name" && value == "missing.pak")
    );
}

//! Whole-file reads, saves and picker handles for ordinary documents.
//! Large archives use their own range-based or streaming paths.
use std::{future::Future, sync::Arc};

#[cfg(not(target_arch = "wasm32"))]
use nsh_core::prelude::*;
use toolkit_handoff::ToolFile;

pub(crate) fn pick_files(
    accept: &'static str,
    multiple: bool,
) -> impl Future<Output = Result<Vec<SelectedFile>, String>> + 'static {
    // Open the browser picker synchronously, in the original user gesture.
    #[cfg(target_arch = "wasm32")]
    let selection = crate::browser_files::pick_selection(accept, false, multiple);
    #[cfg(not(target_arch = "wasm32"))]
    let selection = {
        let _ = accept;
        pick_paths(nsh_core::file_dialog::OpenDialog::files().multiple(multiple))
    };
    async move {
        #[cfg(target_arch = "wasm32")]
        {
            let pick = selection?;
            Ok(pick.await)
        }
        #[cfg(not(target_arch = "wasm32"))]
        selection.await.map(Option::unwrap_or_default)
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
    let dialog = nsh_core::file_dialog::OpenDialog::folders().title(title);
    Ok(pick_paths(dialog)
        .await?
        .and_then(|paths| paths.into_iter().next()))
}

#[cfg(target_arch = "wasm32")]
pub async fn read_file(file: SelectedFile) -> Result<(String, Vec<u8>), String> {
    const MAX_INPUT_BYTES: f64 = 512.0 * 1024.0 * 1024.0;
    let name = file.name();
    if file.size() > MAX_INPUT_BYTES {
        return Err(format!("{name} 超过浏览器的 512 MiB 输入限制"));
    }
    let buffer = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
        .await
        .map_err(crate::browser_files::js_error)?;
    Ok((name, js_sys::Uint8Array::new(&buffer).to_vec()))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn read_file(path: SelectedFile) -> Result<(String, Vec<u8>), String> {
    blocking(move || {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let data = std::fs::read(path).map_err(|error| format!("读取 {name} 失败：{error}"))?;
        Ok((name, data))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(target_arch = "wasm32")]
pub async fn save_file(name: &str, _: &str, _: &[&str], data: Arc<[u8]>) -> Result<bool, String> {
    crate::browser_files::download(name, &data).map(|()| true)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn save_file(
    name: &str,
    title: &str,
    extensions: &[&str],
    data: Arc<[u8]>,
) -> Result<bool, String> {
    use nsh_core::file_dialog::{FileFilter, SaveDialog};
    let mut dialog = SaveDialog::new().file_name(name);
    if !extensions.is_empty() {
        dialog = dialog.filter(FileFilter::new(title, extensions.iter().copied()));
    }
    let Some(path) = pick_save_path(dialog).await? else {
        return Ok(false);
    };
    blocking(move || std::fs::write(path, &data))
        .await
        .map_err(|error| error.to_string())?
        .map(|()| true)
        .map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::{path::PathBuf, sync::Arc};

use dzip_tool::{model::NamedBytes, processing};
#[cfg(not(target_arch = "wasm32"))]
use nsh_core::prelude::*;
use pak_archive::{PakArchive, PakEntryKind};
use toolkit_ui::ToolFile;

use crate::{
    archive_model::{Document, dzip_main, dzip_volume},
    converter::{self, SelectedFile},
};

pub(super) enum Input {
    Selected(SelectedFile),
    Extracted(ToolFile),
}

impl Input {
    fn name(&self) -> String {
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

    pub async fn bytes(self) -> Result<NamedBytes, String> {
        match self {
            Self::Selected(file) => {
                let (name, bytes) = converter::read_file(file).await?;
                Ok(NamedBytes { name, bytes })
            }
            Self::Extracted(file) => {
                let name = file.leaf_name().to_owned();
                let (_, bytes) = file.into_bytes();
                Ok(NamedBytes { name, bytes })
            }
        }
    }
}

pub(super) async fn open_pak(input: Input) -> Result<Document, String> {
    let name = input.name();
    #[cfg(not(target_arch = "wasm32"))]
    let archive = blocking(move || match input {
        Input::Selected(path) => {
            let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
            pak_archive::from_seekable_reader(std::io::BufReader::new(file))
                .map_err(|error| error.to_string())
        }
        Input::Extracted(file) => {
            pak_archive::from_bytes(&file.bytes).map_err(|error| error.to_string())
        }
    })
    .await
    .map_err(|error| error.to_string())?;
    #[cfg(target_arch = "wasm32")]
    let archive = input
        .bytes()
        .await
        .and_then(|file| pak_archive::from_bytes(&file.bytes).map_err(|error| error.to_string()));
    archive
        .map(|archive| Document::pak(name.clone(), archive))
        .map_err(|error| format!("无法打开 {name}：{error}"))
}

pub(super) async fn open_dzip(files: Vec<Input>) -> Result<Document, String> {
    let main_count = files.iter().filter(|file| dzip_main(&file.name())).count();
    if main_count != 1 {
        return Err(if main_count == 0 {
            "请选择一个 .dz 或 .dzip 主文件"
        } else {
            "一次只能打开一个 DZip 主文件；请分别打开多个归档"
        }
        .into());
    }
    let mut main = None;
    let mut auxiliary = Vec::new();
    for input in files {
        let name = input.name();
        if dzip_main(&name) {
            main = Some(input.bytes().await?);
        } else if dzip_volume(&name) {
            auxiliary.push(input.bytes().await?);
        }
    }
    let main = main.ok_or("请选择 DZip 主文件")?;
    auxiliary.sort_by_key(|file| file.name.to_ascii_lowercase());
    processing::open_archive(main.name.clone(), main.bytes, auxiliary)
        .await
        .map(|summary| Document::dzip(summary, None))
        .map_err(|error| format!("无法打开 {}：{error}", main.name))
}

pub(super) async fn save_pak(name: &str, archive: Arc<PakArchive>) -> Result<bool, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use nsh_core::file_dialog::{FileFilter, SaveDialog};

        let dialog = SaveDialog::new()
            .file_name(name)
            .filter(FileFilter::new("PopCap PAK", ["pak", "zip"]));
        let Some(path) = pick_save_path(dialog).await? else {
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
        let bytes = pak_archive::to_bytes(&archive).map_err(|error| error.to_string())?;
        crate::browser_files::download(name, &bytes).map(|()| true)
    }
}

pub(super) async fn save_volumes(volumes: Vec<NamedBytes>) -> Result<Option<String>, String> {
    let main_name = volumes.first().ok_or("归档没有生成任何分卷")?.name.clone();
    if volumes.len() == 1 {
        let volume = volumes.into_iter().next().ok_or("缺少主分卷")?;
        let saved = converter::save_file(
            &main_name,
            "DZip Archive",
            &["dz", "dzip"],
            volume.bytes.into(),
        )
        .await?;
        return Ok(saved.then_some(main_name));
    }
    #[cfg(target_arch = "wasm32")]
    {
        let name = format!("{}-volumes.zip", stem(&main_name));
        let bytes = write_zip(&Files::Dzip(volumes), zip::CompressionMethod::Stored)?;
        crate::browser_files::download(&name, &bytes)?;
        Ok(Some(name))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(root) = choose_directory("选择 DZip 分卷保存目录").await? else {
            return Ok(None);
        };
        let display = root.to_string_lossy().into_owned();
        blocking(move || write_directory(root, &Files::Dzip(volumes)))
            .await
            .map_err(|error| error.to_string())??;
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

    fn entries(&self) -> Result<Vec<ExportEntry<'_>>, String> {
        use std::collections::BTreeSet;

        let entries = match self {
            Self::Pak(archive, ids) => {
                ids.iter()
                    .map(|id| {
                        let entry = archive.entry_at(*id).ok_or("条目不存在")?;
                        let path = entry.path().to_safe_relative_path().map_err(|error| {
                            format!("不安全的归档路径 {}：{error}", entry.path())
                        })?;
                        // Export legacy ZIP symlinks as target-text files, never links.
                        Ok((
                            path,
                            (entry.kind() != PakEntryKind::Directory).then(|| entry.data()),
                        ))
                    })
                    .collect::<Result<Vec<_>, String>>()?
            }
            Self::Dzip(files) => files
                .iter()
                .map(|entry| {
                    let path = dzip::path::resolve_relative_path(&entry.name)
                        .map_err(|error| format!("不安全的归档路径 {}：{error}", entry.name))?;
                    Ok((path, Some(entry.bytes.as_slice())))
                })
                .collect::<Result<Vec<_>, String>>()?,
        };
        let mut names = BTreeSet::new();
        for (path, _) in &entries {
            if !names.insert(path) {
                return Err(format!("导出路径重名：{}", path.display()));
            }
        }
        Ok(entries)
    }
}

pub(super) async fn extract(archive_name: &str, files: Files) -> Result<Option<String>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let (name, method) = match files {
            Files::Pak(..) => (
                format!("{}-extracted.zip", stem(archive_name)),
                zip::CompressionMethod::Deflated,
            ),
            Files::Dzip(_) => (
                "dzip-extracted.zip".to_string(),
                zip::CompressionMethod::Stored,
            ),
        };
        let bytes = write_zip(&files, method)?;
        crate::browser_files::download(&name, &bytes)?;
        Ok(Some(format!("已将所选内容打包为 {name}")))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(root) = choose_directory(&format!("提取 {archive_name}")).await? else {
            return Ok(None);
        };
        let display = root.to_string_lossy().into_owned();
        let count = blocking(move || write_directory(root, &files))
            .await
            .map_err(|error| error.to_string())??;
        Ok(Some(format!("已提取 {count} 个文件到 {display}")))
    }
}

#[cfg(target_arch = "wasm32")]
fn stem(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(name, _)| name)
}

#[cfg(target_arch = "wasm32")]
fn write_zip(files: &Files, method: zip::CompressionMethod) -> Result<Vec<u8>, String> {
    use std::io::{Cursor, Write};

    let entries = files.entries()?;
    let total = entries
        .iter()
        .filter_map(|(_, bytes)| *bytes)
        .fold(0usize, |acc, bytes| acc.saturating_add(bytes.len()));
    if total > rsb_tool::resource_actions::MAX_EXPORT_BYTES {
        return Err("导出超过浏览器的 512 MiB 输入限制".into());
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(method);
    for (path, bytes) in entries {
        let name = path.to_string_lossy().replace('\\', "/");
        if let Some(bytes) = bytes {
            zip.start_file(name, options)
                .map_err(|error| error.to_string())?;
            zip.write_all(bytes).map_err(|error| error.to_string())?;
        } else {
            zip.add_directory(name, options)
                .map_err(|error| error.to_string())?;
        }
    }
    zip.finish()
        .map(Cursor::into_inner)
        .map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn choose_directory(title: &str) -> Result<Option<PathBuf>, String> {
    let dialog = nsh_core::file_dialog::OpenDialog::folders().title(title);
    Ok(pick_paths(dialog)
        .await?
        .and_then(|paths| paths.into_iter().next()))
}

#[cfg(not(target_arch = "wasm32"))]
fn write_directory(root: PathBuf, files: &Files) -> Result<usize, String> {
    use std::io::{BufWriter, Write};

    let entries = files.entries()?;
    let root = root.canonicalize().map_err(|error| error.to_string())?;
    let mut written = 0;
    for (path, bytes) in entries {
        let target = safe_target(&root, &path, bytes.is_none())?;
        if let Some(bytes) = bytes {
            let (file, temporary) = rsb_tool::platform::create_atomic_temp(&target)?;
            let mut writer = BufWriter::new(file);
            let result = writer
                .write_all(bytes)
                .map_err(|error| error.to_string())
                .and_then(|()| rsb_tool::platform::finish_atomic_temp(&temporary, &target, writer));
            if result.is_err() {
                let _ = std::fs::remove_file(temporary);
            }
            result?;
            written += 1;
        }
    }
    Ok(written)
}

#[cfg(not(target_arch = "wasm32"))]
fn safe_target(root: &Path, relative: &Path, directory: bool) -> Result<PathBuf, String> {
    use std::{io::ErrorKind, path::Component};
    let mut target = root.to_path_buf();
    let mut components = relative.components().peekable();
    while let Some(part) = components.next() {
        let Component::Normal(part) = part else {
            return Err(format!("不安全的归档路径 {}", relative.display()));
        };
        target.push(part);
        let needs_dir = components.peek().is_some() || directory;
        match target.symlink_metadata() {
            Ok(meta) if meta.is_symlink() => {
                return Err(format!("拒绝写入符号链接：{}", target.display()));
            }
            Ok(meta) if meta.is_dir() == needs_dir => {
                if needs_dir
                    && !target
                        .canonicalize()
                        .map_err(|e| e.to_string())?
                        .starts_with(root)
                {
                    return Err(format!("目标目录超出导出范围：{}", target.display()));
                }
            }
            Ok(_) => return Err(format!("文件与目录冲突：{}", target.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                if needs_dir {
                    std::fs::create_dir(&target)
                        .map_err(|error| format!("无法创建 {}：{error}", target.display()))?;
                }
            }
            Err(error) => return Err(format!("无法访问 {}：{error}", target.display())),
        }
    }
    Ok(target)
}

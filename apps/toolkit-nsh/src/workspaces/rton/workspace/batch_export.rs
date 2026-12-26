use std::collections::{HashMap, HashSet};

use nsh_base::EditorApi;
use nsh_core::prelude::*;
use rton_editor_core::{BatchExportMode, EncodeOptions, batch_output_path};

use crate::workspaces::rton::processing::{BatchArchive, BatchExport, BatchPushError, BatchSource};

use super::{
    FileListKey, FileSource, I18n, IndexedFile, RtonTab, RtonWorkspace, Surface, text_format,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct BatchProgress {
    pub completed: usize,
    pub total: usize,
    pub mode: BatchExportMode,
}

struct Job {
    path: String,
    source: JobSource,
}

enum JobSource {
    Ready(BatchSource),
    TextTab { tab_id: u64, revision: u64 },
    Indexed(IndexedFile),
}

impl JobSource {
    fn open(tab: RtonTab) -> Self {
        if let Some(bytes) = tab.hex.current.get_untracked() {
            Self::Ready(BatchSource::Bytes(bytes))
        } else {
            Self::TextTab {
                tab_id: tab.id,
                revision: tab.revision.get_untracked(),
            }
        }
    }

    fn materialize(self, workspace: RtonWorkspace, i18n: I18n) -> Result<BatchSource, String> {
        match self {
            Self::Ready(source) => Ok(source),
            Self::TextTab { tab_id, revision } => {
                // Resolve the same tab/revision and copy one text buffer at a time.
                // A later edit must not silently replace the chosen input.
                let tab = workspace
                    .tabs
                    .with_untracked(|tabs| tabs.iter().find(|tab| tab.id == tab_id).copied());
                let Some(tab) = tab
                    .filter(|tab| tab.owner.is_live() && tab.revision.get_untracked() == revision)
                else {
                    return Err(i18n.t("status-file-list-item-stale"));
                };
                let format = tab.surface.with_untracked(Surface::mode).text_format();
                match (format, tab.editor.api::<EditorApi>()) {
                    (Some(format), Some(editor)) => Ok(BatchSource::Text(editor.value(), format)),
                    _ => Err(i18n.t("status-no-export-value")),
                }
            }
            Self::Indexed(file) => {
                let format = text_format(&file.name);
                Ok(match file.source {
                    #[cfg(not(target_arch = "wasm32"))]
                    FileSource::Path(path) => BatchSource::Path(path, format),
                    #[cfg(target_arch = "wasm32")]
                    FileSource::Browser(file) => BatchSource::File(file, format),
                })
            }
        }
    }
}

impl RtonWorkspace {
    pub fn export_selected(self, mode: BatchExportMode, i18n: I18n) {
        if self.busy.get_untracked() {
            return;
        }
        let jobs = self.export_jobs();
        let total = jobs.len();
        if total == 0 {
            self.notice_batch(i18n.t("status-select-files-first"), true);
            return;
        }
        let options = self.options();
        batch(|| {
            self.busy.set(true);
            self.batch_progress.set(Some(BatchProgress {
                completed: 0,
                total,
                mode,
            }));
            self.notice_batch(
                i18n.t_args(
                    "status-batch-converting",
                    &[
                        ("count", total.to_string()),
                        ("format", mode.label().to_owned()),
                    ],
                ),
                false,
            );
        });
        let job = self.owner.run(|| {
            spawn(async move {
                // Paint the progress controls before starting the worker or
                // materializing an edited document on the UI thread.
                next_frame().await;
                let result = self.run_export(jobs, mode, options, i18n).await;
                self.batch_job.replace(None);
                batch(|| {
                    self.batch_progress.set(None);
                    self.busy.set(false);
                    match result {
                        Ok(Some((count, failed))) => {
                            let suffix = if failed == 0 {
                                String::new()
                            } else {
                                i18n.t_args(
                                    "status-batch-failure-suffix",
                                    &[("count", failed.to_string())],
                                )
                            };
                            self.notice_batch(
                                i18n.t_args(
                                    "status-batch-exported",
                                    &[
                                        ("count", count.to_string()),
                                        ("format", mode.label().to_owned()),
                                        ("suffix", suffix),
                                    ],
                                ),
                                false,
                            );
                        }
                        Ok(None) => self.notice_batch(i18n.t("status-export-cancelled"), false),
                        Err(error) => self.notice_batch(error, true),
                    }
                });
            })
        });
        self.batch_job.replace(Some(job));
    }

    pub fn cancel_batch_export(self, i18n: I18n) {
        // Once the save picker opens, it is responsible for cancellation;
        // never report that a file write already in progress was cancelled.
        if self.batch_progress.with_untracked(Option::is_some)
            && let Some(job) = self.batch_job.replace(None)
        {
            job.cancel();
            batch(|| {
                self.batch_progress.set(None);
                self.busy.set(false);
                self.notice_batch(i18n.t("status-export-cancelled"), false);
            });
        }
    }

    fn export_jobs(self) -> Vec<Job> {
        let selection = self.file_selection.get_untracked();
        let tabs = self.tabs.get_untracked();
        let linked: HashMap<_, _> = tabs
            .iter()
            .filter_map(|tab| Some((tab.origin?, *tab)))
            .collect();
        let mut jobs = self.files.with_untracked(|files| {
            files
                .iter()
                .filter(|file| selection.contains(&FileListKey::File(file.id)))
                .map(|file| Job {
                    path: file.name.clone(),
                    source: linked.get(&file.id).map_or_else(
                        || JobSource::Indexed(file.clone()),
                        |tab| JobSource::open(*tab),
                    ),
                })
                .collect::<Vec<_>>()
        });
        jobs.extend(
            tabs.into_iter()
                .filter(|tab| tab.origin.is_none() && selection.contains(&FileListKey::Tab(tab.id)))
                .map(|tab| Job {
                    path: tab.name.get_untracked(),
                    source: JobSource::open(tab),
                }),
        );
        jobs
    }

    async fn run_export(
        self,
        jobs: Vec<Job>,
        mode: BatchExportMode,
        options: EncodeOptions,
        i18n: I18n,
    ) -> Result<Option<(usize, usize)>, String> {
        let total = jobs.len();
        let mut archive = BatchExport::new(mode, options)?;
        let mut paths = ArchivePaths::default();
        let mut exported = 0;
        let mut first_error = None;
        for (index, job) in jobs.into_iter().enumerate() {
            let entry = archive_entry_path(&job.path, mode).and_then(|path| paths.choose(&path));
            let result =
                match entry.and_then(|path| Ok((path, job.source.materialize(self, i18n)?))) {
                    Ok((path, source)) => match archive.push(path.clone(), source).await {
                        Ok(()) => {
                            paths.record(&path);
                            exported += 1;
                            Ok(())
                        }
                        Err(BatchPushError::Entry(error)) => Err(error),
                        Err(BatchPushError::Session(error)) => return Err(error),
                    },
                    Err(error) => Err(error),
                };
            if let Err(error) = result {
                first_error.get_or_insert_with(|| {
                    i18n.t_args("status-file-error", &[("name", job.path), ("error", error)])
                });
            }
            self.batch_progress.set(Some(BatchProgress {
                completed: index + 1,
                total,
                mode,
            }));
        }
        if exported == 0 {
            return Err(first_error.unwrap_or_else(|| i18n.t("status-no-batch-success")));
        }
        let output = archive.finish().await?;
        let name = format!("rton-editor-{}-{}.zip", mode.archive_token(), timestamp());
        self.batch_progress.set(None);
        Ok(download_zip(&name, output)
            .await?
            .then_some((exported, total - exported)))
    }
}

fn archive_entry_path(source: &str, mode: BatchExportMode) -> Result<String, String> {
    let path = source.replace('\\', "/");
    if !path.split('/').all(portable_component) {
        return Err("The file path cannot be stored safely in a portable ZIP".into());
    }
    // Handle a dot-only stem using the shared fallback, without moving the
    // resulting member out of the selected file's relative directory.
    let (dir, name) = path
        .rsplit_once('/')
        .map_or(("", path.as_str()), |(dir, name)| (dir, name));
    let output = batch_output_path(name, mode);
    if !portable_component(&output) {
        return Err("The output path cannot be stored safely in a portable ZIP".into());
    }
    Ok(if dir.is_empty() {
        output
    } else {
        format!("{dir}/{output}")
    })
}

fn portable_component(segment: &str) -> bool {
    if segment.is_empty()
        || segment.ends_with(['.', ' '])
        || segment
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return false;
    }
    let stem = segment
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|s| {
                matches!(
                    s,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
}

#[derive(Default)]
struct ArchivePaths {
    files: HashSet<String>,
    dirs: HashSet<String>,
}

impl ArchivePaths {
    fn choose(&self, path: &str) -> Result<String, String> {
        let canonical = path.to_lowercase();
        if parents(&canonical).any(|parent| self.files.contains(parent)) {
            return Err("A ZIP directory conflicts with a file already exported".into());
        }
        let in_use = |path: &str| self.files.contains(path) || self.dirs.contains(path);
        if !in_use(&canonical) {
            return Ok(path.to_owned());
        }
        let (stem, extension) = path
            .rsplit_once('.')
            .ok_or("Missing ZIP member extension")?;
        for number in 2..=u16::MAX as u32 + 1 {
            let candidate = format!("{stem}-{number}.{extension}");
            if !in_use(&candidate.to_lowercase()) {
                return Ok(candidate);
            }
        }
        Err("Too many ZIP members with the same name".into())
    }

    fn record(&mut self, path: &str) {
        let canonical = path.to_lowercase();
        self.dirs.extend(parents(&canonical).map(str::to_owned));
        self.files.insert(canonical);
    }
}

fn parents(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(index, _)| &path[..index])
}

#[cfg(not(target_arch = "wasm32"))]
fn timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(target_arch = "wasm32")]
fn timestamp() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

#[cfg(not(target_arch = "wasm32"))]
async fn download_zip(name: &str, output: BatchArchive) -> Result<bool, String> {
    super::save_bytes(name, output).await
}

#[cfg(target_arch = "wasm32")]
async fn download_zip(name: &str, output: BatchArchive) -> Result<bool, String> {
    let url = crate::browser_files::start_blob_download(name, &output)?;
    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_paths_keep_relative_directories_and_reject_unsafe_names() {
        assert_eq!(
            archive_entry_path("folder\\.toml", BatchExportMode::Json).unwrap(),
            "folder/rton.json"
        );
        assert_eq!(
            archive_entry_path("a.b/sub/leaf.yml", BatchExportMode::Yaml).unwrap(),
            "a.b/sub/leaf.yaml"
        );
        for bad in [
            "/absolute.json",
            "a/../escape.json",
            "a//file.json",
            "C:\\file.json",
            "dir/nul.toml",
            "a/./file.json",
            "bad\u{0000}name",
            "name.json:ads",
        ] {
            assert!(
                archive_entry_path(bad, BatchExportMode::Json).is_err(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn zip_names_do_not_overwrite_case_folded_entries_or_directories() {
        let mut paths = ArchivePaths::default();
        paths.record("root/level.json");
        paths.record("root/forest.json/item.json");
        assert_eq!(
            paths.choose("root/Level.json").unwrap(),
            "root/Level-2.json"
        );
        assert_eq!(
            paths.choose("root/forest.json").unwrap(),
            "root/forest-2.json"
        );
        assert!(paths.choose("root/level.json/nested.json").is_err());
        assert_eq!(
            paths.choose("root/level-2.json").unwrap(),
            "root/level-2.json",
            "failed or planned entries must not reserve names"
        );
    }
}

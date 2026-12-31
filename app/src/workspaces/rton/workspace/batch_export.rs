use std::collections::HashMap;

use nsh_base::EditorApi;
use nsh_core::prelude::*;
use rton_editor_core::{BatchExportMode, EncodeOptions};

use crate::workspaces::rton::processing::BatchExport;
use rton_tool::batch::{ArchivePaths, BatchArchive, BatchProgress, BatchPushError, BatchSource};

use super::{
    FileListKey, FileSource, I18n, IndexedFile, RtonTab, RtonWorkspace, Surface, text_format,
};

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

    fn materialize(
        self,
        workspace: RtonWorkspace,
        mode: BatchExportMode,
        i18n: I18n,
    ) -> Result<BatchSource, String> {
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
                    (Some(format), Some(editor)) => Ok(BatchSource::Text {
                        text: editor.value(),
                        format,
                        original: if mode == BatchExportMode::Rton {
                            tab.original_document()
                        } else {
                            None
                        },
                    }),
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
        let mut first_error = None;
        for (index, job) in jobs.into_iter().enumerate() {
            let entry = paths.next_path(&job.path, mode);
            let result = match entry
                .and_then(|path| Ok((path, job.source.materialize(self, mode, i18n)?)))
            {
                Ok((path, source)) => match archive.push(path.clone(), source).await {
                    Ok(()) => {
                        paths.record(&path);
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
        let exported = paths.exported();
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
    super::save::save_bytes(name, output).await
}

#[cfg(target_arch = "wasm32")]
async fn download_zip(name: &str, output: BatchArchive) -> Result<bool, String> {
    crate::platform::files::web::download_blob(name, &output).map(|()| true)
}

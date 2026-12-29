use super::*;

impl RtonWorkspace {
    pub fn choose(self, folders: bool, i18n: I18n) {
        if self.busy.get() {
            return;
        }
        self.busy.set(true);
        #[cfg(target_arch = "wasm32")]
        match crate::platform::files::web::pick_filtered("", folders) {
            Ok(pick) => self.task(async move {
                let selected = pick
                    .await
                    .into_iter()
                    .map(crate::platform::files::web::named_file);
                self.index_files(Ok(browser_drafts(selected)), i18n);
            }),
            Err(error) => self.index_files(Err(error), i18n),
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dialog = FileDialog::new();
            let pick = if folders {
                dialog.open_folders()
            } else {
                dialog.open_files()
            };
            self.task(async move {
                let result = match pick.await {
                    Ok(paths) if paths.is_empty() => Ok(Vec::new()),
                    Ok(paths) => native_drafts(paths).await,
                    Err(error) => Err(error),
                };
                self.index_files(result, i18n);
            });
        }
    }

    pub(crate) fn open_selected(
        self,
        files: Vec<crate::platform::files::SelectedFile>,
        i18n: I18n,
    ) {
        self.import_selection(files, i18n, true);
    }

    fn import_selection(
        self,
        files: Vec<crate::platform::files::SelectedFile>,
        i18n: I18n,
        direct: bool,
    ) {
        if self.busy.get_untracked() || files.is_empty() {
            return;
        }
        self.busy.set(true);
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let result = Ok(browser_drafts(
                files
                    .into_iter()
                    .map(crate::platform::files::web::named_file),
            ));
            #[cfg(not(target_arch = "wasm32"))]
            let result = native_drafts(files).await;
            self.finish_import(result, i18n, direct);
        });
    }

    #[cfg(target_arch = "wasm32")]
    pub fn drop_browser(self, files: crate::platform::files::web::DroppedFiles, i18n: I18n) {
        if self.busy.get() {
            return;
        }
        self.busy.set(true);
        self.task(async move {
            let result = files.named().await.map(browser_drafts);
            self.index_files(result, i18n);
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn drop_native(self, event: &FileDropEvent, i18n: I18n) {
        self.hover_drop.set(false);
        if self.busy.get() {
            return;
        }
        let paths = event
            .uris
            .iter()
            .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
            .collect::<Vec<_>>();
        self.import_selection(paths, i18n, false);
    }

    fn index_files(self, drafts: Result<Vec<FileDraft>, String>, i18n: I18n) {
        self.finish_import(drafts, i18n, false);
    }

    // A single file from the global picker goes straight to the editor.
    // Batches and local folder imports stay in the lazy, indexed file list.
    fn finish_import(self, drafts: Result<Vec<FileDraft>, String>, i18n: I18n, direct: bool) {
        batch(|| {
            self.busy.set(false);
            match drafts {
                Ok(mut drafts) if !drafts.is_empty() => {
                    drafts.sort_by(|a, b| a.0.cmp(&b.0));
                    let count = drafts.len();
                    self.files.update(|files| {
                        files.extend(drafts.into_iter().map(|(name, size, source)| {
                            let id = self.next_file.get();
                            self.next_file.set(id.wrapping_add(1).max(1));
                            IndexedFile {
                                id,
                                name,
                                size,
                                source,
                            }
                        }))
                    });
                    if direct
                        && count == 1
                        && let Some(file) = self.files.with_untracked(|files| files.last().cloned())
                    {
                        self.files_sheet_open.set(false);
                        self.inspector_sheet_open.set(false);
                        self.open_file(file, i18n);
                        return;
                    }
                    self.files_sheet_open.set(true);
                    log_status(Tone::Normal, "Indexed source files");
                    self.notice(
                        i18n.t_args("status-indexed-files", &[("count", count.to_string())]),
                        false,
                    );
                }
                Ok(_) => {}
                Err(error) => {
                    log_status(Tone::Error, "Could not index source files");
                    self.notice(error, true);
                }
            }
        });
    }

    pub fn open_file(self, file: IndexedFile, i18n: I18n) {
        if self.busy.get() {
            return;
        }
        if let Some(tab) = self
            .tabs
            .with(|tabs| tabs.iter().find(|tab| tab.origin == Some(file.id)).copied())
        {
            self.activate(tab);
            return;
        }
        self.busy.set(true);
        self.task(async move {
            let result = load_surface(&file).await;
            batch(|| {
                self.finish_open(file.name, Some(file.id), result, &i18n);
                self.busy.set(false);
            });
        });
    }

    pub fn open_extracted(self, files: Vec<ToolFile>, i18n: I18n) {
        self.busy.set(true);
        self.task(async move {
            for file in files {
                let (name, bytes) = file.into_bytes();
                let result = surface_from_bytes(bytes, text_format(&name)).await;
                self.finish_open(name, None, result, &i18n);
            }
            self.busy.set(false);
        });
    }

    fn finish_open(
        self,
        name: String,
        origin: Option<u64>,
        result: Result<LoadedSurface, String>,
        i18n: &I18n,
    ) {
        batch(|| match result {
            Ok(loaded) => {
                self.encrypted.set(loaded.source_options.encrypted);
                self.compact
                    .set(loaded.source_options.encoding == BinaryEncoding::Compact);
                // An opaque encrypted file already failed to produce a clear
                // source. In particular, don't bypass the Web crypto budget
                // by automatically decoding it a second time for a preference.
                let source_ready = loaded.warning.is_none();
                let tab = self.append(
                    name.clone(),
                    loaded.view.clone(),
                    origin,
                    loaded.original_ciphertext,
                );
                if let Some(warning) = loaded.warning {
                    log_status(Tone::Warning, "Opened opaque encrypted RTON as bytes");
                    self.notice(warning.message(*i18n), true);
                } else {
                    log_status(Tone::Normal, "Opened document");
                    self.notice(i18n.t_args("status-opened-file", &[("name", name)]), false);
                }
                if source_ready {
                    let preferred = self
                        .preferred_mode
                        .get_untracked()
                        .filter(|mode| *mode != loaded.view.mode())
                        .map(|mode| PreferredView {
                            mode,
                            encoding: loaded.source_options.encoding,
                            intent: tab.view_intent.get_untracked(),
                        });
                    self.queue_open_work(tab, loaded.view, preferred, *i18n);
                }
            }
            Err(error) => {
                log_status(Tone::Error, "Could not open document");
                self.notice(
                    i18n.t_args(
                        "status-file-read-error",
                        &[("name", name), ("error", error)],
                    ),
                    true,
                );
            }
        });
    }

    pub(super) fn queue_open_work(
        self,
        tab: RtonTab,
        initial: Surface,
        convert: Option<PreferredView>,
        i18n: I18n,
    ) {
        if convert.is_none() && !can_auto_index(&initial) {
            return;
        }
        tab.opening_mode
            .set(convert.map(|preferred| preferred.mode));
        let start = self.auto_index.with(|queue| {
            queue.waiting.push_back(AutoIndexJob {
                tab,
                initial,
                revision: tab.revision.get_untracked(),
                convert,
            });
            !std::mem::replace(&mut queue.running, true)
        });
        if !start {
            return;
        }
        self.task(async move {
            while let Some(job) = self.auto_index.with(|queue| {
                let job = queue.waiting.pop_front();
                if job.is_none() {
                    queue.running = false;
                }
                job
            }) {
                // Present the editor before copying its initial source. One
                // worker at a time keeps a multi-file archive handoff bounded.
                next_frame().await;
                if !self.auto_index_needed(&job) {
                    if let Some(preferred) = job.convert {
                        self.clear_opening(&job, preferred);
                    }
                    continue;
                }
                if let Some(preferred) = job.convert
                    && self.preferred_open_is_current(&job, preferred)
                {
                    let result = processing::convert(WorkerModeSwitchRequest {
                        previous_document_id: None,
                        source: Some(initial_document_source(&job.initial)),
                        target_mode: preferred.mode,
                        encode_options: EncodeOptions {
                            encoding: preferred.encoding,
                            encrypted: false,
                        },
                        search_query: String::new(),
                    })
                    .await;
                    if self.preferred_open_is_current(&job, preferred) {
                        let active = self.active.get_untracked() == Some(job.tab);
                        match result {
                            Ok(result) => {
                                batch(|| {
                                    job.tab
                                        .replace_surface(result.surface.into(), preferred.encoding);
                                    job.tab.install_index(Index {
                                        stats: result.stats,
                                        rows: result.tree_rows,
                                    });
                                    self.clear_opening(&job, preferred);
                                    if active {
                                        self.notice(
                                            i18n.t_args(
                                                "status-switched",
                                                &[("mode", mode_name(preferred.mode).to_owned())],
                                            ),
                                            false,
                                        );
                                    }
                                });
                                continue;
                            }
                            Err(error) if active => self.notice(
                                i18n.t_args("status-cannot-switch", &[("error", error)]),
                                true,
                            ),
                            Err(_) => {}
                        }
                    }
                    self.clear_opening(&job, preferred);
                }
                if !can_auto_index(&job.initial) || !self.auto_index_needed(&job) {
                    continue;
                }
                let source = initial_document_source(&job.initial);
                // Invalid or unsupported inputs stay open unchanged. Validate
                // still reports errors when the user explicitly requests it.
                if let Ok(WorkerInspectResponse::Index { stats, rows }) =
                    processing::inspect(WorkerInspectRequest::Index { source }).await
                    && self.auto_index_needed(&job)
                {
                    job.tab.install_index(Index { stats, rows });
                }
            }
        });
    }

    fn auto_index_needed(self, job: &AutoIndexJob) -> bool {
        let tab = job.tab;
        tab.owner.is_live()
            && self.tabs.with_untracked(|tabs| tabs.contains(&tab))
            && tab.revision.get_untracked() == job.revision
            && tab.surface.with_untracked(Surface::mode) == job.initial.mode()
            && tab.index.with_untracked(Option::is_none)
    }

    fn preferred_open_is_current(self, job: &AutoIndexJob, preferred: PreferredView) -> bool {
        self.auto_index_needed(job) && job.tab.view_intent.get_untracked() == preferred.intent
    }

    fn clear_opening(self, job: &AutoIndexJob, preferred: PreferredView) {
        if job.tab.owner.is_live() && job.tab.view_intent.get_untracked() == preferred.intent {
            job.tab.opening_mode.set(None);
        }
    }
}

fn can_auto_index(surface: &Surface) -> bool {
    let bytes = match surface {
        Surface::Text { initial, .. } => initial.len(),
        Surface::Bytes(bytes) => bytes.len(),
    };
    (1..=INSPECTOR_SOURCE_LIMIT).contains(&bytes)
}

fn initial_document_source(surface: &Surface) -> WorkerDocumentSource {
    match surface {
        Surface::Text { initial, format } => WorkerDocumentSource::Text {
            text: initial.to_string(),
            format: *format,
        },
        Surface::Bytes(bytes) => WorkerDocumentSource::RtonBytes(bytes.to_vec()),
    }
}

async fn load_surface(file: &IndexedFile) -> Result<LoadedSurface, String> {
    let format = text_format(&file.name);
    #[cfg(target_arch = "wasm32")]
    if let (FileSource::Browser(file), Some(format)) = (&file.source, format) {
        return processing::text_file(file.clone(), format)
            .await
            .map(|surface| LoadedSurface::text(surface.into()));
    }
    #[cfg(target_arch = "wasm32")]
    let bytes = {
        let FileSource::Browser(file) = &file.source;
        crate::platform::files::web::read_bytes(file)
            .await
            .map_err(crate::platform::js_error)?
    };
    #[cfg(not(target_arch = "wasm32"))]
    let bytes = {
        let FileSource::Path(path) = &file.source;
        let path = path.clone();
        blocking(move || std::fs::read(path))
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?
    };
    surface_from_bytes(bytes, format).await
}

async fn surface_from_bytes(
    bytes: Vec<u8>,
    format: Option<TextFormat>,
) -> Result<LoadedSurface, String> {
    match format {
        Some(format) => processing::text(bytes, format)
            .await
            .map(|surface| LoadedSurface::text(surface.into())),
        None => Ok(LoadedSurface::binary(bytes.into()).await),
    }
}

#[cfg(target_arch = "wasm32")]
fn browser_drafts(files: impl IntoIterator<Item = (String, web_sys::File)>) -> Vec<FileDraft> {
    files
        .into_iter()
        .filter(|(name, _)| file_paths::is_loadable_display_name(name))
        .map(|(name, file)| {
            (
                file_paths::normalize_display_path(&name),
                file.size() as u64,
                FileSource::Browser(file),
            )
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
async fn native_drafts(paths: Vec<std::path::PathBuf>) -> Result<Vec<FileDraft>, String> {
    blocking(move || {
        let mut queue = paths
            .into_iter()
            .map(|path| {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                (name, path)
            })
            .collect::<Vec<_>>();
        let mut files = Vec::new();
        while let Some((name, path)) = queue.pop() {
            let error = |error: std::io::Error| format!("{}: {error}", path.display());
            let metadata = std::fs::symlink_metadata(&path).map_err(error)?;
            if metadata.is_dir() {
                for entry in std::fs::read_dir(&path).map_err(error)? {
                    let entry = entry.map_err(error)?;
                    queue.push((
                        format!("{name}/{}", entry.file_name().to_string_lossy()),
                        entry.path(),
                    ));
                }
            } else if metadata.is_file() && file_paths::is_loadable_display_name(&name) {
                files.push((name, metadata.len(), FileSource::Path(path)));
            }
        }
        Ok(files)
    })
    .await
    .map_err(|error| error.to_string())?
}

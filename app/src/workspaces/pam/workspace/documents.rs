use super::*;

impl PamWorkspace {
    fn loaded(self, result: Result<Option<LoadedPam>, String>) {
        batch(|| {
            self.file_busy.set(false);
            match result {
                Ok(Some(loaded)) => {
                    let preferences = self.preferences();
                    self.append(
                        EditorTab::from_document(
                            self.next_id.get(),
                            loaded.document,
                            loaded.loaded_images,
                            loaded.original_pam_bytes,
                            &preferences,
                            Vec::new(),
                        ),
                        preferences.autoplay,
                    );
                    log_file_outcome("Open PAM", true);
                }
                Ok(None) => {}
                Err(error) => {
                    log_file_outcome("Open PAM", false);
                    self.error(error);
                }
            }
        });
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        self.file_busy.set(true);
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let result = read_extracted(files);
            #[cfg(not(target_arch = "wasm32"))]
            let result = blocking(move || read_extracted(files))
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result);
            self.loaded(result.map(Some));
        });
    }

    pub(in crate::workspaces::pam) fn open(self, directory: bool) {
        if self.busy.get() {
            return;
        }
        self.file_busy.set(true);
        #[cfg(target_arch = "wasm32")]
        match crate::platform::files::web::pick_filtered(
            ".pam,.json,.yaml,.yml,.toml,.png",
            directory,
        ) {
            Ok(pick) => self.task(async move {
                let files = pick
                    .await
                    .into_iter()
                    .map(crate::platform::files::web::named_file)
                    .collect();
                self.loaded(read_browser(files).await);
            }),
            Err(error) => self.loaded(Err(error)),
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dialog = FileDialog::new();
            let pick = if directory {
                dialog.open_folders()
            } else {
                dialog
                    .filter(FileFilter::new(
                        "PAM / JSON / YAML / TOML / PNG",
                        PAM_EXTENSIONS.iter().copied(),
                    ))
                    .open_files()
            };
            self.task(async move {
                let result = match pick.await {
                    Ok(paths) if paths.is_empty() => Ok(None),
                    Ok(paths) => read_native(paths).await,
                    Err(error) => Err(error),
                };
                self.loaded(result);
            });
        }
    }

    pub(crate) fn open_selected(self, files: Vec<crate::platform::files::SelectedFile>) {
        if self.busy.get_untracked() || files.is_empty() {
            return;
        }
        self.file_busy.set(true);
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let result = read_browser(
                files
                    .into_iter()
                    .map(crate::platform::files::web::named_file)
                    .collect(),
            )
            .await;
            #[cfg(not(target_arch = "wasm32"))]
            let result = read_native(files).await;
            self.loaded(result);
        });
    }

    #[cfg(target_arch = "wasm32")]
    pub(in crate::workspaces::pam) fn drop_browser(
        self,
        files: crate::platform::files::web::DroppedFiles,
    ) {
        if !self.busy.get() {
            self.file_busy.set(true);
            self.task(async move {
                let result = match files.named().await {
                    Ok(files) => read_browser(files).await,
                    Err(error) => Err(error),
                };
                self.loaded(result);
            });
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(in crate::workspaces::pam) fn drop_native(self, event: &FileDropEvent) {
        self.drag_over.set(false);
        if self.busy.get() {
            return;
        }
        let paths = event
            .uris
            .iter()
            .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
            .collect::<Vec<_>>();
        self.open_selected(paths);
    }

    pub(in crate::workspaces::pam) fn save(self, images: bool, locale: I18n) {
        if self.busy.get() {
            return;
        }
        let Some(tab) = self.active.get() else {
            return;
        };
        let action = if images { "Export sprites" } else { "Save PAM" };
        let (document, name, unchanged, loaded_images) = tab.model.with(|tab| {
            let kind = if images {
                ExportKind::ImagesZip
            } else {
                ExportKind::Pam
            };
            let name = export::file_name(tab, kind);
            let saved = tab.unchanged_pam_bytes();
            (tab.document.clone(), name, saved, tab.loaded_images)
        });
        if images && loaded_images == 0 {
            log_file_outcome(action, false);
            self.error(locale.pam("export_images_empty"));
            return;
        }
        self.file_busy.set(true);
        self.task(async move {
            let pam = document.clone();
            let encode = async move {
                if images {
                    pam_tool::processing::export_images(&pam, &AtomicBool::new(false))
                        .await
                        .map(Arc::<[u8]>::from)
                } else if let Some(unchanged) = unchanged {
                    Ok(unchanged)
                } else {
                    pam_editor_core::encode_pam_bytes(&pam.pam)
                        .map(Arc::<[u8]>::from)
                        .map_err(|err| err.to_string())
                }
            };
            #[cfg(target_arch = "wasm32")]
            let bytes = encode.await;
            #[cfg(not(target_arch = "wasm32"))]
            let bytes = blocking(move || pollster::block_on(encode))
                .await
                .map_err(|error| error.to_string())
                .and_then(|output| output);
            let result = match bytes {
                Ok(bytes) => save_bytes(&name, images, bytes.clone())
                    .await
                    .map(|saved| (saved, bytes)),
                Err(error) => Err(error),
            };
            batch(|| {
                self.file_busy.set(false);
                match result {
                    Ok((true, bytes)) => {
                        log_file_outcome(action, true);
                        if !images && tab.owner.is_live() {
                            tab.model.update(|tab| {
                                tab.saved_pam = document.pam.clone();
                                tab.original_pam_bytes = Some(bytes);
                                tab.never_saved = false;
                            });
                        }
                        let key = if images {
                            "export_images_complete"
                        } else {
                            "saved"
                        };
                        self.status
                            .set(Some((format!("{} · {name}", locale.pam(key)), false)));
                    }
                    Ok((false, _)) => {}
                    Err(error) => {
                        log_file_outcome(action, false);
                        self.error(error);
                    }
                }
            });
        });
    }
}

const PAM_EXTENSIONS: &[&str] = &["pam", "json", "yaml", "yml", "toml", "png"];
const MAX_INPUT_BYTES: u64 = 512 * 1024 * 1024;

fn log_file_outcome(action: &'static str, succeeded: bool) {
    // The on-screen status may name a path or show a detailed codec/IO error.
    let (level, outcome) = if succeeded {
        ("INFO", "succeeded")
    } else {
        ("ERROR", "failed")
    };
    push_application_log("PAM", level, "STATUS", format!("{action}: {outcome}"));
}

fn supported(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        PAM_EXTENSIONS
            .iter()
            .any(|candidate| ext.eq_ignore_ascii_case(candidate))
    })
}

fn file_budget(total: &mut u64, next: u64) -> Result<(), String> {
    *total = total.saturating_add(next);
    if *total > MAX_INPUT_BYTES {
        Err("PAM and its assets exceed the 512 MiB input limit".into())
    } else {
        Ok(())
    }
}

fn read_extracted(files: Vec<ToolFile>) -> Result<LoadedPam, String> {
    let mut total = 0;
    let mut inputs = Vec::with_capacity(files.len());
    for file in files {
        file_budget(&mut total, file.bytes.len() as u64)?;
        let (path, bytes) = file.into_bytes();
        inputs.push(InputFile::new(path, bytes));
    }
    load_pam_document(&inputs).map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
async fn read_browser(files: Vec<(String, web_sys::File)>) -> Result<Option<LoadedPam>, String> {
    if files.is_empty() {
        return Ok(None);
    }
    let mut bytes = 0;
    let mut inputs = Vec::new();
    for (path, file) in files {
        if !supported(&path) {
            continue;
        }
        file_budget(&mut bytes, file.size() as u64)?;
        let data = crate::platform::files::web::read_bytes(&file)
            .await
            .map_err(crate::platform::js_error)?;
        inputs.push(InputFile::new(path, data));
    }
    inputs.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    load_pam_document(&inputs)
        .map(Some)
        .map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
async fn read_native(paths: Vec<std::path::PathBuf>) -> Result<Option<LoadedPam>, String> {
    blocking(move || {
        let mut queue = paths;
        let mut inputs = Vec::new();
        let mut bytes = 0;
        while let Some(path) = queue.pop() {
            let error = |error: std::io::Error| format!("{}: {error}", path.display());
            let metadata = std::fs::symlink_metadata(&path).map_err(error)?;
            if metadata.is_dir() {
                for entry in std::fs::read_dir(&path).map_err(error)? {
                    queue.push(entry.map_err(error)?.path());
                }
            } else if metadata.is_file() && supported(&path.to_string_lossy()) {
                file_budget(&mut bytes, metadata.len())?;
                inputs.push(InputFile::new(
                    path.to_string_lossy(),
                    std::fs::read(&path).map_err(error)?,
                ));
            }
        }
        inputs.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        load_pam_document(&inputs)
            .map(Some)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

async fn save_bytes(name: &str, images: bool, bytes: Arc<[u8]>) -> Result<bool, String> {
    let (title, extensions) = if images {
        ("PNG ZIP", ["zip"])
    } else {
        ("PAM", ["pam"])
    };
    crate::platform::files::save_file(name, title, &extensions, bytes).await
}

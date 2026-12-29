use crate::platform::files::save_file;
use crate::{app_logs::push_application_log, file_io::log_file_name};
use crypt_data_tool::model::{CryptTab, SourceKind};
use lawnforge_handoff::ToolFile;
use nsh_core::prelude::*;

const LOG: &str = "CRYPT-DATA";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Normal,
    Warning,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Activity {
    Idle,
    Choosing,
    Reading,
    Transforming,
}

impl Activity {
    pub(super) fn shows_feedback(self) -> bool {
        matches!(self, Self::Reading | Self::Transforming)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CryptWorkspace {
    owner: Owner,
    pub(super) tabs: Signal<Vec<CryptTab>>,
    pub(super) active: Signal<Option<u64>>,
    next_id: Signal<u64>,
    pub(super) activity: Signal<Activity>,
    pub(super) status: Signal<Option<(String, Tone)>>,
    pub(super) drag_over: Signal<bool>,
}

type FileRead = Result<(String, Vec<u8>), String>;

impl crate::session::Session for CryptWorkspace {
    fn handoff_blocked(&self) -> bool {
        self.busy()
    }

    fn count(&self) -> usize {
        self.tabs.with(Vec::len)
    }
    fn documents(&self) -> Vec<crate::session::Document> {
        let workspace = *self;
        self.tabs.with(|tabs| {
            crate::session::ordered(tabs, self.active.get(), move |tab| {
                let id = tab.id;
                crate::session::Document::new(
                    tab.id,
                    tab.document.name.clone(),
                    tab.dirty(),
                    move || workspace.activate(id),
                )
            })
        })
    }
}

impl CryptWorkspace {
    pub(crate) fn new() -> Self {
        Self {
            owner: Owner::current(),
            tabs: signal(Vec::new()),
            active: signal(None),
            next_id: signal(1),
            activity: signal(Activity::Idle),
            status: signal(None),
            drag_over: signal(false),
        }
    }

    pub(super) fn tab(self, id: u64) -> Option<CryptTab> {
        self.tabs
            .with(|tabs| tabs.iter().find(|tab| tab.id == id).cloned())
    }

    pub(super) fn edit(self, id: u64, change: impl FnOnce(&mut CryptTab)) {
        if self.busy() {
            return;
        }
        self.tabs.update(|tabs| {
            if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == id) {
                change(tab);
            }
        });
    }

    pub(super) fn status(self, message: impl Into<String>, tone: Tone) {
        self.status.set(Some((message.into(), tone)));
    }

    pub(super) fn busy(self) -> bool {
        self.activity.get() != Activity::Idle
    }

    fn begin_read(self, count: usize) {
        if count > 0 {
            batch(|| {
                self.activity.set(Activity::Reading);
                self.status(
                    nsh_core::t!("converter.analyzing", count = count),
                    Tone::Normal,
                );
            });
        }
    }

    fn append(self, files: Vec<FileRead>) {
        let mut opened = Vec::new();
        let mut errors = Vec::new();
        for result in files {
            match result {
                Ok((name, bytes)) => {
                    let id = self.next_id.get();
                    self.next_id.set(id.wrapping_add(1).max(1));
                    let tab = CryptTab::new(id, name, bytes);
                    let name = log_file_name(&tab.document.name);
                    let kind = nsh_core::t!(tab.document.source_kind.label_key());
                    push_application_log(LOG, "INFO", "OPEN", format!("Opened {name} ({kind})"));
                    opened.push(tab);
                }
                Err(error) => {
                    push_application_log(LOG, "ERROR", "OPEN", "Could not read file");
                    errors.push(error);
                }
            }
        }
        let count = opened.len();
        batch(|| {
            if let Some(last) = opened.last() {
                self.active.set(Some(last.id));
            }
            self.tabs.update(|tabs| tabs.extend(opened));
            self.activity.set(Activity::Idle);
            match (count, errors.len()) {
                (0, 0) => {}
                (0, _) => self.status(errors.join("\n"), Tone::Error),
                (_, 0) => self.status(nsh_core::t!("common.opened", opened = count), Tone::Normal),
                (_, failed) => self.status(
                    nsh_core::t!("common.opened-failed", count = count, failed = failed),
                    Tone::Warning,
                ),
            }
        });
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        if files.is_empty() || self.activity.get_untracked() != Activity::Idle {
            return;
        }
        self.append(
            files
                .into_iter()
                .map(|file| {
                    let name = file.leaf_name().to_owned();
                    let (_, bytes) = file.into_bytes();
                    Ok((name, bytes))
                })
                .collect(),
        );
    }

    pub(super) fn activate(self, id: u64) {
        if !self.busy() {
            self.active.set(Some(id));
            self.status.set(None);
        }
    }

    pub(crate) fn open_selected(self, files: Vec<crate::platform::files::SelectedFile>) {
        if self.busy() || files.is_empty() {
            return;
        }
        self.read(files);
    }

    fn read(self, files: Vec<crate::platform::files::SelectedFile>) {
        self.begin_read(files.len());
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let results = read_browser_files(files).await;
            #[cfg(not(target_arch = "wasm32"))]
            let results = read_paths(files).await;
            self.append(results);
        });
    }

    pub(crate) fn open(self) {
        if self.busy() {
            return;
        }
        self.activity.set(Activity::Choosing);
        let selection = crate::platform::files::pick_files("", true);
        self.task(async move {
            match selection.await {
                Ok(files) if files.is_empty() => self.activity.set(Activity::Idle),
                Ok(files) => self.read(files),
                Err(error) => self.append(vec![Err(error)]),
            }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn drop_files(self, event: &FileDropEvent) {
        self.drag_over.set(false);
        self.open_selected(
            event
                .uris
                .iter()
                .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
                .collect(),
        );
    }

    pub(super) fn close(self, id: u64) {
        if self.busy() {
            return;
        }
        batch(|| {
            crate::session::close_by(self.tabs, self.active, id, |tab| tab.id);
            self.status.set(None);
        });
    }

    pub(super) fn process(self, id: u64) {
        let Some(tab) = self.tab(id).filter(|_| !self.busy()) else {
            return;
        };
        let kind = tab.document.source_kind;
        let operation = nsh_core::t!(kind.operation_key());
        let action = match kind {
            SourceKind::Raw => "ENCRYPT",
            SourceKind::Wrapped => "DECRYPT",
        };
        let name = log_file_name(&tab.document.name);
        let source_len = tab.document.source.len();
        batch(|| {
            self.activity.set(Activity::Transforming);
            self.status(
                nsh_core::t!(
                    "converter.working",
                    operation = operation,
                    name = tab.document.name
                ),
                Tone::Normal,
            );
        });
        self.task(async move {
            let result = tab.transform().await;
            batch(|| {
                self.activity.set(Activity::Idle);
                match result {
                    Ok(bytes) => {
                        push_application_log(
                            LOG,
                            "INFO",
                            action,
                            format!("Processed {name} ({source_len} -> {} bytes)", bytes.len()),
                        );
                        if kind == SourceKind::Raw && source_len < tab.limit {
                            self.status(nsh_core::t!("converter.passed"), Tone::Warning);
                        } else {
                            self.status(
                                nsh_core::t!("converter.done", operation = operation),
                                Tone::Normal,
                            );
                        }
                        self.edit(id, |current| current.set_result(bytes, tab.key, tab.limit));
                    }
                    Err(error) => {
                        push_application_log(
                            LOG,
                            "ERROR",
                            action,
                            format!("Process {name} failed"),
                        );
                        self.status(
                            nsh_core::t!("converter.failed", operation = operation, error = error),
                            Tone::Error,
                        );
                    }
                }
            });
        });
    }

    pub(super) fn export(self, id: u64) {
        let Some(tab) = self.tab(id).filter(|tab| !tab.dirty() && !self.busy()) else {
            return;
        };
        let name = tab.output_name();
        let Some(bytes) = tab.result else { return };
        let (filter, extensions): (String, &[&str]) = match tab.document.source_kind {
            SourceKind::Raw => (nsh_core::t!("converter.crypt-file"), &["cdat"]),
            SourceKind::Wrapped => (nsh_core::t!("converter.decrypted-file"), &[]),
        };
        self.task(async move {
            match save_file(&name, &filter, extensions, bytes).await {
                Ok(true) => {
                    let logged = log_file_name(&name);
                    push_application_log(LOG, "INFO", "EXPORT", format!("Exported {logged}"));
                    self.status(nsh_core::t!("common.exported", name = name), Tone::Normal);
                }
                Ok(false) => {}
                Err(error) => {
                    let logged = log_file_name(&name);
                    push_application_log(LOG, "ERROR", "EXPORT", format!("Export {logged} failed"));
                    self.status(error, Tone::Error);
                }
            }
        });
    }

    fn task(self, future: impl Future<Output = ()> + 'static) {
        self.owner.run(|| {
            drop(spawn(future));
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn read_paths(paths: Vec<std::path::PathBuf>) -> Vec<FileRead> {
    let results = blocking(move || {
        paths
            .into_iter()
            .map(crate::platform::files::read_path)
            .collect::<Vec<_>>()
    })
    .await;
    match results {
        Ok(files) => files
            .into_iter()
            .map(|file| file.map_err(crate::i18n::Message::resolve))
            .collect(),
        Err(error) => vec![Err(nsh_core::t!("common.read-error", error = error))],
    }
}

#[cfg(target_arch = "wasm32")]
async fn read_browser_files(files: Vec<web_sys::File>) -> Vec<FileRead> {
    let mut results = Vec::with_capacity(files.len());
    for file in files {
        let name = file.name();
        let result = crate::platform::files::web::read_bytes(&file).await;
        results.push(match result {
            Ok(bytes) => Ok((name, bytes)),
            Err(error) => Err(nsh_core::t!(
                "common.unreadable",
                name = name,
                error = format!("{:?}", error)
            )),
        });
    }
    results
}

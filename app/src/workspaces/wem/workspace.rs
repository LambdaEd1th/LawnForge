use super::playback::{Playback, Source};
use crate::workspaces::diagnostics::task_error;
use std::sync::Arc;

use lawnforge_handoff::{EntryFile, ToolFile};
use nsh_core::{
    element::{Stored, create_root, stored},
    prelude::*,
};
use wem_tool::model;
use wem_tool::processing::{self, AudioInfo, ExportTarget};

use crate::{
    app_logs::push_application_log,
    file_io::{FileIo, Tone},
    platform::files::{Input, SelectedFile},
};

const ACCEPT: &str = ".wem,.wav,.ogg,.oga,.opus,.m4a,.mp4,.aac,audio/*";

pub(super) struct Document {
    pub file: EntryFile,
    pub info: AudioInfo,
    pub warning: Option<wem_tool::codec::AudioWarning>,
}

#[derive(Clone)]
pub(super) struct Converted {
    pub name: String,
    pub bytes: Arc<[u8]>,
}

impl PartialEq for Converted {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.bytes, &other.bytes) && self.name == other.name
    }
}

#[derive(Clone, Copy)]
pub(super) struct Tab {
    id: u64,
    owner: Owner,
    pub document: Stored<Arc<Document>>,
    pub playback: Playback,
    pub target: Signal<ExportTarget>,
    pub output: Signal<Option<Converted>>,
}

impl PartialEq for Tab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Tab {
    pub fn id(self) -> u64 {
        self.id
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Workspace {
    pub(super) io: FileIo,
    pub(super) tabs: Signal<Vec<Tab>>,
    pub(super) active: Signal<Option<Tab>>,
    owner: Owner,
    next: Signal<u64>,
}

impl crate::session::Session for Workspace {
    fn handoff_blocked(&self) -> bool {
        self.io.busy.get()
    }

    fn count(&self) -> usize {
        self.tabs.with(Vec::len)
    }
    fn documents(&self) -> Vec<crate::session::Document> {
        let workspace = *self;
        self.tabs.with(|tabs| {
            crate::session::ordered(tabs, self.active.get().map(|tab| tab.id), move |tab| {
                let tab = *tab;
                crate::session::Document::new(
                    tab.id,
                    tab.document.with(|doc| doc.file.name.clone()),
                    false,
                    move || workspace.activate(tab),
                )
            })
        })
    }
}

impl Workspace {
    pub fn new() -> Self {
        let tabs = signal(Vec::<Tab>::new());
        cleanup(move || {
            for tab in tabs.get_untracked() {
                tab.owner.dispose();
            }
        });
        Self {
            io: FileIo::new(),
            tabs,
            active: signal(None),
            owner: Owner::current(),
            next: signal(1),
        }
    }

    pub(super) fn choose(self) {
        self.io.pick(ACCEPT, move |files| self.drop_files(files));
    }

    pub fn drop_files(self, files: Vec<SelectedFile>) {
        self.open(files.into_iter().map(Input::Selected).collect());
    }

    pub fn open_extracted(self, files: Vec<ToolFile>) {
        self.open(files.into_iter().map(Input::Extracted).collect());
    }

    fn open(self, files: Vec<Input>) {
        if files.is_empty() || !self.io.begin(nsh_core::t!("wem.reading")) {
            return;
        }
        self.io.task(async move {
            let mut count = 0;
            let mut preview_warning = false;
            let mut errors = Vec::new();
            for file in files {
                let result: Result<_, String> = async {
                    // A WEM document never edits the source. Keep the archive's
                    // shared allocation, even when its own tab is still open.
                    let file = EntryFile::from(match file {
                        Input::Extracted(mut entry) => {
                            entry.name = entry.leaf_name().to_owned();
                            entry
                        }
                        selected => {
                            let file = selected.bytes().await?;
                            ToolFile::new(file.name, file.bytes)
                        }
                    });
                    let prepared = processing::prepare_shared(file.name.clone(), file.clone())
                        .await
                        .map_err(task_error)
                        .map_err(|error| {
                            nsh_core::t!("common.open-failed", name = file.name, error = error)
                        })?;
                    let document = Document {
                        file,
                        info: prepared.info,
                        warning: prepared.warning,
                    };
                    Ok((
                        document,
                        Source::prepare(prepared.playback, prepared.playback_mime).await,
                    ))
                }
                .await;
                match result {
                    Ok((document, playback)) => {
                        preview_warning |= document.warning.is_some() || playback.is_err();
                        push_application_log(
                            "WEM",
                            "INFO",
                            "OPEN",
                            format!("Opened {} ({})", document.file.name, document.info.codec),
                        );
                        self.append(document, playback);
                        count += 1;
                    }
                    Err(error) => {
                        push_application_log("WEM", "ERROR", "OPEN", &error);
                        errors.push(error);
                    }
                }
            }
            batch(|| {
                self.io.busy.set(false);
                let summary = nsh_core::t!("wem.opened", count = count);
                if errors.is_empty() {
                    if preview_warning {
                        self.io.notice(summary, Tone::Warning);
                    } else if count == 1 {
                        self.io.notice(nsh_core::t!("wem.loaded"), Tone::Normal);
                    } else {
                        self.io.notice(summary, Tone::Normal);
                    }
                } else if count == 0 {
                    self.io.notice(errors.join("；"), Tone::Error);
                } else {
                    self.io
                        .notice(format!("{summary} {}", errors.join("；")), Tone::Warning);
                }
            });
        });
    }

    fn append(self, document: Document, playback: Result<Source, String>) {
        let id = self.next.get_untracked();
        self.next.set(id.wrapping_add(1).max(1));
        let (_, tab) = self.owner.run(|| {
            create_root(|| Tab {
                id,
                owner: Owner::current(),
                document: stored(Arc::new(document)),
                playback: Playback::new(playback),
                target: signal(ExportTarget::Automatic),
                output: signal(None),
            })
        });
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.activate(tab);
        });
    }

    pub(super) fn activate(self, tab: Tab) {
        if self.active.get_untracked() != Some(tab) {
            self.pause();
            self.active.set(Some(tab));
        }
    }

    pub fn pause(self) {
        if let Some(tab) = self.active.get_untracked() {
            tab.playback.pause();
        }
    }

    pub(super) fn close(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        tab.playback.pause();
        batch(|| {
            crate::session::close(self.tabs, self.active, tab);
            self.io.status.set(None);
        });
        crate::session::dispose_tab(tab.owner);
    }

    pub(super) fn select_target(self, tab: Tab, target: ExportTarget) {
        if self.io.busy.get_untracked() || tab.target.get_untracked() == target {
            return;
        }
        batch(|| {
            tab.target.set(target);
            tab.output.set(None);
            self.io.status.set(None);
        });
    }

    pub(super) fn convert(self, tab: Tab) {
        let document = tab.document.get();
        let target = tab.target.get_untracked();
        if !model::available_targets(&document.info).contains(&target)
            || !self.io.begin(nsh_core::t!("wem.processing"))
        {
            return;
        }
        tab.output.set(None);
        self.io.task(async move {
            let result = if let Some(name) =
                wem_tool::codec::wav_preview_name(&document.file.name, &document.info, target)
                && let Some(data) = tab.playback.preview_wav().await
            {
                Ok(processing::ConvertedAudio {
                    name,
                    data,
                    mime: "audio/wav".into(),
                })
            } else {
                processing::convert_shared(
                    document.file.name.clone(),
                    document.file.clone(),
                    target,
                )
                .await
                .map_err(task_error)
            };
            batch(|| {
                self.io.busy.set(false);
                match result {
                    Ok(output) => {
                        push_application_log(
                            "WEM",
                            "INFO",
                            "CONVERT",
                            format!(
                                "Converted {} -> {} ({} bytes)",
                                document.file.name,
                                output.name,
                                output.data.len()
                            ),
                        );
                        tab.output.set(Some(Converted {
                            name: output.name,
                            bytes: output.data.into(),
                        }));
                        self.io.notice(nsh_core::t!("wem.complete"), Tone::Normal);
                    }
                    Err(error) => {
                        push_application_log("WEM", "ERROR", "CONVERT", &error);
                        self.io.notice(error, Tone::Error);
                    }
                }
            });
        });
    }

    pub(super) fn export(self, tab: Tab) {
        if let Some(output) = tab.output.get_untracked() {
            self.io
                .export(output.name, "Audio", &[], output.bytes, || {});
        }
    }
}

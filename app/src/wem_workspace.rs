use std::sync::Arc;

use lawnforge_handoff::ToolFile;
use nsh_core::{
    element::{Stored, create_root, stored},
    prelude::*,
};
use wem_audio_worker::{AudioInfo, ConvertRequest, ExportTarget, PrepareRequest};
use wem_tool::{model, processing};

use crate::{
    app_logs::push_application_log,
    file_io::{FileIo, Tone},
    platform::files::{Input, SelectedFile},
    wem_playback::{Playback, Source},
};

const ACCEPT: &str = ".wem,.wav,.ogg,.oga,.m4a,.mp4,.aac,audio/*";

pub(super) struct Document {
    pub name: String,
    pub info: AudioInfo,
    pub warning: Option<String>,
    bytes: Arc<[u8]>,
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
pub(super) struct Workspace {
    pub io: FileIo,
    pub tabs: Signal<Vec<Tab>>,
    pub active: Signal<Option<Tab>>,
    owner: Owner,
    next: Signal<u64>,
}

impl crate::session::Session for Workspace {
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
                    tab.document.with(|doc| doc.name.clone()),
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

    pub fn choose(self) {
        self.io.pick(ACCEPT, move |files| self.drop_files(files));
    }

    pub fn drop_files(self, files: Vec<SelectedFile>) {
        self.open(files.into_iter().map(Input::Selected).collect());
    }

    pub fn open_extracted(self, files: Vec<ToolFile>) {
        self.open(files.into_iter().map(Input::Extracted).collect());
    }

    fn open(self, files: Vec<Input>) {
        if files.is_empty() || !self.io.begin("正在读取音频…") {
            return;
        }
        self.io.task(async move {
            let mut count = 0;
            let mut preview_warning = false;
            let mut errors = Vec::new();
            for file in files {
                let result: Result<_, String> = async {
                    let file = file.bytes().await?;
                    let prepared = processing::prepare_audio(PrepareRequest {
                        name: file.name.clone(),
                        data: file.bytes.clone(),
                    })
                    .await
                    .map_err(|error| format!("{}：{error}", file.name))?;
                    let document = Document {
                        name: file.name,
                        info: prepared.info.clone(),
                        warning: prepared.warning.clone(),
                        bytes: file.bytes.into(),
                    };
                    Ok((document, Source::prepare(prepared).await))
                }
                .await;
                match result {
                    Ok((document, playback)) => {
                        preview_warning |= document.warning.is_some() || playback.is_err();
                        push_application_log(
                            "WEM",
                            "INFO",
                            "OPEN",
                            format!("Opened {} ({})", document.name, document.info.codec),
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
                let summary = format!("已打开 {count} 个音频。");
                if errors.is_empty() {
                    if preview_warning {
                        self.io.notice(summary, Tone::Warning);
                    } else if count == 1 {
                        self.io.notice("音频已就绪，可以播放或转换。", Tone::Normal);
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

    pub fn activate(self, tab: Tab) {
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

    pub fn close(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        tab.playback.pause();
        batch(|| {
            let mut successor = None;
            self.tabs.update(|tabs| {
                if let Some(index) = tabs.iter().position(|other| *other == tab) {
                    tabs.remove(index);
                    successor = tabs.get(index).or_else(|| tabs.last()).copied();
                }
            });
            if self.active.get_untracked() == Some(tab) {
                self.active.set(successor);
            }
            self.io.status.set(None);
        });
        after_answer(move || tab.owner.dispose());
    }

    pub fn select_target(self, tab: Tab, target: ExportTarget) {
        if self.io.busy.get_untracked() || tab.target.get_untracked() == target {
            return;
        }
        batch(|| {
            tab.target.set(target);
            tab.output.set(None);
            self.io.status.set(None);
        });
    }

    pub fn convert(self, tab: Tab) {
        let document = tab.document.get();
        let target = tab.target.get_untracked();
        if !model::available_targets(&document.info)
            .iter()
            .any(|choice| choice.target == target)
            || !self.io.begin("正在转换音频…")
        {
            return;
        }
        tab.output.set(None);
        self.io.task(async move {
            let result = processing::convert_audio(ConvertRequest {
                name: document.name.clone(),
                data: document.bytes.to_vec(),
                target,
            })
            .await;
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
                                document.name,
                                output.name,
                                output.data.len()
                            ),
                        );
                        tab.output.set(Some(Converted {
                            name: output.name,
                            bytes: output.data.into(),
                        }));
                        self.io.notice("转换完成，可以导出文件。", Tone::Normal);
                    }
                    Err(error) => {
                        push_application_log("WEM", "ERROR", "CONVERT", &error);
                        self.io.notice(error, Tone::Error);
                    }
                }
            });
        });
    }

    pub fn export(self, tab: Tab) {
        if let Some(output) = tab.output.get_untracked() {
            self.io
                .export(output.name, "Audio", &[], output.bytes, || {});
        }
    }
}

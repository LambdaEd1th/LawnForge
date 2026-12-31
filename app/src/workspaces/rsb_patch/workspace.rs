use crate::workspaces::diagnostics::task_error;
use std::{rc::Rc, sync::Arc};

use lawnforge_handoff::ToolFile;
use nsh_core::{element::create_root, prelude::*};
use rsb_patch_tool::processing::{
    self, ApplyRequest, CreateRequest, InspectRequest, PatchMode, PatchSummary,
};

use crate::{
    app_logs::push_application_log,
    file_io::{ExportOutcome, FileIo, Tone, log_file_name},
    platform::files::{Input as OpenInput, SelectedFile, read_file, save_file},
};

pub const PATCH_ACCEPT: &str = ".rsbpatch,.rsbp,.patch";
pub const ARCHIVE_ACCEPT: &str = ".rsb,.obb";
pub const RECORD_PAGE: usize = 500;
const LOG: &str = "RSBP";

#[derive(Clone)]
struct Document {
    summary: Arc<PatchSummary>,
    bytes: Arc<[u8]>,
    created_mode: Option<PatchMode>,
}

impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.summary, &other.summary)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Tab {
    pub id: u64,
    owner: Owner,
    document: Signal<Document>,
    pub query: Signal<String>,
    pub changed: Signal<Option<bool>>,
    pub selected: Signal<Option<usize>>,
    pub limit: Signal<usize>,
}

impl Tab {
    pub fn summary(self) -> Arc<PatchSummary> {
        self.document.with(|doc| doc.summary.clone())
    }
}

#[derive(Clone)]
pub struct Input(Rc<InputFile>);

struct InputFile {
    name: String,
    size: u64,
    data: InputData,
}

enum InputData {
    Selected(SelectedFile),
    Memory(Arc<[u8]>),
}

impl PartialEq for Input {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Input {
    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn size(&self) -> u64 {
        self.0.size
    }

    async fn read(self) -> Result<(String, Vec<u8>), String> {
        match &self.0.data {
            InputData::Selected(file) => read_file(file.clone()).await,
            InputData::Memory(bytes) => Ok((self.0.name.clone(), bytes.to_vec())),
        }
    }

    async fn selected(file: SelectedFile) -> Result<Self, String> {
        #[cfg(target_arch = "wasm32")]
        let (name, size) = (file.name(), file.size() as u64);
        #[cfg(not(target_arch = "wasm32"))]
        let (name, size) = {
            let path = file.clone();
            blocking(move || {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                std::fs::metadata(path)
                    .map(|metadata| (name.clone(), metadata.len()))
                    .map_err(|err| (name, err))
            })
            .await
            .map_err(|err| err.to_string())?
            .map_err(|(name, err)| nsh_core::t!("patch.failed", name = name, err = err))?
        };
        Ok(Self(Rc::new(InputFile {
            name,
            size,
            data: InputData::Selected(file),
        })))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Workflow {
    Create,
    Apply,
}

#[derive(Clone, Copy)]
pub struct Draft {
    pub workflow: Signal<Option<Workflow>>,
    pub before: Signal<Option<Input>>,
    pub other: Signal<Option<Input>>,
    pub mode: Signal<PatchMode>,
}

#[derive(Clone, Copy)]
pub struct Workspace {
    pub io: FileIo,
    pub tabs: Signal<Vec<Tab>>,
    pub active: Signal<Option<Tab>>,
    pub show_details: Signal<bool>,
    pub draft: Draft,
    owner: Owner,
    next: Signal<u64>,
}

impl crate::session::Session for Workspace {
    fn handoff_blocked(&self) -> bool {
        self.io.busy.get() || self.draft.workflow.with(Option::is_some)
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
                    tab.summary().name.clone(),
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
            show_details: signal(true),
            draft: Draft {
                workflow: signal(None),
                before: signal(None),
                other: signal(None),
                mode: signal(PatchMode::default()),
            },
            owner: Owner::current(),
            next: signal(1),
        }
    }

    pub(crate) fn activate(self, tab: Tab) {
        self.active.set(Some(tab));
        if !self.io.busy.get_untracked() {
            self.io.status.set(None);
        }
    }

    pub fn choose(self) {
        self.io.pick(PATCH_ACCEPT, move |files| self.open(files));
    }

    pub fn open(self, files: Vec<SelectedFile>) {
        self.load(files.into_iter().map(OpenInput::Selected).collect());
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        self.load(files.into_iter().map(OpenInput::Extracted).collect());
    }

    fn load(self, files: Vec<OpenInput>) {
        if files.is_empty()
            || self.draft.workflow.get_untracked().is_some()
            || !self.io.begin(nsh_core::t!("patch.checking"))
        {
            return;
        }
        self.io.task(async move {
            let mut opened = 0;
            let mut errors = Vec::new();
            for file in files {
                let result = async {
                    let file = file.bytes().await?;
                    processing::inspect_patch(InspectRequest {
                        name: file.name,
                        data: file.bytes,
                    })
                    .await
                    .map_err(task_error)
                }
                .await;
                match result {
                    Ok(patch) => {
                        let name = log_file_name(&patch.summary.name);
                        self.append(patch.summary, patch.data, None);
                        opened += 1;
                        push_application_log(LOG, "INFO", "OPEN", format!("Opened {name}"));
                    }
                    Err(err) => {
                        errors.push(err);
                        push_application_log(LOG, "ERROR", "OPEN", "Could not open patch");
                    }
                }
            }
            batch(|| {
                self.io.busy.set(false);
                if errors.is_empty() {
                    self.io
                        .notice(nsh_core::t!("patch.opened", opened = opened), Tone::Normal);
                } else {
                    let errors = errors.join("；");
                    if opened == 0 {
                        self.io.notice(errors, Tone::Error);
                    } else {
                        self.io.notice(
                            nsh_core::t!("patch.partial", opened = opened, errors = errors),
                            Tone::Warning,
                        );
                    }
                }
            });
        });
    }

    fn append(self, summary: PatchSummary, bytes: Vec<u8>, created_mode: Option<PatchMode>) {
        let id = self.next.get_untracked();
        self.next.set(id + 1);
        let (_, tab) = self.owner.run(|| {
            create_root(|| Tab {
                id,
                owner: Owner::current(),
                document: signal(Document {
                    summary: Arc::new(summary),
                    bytes: bytes.into(),
                    created_mode,
                }),
                query: signal(String::new()),
                changed: signal(None),
                selected: signal(None),
                limit: signal(RECORD_PAGE),
            })
        });
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.active.set(Some(tab));
        });
    }

    pub fn close(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        batch(|| {
            crate::session::close(self.tabs, self.active, tab);
            self.io.status.set(None);
        });
        crate::session::dispose_tab(tab.owner);
    }

    pub fn export(self, tab: Tab) {
        let doc = tab.document.get_untracked();
        let name = log_file_name(&doc.summary.name);
        self.io.export_observed(
            doc.summary.name.clone(),
            "RSBP Patch",
            &["rsbpatch"],
            doc.bytes,
            move |outcome| match outcome {
                ExportOutcome::Saved => {
                    push_application_log(LOG, "INFO", "EXPORT", format!("Exported {name}"));
                }
                ExportOutcome::Failed => {
                    push_application_log(LOG, "ERROR", "EXPORT", "Could not export patch");
                }
            },
        );
    }

    pub(crate) fn start_create(self) {
        self.workflow(Workflow::Create, None);
    }

    pub fn workflow(self, workflow: Workflow, current: Option<Tab>) {
        if self.io.busy.get_untracked() {
            return;
        }
        let doc = current
            .filter(|_| workflow == Workflow::Apply)
            .map(|tab| tab.document.get_untracked());
        batch(|| {
            self.draft.before.set(None);
            self.draft.mode.set(
                doc.as_ref()
                    .and_then(|doc| doc.created_mode)
                    .unwrap_or_default(),
            );
            self.draft.other.set(doc.map(|doc| {
                Input(Rc::new(InputFile {
                    name: doc.summary.name.clone(),
                    size: doc.summary.container_size,
                    data: InputData::Memory(doc.bytes),
                }))
            }));
            self.io.status.set(None);
            self.draft.workflow.set(Some(workflow));
        });
    }

    fn clear_workflow(self) {
        self.draft.workflow.set(None);
        self.draft.before.set(None);
        self.draft.other.set(None);
    }

    pub fn cancel(self) {
        if !self.io.busy.get_untracked() {
            batch(|| {
                self.clear_workflow();
                self.io.status.set(None);
            });
        }
    }

    pub fn choose_input(self, slot: Signal<Option<Input>>, accept: &'static str) {
        self.io.pick_one(accept, move |file| {
            if !self.io.begin(nsh_core::t!("patch.reading")) {
                return;
            }
            self.io.task(async move {
                let result = Input::selected(file).await;
                batch(|| {
                    self.io.busy.set(false);
                    match result {
                        Ok(file) => {
                            slot.set(Some(file));
                            self.io.status.set(None);
                        }
                        Err(err) => self.io.notice(err, Tone::Error),
                    }
                });
            });
        });
    }

    pub fn submit(self) {
        let (Some(workflow), Some(before), Some(other)) = (
            self.draft.workflow.get_untracked(),
            self.draft.before.get_untracked(),
            self.draft.other.get_untracked(),
        ) else {
            return;
        };
        if !self.io.begin(match workflow {
            Workflow::Create => nsh_core::t!("patch.creating"),
            Workflow::Apply => nsh_core::t!("patch.rebuilding"),
        }) {
            return;
        }
        let mode = self.draft.mode.get_untracked();
        let (action, error_log) = match workflow {
            Workflow::Create => ("CREATE", "Could not create patch"),
            Workflow::Apply => ("APPLY", "Could not rebuild or export archive"),
        };
        self.io.task(async move {
            let result: Result<Option<String>, String> = async {
                let (before_name, before) = before.read().await?;
                let (other_name, other) = other.read().await?;
                match workflow {
                    Workflow::Create => {
                        let created = processing::create_patch(CreateRequest {
                            before_name,
                            before,
                            after_name: other_name,
                            after: other,
                            mode,
                        })
                        .await
                        .map_err(task_error)?;
                        self.append(created.summary, created.data, Some(mode));
                        let name = log_file_name(&created.name);
                        push_application_log(LOG, "INFO", action, format!("Created {name}"));
                        Ok(Some(nsh_core::t!("patch.created", name = created.name)))
                    }
                    Workflow::Apply => {
                        let applied = processing::apply_patch(ApplyRequest {
                            before_name,
                            before,
                            patch_name: other_name,
                            patch: other,
                            mode,
                        })
                        .await
                        .map_err(task_error)?;
                        let saved =
                            save_file(&applied.name, "RSB Archive", &["rsb"], applied.data).await?;
                        if saved {
                            let name = log_file_name(&applied.name);
                            push_application_log(
                                LOG,
                                "INFO",
                                action,
                                format!("Rebuilt and exported {name}"),
                            );
                        }
                        Ok(saved.then(|| nsh_core::t!("patch.exported", name = applied.name)))
                    }
                }
            }
            .await;
            batch(|| {
                self.io.busy.set(false);
                match result {
                    Ok(Some(message)) => {
                        self.clear_workflow();
                        self.io.notice(message, Tone::Normal);
                    }
                    Ok(None) => self.io.status.set(None),
                    Err(err) => {
                        // Codec/IO errors may contain paths or MD5 values. The
                        // active workflow still displays the detailed error.
                        push_application_log(LOG, "ERROR", action, error_log);
                        self.io.notice(err, Tone::Error);
                    }
                }
            });
        });
    }
}

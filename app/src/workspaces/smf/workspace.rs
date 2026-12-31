use crate::workspaces::diagnostics::task_error;
use crate::{
    app_logs::push_application_log,
    file_io::{ExportOutcome, FileIo, Tone, log_file_name},
    platform::files::{Input, SelectedFile},
};
use lawnforge_handoff::ToolFile;
use nsh_core::{element::create_root, prelude::*};
use smf_tool::model::SmfTab;
use smf_tool::processing::{self, PrepareRequest, RebuildRequest};
use std::sync::Arc;

const LOG: &str = "SMF";

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Tab {
    pub(super) id: u64,
    owner: Owner,
    pub(super) model: Signal<SmfTab>,
}

#[derive(Clone, Copy)]
pub(crate) struct SmfWorkspace {
    pub(super) io: FileIo,
    owner: Owner,
    pub(super) tabs: Signal<Vec<Tab>>,
    pub(super) active: Signal<Option<Tab>>,
    next: Signal<u64>,
}

impl crate::session::Session for SmfWorkspace {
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
                    tab.model.with(|m| m.document.name.clone()),
                    tab.model.with(|m| m.dirty()),
                    move || workspace.activate(tab),
                )
            })
        })
    }
}

impl SmfWorkspace {
    pub(crate) fn new() -> Self {
        let tabs = signal(Vec::<Tab>::new());
        cleanup(move || {
            for tab in tabs.get_untracked() {
                tab.owner.dispose();
            }
        });
        Self {
            io: FileIo::new(),
            owner: Owner::current(),
            tabs,
            active: signal(None),
            next: signal(1),
        }
    }

    pub(super) fn activate(self, tab: Tab) {
        if !self.io.busy.get_untracked() {
            batch(|| {
                self.active.set(Some(tab));
                self.io.status.set(None);
            });
        }
    }

    pub(crate) fn choose(self) {
        self.io.pick("", move |files| self.load(files));
    }

    pub(crate) fn load(self, files: Vec<SelectedFile>) {
        self.load_inputs(files.into_iter().map(Input::Selected).collect());
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        self.load_inputs(files.into_iter().map(Input::Extracted).collect());
    }

    fn load_inputs(self, files: Vec<Input>) {
        if files.is_empty() || !self.io.begin(nsh_core::t!("common.opening")) {
            return;
        }
        self.io.task(async move {
            let mut opened = 0;
            let mut failures = Vec::new();
            for file in files {
                let file = match file.bytes().await {
                    Ok(file) => file,
                    Err(error) => {
                        push_application_log(LOG, "ERROR", "OPEN", "Could not read file");
                        failures.push(error);
                        continue;
                    }
                };
                let name = file.name;
                let logged = log_file_name(&name);
                match processing::prepare_document(PrepareRequest {
                    name: name.clone(),
                    data: file.bytes,
                })
                .await
                .map_err(task_error)
                {
                    Ok(document) => {
                        push_application_log(
                            LOG,
                            "INFO",
                            "OPEN",
                            format!("Opened {logged} ({})", document.payload_kind),
                        );
                        let id = self.next.get_untracked();
                        self.next.set(id + 1);
                        let (_, tab) = self.owner.run(|| {
                            create_root(|| Tab {
                                id,
                                owner: Owner::current(),
                                model: signal(SmfTab::new(id, document)),
                            })
                        });
                        batch(|| {
                            self.tabs.update(|tabs| tabs.push(tab));
                            self.active.set(Some(tab));
                        });
                        opened += 1;
                    }
                    Err(error) => {
                        push_application_log(LOG, "ERROR", "OPEN", format!("Open {logged} failed"));
                        failures.push(nsh_core::t!(
                            "common.open-failed",
                            name = name,
                            error = error
                        ));
                    }
                }
            }
            batch(|| {
                self.io.busy.set(false);
                let summary = nsh_core::t!("common.opened", opened = opened);
                if failures.is_empty() {
                    self.io.notice(summary, Tone::Normal);
                } else {
                    self.io.notice(
                        format!("{summary} {}", failures.join("；")),
                        if opened == 0 {
                            Tone::Error
                        } else {
                            Tone::Warning
                        },
                    );
                }
            });
        });
    }

    pub(super) fn close(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        batch(|| {
            crate::session::close(self.tabs, self.active, tab);
            self.io.status.set(None);
        });
        crate::session::dispose_tab(tab.owner);
    }

    pub(super) fn rebuild(self, tab: Tab) {
        if !self.io.begin(nsh_core::t!("converter.recompressing")) {
            return;
        }
        let snapshot = tab.model.get_untracked();
        let name = log_file_name(&snapshot.document.smf_name);
        self.io.task(async move {
            let result = processing::rebuild_document(RebuildRequest {
                payload: snapshot.document.payload.to_vec(),
                variant: snapshot.variant,
                compression_level: snapshot.compression_level,
            })
            .await
            .map_err(task_error);
            batch(|| {
                self.io.busy.set(false);
                match result {
                    Ok(rebuilt) => {
                        push_application_log(LOG, "INFO", "ENCODE", format!("Rebuilt {name}"));
                        tab.model.update(|model| {
                            let doc = Arc::make_mut(&mut model.document);
                            doc.encoded = rebuilt.encoded.into();
                            doc.metadata = rebuilt.metadata;
                            model.built_variant = snapshot.variant;
                            model.built_level = snapshot.compression_level;
                        });
                        self.io
                            .notice(nsh_core::t!("converter.recompressed"), Tone::Normal);
                    }
                    Err(error) => {
                        push_application_log(
                            LOG,
                            "ERROR",
                            "ENCODE",
                            format!("Rebuild {name} failed"),
                        );
                        self.io.notice(error, Tone::Error);
                    }
                }
            });
        });
    }

    pub(super) fn export(self, tab: Tab, what: Output) {
        let tab = tab.model.get_untracked();
        if tab.dirty() && !matches!(what, Output::Payload) {
            return;
        }
        let doc = &tab.document;
        let (name, title, extensions, data, kind) = match what {
            Output::Payload => (
                doc.payload_name.clone(),
                nsh_core::t!("converter.raw"),
                &[][..],
                doc.payload.clone(),
                "PAYLOAD",
            ),
            Output::Smf => (
                doc.smf_name.clone(),
                nsh_core::t!("converter.smf-file"),
                &["smf"][..],
                doc.encoded.clone(),
                "SMF",
            ),
            Output::Tag => (
                doc.tag_name.clone(),
                "SMF Tag".to_owned(),
                &["smf"][..],
                Arc::from(format!("{}\r\n", doc.metadata.md5).into_bytes()),
                "TAG",
            ),
        };
        let logged = log_file_name(&name);
        self.io.export_observed(
            name,
            title,
            extensions,
            data,
            move |outcome| match outcome {
                ExportOutcome::Saved => push_application_log(
                    LOG,
                    "INFO",
                    "EXPORT",
                    format!("Exported {logged} ({kind})"),
                ),
                ExportOutcome::Failed => {
                    push_application_log(LOG, "ERROR", "EXPORT", format!("Export {logged} failed"))
                }
            },
        );
    }
}

#[derive(Clone, Copy)]
pub(super) enum Output {
    Payload,
    Smf,
    Tag,
}

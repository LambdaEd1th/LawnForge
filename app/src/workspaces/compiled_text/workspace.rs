use crate::workspaces::diagnostics::task_error;
use std::sync::Arc;

use compiled_text_tool::model::{
    SourceKind, compiled_output_name, detect_source_kind, plain_output_name,
};
use compiled_text_tool::processing::{
    self, DecodeRequest, DocumentMetadata, EncodeRequest, HeaderVariant,
};
use lawnforge_handoff::ToolFile;
use nsh_core::{element::create_root, prelude::*};

use crate::{
    app_logs::push_application_log,
    file_io::{FileIo, Tone, log_file_name},
    platform::files::{SelectedFile, read_file},
};

const MAX_OUTPUT_BYTES: u64 = 512 * 1024 * 1024;
const LOG: &str = "COMPILED-TEXT";

#[derive(Clone, PartialEq)]
pub(super) struct Model {
    pub(super) name: String,
    pub(super) source: Arc<[u8]>,
    pub(super) kind: SourceKind,
    pub(super) seed: String,
    pub(super) variant: HeaderVariant,
    pub(super) level: u32,
    pub(super) invalid_utf8: bool,
    pub(super) encoded: Option<Arc<[u8]>>,
    pub(super) metadata: Option<DocumentMetadata>,
    revision: u64,
    encoded_revision: Option<u64>,
    output_pending: bool,
}

impl Model {
    pub(super) fn encoded_current(&self) -> bool {
        self.encoded.is_some() && self.encoded_revision == Some(self.revision)
    }

    pub(super) fn revise(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}

#[derive(Clone, Copy)]
pub(super) struct TextTab {
    pub(super) id: u64,
    owner: Owner,
    pub(super) model: Signal<Model>,
    /// Only changed when a new source surface is installed, never while typing.
    pub(super) initial: Signal<Option<SharedString>>,
    pub(super) text: Signal<SharedString>,
    saved: Signal<SharedString>,
}

impl PartialEq for TextTab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl TextTab {
    pub(super) fn dirty(self) -> bool {
        self.model.with(|model| model.output_pending) || self.text.get() != self.saved.get()
    }

    fn replace_text(self, text: Option<SharedString>) {
        let content = text.clone().unwrap_or_default();
        batch(|| {
            self.text.set(content.clone());
            self.saved.set(content);
            self.initial.set(text);
        });
    }

    pub(super) fn edit(self, text: &SharedString) {
        if self.text.with_untracked(|current| current == text) {
            return;
        }
        batch(|| {
            self.text.set(text.clone());
            self.model.update(|model| {
                model.revise();
                model.invalid_utf8 = false;
            });
        });
    }

    pub(super) fn set_seed(self, seed: &str) {
        self.model.update(|model| {
            if model.seed != seed && self.initial.with_untracked(Option::is_some) {
                model.revise();
            }
            model.seed = seed.to_owned();
        });
    }

    pub(super) fn set_variant(self, variant: HeaderVariant) {
        self.model.update(|model| {
            if model.variant != variant {
                model.variant = variant;
                model.revise();
            }
        });
    }

    pub(super) fn set_level(self, level: u32) {
        self.model.update(|model| {
            if model.level != level {
                model.level = level;
                model.revise();
            }
        });
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Confirmation {
    Close(TextTab),
    Reinterpret(TextTab, SourceKind),
}

#[derive(Clone, Copy)]
pub(crate) struct Workspace {
    pub(super) io: FileIo,
    owner: Owner,
    pub(super) tabs: Signal<Vec<TextTab>>,
    pub(super) active: Signal<Option<TextTab>>,
    pub(super) confirmation: Signal<Option<Confirmation>>,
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
                    tab.model.with(|doc| doc.name.clone()),
                    tab.dirty(),
                    move || workspace.active.set(Some(tab)),
                )
            })
        })
    }
}

impl Workspace {
    pub(crate) fn new() -> Self {
        let tabs = signal(Vec::<TextTab>::new());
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
            confirmation: signal(None),
        }
    }

    pub(super) fn choose(self) {
        self.io.pick("", move |files| self.load(files));
    }

    pub(crate) fn load(self, files: Vec<SelectedFile>) {
        if files.is_empty() || !self.io.begin(nsh_core::t!("common.reading")) {
            return;
        }
        self.io.task(async move {
            let mut count = 0;
            let mut failures = Vec::new();
            for file in files {
                match read_file(file).await {
                    Ok((name, bytes)) => {
                        self.append_opened(name, bytes);
                        count += 1;
                    }
                    Err(error) => failures.push(error),
                }
            }
            batch(|| {
                self.io.busy.set(false);
                let summary = nsh_core::t!("common.opened", opened = count);
                if failures.is_empty() {
                    self.io.notice(summary, Tone::Normal);
                } else {
                    self.io.notice(
                        format!("{summary} {}", failures.join("；")),
                        if count == 0 {
                            Tone::Error
                        } else {
                            Tone::Warning
                        },
                    );
                }
            });
        });
    }

    pub(crate) fn blank(self) {
        if self.io.busy.get_untracked() {
            return;
        }
        let name = format!("untitled-{}.txt", self.next.get_untracked());
        self.append(name.clone(), Vec::new());
        self.io
            .notice(nsh_core::t!("common.created", name = name), Tone::Normal);
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        batch(|| {
            for file in files {
                let name = file.leaf_name().to_owned();
                let (_, bytes) = file.into_bytes();
                self.append_opened(name.clone(), bytes);
                self.io.notice(
                    nsh_core::t!("common.from-archive", name = name),
                    Tone::Normal,
                );
            }
        });
    }

    fn append_opened(self, name: String, bytes: Vec<u8>) {
        let log_name = log_file_name(&name);
        let kind = self.append(name, bytes);
        push_application_log(
            LOG,
            "INFO",
            "OPEN",
            format!("Opened {log_name} ({})", nsh_core::t!(kind.label_key())),
        );
    }

    fn append(self, name: String, bytes: Vec<u8>) -> SourceKind {
        let kind = detect_source_kind(&name, &bytes);
        let is_plain = kind == SourceKind::Plain;
        let initial: Option<SharedString> =
            is_plain.then(|| String::from_utf8_lossy(&bytes).into_owned().into());
        let invalid_utf8 = is_plain && std::str::from_utf8(&bytes).is_err();
        let source: Arc<[u8]> = bytes.into();
        let encoded = (!is_plain).then(|| source.clone());
        let id = self.next.get_untracked();
        self.next.set(id + 1);
        let (_, tab) = self.owner.run(|| {
            create_root(|| TextTab {
                id,
                owner: Owner::current(),
                model: signal(Model {
                    name,
                    source,
                    kind,
                    seed: String::new(),
                    variant: HeaderVariant::Compact32,
                    level: 9,
                    invalid_utf8,
                    encoded,
                    metadata: None,
                    revision: 0,
                    encoded_revision: (!is_plain).then_some(0),
                    output_pending: false,
                }),
                text: signal(initial.clone().unwrap_or_default()),
                saved: signal(initial.clone().unwrap_or_default()),
                initial: signal(initial),
            })
        });
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.active.set(Some(tab));
        });
        kind
    }

    pub(super) fn request(self, change: Confirmation) {
        if self.io.busy.get_untracked() {
            return;
        }
        let tab = match change {
            Confirmation::Close(tab) => tab,
            Confirmation::Reinterpret(tab, kind) => {
                if tab.model.with_untracked(|model| model.kind == kind) {
                    return;
                }
                tab
            }
        };
        if tab.dirty() {
            self.confirmation.set(Some(change));
        } else {
            self.confirm(change);
        }
    }

    pub(super) fn confirm(self, change: Confirmation) {
        if self.io.busy.get_untracked() {
            return;
        }
        self.confirmation.set(None);
        match change {
            Confirmation::Close(tab) => self.close(tab),
            Confirmation::Reinterpret(tab, kind) => self.reinterpret(tab, kind),
        }
    }

    fn close(self, tab: TextTab) {
        batch(|| {
            crate::session::close(self.tabs, self.active, tab);
            self.io.status.set(None);
        });
        crate::session::dispose_tab(tab.owner);
    }

    fn reinterpret(self, tab: TextTab, kind: SourceKind) {
        let source = tab.model.with_untracked(|model| model.source.clone());
        let plain = kind == SourceKind::Plain;
        batch(|| {
            tab.model.update(|model| {
                model.kind = kind;
                model.revise();
                model.metadata = None;
                model.invalid_utf8 = plain && std::str::from_utf8(&source).is_err();
                model.encoded = (!plain).then(|| source.clone());
                model.encoded_revision = (!plain).then_some(model.revision);
                model.output_pending = false;
            });
            tab.replace_text(plain.then(|| String::from_utf8_lossy(&source).into_owned().into()));
            self.io.notice(
                nsh_core::t!("converter.switched", kind = nsh_core::t!(kind.label_key())),
                Tone::Normal,
            );
        });
    }

    pub(super) fn process(self, tab: TextTab) {
        let model = tab.model.get_untracked();
        if model.seed.is_empty() {
            return;
        }
        if tab.initial.with_untracked(Option::is_none) {
            self.decode(tab, model);
        } else {
            self.encode(tab, model);
        }
    }

    fn decode(self, tab: TextTab, model: Model) {
        if !self
            .io
            .begin(nsh_core::t!("converter.decoding", file = model.name))
        {
            return;
        }
        let name = log_file_name(&model.name);
        self.io.task(async move {
            let result = processing::decode_document(DecodeRequest {
                data: model.source.to_vec(),
                seed: model.seed,
                max_output_size: MAX_OUTPUT_BYTES,
                allow_base64_whitespace: true,
            })
            .await
            .map_err(task_error);
            batch(|| {
                self.io.busy.set(false);
                match result {
                    Ok(response) => {
                        push_application_log(
                            LOG,
                            "INFO",
                            "DECODE",
                            format!("Decoded {name} ({} bytes)", response.data.len()),
                        );
                        let invalid = std::str::from_utf8(&response.data).is_err();
                        tab.model.update(|model| {
                            model.invalid_utf8 = invalid;
                            model.variant = response.metadata.variant;
                            model.metadata = Some(response.metadata);
                            model.encoded_revision = Some(model.revision);
                        });
                        tab.replace_text(Some(
                            String::from_utf8_lossy(&response.data).into_owned().into(),
                        ));
                        if invalid {
                            self.io
                                .notice(nsh_core::t!("converter.decoded-utf8"), Tone::Warning);
                        } else {
                            self.io
                                .notice(nsh_core::t!("converter.decoded"), Tone::Normal);
                        }
                    }
                    Err(error) => {
                        push_application_log(
                            LOG,
                            "ERROR",
                            "DECODE",
                            format!("Decode {name} failed"),
                        );
                        self.io.notice(
                            nsh_core::t!("converter.decode-failed", error = error),
                            Tone::Error,
                        );
                    }
                }
            });
        });
    }

    fn encode(self, tab: TextTab, model: Model) {
        if !self
            .io
            .begin(nsh_core::t!("converter.encoding", file = model.name))
        {
            return;
        }
        let name = log_file_name(&model.name);
        let text = tab.text.get_untracked();
        self.io.task(async move {
            let result = processing::encode_document(EncodeRequest {
                data: text.as_bytes().to_vec(),
                seed: model.seed,
                variant: model.variant,
                compression_level: model.level,
            })
            .await
            .map_err(task_error);
            batch(|| {
                self.io.busy.set(false);
                match result {
                    Ok(response) => {
                        push_application_log(
                            LOG,
                            "INFO",
                            "ENCODE",
                            format!("Encoded {name} ({} bytes)", response.data.len()),
                        );
                        tab.model.update(|current| {
                            current.encoded = Some(response.data.into());
                            current.metadata = Some(response.metadata);
                            current.encoded_revision = Some(model.revision);
                            current.output_pending = true;
                        });
                        self.io
                            .notice(nsh_core::t!("converter.encoded"), Tone::Normal);
                    }
                    Err(error) => {
                        push_application_log(
                            LOG,
                            "ERROR",
                            "ENCODE",
                            format!("Encode {name} failed"),
                        );
                        self.io.notice(
                            nsh_core::t!("converter.encode-failed", error = error),
                            Tone::Error,
                        );
                    }
                }
            });
        });
    }

    pub(super) fn export(self, tab: TextTab, as_compiled: bool) {
        let model = tab.model.get_untracked();
        let text = tab.text.get_untracked();
        if as_compiled {
            if !model.encoded_current() {
                return;
            }
            let Some(bytes) = model.encoded else {
                return;
            };
            let name = compiled_output_name(&model.name);
            let logged = log_file_name(&name);
            self.io.export(
                name,
                "Compiled Text",
                &["compiled", "txt"],
                bytes,
                move || {
                    push_application_log(LOG, "INFO", "EXPORT", format!("Exported {logged}"));
                    tab.saved.set(text);
                    tab.model.update(|model| model.output_pending = false);
                },
            );
        } else if tab.initial.with_untracked(Option::is_some) {
            let name = plain_output_name(&model.name);
            let logged = log_file_name(&name);
            self.io.export(
                name,
                nsh_core::t!("converter.text-file"),
                &["txt", "json", "xml"],
                Arc::from(text.as_bytes()),
                move || {
                    push_application_log(LOG, "INFO", "EXPORT", format!("Exported {logged}"));
                    tab.saved.set(text);
                },
            );
        }
    }
}

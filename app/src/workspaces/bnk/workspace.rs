pub(crate) mod labels;

use std::{collections::BTreeMap, sync::Arc};

use crate::workspaces::archive_browser::{Clicks, entry, preview::Viewer};
use bnk_archive::{BankChunk, EmbeddedMediaLocation, HierarchyObject, SoundBank};
use bnk_tool::{model::*, processing};
use lawnforge_handoff::{EntryAction, ToolFile};
use nsh_core::{element::create_root, prelude::*};

use crate::{
    app_logs::push_application_log,
    file_io::{FileIo, Tone},
    open_in_tool::OpenInTool,
    platform::files::{Input, SelectedFile, save_file},
};

const ACCEPT: &str = ".bnk,application/octet-stream";
const MEDIA_ACCEPT: &str = ".wem,application/octet-stream";
type HircDrafts = BTreeMap<(usize, usize), Arc<str>>;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Tab {
    pub id: u64,
    owner: Owner,
    pub doc: Signal<Arc<BankDocument>>,
    pub index: Memo<Arc<BankIndex>>,
    pub dirty: Signal<bool>,
    pub section: Signal<BrowserSection>,
    pub selection: Signal<BankSelection>,
    pub clicks: Signal<Clicks<BankSelection>>,
    pub query: Signal<String>,
    pub sort: Signal<BrowserSort>,
    pub page: Signal<usize>,
    pub bank_id: Signal<String>,
    pub language: Signal<String>,
    pub hirc_drafts: Signal<HircDrafts>,
}

impl Tab {
    pub fn select_section(self, section: BrowserSection) {
        let doc = self.index.get_untracked();
        let first = match section {
            BrowserSection::Overview => None,
            BrowserSection::Chunks => doc
                .chunks
                .first()
                .map(|chunk| BankSelection::Chunk(chunk.index)),
            BrowserSection::Hierarchy => {
                doc.hierarchy.first().map(|item| BankSelection::Hierarchy {
                    chunk_index: item.chunk_index,
                    object_index: item.object_index,
                })
            }
            BrowserSection::Media => doc.media.first().map(|item| BankSelection::Media {
                index_chunk: item.index_chunk,
                entry_index: item.entry_index,
            }),
        };
        batch(|| {
            self.section.set(section);
            self.selection.set(first.unwrap_or(BankSelection::Overview));
            self.clicks.set(Clicks::default());
            self.query.set(String::new());
            self.page.set(0);
        });
    }

    pub(super) fn media(self, selection: BankSelection) -> Option<MediaSummary> {
        let BankSelection::Media {
            index_chunk,
            entry_index,
        } = selection
        else {
            return None;
        };
        self.index.with(|index| {
            // The index follows DIDX order, independently of the sorted visible rows.
            let key = (index_chunk, entry_index);
            let i = index
                .media
                .binary_search_by_key(&key, |media| (media.index_chunk, media.entry_index))
                .ok()?;
            Some(index.media[i].clone())
        })
    }

    fn has_changes(self) -> bool {
        let doc = self.doc.get_untracked();
        self.dirty.get_untracked()
            || self.hirc_drafts.with_untracked(|drafts| !drafts.is_empty())
            || self
                .bank_id
                .with_untracked(|draft| *draft != doc.bank.header.id.to_string())
            || self
                .language
                .with_untracked(|draft| *draft != doc.bank.header.language.to_string())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Workspace {
    pub(super) io: FileIo,
    pub(super) tabs: Signal<Vec<Tab>>,
    pub(super) active: Signal<Option<Tab>>,
    pub(super) show_details: Signal<bool>,
    pub(super) discard: Signal<Option<Tab>>,
    owner: Owner,
    next_id: Signal<u64>,
    handoff: OpenInTool,
    pub(crate) viewer: Viewer,
}

impl crate::session::Session for Workspace {
    fn handoff_blocked(&self) -> bool {
        self.io.busy.get() || self.discard.with(Option::is_some) || self.viewer.is_open()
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
                    tab.doc.with(|doc| doc.name.clone()),
                    tab.dirty.get(),
                    move || workspace.activate(tab),
                )
            })
        })
    }
}

impl Workspace {
    pub fn new(handoff: OpenInTool) -> Self {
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
            discard: signal(None),
            owner: Owner::current(),
            next_id: signal(1),
            handoff,
            viewer: Viewer::new("BNK"),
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
        if files.is_empty()
            || self.discard.get_untracked().is_some()
            || !self.io.begin(nsh_core::t!("bnk.reading"))
        {
            return;
        }
        self.io.task(async move {
            let mut errors = Vec::new();
            let mut opened = 0;
            let mut last = None;
            for input in files {
                let result = async {
                    let file = input.bytes().await?;
                    let bytes: Arc<[u8]> = file.bytes.into();
                    let decoded =
                        processing::decode_bank(bytes.clone())
                            .await
                            .map_err(|error| {
                                nsh_core::t!("common.open-failed", name = file.name, error = error)
                            })?;
                    let mode = if decoded.permissive {
                        ParseMode::LosslessFallback
                    } else {
                        ParseMode::Strict
                    };
                    let doc = BankDocument::new(
                        file.name,
                        bytes,
                        decoded.bank,
                        mode,
                        decoded.strict_error,
                    );
                    let extra = if decoded.permissive {
                        nsh_core::t!("bnk.fallback")
                    } else {
                        String::new()
                    };
                    let tone = if decoded.permissive {
                        Tone::Warning
                    } else {
                        Tone::Normal
                    };
                    let tab = self.append(doc);
                    let index = tab.index.get_untracked();
                    let message = nsh_core::t!(
                        "bnk.opened",
                        name = tab.doc.get_untracked().name,
                        extra = extra,
                        chunks = index.chunks.len(),
                        objects = index.hierarchy.len(),
                        media = index.media.len()
                    );
                    log(tone, "OPEN", &message);
                    Ok::<_, String>((message, tone))
                }
                .await;
                match result {
                    Ok(status) => {
                        opened += 1;
                        last = Some(status);
                    }
                    Err(error) => {
                        log(Tone::Error, "OPEN", &error);
                        errors.push(error);
                    }
                }
            }
            batch(|| {
                self.io.busy.set(false);
                if errors.is_empty() {
                    self.io.status.set(last);
                } else if opened == 0 {
                    self.io.notice(errors.join("；"), Tone::Error);
                } else {
                    self.io.notice(
                        nsh_core::t!(
                            "bnk.opened-many",
                            opened = opened,
                            errors = errors.join("；")
                        ),
                        Tone::Warning,
                    );
                }
            });
        });
    }

    fn append(self, doc: BankDocument) -> Tab {
        let id = self.next_id.get_untracked();
        self.next_id.set(id.wrapping_add(1).max(1));
        let bank_id = doc.bank.header.id.to_string();
        let language = doc.bank.header.language.to_string();
        let (_, tab) = self.owner.run(|| {
            create_root(move || {
                let doc = signal(Arc::new(doc));
                Tab {
                    id,
                    owner: Owner::current(),
                    doc,
                    index: computed(move || doc.with(|bank| Arc::new(labels::index(bank)))),
                    dirty: signal(false),
                    section: signal(BrowserSection::Overview),
                    selection: signal(BankSelection::Overview),
                    clicks: signal(Clicks::default()),
                    query: signal(String::new()),
                    sort: signal(BrowserSort::default()),
                    page: signal(0),
                    bank_id: signal(bank_id),
                    language: signal(language),
                    hirc_drafts: signal(BTreeMap::new()),
                }
            })
        });
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.active.set(Some(tab));
        });
        tab
    }

    pub(super) fn activate(self, tab: Tab) {
        batch(|| {
            self.active.set(Some(tab));
            if !self.io.busy.get_untracked() {
                self.io.status.set(None);
            }
        });
    }

    pub(super) fn close_request(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        if tab.has_changes() {
            self.discard.set(Some(tab));
        } else {
            self.close(tab);
        }
    }

    pub(super) fn close(self, tab: Tab) {
        batch(|| {
            crate::session::close(self.tabs, self.active, tab);
            self.discard.set(None);
            self.io.status.set(None);
        });
        crate::session::dispose_tab(tab.owner);
    }

    fn edit(
        self,
        tab: Tab,
        change: impl FnOnce(&mut SoundBank) -> Result<String, String>,
    ) -> Result<String, String> {
        let doc = tab.doc.get_untracked();
        let mut bank = (*doc.bank).clone();
        let message = change(&mut bank)?;
        bank.validate()
            .map_err(|error| user_facing_validation_error(&error.to_string()))?;
        batch(|| {
            tab.doc.set(Arc::new(doc.with_bank(bank)));
            tab.dirty.set(true);
        });
        Ok(message)
    }

    pub(super) fn edit_header(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        let parse = |field: &str, value: String| {
            value.trim().parse::<u32>().map_err(|error| {
                nsh_core::t!(
                    "bnk.invalid-number",
                    field = field,
                    max = u32::MAX,
                    error = error
                )
            })
        };
        let result = self.edit(tab, |bank| {
            bank.header.id = parse("Bank ID", tab.bank_id.get_untracked())?;
            bank.header.language = parse("Language ID", tab.language.get_untracked())?;
            Ok(nsh_core::t!("bnk.applied"))
        });
        if result.is_ok() {
            let doc = tab.doc.get_untracked();
            batch(|| {
                tab.bank_id.set(doc.bank.header.id.to_string());
                tab.language.set(doc.bank.header.language.to_string());
            });
        }
        self.report(
            "EDIT_HEADER",
            result.map_err(|error| nsh_core::t!("bnk.header-failed", error = error)),
        );
    }

    pub(super) fn edit_hierarchy(self, tab: Tab, chunk: usize, index: usize, text: &str) -> bool {
        if self.io.busy.get_untracked() {
            return false;
        }
        let result = (|| {
            let object: HierarchyObject = serde_json::from_str(text)
                .map_err(|error| nsh_core::t!("bnk.json-failed", error = error))?;
            self.edit(tab, |bank| {
                let Some(BankChunk::Hierarchy(objects)) = bank.chunks.get_mut(chunk) else {
                    return Err(nsh_core::t!("bnk.chunk-gone"));
                };
                let slot = objects
                    .get_mut(index)
                    .ok_or_else(|| nsh_core::t!("bnk.object-gone"))?;
                let id = object.id;
                *slot = object;
                Ok(nsh_core::t!("bnk.object-updated", id = id))
            })
            .map_err(|error| nsh_core::t!("bnk.validation-failed", error = error))
        })();
        let applied = result.is_ok();
        if applied {
            tab.hirc_drafts.update(|drafts| {
                drafts.remove(&(chunk, index));
            });
        }
        self.report("EDIT_HIRC", result);
        applied
    }

    pub(super) fn replace_media(self, tab: Tab, media: MediaSummary) {
        self.io.pick_one(MEDIA_ACCEPT, move |file| {
            if !self.io.begin(nsh_core::t!("bnk.replacing")) {
                return;
            }
            let media = media.clone();
            self.io.task(async move {
                let result = async {
                    let file = Input::Selected(file).bytes().await?;
                    if !looks_like_wem(&file.bytes) {
                        return Err(nsh_core::t!("bnk.invalid-wem"));
                    }
                    let data_chunk = media
                        .data_chunk
                        .ok_or_else(|| nsh_core::t!("bnk.no-adjacent"))?;
                    self.edit(tab, |bank| {
                        bank.replace_embedded_media(
                            EmbeddedMediaLocation {
                                index_chunk: media.index_chunk,
                                data_chunk,
                                entry_index: media.entry_index,
                            },
                            file.bytes,
                            16,
                        )
                        .map_err(|error| error.to_string())?;
                        Ok(nsh_core::t!(
                            "bnk.replaced",
                            id = media.id,
                            file = file.name
                        ))
                    })
                }
                .await;
                self.io.busy.set(false);
                self.report(
                    "REPLACE_WEM",
                    result.map_err(|error| nsh_core::t!("bnk.replace-failed", error = error)),
                );
            });
        });
    }

    pub(super) fn export_media(self, tab: Tab, media: MediaSummary) {
        let message = if media.extension == "wem" {
            nsh_core::t!("bnk.extracting")
        } else {
            nsh_core::t!("rsb.extracting-file")
        };
        if !self.io.begin(message) {
            return;
        }
        self.io.task(async move {
            let doc = tab.doc.get_untracked();
            let name = media.title.clone();
            let result = async {
                let bytes = selected_media(&doc, &media)?;
                save_file(
                    &name,
                    &media.extension.to_ascii_uppercase(),
                    &[media.extension],
                    bytes.to_vec(),
                )
                .await
            }
            .await;
            self.saved(
                "EXTRACT_WEM",
                result,
                nsh_core::t!("common.extracted", name = name),
            );
        });
    }

    pub(super) fn open_media(self, tab: Tab, media: MediaSummary) {
        self.open_media_as(tab, media, entry::Open::Auto);
    }

    pub(super) fn open_media_as(self, tab: Tab, media: MediaSummary, mode: entry::Open) {
        if self.io.busy.get_untracked()
            || self.viewer.is_open()
            || self.discard.get_untracked().is_some()
        {
            return;
        }
        let doc = tab.doc.get_untracked();
        let bytes = match selected_media(&doc, &media) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.report("OPEN_MEDIA", Err(error));
                return;
            }
        };
        let action = mode.apply(media.action).resolve(bytes);
        match action {
            EntryAction::Archive => self.io.notice(nsh_core::t!("archive.nested"), Tone::Normal),
            EntryAction::Image
            | EntryAction::Text
            | EntryAction::Hex
            | EntryAction::Audio(_)
            | EntryAction::Unknown => {
                self.viewer
                    .open(action, ToolFile::new(media.title, bytes.to_vec()));
            }
            EntryAction::Tool(kind) => {
                self.handoff
                    .enqueue(kind, vec![ToolFile::new(media.title, bytes.to_vec())]);
                log(
                    Tone::Normal,
                    "OPEN_MEDIA",
                    "Sent embedded media to another tool",
                );
            }
        }
    }

    pub(super) fn validate(self, tab: Tab) {
        let doc = tab.doc.get_untracked();
        match doc.bank.validate() {
            Err(error) => self.report(
                "VALIDATE",
                Err(nsh_core::t!(
                    "bnk.invalid",
                    error = user_facing_validation_error(&error.to_string())
                )),
            ),
            Ok(()) => match doc.bank.validate_twinning_compatibility() {
                Ok(()) => self.report("VALIDATE", Ok(nsh_core::t!("bnk.valid"))),
                Err(error) => {
                    let message = nsh_core::t!(
                        "bnk.chunk-order",
                        error = user_facing_validation_error(&error.to_string())
                    );
                    log(Tone::Warning, "VALIDATE", &message);
                    self.io.notice(message, Tone::Warning);
                }
            },
        }
    }

    pub(super) fn save(self, tab: Tab) {
        if !self.io.begin(nsh_core::t!("bnk.building")) {
            return;
        }
        self.io.task(async move {
            let doc = tab.doc.get_untracked();
            let name = normalized_bnk_name(&doc.name);
            let result = async {
                let bytes: Arc<[u8]> = processing::encode_bank(doc.bank.clone()).await?.into();
                let saved = save_file(&name, "Wwise SoundBank", &["bnk"], bytes.clone()).await?;
                if saved {
                    batch(|| {
                        tab.doc.set(Arc::new(doc.with_saved_bytes(bytes)));
                        tab.dirty.set(false);
                    });
                }
                Ok(saved)
            }
            .await;
            self.saved(
                "REBUILD",
                result.map_err(|error: String| nsh_core::t!("bnk.build-error", error = error)),
                nsh_core::t!("common.rebuilt", name = name),
            );
        });
    }

    fn report(self, action: &'static str, result: Result<String, String>) {
        let (message, tone) = match result {
            Ok(message) => (message, Tone::Normal),
            Err(message) => (message, Tone::Error),
        };
        log(tone, action, &message);
        self.io.notice(message, tone);
    }

    fn saved(self, action: &'static str, result: Result<bool, String>, message: String) {
        batch(|| {
            self.io.busy.set(false);
            match result {
                Ok(true) => self.report(action, Ok(message)),
                Ok(false) => self.io.status.set(None),
                Err(error) => self.report(action, Err(error)),
            }
        });
    }
}

fn log(tone: Tone, action: &'static str, message: &str) {
    let level = match tone {
        Tone::Normal => "INFO",
        Tone::Warning => "WARN",
        Tone::Error => "ERROR",
    };
    push_application_log("BNK", level, action, message);
}

fn selected_media<'a>(doc: &'a BankDocument, media: &MediaSummary) -> Result<&'a [u8], String> {
    let bytes = media_bytes(doc, media)?;
    if bytes.is_empty() {
        return Err(nsh_core::t!("bnk.no-bytes"));
    }
    Ok(bytes)
}

pub(crate) mod labels;
mod library;
mod navigation;
mod playback;
use library::Group;
pub(super) use library::Origin;
pub(super) use navigation::Target;
use playback::Streams;
pub(super) use playback::reason;

use std::{collections::BTreeMap, sync::Arc};

use crate::workspaces::archive_browser::{Clicks, entry, preview::Viewer};
use bnk_tool::{edit::EditError, model::*, processing};
use lawnforge_handoff::{EntryAction, ToolFile, ToolKind};
use nsh_core::{element::create_root, prelude::*};
use wwise_bnk::{
    HierarchyObject,
    media::{BankLinks, WemInfo, external_media_id},
};

use crate::{
    app_logs::push_application_log,
    file_io::{FileIo, Tone},
    open_in_tool::{CompanionSource, OpenInTool},
    platform::files::{Input, SelectedFile, save_file},
};

const ACCEPT: &str = ".bnk,.wem,application/octet-stream";
const MEDIA_ACCEPT: &str = ".wem,application/octet-stream";
type HircDrafts = BTreeMap<(usize, usize), Arc<str>>;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Tab {
    pub id: u64,
    owner: Owner,
    pub group: Group,
    pub asset: Signal<Option<usize>>,
    original: Signal<Arc<BankLinks>>,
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
            BrowserSection::Media => doc.media.first().map(|item| BankSelection::Media(item.key)),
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
        let BankSelection::Media(key) = selection else {
            return None;
        };
        self.index.with(|index| {
            let pos = index.media.binary_search_by_key(&key, |m| m.key).ok()?;
            Some(index.media[pos].clone())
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
    streams: Streams,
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
                if tab.group.owner.is_live() {
                    tab.group.owner.dispose();
                }
            }
        });
        let active = signal(None);
        Self {
            io: FileIo::new(),
            tabs,
            active,
            show_details: signal(true),
            discard: signal(None),
            owner: Owner::current(),
            next_id: signal(1),
            handoff,
            viewer: Viewer::new("BNK"),
            streams: Streams::new(active),
        }
    }

    pub(super) fn choose(self) {
        self.io.pick(ACCEPT, move |files| self.drop_files(files));
    }

    pub fn drop_files(self, files: Vec<SelectedFile>) {
        let (companions, banks): (Vec<_>, Vec<_>) = files
            .into_iter()
            .partition(|f| external_media_id(&Input::Selected(f.clone()).name()).is_some());
        let files = companions
            .into_iter()
            .map(library::named)
            .collect::<Vec<_>>();
        if banks.is_empty() && !files.is_empty() {
            if let Some(tab) = self.active.get_untracked() {
                tab.group.link(self, files);
                self.io.notice(
                    nsh_core::t!(
                        "bnk.linked",
                        count = tab.group.files.with_untracked(|f| f.len())
                    ),
                    Tone::Normal,
                );
            } else {
                self.io
                    .notice(nsh_core::t!("bnk.open-first"), Tone::Warning);
            }
            return;
        }
        self.open(
            banks.into_iter().map(Input::Selected).collect(),
            None,
            files,
        );
    }

    pub fn open_extracted(self, files: Vec<ToolFile>) {
        self.open(
            files.into_iter().map(Input::Extracted).collect(),
            None,
            Vec::new(),
        );
    }

    pub(crate) fn open_linked(self, file: ToolFile, source: CompanionSource) {
        self.open(vec![Input::Extracted(file)], Some(source), Vec::new());
    }

    fn open(
        self,
        files: Vec<Input>,
        origin: Option<CompanionSource>,
        companions: Vec<(String, SelectedFile)>,
    ) {
        if files.is_empty()
            || self.discard.get_untracked().is_some()
            || !self.io.begin(nsh_core::t!("bnk.reading"))
        {
            return;
        }
        self.io.task(async move {
            let (group, asset) = match Group::obtain(self, origin).await {
                Ok(v) => v,
                Err(e) => {
                    self.io.busy.set(false);
                    self.report("LINK", Err(e));
                    return;
                }
            };
            if let Some(asset) = asset
                && let Some(tab) = self.by_asset(group, asset)
            {
                self.io.busy.set(false);
                self.activate(tab);
                return;
            }
            let mut errors = Vec::new();
            let mut opened = 0;
            let mut last = None;
            for input in files {
                let result = async {
                    let file = input.bytes().await?;
                    let doc = decode_document(file.name, file.bytes).await?;
                    let fallback = doc.parse_mode == ParseMode::LosslessFallback;
                    let extra = if fallback {
                        nsh_core::t!("bnk.fallback")
                    } else {
                        String::new()
                    };
                    let tone = if fallback {
                        Tone::Warning
                    } else {
                        Tone::Normal
                    };
                    let tab = self.append(doc, group, asset);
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
            if opened != 0 {
                if !companions.is_empty() {
                    group.link(self, companions)
                } else if asset.is_some() && !group.scanning.get_untracked() {
                    group.scan(self)
                }
            } else if !group.contains_tabs(self) {
                group.owner.dispose();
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

    fn by_asset(self, group: Group, index: usize) -> Option<Tab> {
        self.tabs.with_untracked(|tabs| {
            tabs.iter()
                .copied()
                .find(|t| t.group.id == group.id && t.asset.get_untracked() == Some(index))
        })
    }

    fn append(self, doc: BankDocument, group: Group, asset: Option<usize>) -> Tab {
        let id = self.next_id.get_untracked();
        self.next_id.set(id.wrapping_add(1).max(1));
        let bank_id = doc.bank.header.id.to_string();
        let language = doc.bank.header.language.to_string();
        let (_, tab) = self.owner.run(|| {
            create_root(move || {
                let original = signal(doc.links.clone());
                let doc = signal(Arc::new(doc));
                Tab {
                    id,
                    group,
                    original,
                    asset: signal(asset),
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
        if !tab.group.contains_tabs(self) {
            crate::session::dispose_tab(tab.group.owner);
        }
    }

    fn edit<R>(
        self,
        tab: Tab,
        change: impl FnOnce(&mut BankDocument) -> Result<R, EditError>,
    ) -> Result<R, String> {
        batch(|| {
            let mut result = None;
            tab.doc
                .update(|doc| result = Some(change(Arc::make_mut(doc))));
            let value = result
                .expect("signal updates are synchronous")
                .map_err(edit_error)?;
            tab.dirty.set(true);
            Ok(value)
        })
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
        let result: Result<String, String> = (|| {
            let id = parse("Bank ID", tab.bank_id.get_untracked())?;
            let language = parse("Language ID", tab.language.get_untracked())?;
            self.edit(tab, |doc| doc.set_header(id, language))?;
            Ok(nsh_core::t!("bnk.applied"))
        })();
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
            let id = object.id;
            self.edit(tab, |doc| doc.set_hierarchy_object(chunk, index, object))
                .map(|()| nsh_core::t!("bnk.object-updated", id = id))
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
        if !media.replaceable() {
            return;
        }
        self.io.pick_one(MEDIA_ACCEPT, move |file| {
            if !tab.owner.is_live() || !self.io.begin(nsh_core::t!("bnk.replacing")) {
                return;
            }
            let media = media.clone();
            self.io.task(async move {
                let result = async {
                    let file = Input::Selected(file).bytes().await?;
                    if !WemInfo::inspect(&file.bytes).is_some_and(|w| w.is_complete()) {
                        return Err(nsh_core::t!("bnk.invalid-wem"));
                    }
                    let loc = media
                        .location
                        .ok_or_else(|| nsh_core::t!("bnk.no-adjacent"))?;
                    if !tab.owner.is_live()
                        || tab
                            .doc
                            .with_untracked(|doc| media.embedded(&doc.bank).is_none())
                    {
                        return Err(nsh_core::t!("bnk.gone"));
                    }
                    // The catalog reads the document signal. Resolve it before taking the
                    // mutable document and keep the pre-edit geometry for all comparisons.
                    let catalog = tab.group.catalog.get_untracked();
                    let review = self.edit(tab, |doc| {
                        doc.replace_wem(loc, file.bytes, &catalog, Origin::Tab(tab.id), |object| {
                            tab.hirc_drafts.with_untracked(|drafts| {
                                drafts.contains_key(&(object.chunk_index, object.object_index))
                            })
                        })
                    })?;
                    let message = nsh_core::t!("bnk.replaced", id = media.id, file = file.name);
                    let check_links = review.uncertain
                        || review.other_banks
                        || tab.group.scanning.get_untracked()
                        || tab.group.skipped.get_untracked() != 0;
                    Ok((message, check_links))
                }
                .await;
                self.io.busy.set(false);
                match result {
                    Ok((message, true)) => {
                        let message = format!("{message} {}", nsh_core::t!("bnk.replace-review"));
                        log(Tone::Warning, "REPLACE_WEM", &message);
                        self.io.notice(message, Tone::Warning);
                    }
                    Ok((message, false)) => self.report("REPLACE_WEM", Ok(message)),
                    Err(error) => self.report(
                        "REPLACE_WEM",
                        Err(nsh_core::t!("bnk.replace-failed", error = error)),
                    ),
                }
            });
        });
    }

    pub(super) fn validate(self, tab: Tab) {
        let doc = tab.doc.get_untracked();
        match doc.bank.validation_report() {
            Err(error) => self.report(
                "VALIDATE",
                Err(nsh_core::t!(
                    "bnk.invalid",
                    error = user_facing_validation_error(&error.to_string())
                )),
            ),
            Ok(report) => match report.twinning {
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

fn edit_error(error: EditError) -> String {
    match error {
        EditError::MissingChunk => nsh_core::t!("bnk.chunk-gone"),
        EditError::MissingObject => nsh_core::t!("bnk.object-gone"),
        EditError::DraftConflict => nsh_core::t!("bnk.replace-draft"),
        EditError::Prefetch => nsh_core::t!("bnk.replace-prefetch"),
        EditError::CodecMismatch => nsh_core::t!("bnk.replace-codec"),
        EditError::Ambiguous => nsh_core::t!("bnk.replace-ambiguous"),
        EditError::Format(error) => user_facing_validation_error(&error.to_string()),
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

async fn decode_document(name: String, data: Vec<u8>) -> Result<BankDocument, String> {
    let bytes: Arc<[u8]> = data.into();
    let decoded = processing::decode_bank(bytes.clone())
        .await
        .map_err(|error| nsh_core::t!("common.open-failed", name = name, error = error))?;
    let mode = if decoded.permissive {
        ParseMode::LosslessFallback
    } else {
        ParseMode::Strict
    };
    Ok(BankDocument::new(
        name,
        bytes,
        decoded.bank,
        mode,
        decoded.strict_error,
    ))
}

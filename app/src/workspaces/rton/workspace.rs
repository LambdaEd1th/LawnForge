use std::{
    collections::{HashSet, VecDeque},
    future::Future,
    ops::Range,
    sync::Arc,
};

use lawnforge_handoff::ToolFile;
use nsh_base::{Editor, EditorApi, EditorCommand, EditorSearchResult, EditorSelection};
use nsh_core::{element::create_root, prelude::*};
use rton_editor_core::{
    BinaryEncoding, ByteDocument, EncodeOptions, INSPECTOR_SOURCE_LIMIT, RtonValue, SourceFormat,
    TextFormat, TreeRows, ValueStats, WorkerDocumentSource, WorkerEditorMode, WorkerInspectRequest,
    WorkerInspectResponse, WorkerModeSwitchRequest, WorkerParseRequest, WorkerSurface,
    encode_rton_bytes, value_to_text,
};
use rton_tool::file_paths;

use crate::{
    app_logs::push_application_log,
    file_io::Tone,
    i18n::RtonI18n as I18n,
    workspaces::rton::{hex_state::HexBuffer, processing},
};

mod batch_export;
mod encoded;
mod files;
mod inspector;
mod inspector_properties;
mod preference;
pub(crate) use batch_export::BatchProgress;
use encoded::{CipherOrigin, LoadedSurface, RetainedHex, SaveBytes};
pub(crate) use files::{FileListItem, FileListKey};
pub(crate) use inspector::{InspectorSearch, InspectorSection, InspectorState};

fn log_status(tone: Tone, text: &'static str) {
    // The inline notice retains the actual parser/IO error. It may contain
    // excerpts of plaintext, paths or other data not meant for copied logs.
    let level = match tone {
        Tone::Normal => "INFO",
        Tone::Warning => "WARN",
        Tone::Error => "ERROR",
    };
    push_application_log("RTON", level, "STATUS", text);
}

#[derive(Clone, PartialEq)]
pub(crate) enum Surface {
    Bytes(Arc<[u8]>),
    Text {
        initial: SharedString,
        format: TextFormat,
    },
}

impl Surface {
    pub fn mode(&self) -> WorkerEditorMode {
        match self {
            Self::Bytes(_) => WorkerEditorMode::RtonHex,
            Self::Text { format, .. } => text_mode(*format),
        }
    }

    fn baseline(&self) -> Option<SharedString> {
        match self {
            Self::Text { initial, .. } => Some(initial.clone()),
            Self::Bytes(_) => None,
        }
    }

    fn binary(&self) -> Option<&Arc<[u8]>> {
        match self {
            Self::Bytes(bytes) => Some(bytes),
            Self::Text { .. } => None,
        }
    }
}

impl From<WorkerSurface> for Surface {
    fn from(surface: WorkerSurface) -> Self {
        match surface {
            WorkerSurface::RtonBytes(bytes) => Self::Bytes(bytes.into()),
            WorkerSurface::Text { text, format, .. } => Self::Text {
                initial: text.into(),
                format,
            },
        }
    }
}

pub(crate) const fn text_mode(format: TextFormat) -> WorkerEditorMode {
    match format {
        TextFormat::Json => WorkerEditorMode::Json,
        TextFormat::Yaml => WorkerEditorMode::Yaml,
        TextFormat::Toml => WorkerEditorMode::Toml,
    }
}

pub(crate) fn mode_name(mode: WorkerEditorMode) -> &'static str {
    mode.text_format().map_or("RTON", TextFormat::label)
}

#[derive(Clone, PartialEq)]
pub(crate) struct Index {
    pub stats: ValueStats,
    pub rows: TreeRows,
}

#[derive(Clone, Copy)]
pub(crate) struct RtonTab {
    pub id: u64,
    pub name: Signal<String>,
    pub surface: Signal<Surface>,
    pub editor: ComponentRef<Editor>,
    pub hex: HexBuffer,
    pub dirty: Signal<bool>,
    pub undo: Signal<bool>,
    pub redo: Signal<bool>,
    pub index: Signal<Option<Arc<Index>>>,
    pub inspector: InspectorState,
    pub matches: Signal<Option<EditorSearchResult>>,
    pub selection: Signal<Option<EditorSelection>>,
    cipher_origin: Stored<Option<CipherOrigin>>,
    retained_hex: Stored<Option<RetainedHex>>,
    owner: Owner,
    revision: Signal<u64>,
    view_intent: Signal<u64>,
    text_byte_count: Signal<usize>,
    opening_mode: Signal<Option<WorkerEditorMode>>,
    saved: Signal<Option<SharedString>>,
    dirty_at_switch: Signal<bool>,
    origin: Option<u64>,
}

impl PartialEq for RtonTab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl RtonTab {
    pub(crate) fn opening_mode(self) -> Option<WorkerEditorMode> {
        self.opening_mode.get()
    }

    pub fn changed(self, text: &SharedString) {
        batch(|| {
            self.text_byte_count.set(text.len());
            let dirty =
                self.dirty_at_switch.get() || self.saved.with(|saved| saved.as_ref() != Some(text));
            self.dirty.set(dirty);
            self.revision.update(|value| *value = value.wrapping_add(1));
            self.index.set(None);
            self.inspector.invalidate();
            if let Some(api) = self.editor.api::<EditorApi>() {
                self.undo.set(api.can_undo());
                self.redo.set(api.can_redo());
            }
        });
    }

    pub fn command(self, command: EditorCommand) {
        if self.hex.current.with_untracked(Option::is_some) {
            if matches!(command, EditorCommand::Undo | EditorCommand::Redo) {
                batch(|| {
                    if self.hex.history(matches!(command, EditorCommand::Redo)) {
                        self.hex_changed();
                    }
                });
            }
            return;
        }
        if let Some(api) = self.editor.api::<EditorApi>() {
            api.run(command);
            api.focus();
        }
    }

    pub(crate) fn edit_bytes(self, range: Range<usize>, bytes: Arc<[u8]>) {
        batch(|| {
            if self.hex.splice(range, bytes) {
                self.hex_changed();
            }
        });
    }

    pub(crate) fn replace_byte_matches(
        self,
        ranges: impl IntoIterator<Item = Range<usize>>,
        bytes: Arc<[u8]>,
    ) {
        batch(|| {
            if self.hex.splice_batch(ranges, bytes) {
                self.hex_changed();
            }
        });
    }

    fn hex_changed(self) {
        let (undo, redo) = self.hex.history_available();
        self.undo.set(undo);
        self.redo.set(redo);
        self.revision.update(|value| *value = value.wrapping_add(1));
        self.index.set(None);
        self.inspector.invalidate();
        self.dirty
            .set(self.dirty_at_switch.get_untracked() || self.hex.dirty());
    }

    fn source(self) -> Result<WorkerDocumentSource, String> {
        match self.surface.with(Surface::mode).text_format() {
            Some(format) => {
                let text = if let Some(editor) = self.editor.api::<EditorApi>() {
                    editor.value()
                } else if self.opening_mode.get_untracked().is_some()
                    && let Some(text) = self.surface.with_untracked(Surface::baseline)
                {
                    // An explicit mode choice can interrupt the initial
                    // conversion before the (still unedited) editor mounts.
                    text.to_string()
                } else {
                    return Err("RTON code editor is not mounted".into());
                };
                Ok(WorkerDocumentSource::Text { text, format })
            }
            None => self.hex.current.with_untracked(|document| {
                document
                    .as_ref()
                    .map(|doc| WorkerDocumentSource::RtonBytes(doc.to_vec()))
                    .ok_or_else(|| "RTON byte editor has no document".to_owned())
            }),
        }
    }

    fn replace_surface(self, surface: Surface, encoding: BinaryEncoding) {
        let dirty = self.dirty.get_untracked();
        let baseline = surface.baseline();
        self.text_byte_count
            .set(baseline.as_ref().map_or(0, |text| text.len()));
        self.inspector.output.clear();
        if matches!(surface, Surface::Text { .. }) {
            self.retain_hex_before_text();
        } else if self.restore_hex(encoding, dirty) {
            self.matches.set(None);
            self.selection.set(None);
            return;
        }
        self.dirty_at_switch.set(dirty);
        self.saved.set(baseline);
        self.hex.reset(surface.binary());
        self.surface.set(surface);
        self.undo.set(false);
        self.redo.set(false);
        self.matches.set(None);
        self.selection.set(None);
    }

    fn saved_as(
        self,
        expected_revision: u64,
        baseline: Option<SharedString>,
        binary: Option<ByteDocument>,
    ) {
        self.dirty_at_switch.set(false);
        self.saved.set(baseline);
        if let Some(snapshot) = binary {
            self.hex.mark_saved(snapshot);
        }
        if self.revision.get() == expected_revision {
            self.dirty.set(false);
        } else if self.hex.current.with_untracked(Option::is_some) {
            self.dirty.set(self.hex.dirty());
        }
    }
}

#[derive(Clone)]
pub(crate) struct IndexedFile {
    pub id: u64,
    pub name: String,
    pub size: u64,
    source: FileSource,
}

impl PartialEq for IndexedFile {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[derive(Clone)]
enum FileSource {
    #[cfg(not(target_arch = "wasm32"))]
    Path(std::path::PathBuf),
    #[cfg(target_arch = "wasm32")]
    Browser(web_sys::File),
}

struct AutoIndexJob {
    tab: RtonTab,
    initial: Surface,
    revision: u64,
    convert: Option<PreferredView>,
}

#[derive(Clone, Copy)]
struct PreferredView {
    mode: WorkerEditorMode,
    encoding: BinaryEncoding,
    intent: u64,
}

#[derive(Default)]
struct AutoIndexQueue {
    waiting: VecDeque<AutoIndexJob>,
    running: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoticeOrigin {
    Workspace,
    Validation { tab_id: u64, revision: u64 },
    BatchExport,
}

#[derive(PartialEq, Eq)]
struct Notice {
    message: String,
    error: bool,
    origin: NoticeOrigin,
}

impl Notice {
    fn message(&self) -> (String, bool) {
        (self.message.clone(), self.error)
    }

    fn file_list_feedback(&self) -> Option<(String, bool)> {
        // Routine workspace messages (e.g. indexing or opening a file) do not
        // take up a footer row. Keep errors and batch results visible here.
        (self.error || self.origin == NoticeOrigin::BatchExport).then(|| self.message())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RtonWorkspace {
    owner: Owner,
    auto_index: Stored<AutoIndexQueue>,
    pub tabs: Signal<Vec<RtonTab>>,
    pub active: Signal<Option<RtonTab>>,
    next_tab: Signal<u64>,
    next_file: Signal<u64>,
    files: Signal<Vec<IndexedFile>>,
    pub file_selection: Signal<HashSet<FileListKey>>,
    pub pending_file_removal: Signal<Option<Vec<FileListKey>>>,
    pub batch_progress: Signal<Option<BatchProgress>>,
    batch_job: Stored<Option<Spawned<()>>>,
    pub files_sheet_open: Signal<bool>,
    pub inspector_sheet_open: Signal<bool>,
    pub pending_close: Signal<Option<RtonTab>>,
    pub new_open: Signal<bool>,
    pub hover_drop: Signal<bool>,
    pub busy: Signal<bool>,
    notice_state: Signal<Option<Notice>>,
    pub status: Memo<Option<(String, bool)>>,
    preferred_mode: Signal<Option<WorkerEditorMode>>,
    pub wrap: Signal<bool>,
    pub compact: Signal<bool>,
    pub encrypted: Signal<bool>,
    pub search_open: Signal<bool>,
    pub search: Signal<String>,
    pub replace: Signal<String>,
    pub match_case: Signal<bool>,
}

type FileDraft = (String, u64, FileSource);

impl crate::session::Session for RtonWorkspace {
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
                    file_paths::leaf_display_name(&tab.name.get()),
                    tab.dirty.get(),
                    move || workspace.activate(tab),
                )
            })
        })
    }
}

impl RtonWorkspace {
    pub(crate) fn new() -> Self {
        let tabs = signal(Vec::<RtonTab>::new());
        let notice_state = signal(None::<Notice>);
        cleanup(move || {
            for tab in tabs.get_untracked() {
                tab.owner.dispose();
            }
        });
        Self {
            owner: Owner::current(),
            auto_index: stored(AutoIndexQueue::default()),
            tabs,
            active: signal(None),
            next_tab: signal(1),
            next_file: signal(1),
            files: signal(Vec::new()),
            file_selection: signal(HashSet::new()),
            pending_file_removal: signal(None),
            batch_progress: signal(None),
            batch_job: stored(None),
            files_sheet_open: signal(false),
            inspector_sheet_open: signal(false),
            pending_close: signal(None),
            new_open: signal(false),
            hover_drop: signal(false),
            busy: signal(false),
            notice_state,
            status: computed(move || {
                notice_state.with(|notice| notice.as_ref().map(Notice::message))
            }),
            preferred_mode: signal(preference::load_mode()),
            wrap: signal(preference::load_wrap()),
            compact: signal(false),
            encrypted: signal(false),
            search_open: signal(false),
            search: signal(String::new()),
            replace: signal(String::new()),
            match_case: signal(false),
        }
    }

    fn task(self, job: impl Future<Output = ()> + 'static) {
        self.owner.run(|| drop(spawn(job)));
    }

    fn notice(self, message: String, error: bool) {
        self.set_notice(message, error, NoticeOrigin::Workspace);
    }

    fn notice_batch(self, message: String, error: bool) {
        self.set_notice(message, error, NoticeOrigin::BatchExport);
    }

    fn set_notice(self, message: String, error: bool, origin: NoticeOrigin) {
        self.notice_state.set(Some(Notice {
            message,
            error,
            origin,
        }));
    }

    pub fn file_list_feedback(self) -> Option<(String, bool)> {
        self.notice_state
            .with(|notice| notice.as_ref().and_then(Notice::file_list_feedback))
    }

    fn append(
        self,
        name: String,
        surface: Surface,
        origin: Option<u64>,
        original_ciphertext: Option<Arc<[u8]>>,
    ) -> RtonTab {
        let id = self.next_tab.get();
        self.next_tab.set(id.wrapping_add(1).max(1));
        let initializer = surface.baseline();
        let (owner, create_tab) = self.owner.run(|| {
            create_root(|| {
                let name = signal(name);
                let hex = HexBuffer::new(surface.binary());
                let cipher_origin = stored(
                    original_ciphertext
                        .zip(hex.current.get_untracked())
                        .map(|(ciphertext, clear)| CipherOrigin { ciphertext, clear }),
                );
                let retained_hex = stored(None);
                let surface = signal(surface);
                let editor = component_ref::<Editor>();
                let dirty = signal(false);
                let undo = signal(false);
                let redo = signal(false);
                let index = signal(None);
                let inspector = InspectorState::new();
                let matches = signal(None);
                let selection = signal(None);
                let revision = signal(0);
                let view_intent = signal(0);
                let text_byte_count = signal(initializer.as_ref().map_or(0, |text| text.len()));
                let opening_mode = signal(None);
                let saved = signal(initializer);
                let dirty_at_switch = signal(false);
                move |owner| RtonTab {
                    id,
                    name,
                    surface,
                    editor,
                    hex,
                    dirty,
                    undo,
                    redo,
                    index,
                    inspector,
                    matches,
                    selection,
                    cipher_origin,
                    retained_hex,
                    owner,
                    revision,
                    view_intent,
                    text_byte_count,
                    opening_mode,
                    saved,
                    dirty_at_switch,
                    origin,
                }
            })
        });
        let tab = create_tab(owner);
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.activate(tab);
        });
        tab
    }

    pub fn new_document(self, format: TextFormat, i18n: I18n) {
        if self.busy.get_untracked() {
            return;
        }
        let name = format!("untitled-{}.{}", self.next_tab.get(), format.extension());
        batch(|| {
            self.new_open.set(false);
            self.append(
                name.clone(),
                Surface::Text {
                    initial: "".into(),
                    format,
                },
                None,
                None,
            );
            self.notice(
                i18n.t_args("status-blank-created", &[("name", name)]),
                false,
            );
        });
    }

    pub fn indicated_mode(self) -> Option<WorkerEditorMode> {
        self.active
            .get()
            .map(|tab| tab.surface.with(Surface::mode))
            .or_else(|| self.preferred_mode.get())
    }

    pub fn toggle_wrap(self) {
        let wrap = !self.wrap.get_untracked();
        preference::save_wrap(wrap);
        self.wrap.set(wrap);
    }

    pub fn new_default_document(self, i18n: I18n) {
        if self.busy.get_untracked() {
            return;
        }
        let mode = self.indicated_mode().unwrap_or(WorkerEditorMode::RtonHex);
        let extension = mode.text_format().map_or("rton", TextFormat::extension);
        let name = format!("untitled-{}.{extension}", self.next_tab.get_untracked());
        let value = RtonValue::Object(Vec::new());
        let surface = match mode.text_format() {
            Some(format) => value_to_text(&value, format).map(|text| Surface::Text {
                initial: text.into(),
                format,
            }),
            None => encode_rton_bytes(&value, self.display_options())
                .map(|bytes| Surface::Bytes(bytes.into())),
        };
        batch(|| {
            self.new_open.set(false);
            match surface {
                Ok(surface) => {
                    let tab = self.append(name.clone(), surface.clone(), None, None);
                    self.notice(
                        i18n.t_args("status-blank-created", &[("name", name)]),
                        false,
                    );
                    self.queue_open_work(tab, surface, None, i18n);
                }
                Err(error) => self.notice(error.to_string(), true),
            }
        });
    }

    pub fn activate(self, tab: RtonTab) {
        self.active.set(Some(tab));
        self.notice_state.set(None);
    }

    pub fn request_close(self, tab: RtonTab) {
        if tab.dirty.get() {
            self.pending_close.set(Some(tab));
        } else {
            self.close(tab);
        }
    }

    pub fn close(self, tab: RtonTab) {
        self.auto_index
            .with(|queue| queue.waiting.retain(|job| job.tab != tab));
        batch(|| {
            self.pending_close.set(None);
            self.file_selection.update(|selected| {
                selected.remove(&FileListKey::Tab(tab.id));
            });
            self.tabs.update(|tabs| {
                if let Some(index) = tabs.iter().position(|other| *other == tab) {
                    tabs.remove(index);
                    if self.active.get() == Some(tab) {
                        self.active
                            .set(tabs.get(index).copied().or_else(|| tabs.last().copied()));
                        self.notice_state.set(None);
                    }
                }
            });
        });
        after_answer(move || tab.owner.dispose());
    }

    pub fn choose(self, folders: bool, i18n: I18n) {
        if self.busy.get() {
            return;
        }
        self.busy.set(true);
        #[cfg(target_arch = "wasm32")]
        match crate::browser_files::pick_filtered("", folders) {
            Ok(pick) => self.task(async move {
                let selected = pick.await.into_iter().map(crate::browser_files::named_file);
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
                files.into_iter().map(crate::browser_files::named_file),
            ));
            #[cfg(not(target_arch = "wasm32"))]
            let result = native_drafts(files).await;
            self.finish_import(result, i18n, direct);
        });
    }

    #[cfg(target_arch = "wasm32")]
    pub fn drop_browser(self, files: crate::browser_files::DroppedFiles, i18n: I18n) {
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

    fn queue_open_work(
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

    fn options(self) -> EncodeOptions {
        EncodeOptions {
            encoding: if self.compact.get() {
                BinaryEncoding::Compact
            } else {
                BinaryEncoding::Standard
            },
            encrypted: self.encrypted.get(),
        }
    }

    fn display_options(self) -> EncodeOptions {
        EncodeOptions {
            encrypted: false,
            ..self.options()
        }
    }

    pub fn switch(self, target: WorkerEditorMode, i18n: I18n) {
        if self.busy.get_untracked() {
            return;
        }
        // The user's choice is independent from whether the current file can
        // be converted, and from whether there is a current file at all.
        preference::save_mode(target);
        self.preferred_mode.set(Some(target));
        if let Some(tab) = self.active.get_untracked() {
            tab.view_intent
                .update(|epoch| *epoch = epoch.wrapping_add(1));
            if tab.surface.with_untracked(Surface::mode) != target {
                self.convert_display(tab, target, false, i18n);
            }
            tab.opening_mode.set(None);
        }
    }

    pub fn toggle_compact(self, i18n: I18n) {
        if self.busy.get_untracked() {
            return;
        }
        self.compact.update(|compact| *compact = !*compact);
        if let Some(tab) = self.active.get_untracked()
            && tab.surface.with_untracked(Surface::mode) == WorkerEditorMode::RtonHex
            && tab.opening_mode.get_untracked().is_none()
        {
            // Legacy Compact also changes the active binary view. Changing
            // Encrypted does not: it is only an explicit export option.
            self.convert_display(tab, WorkerEditorMode::RtonHex, true, i18n);
        }
    }

    fn convert_display(
        self,
        tab: RtonTab,
        target: WorkerEditorMode,
        refresh_hex: bool,
        i18n: I18n,
    ) {
        let source = match tab.source() {
            Ok(source) => source,
            Err(error) => {
                self.notice(error, true);
                return;
            }
        };
        let revision = tab.revision.get();
        let options = self.display_options();
        let request = WorkerModeSwitchRequest {
            previous_document_id: None,
            source: Some(source),
            target_mode: target,
            encode_options: options,
            search_query: String::new(),
        };
        self.busy.set(true);
        self.notice(
            i18n.t_args(
                "status-switching",
                &[("mode", mode_name(target).to_owned())],
            ),
            false,
        );
        self.task(async move {
            let result = processing::convert(request).await;
            batch(|| {
                self.busy.set(false);
                if !tab.owner.is_live() {
                    return;
                }
                if tab.revision.get() != revision {
                    log_status(
                        Tone::Warning,
                        "Discarded conversion because the document changed",
                    );
                    self.notice(i18n.t("status-stale-conversion"), true);
                    return;
                }
                match result {
                    Ok(result) => {
                        if refresh_hex {
                            let WorkerSurface::RtonBytes(bytes) = result.surface else {
                                self.notice(i18n.t("status-no-export-value"), true);
                                return;
                            };
                            let len = tab.hex.current.with_untracked(|bytes| {
                                bytes.as_ref().map_or(0, ByteDocument::len)
                            });
                            // Keep the mounted grid and let Undo restore the exact
                            // previous byte representation, including its wrapper on Save.
                            tab.edit_bytes(0..len, bytes.into());
                        } else {
                            tab.replace_surface(result.surface.into(), options.encoding);
                        }
                        tab.install_index(Index {
                            stats: result.stats,
                            rows: result.tree_rows,
                        });
                        log_status(Tone::Normal, "Converted editor view");
                        self.notice(
                            i18n.t_args(
                                "status-switched",
                                &[(
                                    "mode",
                                    if refresh_hex {
                                        options.encoding.label()
                                    } else {
                                        mode_name(target)
                                    }
                                    .to_owned(),
                                )],
                            ),
                            false,
                        );
                    }
                    Err(error) => {
                        log_status(Tone::Error, "Could not convert editor view");
                        self.notice(
                            i18n.t_args("status-cannot-switch", &[("error", error)]),
                            true,
                        );
                    }
                }
            });
        });
    }

    // The workspace status is covered by the modal sheet. Only surface
    // errors from a validation of this exact document revision inside it.
    pub(super) fn validation_error(self, tab: RtonTab) -> Option<String> {
        let current = NoticeOrigin::Validation {
            tab_id: tab.id,
            revision: tab.revision.get(),
        };
        self.notice_state.with(|notice| {
            notice
                .as_ref()
                .filter(|n| n.error && n.origin == current)
                .map(|n| n.message.clone())
        })
    }

    pub fn validate(self, i18n: I18n) {
        let Some(tab) = self.active.get() else {
            return;
        };
        if self.busy.get() || tab.opening_mode.get_untracked().is_some() {
            return;
        }
        let revision = tab.revision.get();
        let origin = NoticeOrigin::Validation {
            tab_id: tab.id,
            revision,
        };
        let source = match tab.source() {
            Ok(source) => source,
            Err(error) => {
                self.set_notice(error, true, origin);
                return;
            }
        };
        self.busy.set(true);
        self.task(async move {
            let result = processing::parse(WorkerParseRequest {
                previous_document_id: None,
                source: Some(source),
                search_query: String::new(),
            })
            .await;
            batch(|| {
                self.busy.set(false);
                if !tab.owner.is_live() || tab.revision.get() != revision {
                    return;
                }
                match result {
                    Ok(result) => {
                        tab.install_index(Index {
                            stats: result.stats,
                            rows: result.tree_rows,
                        });
                        log_status(Tone::Normal, "Validated document");
                        self.notice(i18n.t("status-parsed"), false);
                    }
                    Err(error) => {
                        log_status(Tone::Error, "Could not validate document");
                        self.set_notice(error, true, origin);
                    }
                }
            });
        });
    }

    pub fn save(self, export_as: Option<WorkerEditorMode>, i18n: I18n) {
        let Some(tab) = self.active.get() else {
            return;
        };
        if self.busy.get() || tab.opening_mode.get_untracked().is_some() {
            return;
        }
        let revision = tab.revision.get();
        let mode = export_as.unwrap_or_else(|| tab.surface.with(Surface::mode));
        let binary_baseline = (export_as.is_none() && mode == WorkerEditorMode::RtonHex)
            .then(|| tab.hex.current.get_untracked())
            .flatten();
        let source = if binary_baseline.is_none() {
            match tab.source() {
                Ok(source) => Some(source),
                Err(error) => {
                    self.notice(error, true);
                    return;
                }
            }
        } else {
            None
        };
        let cipher_origin = if binary_baseline.is_some() {
            tab.cipher_origin.with(|original| original.clone())
        } else {
            None
        };
        let source_name = tab.name.get();
        let name = match mode.text_format() {
            Some(format)
                if export_as.is_none()
                    && matches!(
                        SourceFormat::from_file_name(&source_name),
                        SourceFormat::Yaml
                    )
                    && format == TextFormat::Yaml =>
            {
                file_paths::leaf_display_name(&source_name)
            }
            Some(format) => file_paths::export_text_name(&source_name, format),
            None => file_paths::export_rton_name(&source_name),
        };
        let options = self.options();
        self.busy.set(true);
        self.task(async move {
            let payload = match (binary_baseline.clone(), source, export_as.is_none()) {
                (Some(bytes), _, true) => encoded::hex_save_bytes(cipher_origin, bytes)
                    .await
                    .map(|bytes| (bytes, None)),
                (None, Some(WorkerDocumentSource::Text { text, .. }), true) => {
                    let baseline = SharedString::from(text.as_str().to_owned());
                    Ok((SaveBytes::Owned(text.into_bytes()), Some(baseline)))
                }
                (_, Some(source), false) => processing::convert(WorkerModeSwitchRequest {
                    previous_document_id: None,
                    source: Some(source),
                    target_mode: mode,
                    encode_options: options,
                    search_query: String::new(),
                })
                .await
                .map(|output| {
                    let bytes = match output.surface {
                        WorkerSurface::RtonBytes(bytes) => bytes,
                        WorkerSurface::Text { text, .. } => text.into_bytes(),
                    };
                    (SaveBytes::Owned(bytes), None)
                }),
                _ => Err(i18n.t("status-no-export-value")),
            };
            let result = match payload {
                Ok((bytes, clean)) => save_bytes(&name, bytes).await.map(|saved| (saved, clean)),
                Err(error) => Err(error),
            };
            batch(|| {
                self.busy.set(false);
                match result {
                    Ok((true, clean)) => {
                        if export_as.is_none() && tab.owner.is_live() {
                            tab.saved_as(revision, clean, binary_baseline);
                        }
                        log_status(
                            Tone::Normal,
                            if export_as.is_some() {
                                "Exported document"
                            } else {
                                "Saved document"
                            },
                        );
                        self.notice(
                            i18n.t_args("status-exported-file", &[("name", name)]),
                            false,
                        );
                    }
                    Ok((false, _)) => self.notice(i18n.t("status-export-cancelled"), false),
                    Err(error) => {
                        log_status(Tone::Error, "Could not save or export document");
                        self.notice(error, true);
                    }
                }
            });
        });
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

fn text_format(name: &str) -> Option<TextFormat> {
    match SourceFormat::from_file_name(name) {
        SourceFormat::Json => Some(TextFormat::Json),
        SourceFormat::Yaml => Some(TextFormat::Yaml),
        SourceFormat::Toml => Some(TextFormat::Toml),
        SourceFormat::Rton | SourceFormat::Unknown => None,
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
        let buffer = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
            .await
            .map_err(crate::browser_files::js_error)?;
        js_sys::Uint8Array::new(&buffer).to_vec()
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

#[cfg(target_arch = "wasm32")]
async fn save_bytes(name: &str, bytes: impl AsRef<[u8]>) -> Result<bool, String> {
    crate::browser_files::download(name, bytes.as_ref()).map(|()| true)
}

#[cfg(not(target_arch = "wasm32"))]
async fn save_bytes(name: &str, bytes: impl AsRef<[u8]> + Send + 'static) -> Result<bool, String> {
    let mut dialog = FileDialog::new().file_name(name);
    if let Some((_, extension)) = name.rsplit_once('.') {
        dialog = dialog.filter(FileFilter::new(extension.to_uppercase(), [extension]));
    }
    let Some(path) = dialog.save_file().await? else {
        return Ok(false);
    };
    blocking(move || std::fs::write(path, bytes))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod notice_tests {
    use super::*;

    #[test]
    fn file_list_feedback_keeps_batch_results_and_errors_only() {
        for (origin, error, visible) in [
            (NoticeOrigin::Workspace, false, false),
            (NoticeOrigin::Workspace, true, true),
            (NoticeOrigin::BatchExport, false, true),
            (NoticeOrigin::BatchExport, true, true),
        ] {
            let notice = Notice {
                message: "The same localized text".into(),
                error,
                origin,
            };
            let payload = ("The same localized text".into(), error);
            assert_eq!(notice.message(), payload);
            assert_eq!(notice.file_list_feedback(), visible.then_some(payload));
        }
    }
}

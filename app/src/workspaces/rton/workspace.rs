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
mod conversion;
mod encoded;
mod files;
mod import;
mod inspector;
mod inspector_properties;
mod preference;
mod save;
use encoded::{CipherOrigin, LoadedSurface, RetainedHex, SaveBytes};
pub(crate) use files::{FileListItem, FileListKey};
pub(crate) use inspector::{InspectorSearch, InspectorSection, InspectorState};
use rton_tool::batch::BatchProgress;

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

    fn conversion_source(self, target: WorkerEditorMode) -> Result<WorkerDocumentSource, String> {
        let source = self.source()?;
        if target == WorkerEditorMode::RtonHex
            && let WorkerDocumentSource::Text { text, format } = source
        {
            return Ok(match self.original_document() {
                Some(original) => WorkerDocumentSource::EditedText {
                    text,
                    format,
                    original: original.to_vec(),
                },
                None => WorkerDocumentSource::Text { text, format },
            });
        }
        Ok(source)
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
    pub indexed: Signal<bool>,
    pub encrypted: Signal<bool>,
    pub search_open: Signal<bool>,
    pub search: Signal<String>,
    pub replace: Signal<String>,
    pub match_case: Signal<bool>,
}

type FileDraft = (String, u64, FileSource);

impl crate::session::Session for RtonWorkspace {
    fn handoff_blocked(&self) -> bool {
        self.busy.get()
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
            indexed: signal(false),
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
            if crate::session::close(self.tabs, self.active, tab) {
                self.notice_state.set(None);
            }
        });
        crate::session::dispose_tab(tab.owner);
    }

    fn options(self) -> EncodeOptions {
        EncodeOptions {
            encoding: if self.indexed.get() {
                BinaryEncoding::Indexed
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
}

fn text_format(name: &str) -> Option<TextFormat> {
    match SourceFormat::from_file_name(name) {
        SourceFormat::Json => Some(TextFormat::Json),
        SourceFormat::Yaml => Some(TextFormat::Yaml),
        SourceFormat::Toml => Some(TextFormat::Toml),
        SourceFormat::Rton | SourceFormat::Unknown => None,
    }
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

use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    sync::{Arc, atomic::AtomicBool},
};

use lawnforge_handoff::{ToolFile, ToolKind};
use nsh_core::{
    element::{SignalEquals, create_root, signal_with},
    prelude::*,
};
use rsb_tool::{
    archive::domain::{
        ArchiveDocument, BrowserLocation, PacketDocument, RowSelection, archive_path_components,
        format_bytes,
    },
    archive::editing::{self, AddedFile, PacketEdits, RemovedPackets},
    archive::packet_edit::VirtualDirectories,
    archive::save,
    archive::view_model::BrowserSort,
    preview::{PreviewAsset, PtxPreview, PtxPreviewState},
    processing,
    resources::actions::{self, ResourceReader},
    resources::browser::{BrowserSelection, DirectoryIndex, NavigationHistory},
    resources::edit::ResourceDraft,
    resources::{ResourceCatalog, ResourceLocation, normalize_path},
};

use super::{
    catalog,
    file_navigation::{Bookmark, Clicks, FileSelection, History, SavedTarget, Visit},
    preview_geometry::Viewport,
    texture_dialog::{AttributeForm, AttributesDialog, ImportDraft},
};
use crate::{app_logs::push_application_log, file_io::Tone, open_in_tool::OpenInTool};

mod extraction;
mod files;
mod images;
mod packet_edits;
mod resources;

#[cfg(not(target_arch = "wasm32"))]
type ArchiveInput = std::path::PathBuf;
#[cfg(target_arch = "wasm32")]
type ArchiveInput = web_sys::File;

enum OpenInput {
    Selected(ArchiveInput),
    Extracted(ToolFile),
}

fn archive_log(tone: Tone, message: &'static str) {
    // Keep logs useful for a status report without copying codec errors,
    // internal resource names, or paths from the inline UI notices.
    let level = match tone {
        Tone::Normal => "INFO",
        Tone::Warning => "WARN",
        Tone::Error => "ERROR",
    };
    push_application_log("RSB", level, "ARCHIVE", message);
}

pub(super) fn packet_file_tool(path: &str) -> Option<ToolKind> {
    match ToolKind::from_path(path)? {
        kind @ (ToolKind::Newton
        | ToolKind::Rton
        | ToolKind::Wem
        | ToolKind::Particle
        | ToolKind::Reanim) => Some(kind),
        _ => None,
    }
}

#[derive(Clone)]
pub(crate) struct ArchiveSnapshot {
    pub document: Arc<ArchiveDocument>,
    pub edits: PacketEdits,
    pub removed: RemovedPackets,
    pub(super) ptx: Vec<rsb_archive::RsbPtxInfo>,
}

impl ArchiveSnapshot {
    pub(super) fn new(document: ArchiveDocument) -> Self {
        Self {
            ptx: document.ptx_infos.as_ref().clone(),
            document: Arc::new(document),
            edits: PacketEdits::new(),
            removed: RemovedPackets::new(),
        }
    }

    pub fn dirty(&self) -> bool {
        !self.edits.is_empty()
            || !self.removed.is_empty()
            || self.document.metadata_override.is_some()
            || self.ptx != *self.document.ptx_infos
    }

    fn archive_edit(&self) -> rsb_archive::RsbArchiveEdit {
        editing::archive_edit(
            &self.edits,
            &self.removed,
            self.document.packets.len(),
            &self.ptx,
            &self.document.ptx_infos,
        )
    }

    pub(super) fn presentation_archive(&self) -> Arc<ArchiveDocument> {
        let mut document = self.document.as_ref().clone();
        document.ptx_infos = Arc::new(self.ptx.clone());
        Arc::new(document)
    }

    pub(super) fn reader(&self) -> ResourceReader {
        ResourceReader::new(
            self.presentation_archive(),
            self.edits.clone(),
            self.removed.clone(),
        )
    }
}

pub(crate) struct CatalogView {
    pub catalog: Arc<ResourceCatalog>,
    pub tree: DirectoryIndex,
    pub sources: Vec<String>,
    pub warnings: Vec<String>,
    pub file_count: usize,
}

#[derive(Clone)]
pub(crate) enum Scan {
    Idle,
    Loading,
    Ready(Arc<CatalogView>),
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FileDialogMode {
    CreateDirectory,
    Rename,
    Delete,
}

#[derive(Clone)]
pub(super) struct PacketFileDialog {
    packet: Arc<PacketDocument>,
    pub target: RowSelection,
    pub mode: FileDialogMode,
    pub path: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RsgEditMode {
    Add,
    Rename,
    Properties,
    Remove,
}

#[derive(Clone)]
pub(super) struct RsgDialog {
    pub mode: RsgEditMode,
    pub index: Option<usize>,
    pub name: String,
    pub textures: u32,
}

#[derive(Clone, PartialEq)]
pub(super) struct RsbImagePreview {
    pub asset: PreviewAsset,
    pub name: String,
    pub dimensions: [u32; 2],
    pub rendered: [u32; 2],
    pub format: String,
    pub apple_channel_order: bool,
    pub summary: String,
    source: PreviewSource,
}

#[derive(Clone, PartialEq)]
enum PreviewSource {
    Ptx {
        packet_index: usize,
        file_index: usize,
    },
    Png(Arc<Vec<u8>>),
}

impl RsbImagePreview {
    fn texture(packet_index: usize, image: PtxPreview) -> Self {
        let dimensions = [image.width, image.height];
        let rendered = [image.rendered_width, image.rendered_height];
        Self {
            asset: image.asset,
            name: image.name,
            dimensions,
            rendered,
            format: image.format,
            apple_channel_order: image.apple_channel_order,
            summary: format!(
                "PTX #{} · {}",
                image.global_index,
                format_bytes(image.payload_size as u64)
            ),
            source: PreviewSource::Ptx {
                packet_index,
                file_index: image.file_index,
            },
        }
    }

    fn resource(name: String, png: actions::ResourcePng) -> Result<Self, String> {
        let dimensions = [png.width, png.height];
        Ok(Self {
            asset: PreviewAsset::from_png(&png.bytes)?,
            name,
            dimensions,
            rendered: dimensions,
            format: "PNG".into(),
            apple_channel_order: false,
            summary: format_bytes(png.bytes.len() as u64),
            source: PreviewSource::Png(Arc::new(png.bytes)),
        })
    }
}

// A logical PNG may keep its atlas's .ptx name. Use the request type for progress and errors.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PreviewKind {
    Texture,
    Resource,
}

#[derive(Clone, PartialEq)]
pub(super) enum RsbPreview {
    Loading {
        kind: PreviewKind,
        name: String,
        thumbnail: Option<RsbImagePreview>,
    },
    Ready(RsbImagePreview),
    Failed {
        kind: PreviewKind,
        name: String,
        message: String,
    },
}

impl RsbPreview {
    pub fn image(&self) -> Option<&RsbImagePreview> {
        match self {
            Self::Loading { thumbnail, .. } => thumbnail.as_ref(),
            Self::Ready(image) => Some(image),
            Self::Failed { .. } => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Loading { name, .. } | Self::Failed { name, .. } => name,
            Self::Ready(image) => &image.name,
        }
    }
}

#[derive(Clone)]
pub(super) struct PhysicalDeletion {
    packet: Option<Arc<PacketDocument>>,
    targets: BTreeSet<RowSelection>,
    pub prompt: String,
}

#[derive(Clone, Copy)]
pub(crate) struct RsbTab {
    pub id: u64,
    owner: Owner,
    handoff: OpenInTool,
    pub data: Signal<ArchiveSnapshot>,
    pub scan: Signal<Scan>,
    imports: Signal<catalog::Imports>,
    scan_epoch: Signal<u64>,
    pub history: Signal<NavigationHistory>,
    pub expanded: Signal<BTreeSet<String>>,
    pub query: Signal<String>,
    pub group: Signal<String>,
    pub kind: Signal<String>,
    pub mapping: Signal<String>,
    pub sort: Signal<BrowserSort>,
    pub selection: Signal<BrowserSelection>,
    pub grid: Signal<bool>,
    pub details: Signal<bool>,
    pub packet: Signal<Option<Arc<PacketDocument>>>,
    pub file_selection: Signal<FileSelection>,
    file_clicks: Signal<Clicks>,
    pub(super) file_history: Signal<History>,
    pub(super) file_scroll_y: Signal<Option<f32>>,
    pub(super) file_route_revision: Signal<u64>,
    pub(super) file_list: ElementRef,
    pub(super) show_file_properties: Signal<bool>,
    pub(super) file_preview: Signal<Option<PtxPreviewState>>,
    file_preview_epoch: Signal<u64>,
    pub(super) physical_deletion: Signal<Option<PhysicalDeletion>>,
    pub(super) file_dialog: Signal<Option<PacketFileDialog>>,
    pub(super) import_dialog: Signal<Option<ImportDraft>>,
    pub(super) import_as_texture: Signal<bool>,
    pub(super) attributes_dialog: Signal<Option<AttributesDialog>>,
    pub(super) attributes_form: Signal<AttributeForm>,
    pub(super) texture_encoding: Signal<String>,
    pub(super) rsg_dialog: Signal<Option<RsgDialog>>,
    pub(super) rsg_compression: Signal<String>,
    pub(super) file_name: Signal<String>,
    pub(super) file_error: Signal<Option<String>>,
    pub packet_dir: Signal<Vec<String>>,
    file_directories: Signal<BTreeMap<usize, VirtualDirectories>>,
    pub packet_query: Signal<String>,
    pub(super) file_kind: Signal<String>,
    pub packet_sort: Signal<BrowserSort>,
    pub operation: Signal<Option<String>>,
    pub export_cancel: Signal<Option<Arc<AtomicBool>>>,
    pub notice: Signal<Option<(String, bool)>>,
    pub draft: Signal<Option<ResourceDraft>>,
    pub draft_error: Signal<Option<String>>,
    pub replacement: Signal<Option<Arc<AddedFile>>>,
    pub(super) preview: Signal<Option<RsbPreview>>,
    pub(super) preview_viewport: Signal<Viewport>,
    preview_task: Stored<Option<Spawned<()>>>,
}

impl PartialEq for RsbTab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl RsbTab {
    fn task(self, job: impl Future<Output = ()> + 'static) {
        self.owner.run(|| drop(spawn(job)));
    }

    fn status(self, message: impl Into<String>, error: bool) {
        self.notice.set(Some((message.into(), error)));
    }

    fn begin(self, operation: impl Into<String>) -> bool {
        if self.operation.get_untracked().is_some() {
            return false;
        }
        batch(|| {
            self.operation.set(Some(operation.into()));
            self.notice.set(None);
        });
        true
    }

    pub fn busy(self) -> bool {
        self.operation.get().is_some()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct RsbWorkspace {
    owner: Owner,
    handoff: OpenInTool,
    pub tabs: Signal<Vec<RsbTab>>,
    pub active: Signal<Option<RsbTab>>,
    next: Signal<u64>,
    pub opening: Signal<usize>,
    chooser: Signal<bool>,
    pub drag_over: Signal<bool>,
    pub explorer: Signal<bool>,
    pub folders: Signal<bool>,
    pub file_details: Signal<bool>,
    pub notice: Signal<Option<(String, bool)>>,
    pub pending_close: Signal<Option<RsbTab>>,
}

impl crate::session::Session for RsbWorkspace {
    fn handoff_blocked(&self) -> bool {
        self.opening.get() != 0
            || self.chooser.get()
            || self.pending_close.get().is_some()
            || self.active.get().is_some_and(|tab| {
                tab.busy()
                    || tab.draft.with(Option::is_some)
                    || tab.rsg_dialog.with(Option::is_some)
                    || tab.file_dialog.with(Option::is_some)
                    || tab.physical_deletion.with(Option::is_some)
                    || tab.import_dialog.with(Option::is_some)
                    || tab.attributes_dialog.with(Option::is_some)
                    || tab.preview.with(Option::is_some)
            })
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
                    tab.data.with(|data| data.document.display_name.clone()),
                    tab.data.with(ArchiveSnapshot::dirty),
                    move || workspace.activate(tab),
                )
            })
        })
    }
}

impl RsbWorkspace {
    pub fn new(handoff: OpenInTool) -> Self {
        #[cfg(target_arch = "wasm32")]
        processing::set_worker_url(
            "./assets/rsb/worker/rsb-worker.js?v=20261119-resource-image-v2",
        );
        let tabs = signal(Vec::<RsbTab>::new());
        cleanup(move || {
            for tab in tabs.get_untracked() {
                tab.stop_export();
                tab.owner.dispose();
            }
        });
        Self {
            owner: Owner::current(),
            handoff,
            tabs,
            active: signal(None),
            next: signal(0),
            opening: signal(0),
            chooser: signal(false),
            drag_over: signal(false),
            explorer: signal(false),
            folders: signal(true),
            file_details: signal(true),
            notice: signal(None),
            pending_close: signal(None),
        }
    }

    fn task(self, job: impl Future<Output = ()> + 'static) {
        self.owner.run(|| drop(spawn(job)));
    }

    fn append(self, document: ArchiveDocument) {
        let id = self.next.get_untracked();
        self.next.set(id.wrapping_add(1));
        let (_, tab) = self.owner.run(|| {
            create_root(|| RsbTab {
                id,
                owner: Owner::current(),
                handoff: self.handoff,
                data: signal_with(ArchiveSnapshot::new(document), SignalEquals::Never),
                scan: signal_with(Scan::Idle, SignalEquals::Never),
                imports: signal_with(Default::default(), SignalEquals::Never),
                scan_epoch: signal(0),
                history: signal(NavigationHistory::default()),
                expanded: signal(BTreeSet::from([String::new()])),
                query: signal(String::new()),
                group: signal(String::new()),
                kind: signal(String::new()),
                mapping: signal(String::new()),
                sort: signal(BrowserSort::default()),
                selection: signal(BrowserSelection::default()),
                grid: signal(false),
                details: signal(true),
                packet: signal(None),
                file_selection: signal(FileSelection::default()),
                file_clicks: signal(Clicks::default()),
                file_history: signal(History::default()),
                file_scroll_y: signal(Some(0.0)),
                file_route_revision: signal(0),
                file_list: element_ref(),
                show_file_properties: signal(false),
                file_preview: signal(None),
                file_preview_epoch: signal(0),
                physical_deletion: signal_with(None, SignalEquals::Never),
                file_dialog: signal_with(None, SignalEquals::Never),
                import_dialog: signal_with(None, SignalEquals::Never),
                import_as_texture: signal(false),
                attributes_dialog: signal_with(None, SignalEquals::Never),
                attributes_form: signal(AttributeForm::default()),
                texture_encoding: signal("metadata".into()),
                rsg_dialog: signal_with(None, SignalEquals::Never),
                rsg_compression: signal("2".into()),
                file_name: signal(String::new()),
                file_error: signal(None),
                packet_dir: signal(Vec::new()),
                file_directories: signal(BTreeMap::new()),
                packet_query: signal(String::new()),
                file_kind: signal("all".into()),
                packet_sort: signal(BrowserSort::default()),
                operation: signal(None),
                export_cancel: signal_with(None, SignalEquals::Never),
                notice: signal(None),
                draft: signal_with(None, SignalEquals::Never),
                draft_error: signal(None),
                replacement: signal(None),
                preview: signal(None),
                preview_viewport: signal(Viewport::new([1.0; 2])),
                preview_task: stored(None),
            })
        });
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.activate(tab);
        });
    }

    pub fn activate(self, tab: RsbTab) {
        batch(|| {
            self.active.set(Some(tab));
            self.notice.set(None);
            if self.explorer.get_untracked() {
                tab.ensure_scan();
            }
        });
    }

    pub fn show_resources(self, open: bool) {
        batch(|| {
            self.explorer.set(open);
            if open && let Some(tab) = self.active.get_untracked() {
                tab.ensure_scan();
            }
        });
    }

    pub fn locate_resource(self, tab: RsbTab, location: ResourceLocation) {
        if self.active.get_untracked() != Some(tab) || !tab.begin(nsh_core::t!("rsb.locating")) {
            return;
        }
        let snapshot = tab.data.get_untracked();
        tab.task(async move {
            let result = async {
                let packet = if let Some(edited) = snapshot.edits.get(&location.packet_index) {
                    edited.document.clone()
                } else {
                    Arc::new(
                        processing::load_manifest_packet(snapshot.document, location.packet_index)
                            .await?,
                    )
                };
                let normalized = normalize_path(&location.path);
                let index = packet
                    .files
                    .iter()
                    .position(|file| file.path == location.path)
                    .or_else(|| {
                        packet
                            .files
                            .iter()
                            .position(|file| normalize_path(&file.path) == normalized)
                    })
                    .ok_or_else(|| nsh_core::t!("rsb.not-found"))?;
                let mut directory = archive_path_components(&packet.files[index].path);
                directory.pop();
                Ok::<_, String>((packet, index, directory))
            }
            .await;
            if !tab.owner.is_live() {
                return;
            }
            batch(|| {
                tab.operation.set(None);
                match result {
                    Ok((packet, index, directory)) => {
                        tab.file_kind.set("all".into());
                        let target = Bookmark {
                            selection: rsb_tool::archive::view_model::Selection::one(
                                SavedTarget::File(packet.files[index].path.clone()),
                            ),
                            location: BrowserLocation::Packet {
                                packet_index: packet.record.index,
                                directory,
                            },
                            ..Bookmark::default()
                        };
                        tab.visit_file_location(
                            Visit::New,
                            tab.file_bookmark(),
                            target,
                            Some(packet),
                        );
                        // A slow packet load may finish after the user switches
                        // archive tabs. Don't change that other tab's view.
                        if self.active.get_untracked() == Some(tab) {
                            self.show_resources(false);
                        }
                        tab.status(
                            nsh_core::t!(
                                "rsb.located",
                                packet = location.packet_name,
                                path = location.path
                            ),
                            false,
                        );
                    }
                    Err(error) => tab.status(nsh_core::t!("rsb.locate-error", error = error), true),
                }
            });
        });
    }

    pub fn request_close(self, tab: RsbTab) {
        if tab.busy() {
            return;
        }
        if tab.data.with(ArchiveSnapshot::dirty) {
            self.pending_close.set(Some(tab));
        } else {
            self.close(tab);
        }
    }

    pub fn close(self, tab: RsbTab) {
        batch(|| {
            self.pending_close.set(None);
            if crate::session::close(self.tabs, self.active, tab)
                && let Some(next) = self.active.get_untracked()
            {
                self.activate(next);
            }
        });
        crate::session::dispose_tab(tab.owner);
    }

    pub fn choose(self) {
        if self.chooser.get_untracked() {
            return;
        }
        self.chooser.set(true);
        #[cfg(target_arch = "wasm32")]
        let picker = crate::platform::files::web::pick_filtered(".rsb", false);
        #[cfg(not(target_arch = "wasm32"))]
        let picker = FileDialog::new().open_files();
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let paths = match picker {
                Ok(picker) => Ok(picker.await),
                Err(error) => Err(error),
            };
            #[cfg(not(target_arch = "wasm32"))]
            let paths = picker.await;
            self.chooser.set(false);
            match paths {
                Ok(paths) => self.open(paths),
                Err(error) => {
                    archive_log(Tone::Error, "Could not select archive");
                    self.notice.set(Some((error, true)));
                }
            }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn drop_native(self, event: &FileDropEvent) {
        self.open(
            event
                .uris
                .iter()
                .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
                .collect(),
        );
    }

    pub fn open(self, paths: Vec<ArchiveInput>) {
        self.drag_over.set(false);
        self.open_inputs(paths.into_iter().map(OpenInput::Selected).collect());
    }

    pub fn open_extracted(self, files: Vec<ToolFile>) {
        self.open_inputs(files.into_iter().map(OpenInput::Extracted).collect());
    }

    fn open_inputs(self, inputs: Vec<OpenInput>) {
        if inputs.is_empty() {
            return;
        }
        self.opening.update(|count| *count += inputs.len());
        self.notice.set(None);
        self.task(async move {
            for input in inputs {
                let loaded = match input {
                    OpenInput::Extracted(file) => open_extracted_archive(file).await,
                    #[cfg(target_arch = "wasm32")]
                    OpenInput::Selected(file) => rsb_tool::web::file::open_browser(file).await,
                    #[cfg(not(target_arch = "wasm32"))]
                    OpenInput::Selected(path) => processing::open_native(path).await,
                };
                batch(|| {
                    self.opening.update(|count| *count -= 1);
                    match loaded {
                        Ok(document) => {
                            #[cfg(not(target_arch = "wasm32"))]
                            if let Some(path) = document.source_path()
                                && let Some(tab) = self.tabs.with_untracked(|tabs| {
                                    tabs.iter().copied().find(|tab| {
                                        tab.data.with_untracked(|data| {
                                            data.document.source_path() == Some(path)
                                        })
                                    })
                                })
                            {
                                self.activate(tab);
                                return;
                            }
                            self.append(document);
                            archive_log(Tone::Normal, "Opened archive");
                        }
                        Err(error) => {
                            archive_log(Tone::Error, "Could not open archive");
                            self.notice.set(Some((
                                nsh_core::t!("rsb.open-rsb-error", error = error),
                                true,
                            )));
                        }
                    }
                });
            }
        });
    }

    pub fn save(self, tab: RsbTab, save_as: bool) {
        let snapshot = tab.data.get_untracked();
        let dirty = snapshot.dirty();
        if (!dirty && !save_as) || !tab.begin(nsh_core::t!("rsb.saving")) {
            return;
        }
        let selection = tab.selected_resource().map(|row| row.entry);
        tab.task(async move {
            // Remember the view running against the original path while the
            // save dialog and streaming write are in flight.
            let edit = dirty.then(|| snapshot.archive_edit());
            #[cfg(target_arch = "wasm32")]
            let result = save_browser(snapshot, edit).await;
            #[cfg(not(target_arch = "wasm32"))]
            let result = self.save_native(tab, snapshot, edit, save_as).await;
            if !tab.owner.is_live() {
                return;
            }
            batch(|| {
                tab.operation.set(None);
                match result {
                    Ok(SaveResult::Saved(document)) => {
                        tab.close_preview();
                        tab.data.set(ArchiveSnapshot::new(*document));
                        tab.packet.set(None);
                        tab.packet_dir.set(Vec::new());
                        tab.file_directories.set(BTreeMap::new());
                        tab.packet_query.set(String::new());
                        tab.file_kind.set("all".into());
                        tab.file_selection.set(FileSelection::default());
                        tab.file_clicks.set(Clicks::default());
                        tab.file_history.set(History::default());
                        tab.file_scroll_y.set(Some(0.0));
                        tab.file_route_revision
                            .update(|revision| *revision = revision.wrapping_add(1));
                        tab.invalidate_file_preview();
                        if self.explorer.get_untracked()
                            || !tab.scan.with_untracked(|scan| matches!(scan, Scan::Idle))
                        {
                            tab.refresh(selection);
                        }
                        archive_log(Tone::Normal, "Saved and verified archive");
                        tab.status(nsh_core::t!("rsb.saved"), false);
                    }
                    #[cfg(target_arch = "wasm32")]
                    Ok(SaveResult::Original) => {
                        archive_log(Tone::Normal, "Exported unchanged archive");
                        tab.status(nsh_core::t!("rsb.exported-original"), false);
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    Ok(SaveResult::Cancelled) => {}
                    Err(error) => {
                        archive_log(Tone::Error, "Could not save archive");
                        tab.status(nsh_core::t!("rsb.save-failed", error = error), true);
                    }
                }
            });
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn save_native(
        self,
        tab: RsbTab,
        snapshot: ArchiveSnapshot,
        edit: Option<rsb_archive::RsbArchiveEdit>,
        save_as: bool,
    ) -> Result<SaveResult, String> {
        let path = if let Some(path) = snapshot.document.source_path().filter(|_| !save_as) {
            path.to_path_buf()
        } else {
            let dialog = FileDialog::new()
                .file_name(&snapshot.document.display_name)
                .filter(FileFilter::new("RSB", ["rsb"]));
            let Some(path) = dialog.save_file().await? else {
                return Ok(SaveResult::Cancelled);
            };
            path
        };
        let open = self.tabs.with_untracked(|tabs| {
            tabs.iter()
                .filter(|&&other| other != tab)
                .filter_map(|other| {
                    other.data.with_untracked(|data| {
                        data.document.source_path().map(std::path::Path::to_owned)
                    })
                })
                .collect::<Vec<_>>()
        });
        let in_use = nsh_core::t!("rsb.in-use");
        let document = blocking(move || {
            if save::target_in_use(&path, &open) {
                return Err(in_use);
            }
            save::write_native(&snapshot.document, edit.as_ref(), path)
        })
        .await
        .map_err(|error| error.to_string())??;
        Ok(SaveResult::Saved(Box::new(document)))
    }
}

async fn open_extracted_archive(file: ToolFile) -> Result<ArchiveDocument, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let name = file.leaf_name().to_owned();
        let (_, bytes) = file.into_bytes();
        processing::open_memory(name, bytes).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        // Extraction already materialized this individual resource. Move it
        // into a browser File so the new tab reads bounded slices and an
        // unchanged Save As uses the original bytes, including any padding.
        rsb_tool::web::file::check_read_size(file.bytes.len())?;
        let bytes = js_sys::Uint8Array::from(file.bytes.as_slice());
        let parts = js_sys::Array::of1(&bytes);
        let input = web_sys::File::new_with_blob_sequence(&parts, file.leaf_name())
            .map_err(|error| nsh_core::t!("rsb.embedded-error", error = format!("{:?}", error)))?;
        drop(file);
        rsb_tool::web::file::open_browser(input).await
    }
}

enum SaveResult {
    Saved(Box<ArchiveDocument>),
    #[cfg(target_arch = "wasm32")]
    Original,
    #[cfg(not(target_arch = "wasm32"))]
    Cancelled,
}

#[cfg(target_arch = "wasm32")]
async fn save_browser(
    snapshot: ArchiveSnapshot,
    edit: Option<rsb_archive::RsbArchiveEdit>,
) -> Result<SaveResult, String> {
    let document = snapshot.document;
    let name = &document.display_name;
    if edit.is_none()
        && let Some(file) = document.browser_file()
    {
        crate::platform::files::web::download_blob(name, file)?;
        return Ok(SaveResult::Original);
    }
    let file = save::browser_file(document.clone(), &edit.unwrap_or_default()).await?;
    let mut saved = rsb_tool::web::file::open_browser(file.clone()).await?;
    saved.channel_order_mode = document.channel_order_mode;
    crate::platform::files::web::download_blob(name, &file)?;
    Ok(SaveResult::Saved(Box::new(saved)))
}

const MAX_PICKED_BYTES: u64 = 128 * 1024 * 1024;
#[cfg(target_arch = "wasm32")]
const PHYSICAL_PICK_LIMIT: u64 = MAX_PICKED_BYTES;
#[cfg(not(target_arch = "wasm32"))]
const PHYSICAL_PICK_LIMIT: u64 = u32::MAX as u64;

fn file_pick_limit(limit: u64) -> crate::i18n::Message {
    if limit == MAX_PICKED_BYTES {
        crate::i18n::message!("rsb.selection-limit")
    } else {
        crate::i18n::message!("rsb.rsg-limit")
    }
}

fn pick_one_file(limit: u64) -> impl Future<Output = Result<Option<AddedFile>, String>> {
    let picked = pick_packet_files(false, limit);
    async move { Ok(picked.await?.into_iter().next()) }
}

#[cfg(not(target_arch = "wasm32"))]
async fn pick_packet_files(multiple: bool, limit: u64) -> Result<Vec<AddedFile>, String> {
    use std::io::Read;
    let paths = crate::platform::files::pick_files("", multiple).await?;
    blocking(move || {
        let mut output = Vec::with_capacity(paths.len());
        let mut remaining = limit;
        for path in paths {
            let name = path
                .file_name()
                .ok_or(crate::i18n::message!("rsb.missing-name"))?
                .to_string_lossy()
                .into_owned();
            let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
            if file.metadata().map_err(|error| error.to_string())?.len() > remaining {
                return Err(file_pick_limit(limit));
            }
            let mut data = Vec::new();
            file.take(remaining + 1)
                .read_to_end(&mut data)
                .map_err(|error| error.to_string())?;
            remaining = remaining
                .checked_sub(data.len() as u64)
                .ok_or_else(|| file_pick_limit(limit))?;
            output.push(AddedFile { name, data });
        }
        Ok(output)
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(crate::i18n::Message::resolve)
}

#[cfg(target_arch = "wasm32")]
fn pick_packet_files(
    multiple: bool,
    limit: u64,
) -> impl Future<Output = Result<Vec<AddedFile>, String>> {
    let picked = crate::platform::files::web::pick_selection("", false, multiple);
    async move {
        let files = picked?.await;
        let size = files
            .iter()
            .fold(0_u64, |size, file| size.saturating_add(file.size() as u64));
        if size > limit {
            return Err(file_pick_limit(limit).resolve());
        }
        let mut output = Vec::with_capacity(files.len());
        for file in files {
            output.push(AddedFile {
                name: file.name(),
                data: rsb_tool::web::file::read_range(&file, 0, file.size() as usize).await?,
            });
        }
        Ok(output)
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) async fn save_small_file(name: &str, bytes: Arc<Vec<u8>>) -> Result<bool, String> {
    crate::platform::files::web::download(name, &bytes).map(|()| true)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn save_small_file(name: &str, bytes: Arc<Vec<u8>>) -> Result<bool, String> {
    let dialog = FileDialog::new().file_name(name);
    let Some(path) = dialog.save_file().await? else {
        return Ok(false);
    };
    blocking(move || crate::platform::files::write_path(&path, &bytes))
        .await
        .map_err(|error| error.to_string())?
        .map(|()| true)
}

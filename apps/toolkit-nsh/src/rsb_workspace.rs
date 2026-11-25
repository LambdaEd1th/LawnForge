use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use nsh_core::{
    element::{SignalEquals, create_root, signal_with},
    prelude::*,
};
use rsb_tool::{
    archive_editing::{PacketChange, PacketEdit},
    archive_save,
    domain::{
        ArchiveChannelOrderMode, ArchiveDocument, BrowserLocation, PacketDocument, RowSelection,
        archive_path_components, format_bytes,
    },
    editing::{self, AddedFile, PacketEdits, RemovedPackets},
    packet_edit::{FileChange, FileEdit, VirtualDirectories},
    preview::{self, PreviewAsset, PreviewQuality, PtxPreview, PtxPreviewState},
    processing,
    resource_actions::{self, ResourceReader},
    resource_browser::{BrowserSelection, BrowserTarget, DirectoryIndex, NavigationHistory},
    resource_edit::{self, ResourceDraft, ResourceEditMode},
    resources::{
        MappedResource, MappingState, ResourceCatalog, ResourceEntry, ResourceLocation,
        normalize_path,
    },
    texture_edit::{self, TextureAttributes, TextureImport},
    view_model::BrowserSort,
};
use toolkit_ui::{ToolFile, ToolKind, push_application_log};

use crate::{
    converter::Tone,
    open_in_tool::OpenInTool,
    rsb_catalog,
    rsb_file_navigation::{Bookmark, Clicks, History, Selection, Visit},
    rsb_preview_geometry::Viewport,
    rsb_texture_dialog::{
        AttributeForm, AttributesDialog, AttributesTarget, ImportDraft, encoding_key,
        selected_encoding,
    },
    tool_drawer::ToolDrawer,
};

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

pub(super) fn packet_file_tool(path: &str) -> Option<(ToolKind, &'static str)> {
    let kind = ToolKind::from_path(path)?;
    let label = match kind {
        ToolKind::Newton => "在 NEWTON Manifest 中打开",
        ToolKind::Rton => "在 RTON Editor 中打开",
        ToolKind::Wem => "在 WEM Audio 中打开",
        ToolKind::Particle => "在 Particle 中打开",
        ToolKind::Reanim => "在 REANIM 中打开",
        _ => return None,
    };
    Some((kind, label))
}

#[derive(Clone)]
pub(crate) struct ArchiveSnapshot {
    pub document: Arc<ArchiveDocument>,
    pub edits: PacketEdits,
    pub removed: RemovedPackets,
    pub(super) ptx: Vec<rsb_archive::RsbPtxInfo>,
}

impl ArchiveSnapshot {
    fn new(document: ArchiveDocument) -> Self {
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

    fn reader(&self) -> ResourceReader {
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
    pub footer: String,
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
        let mut footer = format!(
            "PTX #{}  •  {}",
            image.global_index,
            format_bytes(image.payload_size as u64)
        );
        if dimensions != rendered {
            footer.push_str(&format!("  •  预览 {} × {}", rendered[0], rendered[1]));
        }
        Self {
            asset: image.asset,
            name: image.name,
            dimensions,
            rendered,
            format: image.format,
            apple_channel_order: image.apple_channel_order,
            footer,
            source: PreviewSource::Ptx {
                packet_index,
                file_index: image.file_index,
            },
        }
    }

    fn resource(name: String, png: resource_actions::ResourcePng) -> Result<Self, String> {
        let dimensions = [png.width, png.height];
        Ok(Self {
            asset: PreviewAsset::from_png(&png.bytes)?,
            name,
            dimensions,
            rendered: dimensions,
            format: "PNG".into(),
            apple_channel_order: false,
            footer: format!("{}  •  PNG", format_bytes(png.bytes.len() as u64)),
            source: PreviewSource::Png(Arc::new(png.bytes)),
        })
    }
}

#[derive(Clone, PartialEq)]
pub(super) enum RsbPreview {
    Loading {
        name: String,
        thumbnail: Option<RsbImagePreview>,
    },
    Ready(RsbImagePreview),
    Failed {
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

#[derive(Clone, Copy)]
pub(crate) struct RsbTab {
    pub id: u64,
    owner: Owner,
    handoff: OpenInTool,
    pub data: Signal<ArchiveSnapshot>,
    pub scan: Signal<Scan>,
    imports: Signal<rsb_catalog::Imports>,
    scan_epoch: Signal<u64>,
    pub history: Signal<NavigationHistory>,
    pub expanded: Signal<BTreeSet<String>>,
    pub query: Signal<String>,
    pub group: Signal<String>,
    pub kind: Signal<String>,
    pub mapping: Signal<String>,
    pub open_as: Signal<String>,
    pub sort: Signal<BrowserSort>,
    pub selection: Signal<BrowserSelection>,
    pub grid: Signal<bool>,
    pub details: Signal<bool>,
    pub packet: Signal<Option<Arc<PacketDocument>>>,
    pub file_selection: Signal<Option<RowSelection>>,
    file_clicks: Signal<Clicks>,
    pub(super) file_history: Signal<History>,
    pub(super) file_scroll_y: Signal<Option<f32>>,
    pub(super) file_route_revision: Signal<u64>,
    pub(super) file_list: ElementRef,
    pub(super) show_file_properties: Signal<bool>,
    pub(super) file_preview: Signal<Option<PtxPreviewState>>,
    file_preview_epoch: Signal<u64>,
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
    pub operation: Signal<Option<&'static str>>,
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

    fn begin(self, operation: &'static str) -> bool {
        if self.operation.get_untracked().is_some() {
            return false;
        }
        batch(|| {
            self.operation.set(Some(operation));
            self.notice.set(None);
        });
        true
    }

    pub fn busy(self) -> bool {
        self.operation.get().is_some()
    }

    pub fn ensure_scan(self) {
        if self.scan.with_untracked(|scan| matches!(scan, Scan::Idle)) {
            self.refresh(None);
        }
    }

    pub fn rescan(self) {
        if !self.busy() && !self.scan.with(|scan| matches!(scan, Scan::Loading)) {
            self.refresh(self.selected_resource().map(|row| row.entry));
        }
    }

    fn refresh(self, selection: Option<ResourceEntry>) {
        self.refresh_prepared(selection, None);
    }

    fn refresh_prepared(
        self,
        selection: Option<ResourceEntry>,
        prepared: Option<rsb_catalog::Prepared>,
    ) {
        let epoch = self.scan_epoch.get_untracked().wrapping_add(1);
        batch(|| {
            self.scan_epoch.set(epoch);
            self.scan.set(Scan::Loading);
            self.selection.set(BrowserSelection::default());
            self.close_preview();
        });
        let snapshot = self.data.get_untracked();
        let imports = self.imports.get_untracked();
        self.task(async move {
            let result = rsb_catalog::scan(snapshot, imports, prepared).await;
            if !self.owner.is_live() || self.scan_epoch.get_untracked() != epoch {
                return;
            }
            batch(|| match result {
                Ok(ready) => {
                    if !self.history.with_untracked(|history| {
                        ready.tree.directories.contains_key(history.current())
                    }) {
                        self.history.set(NavigationHistory::default());
                    }
                    if let Some(entry) = selection
                        && let Some(index) = ready.catalog.rows.iter().position(|row| {
                            row.entry.id == entry.id
                                && row.entry.subgroup == entry.subgroup
                                && row.entry.path == entry.path
                                && row.entry.resolution == entry.resolution
                                && row.entry.language == entry.language
                        })
                    {
                        self.selection.update(|selection| {
                            let target = BrowserTarget::Resource(index);
                            selection.targets.insert(target.clone());
                            selection.focused = Some(target);
                        });
                    }
                    self.scan.set(Scan::Ready(Arc::new(ready)));
                    archive_log(Tone::Normal, "Indexed resources");
                }
                Err(error) => {
                    self.scan.set(Scan::Failed(error));
                    archive_log(Tone::Error, "Could not index resources");
                }
            });
        });
    }

    pub fn can_import(self) -> bool {
        !self.busy() && !self.scan.with(|scan| matches!(scan, Scan::Loading))
    }

    pub fn import_manifest(self) {
        if !self.can_import() || !self.begin("正在导入资源清单…") {
            return;
        }
        let pick = rsb_catalog::pick_manifest(self.imports.get_untracked());
        self.task(async move {
            let result = pick.await;
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(Some(import)) => {
                        let selection = self.selected_resource().map(|row| row.entry);
                        self.imports.set(import.imports);
                        archive_log(Tone::Normal, "Imported resource manifest for mapping");
                        self.status(
                            format!(
                                "已导入 {} · {} 个资源，仅用于映射",
                                import.name, import.count
                            ),
                            false,
                        );
                        self.refresh_prepared(selection, import.prepared);
                    }
                    Ok(None) => {}
                    // A failed import never mutates the existing catalog or the archive.
                    Err(error) => {
                        archive_log(Tone::Error, "Could not import resource manifest");
                        self.status(format!("导入失败：{error}"), true);
                    }
                }
            });
        });
    }

    pub fn navigate(self, path: String, catalog: &CatalogView) {
        batch(|| {
            self.expanded
                .update(|expanded| expanded.extend(catalog.tree.breadcrumbs(&path)));
            self.history.update(|history| history.navigate(path));
            self.query.set(String::new());
            self.selection.set(BrowserSelection::default());
        });
    }

    pub fn go(self, forward: bool) {
        batch(|| {
            self.history.update(|history| {
                if forward {
                    history.forward()
                } else {
                    history.back()
                }
            });
            self.query.set(String::new());
            self.selection.set(BrowserSelection::default());
        });
    }

    pub fn selected_resource(self) -> Option<MappedResource> {
        let Some(BrowserTarget::Resource(index)) = self.selection.with(|sel| sel.focused.clone())
        else {
            return None;
        };
        self.scan.with(|scan| match scan {
            Scan::Ready(view) => view.catalog.rows.get(index).cloned(),
            _ => None,
        })
    }

    fn file_bookmark(self) -> Bookmark {
        let packet = self.packet.get_untracked();
        Bookmark {
            location: packet.as_ref().map_or(BrowserLocation::Archive, |packet| {
                BrowserLocation::Packet {
                    packet_index: packet.record.index,
                    directory: self.packet_dir.get_untracked(),
                }
            }),
            query: self.packet_query.get_untracked(),
            kind: Some(self.file_kind.get_untracked()),
            sort: Some(self.packet_sort.get_untracked()),
            scroll_y: self.file_scroll_y.get_untracked(),
            selection: self
                .file_selection
                .get_untracked()
                .and_then(|selection| Selection::capture(selection, packet.as_deref())),
        }
    }

    fn visit_file_location(
        self,
        visit: Visit,
        previous: Bookmark,
        destination: Bookmark,
        packet: Option<Arc<PacketDocument>>,
    ) {
        if previous.location != destination.location || !matches!(visit, Visit::New) {
            self.file_history
                .update(|history| history.record(visit, previous));
        }
        let directory = match destination.location {
            BrowserLocation::Archive => Vec::new(),
            BrowserLocation::Packet { mut directory, .. } => {
                if let Some(packet) = &packet {
                    let folders = self.virtual_dirs(packet.record.index);
                    while !packet.directory_index.has_directory(&directory)
                        && !folders.iter().any(|path| path.starts_with(&directory))
                        && directory.pop().is_some()
                    {}
                }
                directory
            }
        };
        let selection = destination
            .selection
            .and_then(|value| value.restore(packet.as_deref()));
        batch(|| {
            self.close_preview();
            self.packet_dir.set(directory);
            self.packet_query.set(destination.query);
            if let Some(kind) = destination.kind {
                self.file_kind.set(kind);
            }
            if let Some(sort) = destination.sort {
                self.packet_sort.set(sort);
            }
            self.file_scroll_y.set(destination.scroll_y);
            self.file_route_revision
                .update(|revision| *revision = revision.wrapping_add(1));
            self.file_selection.set(selection);
            self.file_clicks.set(Clicks::default());
            self.packet.set(packet);
        });
        self.update_file_preview();
    }

    fn navigate_files(self, destination: Bookmark, visit: Visit) {
        if self.busy() {
            return;
        }
        let previous = self.file_bookmark();
        if matches!(visit, Visit::New) && previous.location == destination.location {
            return;
        }
        let BrowserLocation::Packet {
            packet_index: index,
            ..
        } = destination.location
        else {
            self.visit_file_location(visit, previous, destination, None);
            return;
        };
        if let Some(packet) = self
            .packet
            .get_untracked()
            .filter(|packet| packet.record.index == index)
        {
            self.visit_file_location(visit, previous, destination, Some(packet));
            return;
        }
        if !self.begin("正在读取 RSG…") {
            return;
        }
        let snapshot = self.data.get_untracked();
        self.task(async move {
            let result = if snapshot.removed.contains(&index) {
                Err("该 RSG 已从当前归档移除".into())
            } else if let Some(edit) = snapshot.edits.get(&index) {
                Ok(edit.document.clone())
            } else {
                processing::load_packet(snapshot.document, index)
                    .await
                    .map(Arc::new)
            };
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(packet) => {
                        self.visit_file_location(visit, previous, destination, Some(packet))
                    }
                    Err(error) => self.status(error, true),
                }
            });
        });
    }

    pub fn open_packet(self, index: usize) {
        self.navigate_files(
            Bookmark {
                location: BrowserLocation::Packet {
                    packet_index: index,
                    directory: Vec::new(),
                },
                ..Bookmark::default()
            },
            Visit::New,
        );
    }

    pub fn open_file_directory(self, directory: Vec<String>) {
        if let Some(packet) = self.packet.get_untracked() {
            self.navigate_files(
                Bookmark {
                    location: BrowserLocation::Packet {
                        packet_index: packet.record.index,
                        directory,
                    },
                    ..Bookmark::default()
                },
                Visit::New,
            );
        }
    }

    pub fn open_archive_root(self) {
        let selection = self.packet.with_untracked(|packet| {
            packet
                .as_ref()
                .map(|packet| Selection::Packet(packet.record.index))
        });
        self.navigate_files(
            Bookmark {
                selection,
                ..Bookmark::default()
            },
            Visit::New,
        );
    }

    pub fn up_file_directory(self) {
        let Some(packet) = self.packet.get_untracked() else {
            return;
        };
        let path = self.packet_dir.get_untracked();
        let (location, fallback) = if path.is_empty() {
            (
                BrowserLocation::Archive,
                Selection::Packet(packet.record.index),
            )
        } else {
            let mut parent = path.clone();
            parent.pop();
            (
                BrowserLocation::Packet {
                    packet_index: packet.record.index,
                    directory: parent,
                },
                Selection::Directory(path),
            )
        };
        let mut destination = self
            .file_history
            .with_untracked(|history| history.latest(&location).cloned())
            .unwrap_or(Bookmark {
                location,
                ..Bookmark::default()
            });
        destination.selection.get_or_insert(fallback);
        self.navigate_files(destination, Visit::New);
    }

    pub(super) fn file_go(self, visit: Visit) {
        if let Some(destination) = self
            .file_history
            .with_untracked(|history| history.destination(visit).cloned())
        {
            self.navigate_files(destination, visit);
        }
    }

    pub fn clear_file_selection(self) {
        self.select_file_context(None);
    }

    pub(super) fn select_file_context(self, target: Option<RowSelection>) {
        self.file_clicks.set(Clicks::default());
        self.set_file_selection(target);
    }

    pub(super) fn reset_file_scroll(self) {
        self.file_scroll_y.set(Some(0.0));
        self.file_list.scroll_to_offset(Points(0.0), false);
    }

    pub(super) fn refilter_files(self) {
        self.clear_file_selection();
        self.reset_file_scroll();
    }

    fn set_file_selection(self, target: Option<RowSelection>) {
        if self.file_selection.get_untracked() != target {
            self.file_selection.set(target);
            self.update_file_preview();
        }
    }

    pub fn start_file_press(self, target: RowSelection, event: &PressEvent) {
        if !self.busy() {
            self.file_clicks
                .update(|sequence| sequence.begin(target, event));
        }
    }

    pub fn press_file_row(self, target: RowSelection, clicks: u32) {
        if self.busy() {
            return;
        }
        let mut activate = false;
        self.file_clicks
            .update(|sequence| activate = sequence.press(&target, clicks));
        self.set_file_selection(Some(target.clone()));
        if activate {
            self.activate_file_row(target);
        }
    }

    pub fn activate_file_row(self, target: RowSelection) {
        if self.busy() {
            return;
        }
        self.file_clicks.set(Clicks::default());
        self.set_file_selection(Some(target.clone()));
        match target {
            RowSelection::Packet(index) => self.open_packet(index),
            RowSelection::Directory(path) => self.open_file_directory(path),
            RowSelection::File(index) => {
                if let Some(packet) = self.packet.get_untracked() {
                    if packet.files.get(index).is_some_and(|file| {
                        file.is_part1 || file.path.to_ascii_lowercase().ends_with(".ptx")
                    }) {
                        self.open_file_preview();
                    } else {
                        self.open_packet_file(&packet, index);
                    }
                }
            }
        }
    }

    pub(super) fn can_open_file_item(self) -> bool {
        !self.busy()
            && match self.file_selection.get() {
                Some(RowSelection::Packet(_) | RowSelection::Directory(_)) => true,
                Some(RowSelection::File(index)) => self.packet.with(|packet| {
                    packet
                        .as_ref()
                        .and_then(|packet| packet.files.get(index))
                        .is_some_and(|file| file.is_part1 || packet_file_tool(&file.path).is_some())
                }),
                None => false,
            }
    }

    fn invalidate_file_preview(self) -> u64 {
        let next = self.file_preview_epoch.get_untracked().wrapping_add(1);
        self.file_preview_epoch.set(next);
        self.file_preview.set(None);
        next
    }

    fn selected_texture(self) -> Option<(Arc<PacketDocument>, usize)> {
        let (packet, index) = self.focused_packet_file()?;
        let file = &packet.files[index];
        (file.is_part1 || file.path.to_ascii_lowercase().ends_with(".ptx"))
            .then_some((packet, index))
    }

    fn update_file_preview(self) {
        let epoch = self.invalidate_file_preview();
        let Some((packet, file_index)) = self.selected_texture() else {
            return;
        };
        let quality = PreviewQuality::Thumbnail;
        self.file_preview.set(Some(PtxPreviewState::Loading {
            file_index,
            quality,
        }));
        self.task(async move {
            // Coalesce rapid row and mode changes; late results from a different
            // packet or channel mode must not replace the current thumbnail.
            timer(std::time::Duration::from_millis(55)).await;
            if self.file_preview_epoch.get_untracked() != epoch {
                return;
            }
            let archive = self
                .data
                .with_untracked(ArchiveSnapshot::presentation_archive);
            let result = match preview::prepare_preview(&archive, packet, file_index, quality) {
                Ok(prepared) => preview::decode_for_tab(prepared).await,
                Err(error) => Err(error),
            };
            if !self.owner.is_live() || self.file_preview_epoch.get_untracked() != epoch {
                return;
            }
            self.file_preview.set(Some(match result {
                Ok(image) => PtxPreviewState::Ready(image),
                Err(message) => PtxPreviewState::Error {
                    file_index,
                    quality,
                    message,
                },
            }));
        });
    }

    pub fn set_file_channel_order(self, mode: ArchiveChannelOrderMode) {
        if self.busy()
            || self
                .data
                .with_untracked(|data| data.document.channel_order_mode == mode)
        {
            return;
        }
        self.data
            .update(|data| Arc::make_mut(&mut data.document).channel_order_mode = mode);
        self.close_preview();
        self.update_file_preview();
    }

    pub(super) fn close_preview(self) {
        if let Some(task) = self.preview_task.replace(None) {
            task.cancel();
        }
        self.preview.set(None);
    }

    fn show_preview(
        self,
        name: String,
        thumbnail: Option<RsbImagePreview>,
        load: impl Future<Output = Result<RsbImagePreview, String>> + 'static,
    ) {
        batch(|| {
            self.close_preview();
            self.show_file_properties.set(false);
            self.preview_viewport.set(Viewport::new(
                thumbnail
                    .as_ref()
                    .map_or([1.0; 2], |image| image.rendered.map(|axis| axis as f32)),
            ));
            self.preview.set(Some(RsbPreview::Loading {
                name: name.clone(),
                thumbnail,
            }));
        });
        let task = self.owner.run(|| {
            spawn(async move {
                let result = load.await;
                if self.owner.is_live() {
                    batch(|| {
                        self.preview.set(Some(match result {
                            Ok(image) => {
                                self.preview_viewport.update(|viewport| {
                                    viewport.set_image(image.rendered.map(|axis| axis as f32))
                                });
                                RsbPreview::Ready(image)
                            }
                            Err(message) => RsbPreview::Failed { name, message },
                        }));
                    });
                }
            })
        });
        self.preview_task.replace(Some(task));
    }

    pub fn open_file_preview(self) {
        if self.busy() {
            return;
        }
        let Some((packet, index)) = self.selected_texture() else {
            return;
        };
        let packet_index = packet.record.index;
        let path = &packet.files[index].path;
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned();
        let thumbnail = self.file_preview.with_untracked(|state| match state {
            Some(PtxPreviewState::Ready(image)) if image.file_index == index => {
                Some(RsbImagePreview::texture(packet_index, image.clone()))
            }
            _ => None,
        });
        let archive = self
            .data
            .with_untracked(ArchiveSnapshot::presentation_archive);
        self.show_preview(name, thumbnail, async move {
            let prepared =
                preview::prepare_preview(&archive, packet, index, PreviewQuality::Detail)?;
            let image = preview::decode_for_tab(prepared).await?;
            Ok(RsbImagePreview::texture(packet_index, image))
        });
    }

    pub fn export_file_png(self) {
        let Some((packet, index)) = self.selected_texture() else {
            return;
        };
        self.export_texture_png(packet, index);
    }

    fn export_texture_png(self, packet: Arc<PacketDocument>, index: usize) {
        if !self.begin("正在导出原尺寸 PNG…") {
            return;
        }
        let archive = self
            .data
            .with_untracked(ArchiveSnapshot::presentation_archive);
        self.task(async move {
            let result = async {
                let prepared = preview::prepare_png_export(&archive, packet, index)?;
                let image =
                    processing::decode_png(prepared.packet, prepared.file_index, prepared.spec)
                        .await?;
                save_small_file(&prepared.output_name, Arc::new(image.png)).await
            }
            .await;
            if self.owner.is_live() {
                self.finish_export(
                    result,
                    "Exported preview PNG",
                    "Could not export preview PNG",
                );
            }
        });
    }

    pub(super) fn copy_preview_image(self, asset: PreviewAsset) {
        if !self.begin("正在复制图像…") {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        let copy = rsb_tool::platform::begin_copy_preview_image(&asset.url());
        self.task(async move {
            #[cfg(not(target_arch = "wasm32"))]
            let result = blocking(move || {
                pollster::block_on(rsb_tool::platform::copy_preview_image(&asset.url()))
            })
            .await
            .map_err(|error| error.to_string())
            .and_then(|result| result);
            #[cfg(target_arch = "wasm32")]
            let result = {
                let result = match copy {
                    Ok(copy) => copy.await.map(|_| ()).map_err(|error| format!("{error:?}")),
                    Err(error) => Err(error),
                };
                drop(asset);
                result
            };
            if self.owner.is_live() {
                batch(|| {
                    self.operation.set(None);
                    match result {
                        Ok(()) => {
                            archive_log(Tone::Normal, "Copied preview image");
                            self.status("已复制预览图像", false);
                        }
                        Err(error) => {
                            archive_log(Tone::Error, "Could not copy preview image");
                            self.status(format!("复制图像失败：{error}"), true);
                        }
                    }
                });
            }
        });
    }

    pub(super) fn copy_current_preview(self) {
        if let Some(asset) = self
            .preview
            .with_untracked(|preview| preview.as_ref()?.image().map(|image| image.asset.clone()))
        {
            self.copy_preview_image(asset);
        }
    }

    pub(super) fn export_current_preview(self) {
        let image = self
            .preview
            .with_untracked(|preview| preview.as_ref()?.image().cloned());
        let Some(image) = image else { return };
        match image.source {
            PreviewSource::Ptx {
                packet_index,
                file_index,
            } => {
                if let Some(packet) = self
                    .packet
                    .get_untracked()
                    .filter(|packet| packet.record.index == packet_index)
                {
                    self.export_texture_png(packet, file_index);
                }
            }
            PreviewSource::Png(bytes) => {
                if !self.begin("正在导出原尺寸 PNG…") {
                    return;
                }
                let name = image.name.rsplit(['/', '\\']).next().unwrap_or(&image.name);
                let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
                let output = format!("{stem}.png");
                self.task(async move {
                    let result = save_small_file(&output, bytes).await;
                    if self.owner.is_live() {
                        self.finish_export(
                            result,
                            "Exported preview PNG",
                            "Could not export preview PNG",
                        );
                    }
                });
            }
        }
    }

    pub fn preview_row(self, row: MappedResource) {
        if !resource_actions::can_preview(&row) || self.busy() {
            return;
        }
        let snapshot = self.data.get_untracked();
        let name = resource_actions::output_path(&row);
        self.show_preview(name.clone(), None, async move {
            let pixels = snapshot.reader().png_with_size(&row).await?;
            RsbImagePreview::resource(name, pixels)
        });
    }

    pub fn open_resource(self, row: MappedResource) {
        if !resource_actions::can_extract(&row) {
            return;
        }
        let explicit = self
            .open_as
            .with_untracked(|mode| OpenInTool::destination(mode));
        if explicit.is_none() && resource_actions::can_preview(&row) {
            self.preview_row(row);
            return;
        }
        let Some(kind) = explicit.or_else(|| resource_actions::tool_kind(&row)) else {
            self.status(
                "没有可用的对应工具。请从“打开方式”选择工具，或导出原始文件。",
                true,
            );
            archive_log(
                Tone::Warning,
                "No compatible tool for the selected resource",
            );
            return;
        };
        let Scan::Ready(ready) = self.scan.get_untracked() else {
            return;
        };
        if !self.begin(if kind == ToolKind::Pam {
            "正在读取 PAM 并收集引用的图集子图…"
        } else {
            "正在读取资源…"
        }) {
            return;
        }
        let snapshot = self.data.get_untracked();
        self.task(async move {
            let job = files_for_tool(snapshot, row, kind, ready.catalog.clone());
            #[cfg(target_arch = "wasm32")]
            let result = job.await;
            #[cfg(not(target_arch = "wasm32"))]
            let result = blocking(move || pollster::block_on(job))
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result);
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok((files, warnings)) => {
                        if !warnings.is_empty() {
                            push_application_log(
                                "RSB",
                                "WARN",
                                "OPEN",
                                format!(
                                    "{} notice(s) while gathering linked assets",
                                    warnings.len()
                                ),
                            );
                        }
                        archive_log(Tone::Normal, "Sent resource to another tool");
                        self.status(
                            format!(
                                "发送到 {} · {} 个附带图片 · {} 条提示",
                                kind.label(),
                                files.len().saturating_sub(1),
                                warnings.len(),
                            ),
                            false,
                        );
                        self.handoff.enqueue(kind, files);
                    }
                    Err(error) => {
                        archive_log(Tone::Error, "Could not read resource for another tool");
                        self.status(format!("打开失败：{error}"), true);
                    }
                }
            });
        });
    }

    pub fn export_selected(self, ready: &Arc<CatalogView>, indices: Arc<Vec<usize>>) {
        if indices.is_empty()
            || !self.scan.with_untracked(
                |scan| matches!(scan, Scan::Ready(current) if Arc::ptr_eq(ready, current)),
            )
            || !self.begin("正在导出所选资源…")
        {
            return;
        }
        let catalog = ready.catalog.clone();
        let snapshot = self.data.get_untracked();
        let stop = Arc::new(AtomicBool::new(false));
        self.export_cancel.set(Some(stop.clone()));
        self.task(async move {
            let result = crate::rsb_export::selected(
                snapshot.reader(),
                catalog,
                indices,
                &snapshot.document.display_name,
                stop,
            )
            .await;
            if self.owner.is_live() {
                batch(|| {
                    self.export_cancel.set(None);
                    self.operation.set(None);
                    match result {
                        Ok(result) => {
                            use crate::rsb_export::Outcome;
                            match result {
                                Outcome::Saved { skipped: 0, .. } => {
                                    archive_log(Tone::Normal, "Exported selected resources");
                                }
                                Outcome::Saved { .. } => {
                                    archive_log(
                                        Tone::Warning,
                                        "Exported resources with skipped entries",
                                    );
                                }
                                Outcome::Cancelled { parts: 1.. } => {
                                    archive_log(
                                        Tone::Warning,
                                        "Cancelled resource export after saving some ZIP parts",
                                    );
                                }
                                Outcome::Cancelled { parts: 0 } | Outcome::Dismissed => {}
                            }
                            self.status(result.message(), false);
                        }
                        Err(error) => {
                            archive_log(Tone::Error, "Could not export selected resources");
                            self.status(format!("导出失败：{error}"), true);
                        }
                    }
                });
            }
        });
    }

    pub fn cancel_export(self) {
        if self.stop_export() {
            self.operation.set(Some("正在取消，等待当前解码结束…"));
        }
    }

    fn stop_export(self) -> bool {
        self.export_cancel.with_untracked(|stop| {
            stop.as_deref().is_some_and(|flag| {
                flag.store(true, Ordering::Relaxed);
                true
            })
        })
    }

    pub fn export_packet(self, index: usize, name: String) {
        if !self.begin("正在提取 RSG…") {
            return;
        }
        let snapshot = self.data.get_untracked();
        let name = format!("{}.rsg", resource_actions::safe_path(&name, "packet"));
        self.task(async move {
            let result = async {
                if let Some(edit) = snapshot.edits.get(&index) {
                    return save_small_file(&name, edit.document.raw.clone()).await;
                }
                #[cfg(target_arch = "wasm32")]
                if let Some(file) = snapshot.document.browser_file()
                    && let Some(record) = snapshot.document.packets.get(index)
                {
                    let start = u64::from(record.info.rsg_offset);
                    let end = start + u64::from(record.info.rsg_length);
                    if end > snapshot.document.byte_len {
                        return Err("RSG 包超出文件范围".into());
                    }
                    let part = file
                        .slice_with_f64_and_f64(start as f64, end as f64)
                        .map_err(crate::browser_files::js_error)?;
                    return rsb_tool::platform::save_blob(&name, &part);
                }
                let bytes = processing::packet_raw(snapshot.document, index).await?;
                save_small_file(&name, Arc::new(bytes)).await
            }
            .await;
            if self.owner.is_live() {
                self.finish_export(
                    result,
                    "Extracted RSG packet",
                    "Could not extract RSG packet",
                );
            }
        });
    }

    pub fn open_packet_file(self, packet: &PacketDocument, index: usize) {
        if self.busy() {
            return;
        }
        let Some(file) = packet.files.get(index) else {
            return;
        };
        if let Some((kind, _)) = packet_file_tool(&file.path) {
            let name = file.path.rsplit(['/', '\\']).next().unwrap_or(&file.path);
            self.handoff
                .enqueue(kind, vec![ToolFile::new(name, file.data.clone())]);
        }
    }

    pub fn export_file(self, name: String, packet: Arc<PacketDocument>, index: usize) {
        if !self.begin("正在提取文件…") {
            return;
        }
        self.task(async move {
            let result = save_small_file(&name, Arc::new(packet.files[index].data.clone())).await;
            if self.owner.is_live() {
                self.finish_export(
                    result,
                    "Extracted file from RSG",
                    "Could not extract file from RSG",
                );
            }
        });
    }

    pub(super) fn extract_physical_selection(self) {
        let Some(selection) = self.file_selection.get_untracked() else {
            return;
        };
        match selection {
            RowSelection::Packet(index) => {
                if let Some(record) = self.data.with_untracked(|data| {
                    editing::packet_record(&data.document, &data.edits, index)
                }) {
                    self.export_packet(index, record.info.name);
                }
            }
            RowSelection::File(index) => {
                if let Some(packet) = self.packet.get_untracked()
                    && let Some(file) = packet.files.get(index)
                {
                    let name = file
                        .path
                        .rsplit(['/', '\\'])
                        .next()
                        .unwrap_or(&file.path)
                        .to_string();
                    self.export_file(name, packet, index);
                }
            }
            RowSelection::Directory(path) => {
                if let Some(packet) = self.packet.get_untracked()
                    && self.begin("正在提取文件夹…")
                {
                    self.task(async move {
                        let result = crate::rsb_export::physical_directory(packet, path).await;
                        if self.owner.is_live() {
                            self.operation.set(None);
                            match result {
                                Ok(Some(count)) => {
                                    archive_log(Tone::Normal, "Extracted directory from RSG");
                                    self.status(format!("已提取 {count} 个文件"), false)
                                }
                                Ok(None) => {}
                                Err(error) => {
                                    archive_log(
                                        Tone::Error,
                                        "Could not extract directory from RSG",
                                    );
                                    self.status(format!("提取失败：{error}"), true);
                                }
                            }
                        }
                    });
                }
            }
        }
    }

    pub fn can_edit_packet_file(self) -> bool {
        !self.busy()
            && self.selected_file_index().is_some_and(|index| {
                self.packet.with(|packet| {
                    packet
                        .as_ref()
                        .is_some_and(|packet| index < packet.files.len())
                })
            })
    }

    pub(super) fn virtual_dirs(self, index: usize) -> VirtualDirectories {
        self.file_directories
            .with(|entries| entries.get(&index).cloned().unwrap_or_default())
    }

    pub(super) fn can_delete_file_context(self, target: &RowSelection) -> bool {
        match target {
            RowSelection::Packet(index) => self.data.with(|data| {
                !data.removed.contains(index)
                    && editing::packet_record(&data.document, &data.edits, *index).is_some()
            }),
            RowSelection::Directory(path) => self.packet.with(|packet| {
                packet.as_ref().is_some_and(|packet| {
                    packet.directory_index.directory_summary(path).0 > 0
                        || self.file_directories.with(|entries| {
                            entries.get(&packet.record.index).is_some_and(|dirs| {
                                dirs.iter().any(|candidate| candidate.starts_with(path))
                            })
                        })
                })
            }),
            RowSelection::File(index) => self.packet.with(|packet| {
                packet
                    .as_ref()
                    .is_some_and(|packet| *index < packet.files.len())
            }),
        }
    }

    pub(super) fn can_edit_file_item(self) -> bool {
        !self.busy()
            && self.packet.with(Option::is_some)
            && self.file_selection.with(|target| {
                matches!(
                    target,
                    Some(RowSelection::File(_) | RowSelection::Directory(_))
                )
            })
    }

    pub(super) fn selected_packet(self) -> Option<usize> {
        match self.file_selection.get() {
            Some(RowSelection::Packet(index)) => Some(index),
            _ => None,
        }
    }

    pub(super) fn open_rsg_dialog(self, mode: RsgEditMode) {
        if self.busy() {
            return;
        }
        let (draft, flags) = if mode == RsgEditMode::Add {
            let name = self.data.with_untracked(|data| {
                let names: BTreeSet<_> =
                    editing::visible_packet_records(&data.document, &data.edits, &data.removed)
                        .into_iter()
                        .map(|record| record.info.name.to_ascii_lowercase())
                        .collect();
                std::iter::once("NewRsg".to_string())
                    .chain((2..).map(|suffix| format!("NewRsg_{suffix}")))
                    .find(|name| !names.contains(&name.to_ascii_lowercase()))
                    .expect("an unused RSG name")
            });
            (
                RsgDialog {
                    mode,
                    index: None,
                    name,
                    textures: 0,
                },
                2,
            )
        } else {
            let Some(index) = self.selected_packet() else {
                return;
            };
            let Some(record) = self
                .data
                .with_untracked(|data| editing::packet_record(&data.document, &data.edits, index))
            else {
                return;
            };
            let flags = record.header.as_ref().map_or(0, |header| header.flags);
            (
                RsgDialog {
                    mode,
                    index: Some(index),
                    name: record.info.name,
                    textures: record.info.ptx_number,
                },
                flags,
            )
        };
        batch(|| {
            self.show_file_properties.set(false);
            self.file_error.set(None);
            self.file_name.set(draft.name.clone());
            self.rsg_compression.set(flags.to_string());
            self.rsg_dialog.set(Some(draft));
        });
    }

    pub(super) fn dismiss_rsg_dialog(self) {
        if !self.busy() {
            self.rsg_dialog.set(None);
            self.file_error.set(None);
        }
    }

    pub(super) fn apply_rsg_dialog(self) {
        let Some(draft) = self.rsg_dialog.get_untracked() else {
            return;
        };
        let name = self.file_name.get_untracked();
        let flags = self.rsg_compression.get_untracked().parse::<u32>().ok();
        let change = match (draft.mode, draft.index) {
            (RsgEditMode::Add, None) => PacketChange::Add {
                name,
                flags: flags.unwrap_or(2),
            },
            (RsgEditMode::Rename, Some(index)) => PacketChange::Change {
                index,
                name,
                flags: None,
            },
            (RsgEditMode::Properties, Some(index)) => PacketChange::Change { index, name, flags },
            (RsgEditMode::Remove, Some(index)) => PacketChange::Remove { index },
            _ => return,
        };
        if self.begin("正在更新 RSG…") {
            self.file_error.set(None);
            self.run_packet_edit(true, async move { Ok(Some(change)) });
        }
    }

    pub(super) fn replace_selected_packet(self) {
        let Some(index) = self.selected_packet() else {
            return;
        };
        if self.begin("正在读取替换 RSG…") {
            let pick = pick_one_file(PHYSICAL_PICK_LIMIT);
            self.run_packet_edit(false, async move {
                Ok(pick.await?.map(|file| PacketChange::Replace {
                    index,
                    raw: file.data,
                }))
            });
        }
    }

    fn run_packet_edit(
        self,
        in_dialog: bool,
        change: impl Future<Output = Result<Option<PacketChange>, String>> + 'static,
    ) {
        let snapshot = self.data.get_untracked();
        self.task(async move {
            let result = async {
                let Some(change) = change.await? else {
                    return Ok(None);
                };
                self.operation.set(Some("正在更新 RSG…"));
                let edit = PacketEdit {
                    archive: snapshot.document,
                    edits: snapshot.edits,
                    removed: snapshot.removed,
                    ptx: snapshot.ptx,
                };
                #[cfg(target_arch = "wasm32")]
                let commit = edit.apply(change).await?;
                #[cfg(not(target_arch = "wasm32"))]
                let commit = blocking(move || pollster::block_on(edit.apply(change)))
                    .await
                    .map_err(|error| error.to_string())??;
                Ok::<_, String>(Some(commit))
            }
            .await;
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(Some(commit)) => {
                        let selected = self.selected_resource().map(|row| row.entry);
                        if let Some(index) = commit.removed {
                            self.file_history
                                .update(|history| history.forget_packet(index));
                            self.file_directories.update(|dirs| {
                                dirs.remove(&index);
                            });
                        }
                        self.data.set(ArchiveSnapshot {
                            document: commit.edit.archive,
                            edits: commit.edit.edits,
                            removed: commit.edit.removed,
                            ptx: commit.edit.ptx,
                        });
                        self.file_clicks.set(Clicks::default());
                        self.set_file_selection(commit.focus.map(RowSelection::Packet));
                        if in_dialog {
                            self.dismiss_rsg_dialog();
                        }
                        archive_log(Tone::Normal, "Edited RSG packet; archive is not saved");
                        self.status(commit.message, false);
                        if !self.scan.with_untracked(|scan| matches!(scan, Scan::Idle)) {
                            self.refresh(selected);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        archive_log(Tone::Error, "Could not edit RSG packet");
                        if in_dialog {
                            self.file_error.set(Some(error));
                        } else {
                            self.status(format!("修改失败：{error}"), true);
                        }
                    }
                }
            });
        });
    }

    pub fn selected_file_index(self) -> Option<usize> {
        match self.file_selection.get() {
            Some(RowSelection::File(index)) => Some(index),
            _ => None,
        }
    }

    fn focused_packet_file(self) -> Option<(Arc<PacketDocument>, usize)> {
        let packet = self.packet.get_untracked()?;
        let Some(RowSelection::File(index)) = self.file_selection.get_untracked() else {
            return None;
        };
        (index < packet.files.len()).then_some((packet, index))
    }

    pub fn add_packet_files(self) {
        self.add_packet_files_at(self.packet_dir.get_untracked());
    }

    pub(super) fn add_packet_files_at(self, directory: Vec<String>) {
        let Some(packet) = self.packet.get_untracked() else {
            return;
        };
        if !self.begin("正在读取文件…") {
            return;
        }
        let pick = pick_packet_files(true, PHYSICAL_PICK_LIMIT);
        self.task(async move {
            let selection = pick.await;
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match selection {
                    Ok(files) if !files.is_empty() => {
                        self.file_error.set(None);
                        self.import_as_texture.set(false);
                        self.import_dialog.set(Some(ImportDraft {
                            packet,
                            directory,
                            files,
                        }));
                    }
                    Ok(_) => {}
                    Err(error) => self.status(format!("读取文件失败：{error}"), true),
                }
            });
        });
    }

    pub(super) fn dismiss_import_dialog(self) {
        if !self.busy() {
            self.import_dialog.set(None);
            self.file_error.set(None);
        }
    }

    pub(super) fn confirm_import_dialog(self) {
        if self.busy() {
            return;
        }
        let mut draft = None;
        self.import_dialog.update(|current| draft = current.take());
        let Some(mut draft) = draft else { return };
        if !self.same_packet(&draft.packet) {
            return;
        }
        if self.import_as_texture.get_untracked()
            && let Some(kind) = draft.texture()
        {
            let defaults = self.data.with_untracked(|data| {
                texture_edit::import_defaults(
                    &draft.files[0],
                    kind,
                    &draft.directory,
                    &draft.packet,
                    &data.ptx,
                )
            });
            match defaults {
                Ok(defaults) => batch(|| {
                    let file = Arc::new(draft.files.pop().expect("texture import has one file"));
                    self.file_error.set(None);
                    self.attributes_form
                        .set(AttributeForm::new(defaults.path, Some(defaults.attributes)));
                    self.texture_encoding
                        .set(encoding_key(defaults.encoding).into());
                    self.attributes_dialog.set(Some(AttributesDialog {
                        packet: draft.packet,
                        target: AttributesTarget::Add { file, kind },
                    }));
                }),
                Err(error) => batch(|| {
                    self.file_error.set(Some(error));
                    self.import_dialog.set(Some(draft));
                }),
            }
        } else if self.begin("正在添加文件…") {
            self.run_file_edit(draft.packet, false, async move {
                Ok(Some(FileChange::Add {
                    directory: draft.directory,
                    files: draft.files,
                }))
            });
        }
    }

    pub fn replace_packet_file(self) {
        let Some((packet, index)) = self.focused_packet_file() else {
            return;
        };
        if !self.begin("正在读取替换文件…") {
            return;
        }
        let pick = pick_one_file(PHYSICAL_PICK_LIMIT);
        self.run_file_edit(packet, false, async move {
            Ok(pick.await?.map(|file| FileChange::Replace {
                index,
                data: file.data,
            }))
        });
    }

    fn same_packet(self, packet: &Arc<PacketDocument>) -> bool {
        self.packet.with_untracked(|current| {
            current
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, packet))
        })
    }

    pub(super) fn open_file_attributes(self) {
        let Some((packet, index)) = self.focused_packet_file() else {
            return;
        };
        if self.busy() {
            return;
        }
        let file = &packet.files[index];
        let attributes = self
            .data
            .with_untracked(|data| TextureAttributes::for_file(&packet, file, &data.ptx));
        let form = AttributeForm::new(file.path.clone(), attributes);
        batch(|| {
            self.show_file_properties.set(false);
            self.file_error.set(None);
            self.attributes_form.set(form);
            self.attributes_dialog.set(Some(AttributesDialog {
                packet,
                target: AttributesTarget::File {
                    index,
                    has_texture: attributes.is_some(),
                },
            }));
        });
    }

    pub(super) fn dismiss_attributes_dialog(self) {
        if !self.busy() {
            self.attributes_dialog.set(None);
            self.file_error.set(None);
        }
    }

    pub(super) fn apply_attributes_dialog(self) {
        if self.busy() {
            return;
        }
        let Some(draft) = self.attributes_dialog.get_untracked() else {
            return;
        };
        if !self.same_packet(&draft.packet) {
            self.dismiss_attributes_dialog();
            return;
        }
        let form = self.attributes_form.get_untracked();
        let change = (|| {
            let change = match draft.target {
                AttributesTarget::Add { file, kind } => {
                    let attributes = form.texture()?;
                    let encoding = (kind == TextureImport::Raster)
                        .then(|| selected_encoding(&self.texture_encoding.get_untracked()));
                    FileChange::AddTexture {
                        path: form.path,
                        data: file.data.clone(),
                        encoding,
                        attributes,
                    }
                }
                AttributesTarget::File { index, has_texture } => {
                    let texture = has_texture.then(|| form.texture()).transpose()?;
                    FileChange::Properties {
                        index,
                        path: form.path,
                        texture,
                    }
                }
            };
            Ok::<_, String>(change)
        })();
        let change = match change {
            Ok(change) => change,
            Err(error) => {
                self.file_error.set(Some(error));
                return;
            }
        };
        if self.begin("正在处理文件属性…") {
            self.file_error.set(None);
            self.run_file_edit(draft.packet, true, async move { Ok(Some(change)) });
        }
    }

    pub fn open_file_dialog(self, mode: FileDialogMode) {
        self.open_file_dialog_at(mode, self.packet_dir.get_untracked());
    }

    pub(super) fn create_file_directory_at(self, parent: Vec<String>) {
        self.open_file_dialog_at(FileDialogMode::CreateDirectory, parent);
    }

    fn open_file_dialog_at(self, mode: FileDialogMode, parent: Vec<String>) {
        if self.busy() {
            return;
        }
        let Some(packet) = self.packet.get_untracked() else {
            return;
        };
        let (target, path, name) = if mode == FileDialogMode::CreateDirectory {
            let folders = self.virtual_dirs(packet.record.index);
            let items = packet
                .directory_index
                .items_with_virtual(&parent, folders.iter());
            let name = std::iter::once("新建文件夹".to_string())
                .chain((2..).map(|suffix| format!("新建文件夹 {suffix}")))
                .find(|candidate| {
                    !items
                        .iter()
                        .any(|item| item.name().eq_ignore_ascii_case(candidate))
                })
                .expect("an unused folder name");
            let path = if parent.is_empty() {
                "RSG 根目录".to_string()
            } else {
                parent.join("/")
            };
            (RowSelection::Directory(parent), path, name)
        } else {
            let Some(target) = self.file_selection.get_untracked() else {
                return;
            };
            let path = match &target {
                RowSelection::File(index) => {
                    let Some(file) = packet.files.get(*index) else {
                        return;
                    };
                    file.path.clone()
                }
                RowSelection::Directory(path) => path.join("/"),
                RowSelection::Packet(_) => return,
            };
            let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_string();
            (target, path, name)
        };
        batch(|| {
            self.file_error.set(None);
            self.file_name.set(name);
            self.file_dialog.set(Some(PacketFileDialog {
                packet,
                target,
                mode,
                path,
            }));
        });
    }

    pub fn dismiss_file_dialog(self) {
        if !self.busy() {
            self.file_dialog.set(None);
            self.file_error.set(None);
        }
    }

    pub fn apply_file_dialog(self) {
        let Some(draft) = self.file_dialog.get_untracked() else {
            return;
        };
        if !self.same_packet(&draft.packet) {
            self.dismiss_file_dialog();
            return;
        }
        let name = self.file_name.get_untracked().trim().to_string();
        let change = match (draft.mode, draft.target) {
            (FileDialogMode::CreateDirectory, RowSelection::Directory(parent)) => {
                FileChange::CreateDirectory { parent, name }
            }
            (FileDialogMode::Rename, RowSelection::File(index)) => {
                FileChange::Rename { index, name }
            }
            (FileDialogMode::Rename, RowSelection::Directory(path)) => {
                FileChange::RenameDirectory { path, name }
            }
            (FileDialogMode::Delete, RowSelection::File(index)) => FileChange::Delete { index },
            (FileDialogMode::Delete, RowSelection::Directory(path)) => {
                FileChange::DeleteDirectory { path }
            }
            _ => return,
        };
        if !self.begin("正在修改包内项目…") {
            return;
        }
        self.file_error.set(None);
        self.run_file_edit(draft.packet, true, async move { Ok(Some(change)) });
    }

    fn run_file_edit(
        self,
        original: Arc<PacketDocument>,
        from_dialog: bool,
        change: impl Future<Output = Result<Option<FileChange>, String>> + 'static,
    ) {
        let snapshot = self.data.get_untracked();
        let index = original.record.index;
        let directories = self.virtual_dirs(index);
        self.task(async move {
            let result = async {
                let Some(change) = change.await? else {
                    return Ok(None);
                };
                self.operation.set(Some("正在重打包 RSG…"));
                let edit = FileEdit {
                    archive: snapshot.document,
                    packet: original.clone(),
                    edits: snapshot.edits,
                    ptx: snapshot.ptx,
                    directories,
                };
                #[cfg(target_arch = "wasm32")]
                let commit = edit.apply(change).await?;
                #[cfg(not(target_arch = "wasm32"))]
                let commit = blocking(move || pollster::block_on(edit.apply(change)))
                    .await
                    .map_err(|error| error.to_string())??;
                Ok::<_, String>(Some(commit))
            }
            .await;
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(Some(commit)) => {
                        let selected = self.selected_resource().map(|row| row.entry);
                        if commit.packed {
                            self.data.update(|data| {
                                data.document = commit.edit.archive;
                                data.edits = commit.edit.edits;
                                data.ptx = commit.edit.ptx;
                            });
                        }
                        self.file_directories.update(|dirs| {
                            if commit.edit.directories.is_empty() {
                                dirs.remove(&index);
                            } else {
                                dirs.insert(index, commit.edit.directories);
                            }
                        });
                        // Complete the edit for its original packet without
                        // changing a different view the user navigated to.
                        if self.same_packet(&original) {
                            self.install_file_edit(commit.edit.packet, commit.focus);
                        }
                        if from_dialog {
                            self.dismiss_file_dialog();
                            self.dismiss_attributes_dialog();
                        }
                        archive_log(
                            Tone::Normal,
                            if commit.packed {
                                "Edited file in RSG; archive is not saved"
                            } else {
                                "Updated virtual RSG folders"
                            },
                        );
                        self.status(commit.message, false);
                        if commit.packed
                            && !self.scan.with_untracked(|scan| matches!(scan, Scan::Idle))
                        {
                            self.refresh(selected);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        archive_log(Tone::Error, "Could not edit file in RSG");
                        if from_dialog {
                            self.file_error.set(Some(error));
                        } else {
                            self.status(format!("修改失败：{error}"), true);
                        }
                    }
                }
            });
        });
    }

    fn install_file_edit(self, packet: Arc<PacketDocument>, focus: Option<RowSelection>) {
        if let Some(RowSelection::File(index)) = focus
            && let Some(file) = packet.files.get(index)
        {
            let mut parent = archive_path_components(&file.path);
            parent.pop();
            if parent != self.packet_dir.get_untracked() {
                self.visit_file_location(
                    Visit::New,
                    self.file_bookmark(),
                    Bookmark {
                        location: BrowserLocation::Packet {
                            packet_index: packet.record.index,
                            directory: parent,
                        },
                        kind: Some("all".into()),
                        selection: Some(Selection::File(file.path.clone())),
                        ..Bookmark::default()
                    },
                    Some(packet),
                );
                return;
            }
        }
        self.file_selection.set(focus);
        self.file_clicks.set(Clicks::default());
        self.packet.set(Some(packet));
        self.update_file_preview();
    }

    fn finish_export(
        self,
        result: Result<bool, String>,
        success: &'static str,
        failure: &'static str,
    ) {
        batch(|| {
            self.operation.set(None);
            match result {
                Ok(true) => {
                    archive_log(Tone::Normal, success);
                    self.status("已导出", false);
                }
                Ok(false) => {}
                Err(error) => {
                    archive_log(Tone::Error, failure);
                    self.status(error, true);
                }
            }
        });
    }

    pub fn open_draft(self, mode: ResourceEditMode) {
        if self.busy() {
            return;
        }
        let Scan::Ready(ready) = self.scan.get_untracked() else {
            return;
        };
        let current = self.selected_resource();
        let mut entry = current
            .as_ref()
            .map(|row| row.entry.clone())
            .unwrap_or_default();
        if mode == ResourceEditMode::Add {
            if entry.source.is_empty()
                || current.is_some_and(|row| row.state == MappingState::Unlisted)
            {
                entry = ready
                    .catalog
                    .rows
                    .iter()
                    .find(|row| row.state != MappingState::Unlisted)
                    .map(|row| row.entry.clone())
                    .unwrap_or_default();
            }
            entry.id.clear();
            entry.path.clear();
            entry.parent.clear();
            entry.atlas = false;
            entry.region = None;
            entry.kind = "File".into();
        }
        batch(|| {
            self.replacement.set(None);
            self.draft_error.set(None);
            self.draft.set(Some(ResourceDraft::new(mode, entry)));
        });
    }

    pub fn cancel_draft(self) {
        if !self.busy() {
            batch(|| {
                self.draft.set(None);
                self.draft_error.set(None);
                self.replacement.set(None);
            });
        }
    }

    pub fn choose_replacement(self) {
        if !self.begin("正在读取内容文件…") {
            return;
        }
        let pick = pick_one_file(MAX_PICKED_BYTES);
        self.task(async move {
            let result = pick.await;
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(Some(file)) => {
                        self.replacement.set(Some(Arc::new(file)));
                        self.draft_error.set(None);
                    }
                    Ok(None) => {}
                    Err(error) => self.draft_error.set(Some(error)),
                }
            });
        });
    }

    pub fn apply_draft(self) {
        let (Some(draft), Scan::Ready(ready)) =
            (self.draft.get_untracked(), self.scan.get_untracked())
        else {
            return;
        };
        if !self.begin("正在应用修改…") {
            return;
        }
        let change = draft.change(
            self.replacement
                .with_untracked(|file| file.as_deref().cloned()),
        );
        let change = match change {
            Ok(change) => change,
            Err(error) => {
                archive_log(Tone::Error, "Could not edit resource");
                self.operation.set(None);
                self.draft_error.set(Some(error));
                return;
            }
        };
        let selection = change.after.clone();
        let snapshot = self.data.get_untracked();
        self.draft_error.set(None);
        self.task(async move {
            let apply = resource_edit::apply(
                snapshot.document.clone(),
                snapshot.edits,
                snapshot.removed,
                snapshot.ptx,
                ready.catalog.clone(),
                change,
            );
            #[cfg(target_arch = "wasm32")]
            let result = apply.await;
            #[cfg(not(target_arch = "wasm32"))]
            let result = blocking(move || pollster::block_on(apply))
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result);
            if !self.owner.is_live() {
                return;
            }
            batch(|| {
                self.operation.set(None);
                match result {
                    Ok(commit) => {
                        self.data.update(|data| {
                            Arc::make_mut(&mut data.document).metadata_override = commit.metadata;
                            data.edits = commit.edits;
                            data.ptx = commit.ptx;
                        });
                        self.packet.set(None);
                        self.invalidate_file_preview();
                        self.file_selection.set(None);
                        self.cancel_draft();
                        self.refresh(selection);
                        archive_log(Tone::Normal, "Edited resource; archive is not saved");
                        self.status(commit.message, false);
                    }
                    Err(error) => {
                        archive_log(Tone::Error, "Could not edit resource");
                        self.draft_error.set(Some(error));
                    }
                }
            });
        });
    }
}

async fn files_for_tool(
    snapshot: ArchiveSnapshot,
    row: MappedResource,
    kind: ToolKind,
    catalog: Arc<ResourceCatalog>,
) -> Result<(Vec<ToolFile>, Vec<String>), String> {
    let mut reader = snapshot.reader();
    if kind == ToolKind::Pam {
        reader.pam_files(&row, &catalog, || false).await
    } else {
        let file = reader.extract(&row).await?;
        Ok((vec![file], Vec::new()))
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
    pub drawer: ToolDrawer,
    pub notice: Signal<Option<(String, bool)>>,
    pub pending_close: Signal<Option<RsbTab>>,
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
            drawer: ToolDrawer::new(),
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
                open_as: signal(String::new()),
                sort: signal(BrowserSort::default()),
                selection: signal(BrowserSelection::default()),
                grid: signal(false),
                details: signal(true),
                packet: signal(None),
                file_selection: signal(None),
                file_clicks: signal(Clicks::default()),
                file_history: signal(History::default()),
                file_scroll_y: signal(Some(0.0)),
                file_route_revision: signal(0),
                file_list: element_ref(),
                show_file_properties: signal(false),
                file_preview: signal(None),
                file_preview_epoch: signal(0),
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
            self.drawer.open.set(false);
            self.explorer.set(open);
            if open && let Some(tab) = self.active.get_untracked() {
                tab.ensure_scan();
            }
        });
    }

    pub fn locate_resource(self, tab: RsbTab, location: ResourceLocation) {
        if self.active.get_untracked() != Some(tab) || !tab.begin("正在定位资源文件…") {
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
                    .ok_or("索引对应的文件不存在；请重新扫描资源清单")?;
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
                            selection: Some(Selection::File(packet.files[index].path.clone())),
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
                            format!("已定位 {} / {}", location.packet_name, location.path),
                            false,
                        );
                    }
                    Err(error) => tab.status(format!("定位失败：{error}"), true),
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
            let mut successor = None;
            self.tabs.update(|tabs| {
                if let Some(index) = tabs.iter().position(|other| *other == tab) {
                    tabs.remove(index);
                    successor = tabs.get(index).or_else(|| tabs.last()).copied();
                }
            });
            if self.active.get_untracked() == Some(tab) {
                self.active.set(successor);
                if let Some(next) = successor {
                    self.activate(next);
                }
            }
        });
        after_answer(move || tab.owner.dispose());
    }

    pub fn choose(self) {
        if self.chooser.get_untracked() {
            return;
        }
        self.chooser.set(true);
        #[cfg(target_arch = "wasm32")]
        let picker = crate::browser_files::pick_filtered(".rsb", false);
        #[cfg(not(target_arch = "wasm32"))]
        let picker = pick_paths(nsh_core::file_dialog::OpenDialog::files().multiple(true));
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let paths = match picker {
                Ok(picker) => Ok(picker.await),
                Err(error) => Err(error),
            };
            #[cfg(not(target_arch = "wasm32"))]
            let paths = picker.await.map(Option::unwrap_or_default);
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

    pub fn handoff_blocked(self) -> bool {
        self.opening.get() != 0
            || self.chooser.get()
            || self.pending_close.get().is_some()
            || self.active.get().is_some_and(|tab| {
                tab.busy()
                    || tab.draft.with(Option::is_some)
                    || tab.rsg_dialog.with(Option::is_some)
                    || tab.file_dialog.with(Option::is_some)
                    || tab.import_dialog.with(Option::is_some)
                    || tab.attributes_dialog.with(Option::is_some)
                    || tab.preview.with(Option::is_some)
            })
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
        self.drawer.open.set(false);
        self.task(async move {
            for input in inputs {
                let loaded = match input {
                    OpenInput::Extracted(file) => open_extracted_archive(file).await,
                    #[cfg(target_arch = "wasm32")]
                    OpenInput::Selected(file) => rsb_tool::web_file::open_browser(file).await,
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
                            self.notice
                                .set(Some((format!("打开 RSB 失败：{error}"), true)));
                        }
                    }
                });
            }
        });
    }

    pub fn save(self, tab: RsbTab, save_as: bool) {
        let snapshot = tab.data.get_untracked();
        let dirty = snapshot.dirty();
        if (!dirty && !save_as) || !tab.begin("正在保存 RSB…") {
            return;
        }
        let selection = tab.selected_resource().map(|row| row.entry);
        self.drawer.open.set(false);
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
                        tab.file_selection.set(None);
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
                        tab.status("RSB 归档已保存并重新验证", false);
                    }
                    #[cfg(target_arch = "wasm32")]
                    Ok(SaveResult::Original) => {
                        archive_log(Tone::Normal, "Exported unchanged archive");
                        tab.status("已导出原始 RSB 归档", false);
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    Ok(SaveResult::Cancelled) => {}
                    Err(error) => {
                        archive_log(Tone::Error, "Could not save archive");
                        tab.status(format!("保存失败：{error}"), true);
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
            use nsh_core::file_dialog::{FileFilter, SaveDialog};
            let dialog = SaveDialog::new()
                .file_name(&snapshot.document.display_name)
                .filter(FileFilter::new("RSB", ["rsb"]));
            let Some(path) = pick_save_path(dialog).await? else {
                return Ok(SaveResult::Cancelled);
            };
            path
        };
        if self.tabs.with_untracked(|tabs| {
            tabs.iter().any(|other| {
                *other != tab
                    && other
                        .data
                        .with_untracked(|data| data.document.source_path() == Some(path.as_path()))
            })
        }) {
            return Err("另一个标签页正在使用该文件".into());
        }
        let channel_order = snapshot.document.channel_order_mode;
        let mut document =
            blocking(move || archive_save::write_native(&snapshot.document, edit.as_ref(), path))
                .await
                .map_err(|error| error.to_string())??;
        document.channel_order_mode = channel_order;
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
        rsb_tool::web_file::check_read_size(file.bytes.len())?;
        let bytes = js_sys::Uint8Array::from(file.bytes.as_slice());
        let parts = js_sys::Array::of1(&bytes);
        let input = web_sys::File::new_with_blob_sequence(&parts, file.leaf_name())
            .map_err(|error| format!("无法创建内嵌归档文件：{error:?}"))?;
        drop(file);
        rsb_tool::web_file::open_browser(input).await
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
        rsb_tool::platform::save_blob(name, file)?;
        return Ok(SaveResult::Original);
    }
    let file = archive_save::browser_file(document.clone(), &edit.unwrap_or_default()).await?;
    let mut saved = rsb_tool::web_file::open_browser(file.clone()).await?;
    saved.channel_order_mode = document.channel_order_mode;
    rsb_tool::platform::save_blob(name, &file)?;
    Ok(SaveResult::Saved(Box::new(saved)))
}

const MAX_PICKED_BYTES: u64 = 128 * 1024 * 1024;
#[cfg(target_arch = "wasm32")]
const PHYSICAL_PICK_LIMIT: u64 = MAX_PICKED_BYTES;
#[cfg(not(target_arch = "wasm32"))]
const PHYSICAL_PICK_LIMIT: u64 = u32::MAX as u64;

fn file_pick_limit(limit: u64) -> &'static str {
    if limit == MAX_PICKED_BYTES {
        "本次选择的文件总量不能超过 128 MiB"
    } else {
        "本次选择的文件总量超过 RSG 的 4 GiB 上限"
    }
}

fn pick_one_file(limit: u64) -> impl Future<Output = Result<Option<AddedFile>, String>> {
    let picked = pick_packet_files(false, limit);
    async move { Ok(picked.await?.into_iter().next()) }
}

#[cfg(not(target_arch = "wasm32"))]
async fn pick_packet_files(multiple: bool, limit: u64) -> Result<Vec<AddedFile>, String> {
    use std::io::Read;
    let paths = pick_paths(nsh_core::file_dialog::OpenDialog::files().multiple(multiple))
        .await?
        .unwrap_or_default();
    blocking(move || {
        let mut output = Vec::with_capacity(paths.len());
        let mut remaining = limit;
        for path in paths {
            let name = path
                .file_name()
                .ok_or("所选文件没有名称")?
                .to_string_lossy()
                .into_owned();
            let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
            if file.metadata().map_err(|error| error.to_string())?.len() > remaining {
                return Err(file_pick_limit(limit).into());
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
}

#[cfg(target_arch = "wasm32")]
fn pick_packet_files(
    multiple: bool,
    limit: u64,
) -> impl Future<Output = Result<Vec<AddedFile>, String>> {
    let picked = crate::browser_files::pick_selection("", false, multiple);
    async move {
        let files = picked?.await;
        let size = files
            .iter()
            .fold(0_u64, |size, file| size.saturating_add(file.size() as u64));
        if size > limit {
            return Err(file_pick_limit(limit).into());
        }
        let mut output = Vec::with_capacity(files.len());
        for file in files {
            output.push(AddedFile {
                name: file.name(),
                data: rsb_tool::web_file::read_range(&file, 0, file.size() as usize).await?,
            });
        }
        Ok(output)
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) async fn save_small_file(name: &str, bytes: Arc<Vec<u8>>) -> Result<bool, String> {
    crate::browser_files::download(name, &bytes).map(|()| true)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn save_small_file(name: &str, bytes: Arc<Vec<u8>>) -> Result<bool, String> {
    let dialog = nsh_core::file_dialog::SaveDialog::new().file_name(name);
    let Some(path) = pick_save_path(dialog).await? else {
        return Ok(false);
    };
    blocking(move || std::fs::write(path, bytes.as_slice()))
        .await
        .map_err(|error| error.to_string())?
        .map(|()| true)
        .map_err(|error| error.to_string())
}

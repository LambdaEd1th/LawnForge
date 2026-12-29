//! Per-document preview requests and actions, independent of the responsive
//! archive list. Closing the viewer cancels its decoder, including a Web Worker.
use std::{future::Future, rc::Rc};

use lawnforge_handoff::{EntryAction, ToolFile};
use nsh_core::{
    element::{SignalEquals, signal_with},
    prelude::*,
};
use rsb_tool::{
    archive::domain::format_bytes,
    preview::PreviewAsset,
    resources::actions::{ResourceExport, ResourcePng, safe_path},
};

use super::{
    file::{Content, FilePreview},
    geometry::Viewport,
};
use crate::{app_logs::push_application_log, platform::files::save_file};

#[derive(Clone)]
pub(crate) struct PreviewImage {
    pub asset: PreviewAsset,
    pub name: String,
    pub dimensions: [u32; 2],
    pub rendered: [u32; 2],
    pub format: String,
    pub apple_channel_order: bool,
    pub summary: String,
    pub export: Rc<dyn Fn()>,
}

// A logical PNG may keep its atlas's .ptx name. Use the request type for progress and errors.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreviewKind {
    Texture,
    Resource,
}

#[derive(Clone)]
pub(super) enum PreviewState {
    Loading {
        kind: PreviewKind,
        name: String,
        thumbnail: Option<PreviewImage>,
    },
    Ready(PreviewImage),
    File(FilePreview),
    Failed {
        kind: PreviewKind,
        name: String,
        message: String,
        raw: Option<ResourceExport>,
    },
}

impl PreviewState {
    pub fn image(&self) -> Option<&PreviewImage> {
        match self {
            Self::Loading { thumbnail, .. } => thumbnail.as_ref(),
            Self::Ready(image) => Some(image),
            Self::Failed { .. } | Self::File(_) => None,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Loading { name, .. } | Self::Failed { name, .. } => name,
            Self::Ready(image) => &image.name,
            Self::File(file) => &file.source.name,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Viewer {
    owner: Owner,
    label: &'static str,
    pub(super) preview: Signal<Option<PreviewState>>,
    pub(super) viewport: Signal<Viewport>,
    load_task: Stored<Option<Spawned<()>>>,
    pub(crate) operation: Signal<Option<String>>,
    pub(crate) notice: Signal<Option<(String, bool)>>,
}

impl Viewer {
    pub(crate) fn new(label: &'static str) -> Self {
        Self {
            owner: Owner::current(),
            label,
            preview: signal_with(None, SignalEquals::Never),
            viewport: signal(Viewport::new([1.0; 2])),
            load_task: stored(None),
            operation: signal(None),
            notice: signal(None),
        }
    }

    pub(crate) fn is_open(self) -> bool {
        self.preview.with(Option::is_some)
    }

    pub(crate) fn busy(self) -> bool {
        self.operation.with(Option::is_some)
    }

    fn task(self, task: impl Future<Output = ()> + 'static) {
        self.owner.run(|| drop(spawn(task)));
    }

    fn log(self, level: &'static str, message: &'static str) {
        push_application_log(self.label, level, "ARCHIVE", message);
    }

    fn status(self, message: String, error: bool) {
        self.notice.set(Some((message, error)));
    }

    fn begin(self, action: String) -> bool {
        if self.operation.get_untracked().is_some() {
            return false;
        }
        batch(|| {
            self.notice.set(None);
            self.operation.set(Some(action));
        });
        true
    }

    pub(crate) fn close(self) {
        if let Some(task) = self.load_task.replace(None) {
            task.cancel();
        }
        self.preview.set(None);
    }

    pub(crate) fn open(self, action: EntryAction, file: impl Into<ResourceExport>) {
        let source = file.into();
        let content = match action {
            EntryAction::Audio(format) => Content::Audio(format),
            EntryAction::Hex => Content::Hex { failed: false },
            EntryAction::Text | EntryAction::Unknown => {
                Content::detect(&source, action == EntryAction::Text)
            }
            EntryAction::Image => return self.show_raster(source),
            EntryAction::Archive | EntryAction::Tool(_) => return,
        };
        self.show_file(FilePreview { source, content });
    }

    fn show_file(self, file: FilePreview) {
        batch(|| {
            self.close();
            self.preview.set(Some(PreviewState::File(file)));
        });
    }

    pub(super) fn fallback(self) {
        let source = self.preview.with_untracked(|state| match state {
            Some(PreviewState::Failed { raw, .. }) => raw.clone(),
            Some(PreviewState::File(file)) => Some(file.source.clone()),
            _ => None,
        });
        if let Some(source) = source {
            self.show_file(FilePreview::fallback(source));
        }
    }

    pub(crate) fn show(
        self,
        kind: PreviewKind,
        name: String,
        thumbnail: Option<PreviewImage>,
        load: impl Future<Output = Result<PreviewImage, (String, Option<ResourceExport>)>> + 'static,
    ) {
        batch(|| {
            self.close();
            self.viewport.set(Viewport::new(
                thumbnail
                    .as_ref()
                    .map_or([1.0; 2], |image| image.rendered.map(|axis| axis as f32)),
            ));
            self.preview.set(Some(PreviewState::Loading {
                kind,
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
                                self.viewport.update(|viewport| {
                                    viewport.set_image(image.rendered.map(|axis| axis as f32))
                                });
                                PreviewState::Ready(image)
                            }
                            // A catalog-backed texture can reveal its original bytes
                            // only after the packet has been loaded.
                            Err((_, Some(source)))
                                if EntryAction::identify(source.bytes()).0
                                    == EntryAction::Archive =>
                            {
                                self.status(nsh_core::t!("archive.nested"), false);
                                self.preview.set(None);
                                return;
                            }
                            Err((_, Some(source))) if kind == PreviewKind::Resource => {
                                PreviewState::File(FilePreview::fallback(source))
                            }
                            Err((message, raw)) => PreviewState::Failed {
                                kind,
                                name,
                                message,
                                raw,
                            },
                        }));
                    });
                }
            })
        });
        self.load_task.replace(Some(task));
    }

    fn show_raster(self, file: ResourceExport) {
        let (_, ext) = EntryAction::identify(file.bytes());
        let format = match ext {
            "webp" => "WebP".to_owned(),
            "jpg" => "JPEG".to_owned(),
            _ => ext.to_ascii_uppercase(),
        };
        let original = (format, file.bytes().len());
        self.show_png(file.name.clone(), Some(original), async move {
            file.clone()
                .raster_png()
                .await
                .map_err(|error| (error, Some(file)))
        });
    }

    pub(crate) fn show_png(
        self,
        name: String,
        original: Option<(String, usize)>,
        load: impl Future<Output = Result<ResourcePng, (String, Option<ResourceExport>)>> + 'static,
    ) {
        self.show(PreviewKind::Resource, name.clone(), None, async move {
            let png = load.await?;
            let dimensions = [png.width, png.height];
            let leaf = name.rsplit(['/', '\\']).next().unwrap_or(&name);
            let stem = leaf.rsplit_once('.').map_or(leaf, |(stem, _)| stem);
            let output = format!("{stem}.png");
            let file = ResourceExport::from(ToolFile::new(output, png.bytes));
            let (format, length) = original.unwrap_or_else(|| ("PNG".into(), file.bytes().len()));
            Ok(PreviewImage {
                asset: PreviewAsset::from_png(file.bytes()).map_err(|error| (error, None))?,
                name,
                dimensions,
                rendered: dimensions,
                format,
                apple_channel_order: false,
                summary: format_bytes(length as u64),
                export: Rc::new(move || self.export_file(file.clone(), nsh_core::t!("rsb.png"))),
            })
        });
    }

    fn export_file(self, file: ResourceExport, title: String) {
        if !self.begin(title.clone()) {
            return;
        }
        self.task(async move {
            // Export the whole entry, independent of the current text page, byte
            // selection or the decoded stream used by the audio player.
            let leaf = file.name.rsplit(['/', '\\']).next().unwrap_or_default();
            let name = safe_path(leaf, "entry.bin");
            let result = save_file(&name, &title, &[], file).await;
            if self.owner.is_live() {
                batch(|| {
                    self.operation.set(None);
                    match result {
                        Ok(true) => {
                            self.log("INFO", "Exported preview file");
                            self.status(nsh_core::t!("studio-rsb-exported"), false);
                        }
                        Ok(false) => {}
                        Err(error) => {
                            self.log("ERROR", "Could not export preview file");
                            self.status(error, true);
                        }
                    }
                });
            }
        });
    }

    pub(crate) fn copy_preview_image(self, asset: PreviewAsset) {
        if !self.begin(nsh_core::t!("rsb.copying")) {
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
                    Ok(copy) => copy.await.map(|_| ()).map_err(|error| {
                        js_sys::Reflect::get(&error, &"message".into())
                            .ok()
                            .and_then(|message| message.as_string())
                            .unwrap_or_else(|| crate::platform::js_error(error))
                    }),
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
                            self.log("INFO", "Copied preview image");
                            self.status(nsh_core::t!("rsb-preview-copied"), false);
                        }
                        Err(error) => {
                            self.log("ERROR", "Could not copy preview image");
                            self.status(
                                nsh_core::t!("rsb-preview-copy-error", error = error),
                                true,
                            );
                        }
                    }
                });
            }
        });
    }

    fn image(self) -> Option<PreviewImage> {
        self.preview
            .with_untracked(|state| state.as_ref()?.image().cloned())
    }

    pub(super) fn copy_current_preview(self) {
        if let Some(image) = self.image() {
            self.copy_preview_image(image.asset);
        }
    }

    pub(super) fn export_current_preview(self) {
        match self.preview.get_untracked() {
            Some(PreviewState::File(file)) => {
                self.export_file(file.source, nsh_core::t!("common.export"))
            }
            Some(state) => {
                if let Some(image) = state.image() {
                    (image.export)();
                }
            }
            None => {}
        }
    }
}

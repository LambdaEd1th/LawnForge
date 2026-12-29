//! Preview requests, native and browser image copy, and PNG export.

use std::{future::Future, sync::Arc};

use nsh_core::prelude::*;
use rsb_tool::{
    archive::domain::{ArchiveChannelOrderMode, PacketDocument},
    preview::{self, PreviewAsset, PreviewQuality, PtxPreviewState},
    processing,
    resources::MappedResource,
    resources::actions,
};

use super::super::preview_geometry::Viewport;
use super::{
    ArchiveSnapshot, PreviewKind, PreviewSource, RsbImagePreview, RsbPreview, RsbTab, archive_log,
    save_small_file,
};
use crate::file_io::Tone;

impl RsbTab {
    pub(super) fn invalidate_file_preview(self) -> u64 {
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

    pub(super) fn update_file_preview(self) {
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

    pub(in crate::workspaces::rsb) fn set_file_channel_order(self, mode: ArchiveChannelOrderMode) {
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

    pub(in crate::workspaces::rsb) fn close_preview(self) {
        if let Some(task) = self.preview_task.replace(None) {
            task.cancel();
        }
        self.preview.set(None);
    }

    fn show_preview(
        self,
        kind: PreviewKind,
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
                                self.preview_viewport.update(|viewport| {
                                    viewport.set_image(image.rendered.map(|axis| axis as f32))
                                });
                                RsbPreview::Ready(image)
                            }
                            Err(message) => RsbPreview::Failed {
                                kind,
                                name,
                                message,
                            },
                        }));
                    });
                }
            })
        });
        self.preview_task.replace(Some(task));
    }

    pub(in crate::workspaces::rsb) fn open_file_preview(self) {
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
        self.show_preview(PreviewKind::Texture, name, thumbnail, async move {
            let prepared =
                preview::prepare_preview(&archive, packet, index, PreviewQuality::Detail)?;
            let image = preview::decode_for_tab(prepared).await?;
            Ok(RsbImagePreview::texture(packet_index, image))
        });
    }

    pub(in crate::workspaces::rsb) fn export_file_png(self) {
        let Some((packet, index)) = self.selected_texture() else {
            return;
        };
        self.export_texture_png(packet, index);
    }

    fn export_texture_png(self, packet: Arc<PacketDocument>, index: usize) {
        if !self.begin(nsh_core::t!("rsb.png")) {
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

    pub(in crate::workspaces::rsb) fn copy_preview_image(self, asset: PreviewAsset) {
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
                            archive_log(Tone::Normal, "Copied preview image");
                            self.status(nsh_core::t!("rsb-preview-copied"), false);
                        }
                        Err(error) => {
                            archive_log(Tone::Error, "Could not copy preview image");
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

    pub(in crate::workspaces::rsb) fn copy_current_preview(self) {
        if let Some(asset) = self
            .preview
            .with_untracked(|preview| preview.as_ref()?.image().map(|image| image.asset.clone()))
        {
            self.copy_preview_image(asset);
        }
    }

    pub(in crate::workspaces::rsb) fn export_current_preview(self) {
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
                if !self.begin(nsh_core::t!("rsb.png")) {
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

    pub(in crate::workspaces::rsb) fn preview_row(self, row: MappedResource) {
        if !actions::can_preview(&row) || self.busy() {
            return;
        }
        let snapshot = self.data.get_untracked();
        let name = actions::output_path(&row);
        self.show_preview(PreviewKind::Resource, name.clone(), None, async move {
            let pixels = snapshot.reader().png_with_size(&row).await?;
            RsbImagePreview::resource(name, pixels)
        });
    }
}

//! Preview requests, native and browser image copy, and PNG export.

use std::{rc::Rc, sync::Arc};

use nsh_core::prelude::*;
use rsb_tool::{
    archive::domain::{ArchiveChannelOrderMode, PacketDocument, format_bytes},
    preview::{self, PreviewQuality, PtxPreview, PtxPreviewState},
    processing,
    resources::MappedResource,
    resources::actions,
};

use super::{ArchiveSnapshot, RsbTab, save_small_file};
use crate::workspaces::archive_browser::preview::{PreviewImage, PreviewKind};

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
        (file.is_part1 && super::packet_action(file) == lawnforge_handoff::EntryAction::Image)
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
        self.viewer.close();
        self.update_file_preview();
    }

    fn texture(self, packet: Arc<PacketDocument>, image: PtxPreview) -> PreviewImage {
        let file_index = image.file_index;
        PreviewImage {
            asset: image.asset,
            name: image.name,
            dimensions: [image.width, image.height],
            rendered: [image.rendered_width, image.rendered_height],
            format: image.format,
            apple_channel_order: image.apple_channel_order,
            summary: format!(
                "PTX #{} · {}",
                image.global_index,
                format_bytes(image.payload_size as u64)
            ),
            export: Rc::new(move || self.export_texture_png(packet.clone(), file_index)),
        }
    }

    pub(in crate::workspaces::rsb) fn open_file_preview(self) {
        if self.busy() {
            return;
        }
        let Some((packet, index)) = self.selected_texture() else {
            return;
        };
        let path = &packet.files[index].path;
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned();
        let thumbnail = self.file_preview.with_untracked(|state| match state {
            Some(PtxPreviewState::Ready(image)) if image.file_index == index => {
                Some(self.texture(packet.clone(), image.clone()))
            }
            _ => None,
        });
        let archive = self
            .data
            .with_untracked(ArchiveSnapshot::presentation_archive);
        self.show_file_properties.set(false);
        self.viewer
            .show(PreviewKind::Texture, name, thumbnail, async move {
                let failed = |error| {
                    (
                        error,
                        actions::ResourceExport::packet_file(packet.clone(), index).ok(),
                    )
                };
                let prepared = preview::prepare_preview(
                    &archive,
                    packet.clone(),
                    index,
                    PreviewQuality::Detail,
                )
                .map_err(failed)?;
                let image = preview::decode_for_tab(prepared).await.map_err(failed)?;
                Ok(self.texture(packet.clone(), image))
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

    pub(in crate::workspaces::rsb) fn preview_row(self, row: MappedResource) {
        if !actions::can_preview(&row) || self.busy() {
            return;
        }
        let snapshot = self.data.get_untracked();
        let name = actions::output_path(&row);
        self.show_file_properties.set(false);
        self.viewer.show_png(name, None, async move {
            let mut reader = snapshot.reader();
            match reader.png_with_size(&row).await {
                Ok(png) => Ok(png),
                Err(error) => {
                    // Atlas children have no independent raw payload.
                    let raw = if row.state == rsb_tool::resources::MappingState::AtlasChild {
                        None
                    } else {
                        reader.export_entry(&row).await.ok()
                    };
                    Err((error, raw))
                }
            }
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
use super::background;
use super::packet_reader::SelectedFile;
use crate::archive::domain::{ArchiveDocument, PacketDocument};
use lawnforge_archive::preview::PreviewPng;
use lawnforge_handoff::EntryFile;
use rsb_preview_worker::{
    AtlasRegion, AtlasSource, PreviewSpec, ResourceImageReplaceRequest, ResourceImageReplacement,
    ResourceImageRequest,
};
use std::sync::Arc;

#[cfg(target_arch = "wasm32")]
use {lawnforge_worker::Connection, serde::Serialize};
#[cfg(not(target_arch = "wasm32"))]
use {rsb_preview_worker::ResourceImageCache, std::sync::Mutex};

pub(crate) struct ResourceImageFile {
    file: EntryFile,
    ptx: Option<PreviewSpec>,
}

impl ResourceImageFile {
    pub(crate) fn new(
        archive: &Arc<ArchiveDocument>,
        packet: Arc<PacketDocument>,
        index: usize,
    ) -> Result<Self, String> {
        let file = packet.files.get(index).ok_or("图像文件索引已失效")?;
        Self::selected(
            archive,
            SelectedFile {
                file: super::packet_file(&packet, index)?,
                texture: archive.texture_metadata(&packet.record, file),
                is_part1: file.is_part1,
            },
        )
    }

    pub(crate) fn selected(
        archive: &ArchiveDocument,
        source: SelectedFile,
    ) -> Result<Self, String> {
        let file = source.file;
        let ptx = if source.is_part1 || file.name.to_ascii_uppercase().ends_with(".PTX") {
            let metadata = source.texture.ok_or("归档中缺少该 PTX 的全局纹理元数据")?;
            Some(crate::preview::texture_spec(
                &metadata,
                crate::preview::archive_uses_apple_channel_order(archive),
                rsb_preview_worker::FULL_RESOLUTION,
            ))
        } else {
            None
        };
        Ok(Self { file, ptx })
    }

    fn source(&self) -> Result<AtlasSource<&[u8]>, String> {
        let data = self.file.bytes();
        #[cfg(target_arch = "wasm32")]
        crate::web::file::check_read_size(data.len())?;
        Ok(AtlasSource {
            data,
            ptx: self.ptx.clone(),
        })
    }
}

/// An export or preview owns its decoder. Dropping it releases the browser
/// worker and its atlas, without cancelling work in a different archive tab.
#[derive(Default)]
pub(crate) struct ResourceImages {
    #[cfg(not(target_arch = "wasm32"))]
    cache: Arc<Mutex<ResourceImageCache>>,
    #[cfg(target_arch = "wasm32")]
    worker: Option<Connection>,
}

impl ResourceImages {
    pub(crate) async fn png(
        &mut self,
        source: Option<ResourceImageFile>,
        region: Option<AtlasRegion>,
    ) -> Result<PreviewPng, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let cache = self.cache.clone();
            background(move || {
                let source = source.as_ref().map(ResourceImageFile::source).transpose()?;
                cache
                    .lock()
                    .map_err(|error| error.to_string())?
                    .render(ResourceImageRequest { source, region })
                    .map_err(|error| error.to_string())
            })
            .await
        }
        #[cfg(target_arch = "wasm32")]
        {
            let source = source.as_ref().map(ResourceImageFile::source).transpose()?;
            let request = serialize(&ResourceImageRequest { source, region })?;
            let worker = Connection::get_or_open(&mut self.worker, super::preview_worker)?;
            let result = match worker.request("resource_image", request) {
                Ok(promise) => super::decode_web_response(promise).await,
                Err(error) => Err(error),
            };
            if result.is_err() {
                self.worker = None;
            }
            result
        }
    }
}

pub(crate) async fn replace_resource_image(
    source: ResourceImageFile,
    replacement: &[u8],
    region: Option<AtlasRegion>,
) -> Result<ResourceImageReplacement, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let replacement = replacement.to_vec();
        background(move || {
            rsb_preview_worker::replace_resource_image(ResourceImageReplaceRequest {
                source: source.source()?,
                replacement: replacement.as_slice(),
                region,
            })
            .map_err(|error| error.to_string())
        })
        .await
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::web::file::check_read_size(replacement.len())?;
        let request = serialize(&ResourceImageReplaceRequest {
            source: source.source()?,
            replacement,
            region,
        })?;
        // A full atlas replacement can grow the worker heap; releasing this
        // operation's worker also releases those pages after commit/cancel.
        let mut worker = super::preview_worker()?;
        super::decode_web_response(worker.request("replace_resource_image", request)?).await
    }
}

#[cfg(target_arch = "wasm32")]
fn serialize(request: &impl Serialize) -> Result<wasm_bindgen::JsValue, String> {
    request
        .serialize(&serde_wasm_bindgen::Serializer::new())
        .map_err(|error| error.to_string())
}

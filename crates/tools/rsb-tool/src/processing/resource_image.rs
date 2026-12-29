use crate::archive::domain::{ArchiveDocument, PacketDocument};
use rsb_preview_worker::{
    AtlasRegion, AtlasSource, PreviewSpec, ResourceImageReplaceRequest, ResourceImageReplacement,
    ResourceImageRequest, ResourcePng,
};
use std::sync::Arc;

#[cfg(target_arch = "wasm32")]
use {lawnforge_worker::Connection, serde::Serialize};
#[cfg(not(target_arch = "wasm32"))]
use {rsb_preview_worker::ResourceImageCache, std::sync::Mutex};

pub(crate) enum ResourceImageFile {
    Packet {
        packet: Arc<PacketDocument>,
        index: usize,
        ptx: Option<PreviewSpec>,
    },
    Raster(Arc<Vec<u8>>),
}

impl ResourceImageFile {
    pub(crate) fn new(
        archive: &Arc<ArchiveDocument>,
        packet: Arc<PacketDocument>,
        index: usize,
    ) -> Result<Self, String> {
        let file = packet.files.get(index).ok_or("图像文件索引已失效")?;
        let ptx = (file.is_part1 || file.path.to_ascii_uppercase().ends_with(".PTX"))
            .then(|| {
                crate::preview::prepare_png_export(archive, packet.clone(), index)
                    .map(|prepared| prepared.spec)
            })
            .transpose()?;
        Ok(Self::Packet { packet, index, ptx })
    }

    fn source(&self) -> Result<AtlasSource<&[u8]>, String> {
        let (data, ptx) = match self {
            Self::Packet { packet, index, ptx } => {
                (packet.files[*index].data.as_slice(), ptx.clone())
            }
            Self::Raster(bytes) => (bytes.as_slice(), None),
        };
        #[cfg(target_arch = "wasm32")]
        crate::web::file::check_read_size(data.len())?;
        Ok(AtlasSource { data, ptx })
    }
}

/// Decode one ordinary image using the same allocation limits, background
/// pool and Web Worker as atlas previews. No RSB or texture header is needed.
pub(crate) async fn raster_png(bytes: Arc<Vec<u8>>) -> Result<ResourcePng, String> {
    ResourceImages::default()
        .png(Some(ResourceImageFile::Raster(bytes)), None)
        .await
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn raster_previews_decode_the_original_size_without_a_packet() {
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;
    let image = image::DynamicImage::from(RgbaImage::from_pixel(7, 5, Rgba([23, 91, 140, 255])));
    for format in [
        ImageFormat::Png,
        ImageFormat::Gif,
        ImageFormat::Ico,
        ImageFormat::Tiff,
        ImageFormat::Bmp,
        ImageFormat::WebP,
        ImageFormat::Jpeg,
    ] {
        let mut stream = Cursor::new(Vec::new());
        image.write_to(&mut stream, format).unwrap();
        let raw = stream.into_inner();
        let (kind, _) = lawnforge_handoff::EntryAction::identify(&raw);
        assert_eq!(kind, lawnforge_handoff::EntryAction::Image, "{format:?}");
        let png = pollster::block_on(raster_png(Arc::new(raw))).unwrap();
        assert_eq!([png.width, png.height], [7, 5]);
        let decoded = image::load_from_memory_with_format(&png.bytes, ImageFormat::Png).unwrap();
        if format != ImageFormat::Jpeg {
            assert_eq!(decoded.to_rgba8(), image.to_rgba8());
        }
    }
    assert!(pollster::block_on(raster_png(Arc::new(vec![1, 2]))).is_err());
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
    ) -> Result<ResourcePng, String> {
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

#[cfg(not(target_arch = "wasm32"))]
async fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = futures_channel::oneshot::channel();
    super::preview_pool().spawn(move || {
        let _ = sender.send(work());
    });
    receiver
        .await
        .map_err(|_| "图集后台任务意外终止".to_string())?
}

#[cfg(target_arch = "wasm32")]
fn serialize(request: &impl Serialize) -> Result<wasm_bindgen::JsValue, String> {
    request
        .serialize(&serde_wasm_bindgen::Serializer::new())
        .map_err(|error| error.to_string())
}

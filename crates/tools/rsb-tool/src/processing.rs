use crate::archive::domain::{ArchiveDocument, PacketDocument};
#[cfg(not(target_arch = "wasm32"))]
use crate::archive::editing;
#[cfg(target_arch = "wasm32")]
use rsb_archive::Part1Extra;
use rsb_archive::{RsgHeader, UnpackedFile};
#[cfg(target_arch = "wasm32")]
use rsb_preview_worker::{PacketFile, PacketRequest, PacketResponse};
use rsb_preview_worker::{
    PreviewResponse, PreviewSpec, TextureEncodeRequest, TextureEncodeResponse,
};
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
};

#[cfg(target_arch = "wasm32")]
use js_sys::Promise;
#[cfg(target_arch = "wasm32")]
use lawnforge_worker::Connection;
#[cfg(target_arch = "wasm32")]
use serde::{Serialize, de::DeserializeOwned};
#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsValue;

mod resource_image;
pub(crate) use resource_image::{
    ResourceImageFile, ResourceImages, raster_png, replace_resource_image,
};

#[cfg(not(target_arch = "wasm32"))]
static GENERATION: AtomicU64 = AtomicU64::new(0);

pub struct ProcessedPreview {
    pub response: PreviewResponse,
    pub url: String,
}

pub async fn load_embedded_manifest(
    archive: Arc<ArchiveDocument>,
) -> Result<crate::resources::ManifestData, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        archive_pool().spawn(move || {
            let _ = sender.send(crate::resources::embedded_manifest(&archive));
        });
        receiver
            .await
            .map_err(|_| "资源描述后台任务意外终止".to_string())?
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::resources::embedded_manifest(&archive)
    }
}

pub async fn parse_resource_manifest(
    file: crate::archive::editing::AddedFile,
) -> Result<crate::resources::ManifestData, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        archive_pool().spawn(move || {
            let _ = sender.send(crate::resources::parse_manifest(&file.name, &file.data));
        });
        receiver
            .await
            .map_err(|_| "资源清单解码后台任务意外终止".to_string())?
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::resources::parse_manifest(&file.name, &file.data)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn open_native(path: std::path::PathBuf) -> Result<ArchiveDocument, String> {
    let (sender, receiver) = futures_channel::oneshot::channel();
    archive_pool().spawn(move || {
        let _ = sender.send(crate::archive::loader::open_native(path));
    });
    receiver
        .await
        .map_err(|_| "RSB 索引后台任务意外终止".to_string())?
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn source_bytes(archive: Arc<ArchiveDocument>) -> Result<Vec<u8>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        archive_pool().spawn(move || {
            let _ = sender.send(archive.source_bytes());
        });
        receiver
            .await
            .map_err(|_| "RSB 读取后台任务意外终止".to_string())?
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WORKER_URL: RefCell<Option<String>> = const { RefCell::new(None) };
    static WORKER: RefCell<Option<Connection>> = const { RefCell::new(None) };
    static ENCODE_WORKER: RefCell<Option<Connection>> = const { RefCell::new(None) };
    static EXPORT_WORKER: RefCell<Option<Connection>> = const { RefCell::new(None) };
    static MANIFEST_WORKER: RefCell<Option<Connection>> = const { RefCell::new(None) };
    static GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub fn begin_request() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        GENERATION.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    }
    #[cfg(target_arch = "wasm32")]
    {
        WORKER.with(|slot| {
            let should_cancel = slot.borrow().as_ref().is_some_and(Connection::has_pending);
            if should_cancel && let Some(worker) = slot.borrow_mut().take() {
                worker.cancel("PTX 预览任务已被新的选择替代");
            }
        });
        GENERATION.with(|generation| {
            let next = generation.get().wrapping_add(1).max(1);
            generation.set(next);
            next
        })
    }
}

pub fn is_current(generation: u64) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        GENERATION.load(Ordering::Relaxed) == generation
    }
    #[cfg(target_arch = "wasm32")]
    {
        GENERATION.with(|current| current.get() == generation)
    }
}

pub async fn perform(
    packet: Arc<PacketDocument>,
    file_index: usize,
    spec: PreviewSpec,
    generation: u64,
) -> Result<ProcessedPreview, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        preview_pool().spawn(move || {
            let result = packet
                .files
                .get(file_index)
                .ok_or_else(|| "PTX 文件索引已失效".to_string())
                .and_then(|file| {
                    rsb_preview_worker::perform_borrowed(&file.data, &spec, || {
                        !is_current(generation)
                    })
                    .map_err(|error| error.to_string())
                })
                .and_then(|response| {
                    let url = crate::platform::preview_url(&response.png)?;
                    Ok(ProcessedPreview { response, url })
                });
            let _ = sender.send(result);
        });
        receiver
            .await
            .map_err(|_| "PTX 后台任务意外终止".to_string())?
    }

    #[cfg(target_arch = "wasm32")]
    {
        if !is_current(generation) {
            return Err("PTX 预览任务已被新的选择替代".to_string());
        }
        let data = packet
            .files
            .get(file_index)
            .ok_or_else(|| "PTX 文件索引已失效".to_string())?
            .data
            .clone();
        let request = rsb_preview_worker::PreviewRequest { data, spec };
        let serializer = serde_wasm_bindgen::Serializer::new();
        let request = request
            .serialize(&serializer)
            .map_err(|error| error.to_string())?;
        let promise = WORKER.with(|slot| {
            Connection::get_or_open(&mut slot.borrow_mut(), preview_worker)?
                .request("preview", request)
        })?;
        let response = decode_web_response::<PreviewResponse>(promise).await?;
        if !is_current(generation) {
            return Err("PTX 预览任务已被新的选择替代".to_string());
        }
        let url = crate::platform::preview_url(&response.png)?;
        Ok(ProcessedPreview { response, url })
    }
}

pub async fn load_packet(
    archive: Arc<ArchiveDocument>,
    packet_index: usize,
) -> Result<PacketDocument, String> {
    load_packet_impl(archive, packet_index, false).await
}

pub async fn load_manifest_packet(
    archive: Arc<ArchiveDocument>,
    packet_index: usize,
) -> Result<PacketDocument, String> {
    // Background indexing must not be cancelled by an interactive PTX preview.
    load_packet_impl(archive, packet_index, true).await
}

/// Decode an imported packet off the browser UI thread, without sharing the
/// decoder that interactive previews can cancel.
pub(crate) async fn unpack_imported_packet(
    raw: Vec<u8>,
    _header: &RsgHeader,
) -> Result<Vec<UnpackedFile>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        // The native edit transaction already runs on its blocking executor.
        rsb_archive::unpack_rsg(&mut std::io::Cursor::new(raw))
            .map_err(|error| format!("RSG 解压失败：{error}"))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let unpacked = (_header.part0_size as usize).saturating_add(_header.part1_size as usize);
        crate::web::file::check_read_size(unpacked)?;
        let request = serialize_packet_request(raw)?;
        let mut worker = preview_worker()?;
        let promise = worker.request("unpack", request)?;
        let result = decode_web_response::<PacketResponse>(promise).await?;
        Ok(result.files.into_iter().map(unpacked_file).collect())
    }
}

pub async fn packet_raw(
    archive: Arc<ArchiveDocument>,
    packet_index: usize,
) -> Result<Vec<u8>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        archive_pool().spawn(move || {
            let _ = sender.send(
                archive
                    .read_packet_raw(packet_index)
                    .map(|(_, bytes)| bytes),
            );
        });
        receiver
            .await
            .map_err(|_| "RSG 读取后台任务意外终止".to_string())?
    }
    #[cfg(target_arch = "wasm32")]
    {
        archive
            .read_packet_raw_async(packet_index)
            .await
            .map(|(_, bytes)| bytes)
    }
}

pub async fn open_memory(name: String, bytes: Vec<u8>) -> Result<ArchiveDocument, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        preview_pool().spawn(move || {
            let _ = sender.send(crate::archive::loader::open_memory(name, bytes));
        });
        receiver
            .await
            .map_err(|_| "归档加载任务意外终止".to_string())?
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::archive::loader::open_memory(name, bytes)
    }
}

async fn load_packet_impl(
    archive: Arc<ArchiveDocument>,
    packet_index: usize,
    manifest: bool,
) -> Result<PacketDocument, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = manifest;
        let (sender, receiver) = futures_channel::oneshot::channel();
        preview_pool().spawn(move || {
            let _ = sender.send(archive.load_packet(packet_index));
        });
        receiver
            .await
            .map_err(|_| "RSG 后台任务意外终止".to_string())?
    }

    #[cfg(target_arch = "wasm32")]
    {
        let (record, raw) = archive.read_packet_raw_async(packet_index).await?;
        let request = serialize_packet_request(raw)?;
        let unpack = |slot: &RefCell<Option<Connection>>| {
            Connection::get_or_open(&mut slot.borrow_mut(), preview_worker)?
                .request("unpack", request)
        };
        let promise = if manifest {
            MANIFEST_WORKER.with(unpack)
        } else {
            WORKER.with(unpack)
        }?;
        let response = decode_web_response::<PacketResponse>(promise).await?;
        let files = response.files.into_iter().map(unpacked_file).collect();
        Ok(PacketDocument::new(record, Vec::new(), files))
    }
}

#[cfg(target_arch = "wasm32")]
fn serialize_packet_request(raw: Vec<u8>) -> Result<JsValue, String> {
    PacketRequest { raw }
        .serialize(&serde_wasm_bindgen::Serializer::new())
        .map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn unpacked_file(file: PacketFile) -> UnpackedFile {
    UnpackedFile {
        path: file.path,
        data: file.data,
        is_part1: file.is_part1,
        part1_info: match (file.texture_id, file.width, file.height) {
            (Some(id), Some(width), Some(height)) => Some(Part1Extra { id, width, height }),
            _ => None,
        },
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn rebuild_archive(
    archive: Arc<ArchiveDocument>,
    edit: rsb_archive::RsbArchiveEdit,
) -> Result<Vec<u8>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        preview_pool().spawn(move || {
            let _ = sender.send(editing::rebuild_archive(&archive, &edit));
        });
        receiver
            .await
            .map_err(|_| "RSB 重建任务意外终止".to_string())?
    }
}

pub async fn encode_texture(
    request: TextureEncodeRequest,
) -> Result<TextureEncodeResponse, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        preview_pool().spawn(move || {
            let result =
                rsb_preview_worker::encode_texture(request).map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        receiver
            .await
            .map_err(|_| "PTX 编码后台任务意外终止".to_string())?
    }

    #[cfg(target_arch = "wasm32")]
    {
        let serializer = serde_wasm_bindgen::Serializer::new();
        let request = request
            .serialize(&serializer)
            .map_err(|error| error.to_string())?;
        let promise = ENCODE_WORKER.with(|slot| {
            Connection::get_or_open(&mut slot.borrow_mut(), preview_worker)?
                .request("encode", request)
        })?;
        decode_web_response::<TextureEncodeResponse>(promise).await
    }
}

pub async fn decode_png(
    packet: Arc<PacketDocument>,
    file_index: usize,
    spec: PreviewSpec,
) -> Result<PreviewResponse, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        preview_pool().spawn(move || {
            let result = packet
                .files
                .get(file_index)
                .ok_or_else(|| "PTX 文件索引已失效".to_string())
                .and_then(|file| {
                    rsb_preview_worker::perform_borrowed(&file.data, &spec, || false)
                        .map_err(|error| error.to_string())
                });
            let _ = sender.send(result);
        });
        receiver
            .await
            .map_err(|_| "PTX 导出后台任务意外终止".to_string())?
    }

    #[cfg(target_arch = "wasm32")]
    {
        let data = packet
            .files
            .get(file_index)
            .ok_or_else(|| "PTX 文件索引已失效".to_string())?
            .data
            .clone();
        let request = rsb_preview_worker::PreviewRequest { data, spec };
        let serializer = serde_wasm_bindgen::Serializer::new();
        let request = request
            .serialize(&serializer)
            .map_err(|error| error.to_string())?;
        let promise = EXPORT_WORKER.with(|slot| {
            Connection::get_or_open(&mut slot.borrow_mut(), preview_worker)?
                .request("preview", request)
        })?;
        decode_web_response::<PreviewResponse>(promise).await
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn preview_pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        let threads = std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(2)
            .saturating_sub(1)
            .clamp(1, 2);
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|index| format!("rsb-preview-{index}"))
            .build()
            .expect("failed to create RSB preview thread pool")
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn archive_pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .thread_name(|_| "rsb-archive-io".to_string())
            .build()
            .expect("failed to create RSB archive thread pool")
    })
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn open_worker(url: &str) -> Result<Connection, String> {
    Connection::open(url, "PTX Preview Worker 加载失败", "RSB 后台任务已关闭")
}

#[cfg(target_arch = "wasm32")]
fn preview_worker() -> Result<Connection, String> {
    open_worker(&worker_url())
}

#[cfg(target_arch = "wasm32")]
async fn decode_web_response<T: DeserializeOwned>(promise: Promise) -> Result<T, String> {
    let response = web_worker_response(promise).await?;
    serde_wasm_bindgen::from_value(response).map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn web_worker_response(promise: Promise) -> Result<JsValue, String> {
    lawnforge_worker::response(promise, "PTX Preview Worker 执行失败").await
}

#[cfg(target_arch = "wasm32")]
fn worker_url() -> String {
    if let Some(url) = WORKER_URL.with(|url| url.borrow().clone()) {
        return url;
    }
    let root = "./assets/rsb";
    format!(
        "{}/worker/rsb-worker.js?v=20261119-resource-image-v2",
        root.trim_end_matches('/')
    )
}

/// Selects the Worker URL used below the Web application's deployment path.
/// Set it before the first processing request.
#[cfg(target_arch = "wasm32")]
pub fn set_worker_url(url: impl Into<String>) {
    WORKER_URL.with(|stored| stored.replace(Some(url.into())));
}

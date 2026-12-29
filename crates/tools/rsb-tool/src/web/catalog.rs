//! Keep archive reads bounded on the browser File. The dedicated scanner
//! owns manifest decoding and the resource/directory index, not the UI thread.

use crate::{
    archive::domain::ArchiveDocument,
    archive::editing::{PacketEdits, RemovedPackets},
    archive::loader::ArchiveSource,
    processing::{open_worker, web_worker_response},
    resources::catalog::{
        self, BATCH_ROWS, CatalogBatch, CatalogData, CatalogHeader, CatalogInputs, MAX_WIRE_BYTES,
    },
    resources::sizes::load_sizes_for,
    resources::{self, MAX_MANIFEST_BYTES},
    web::file::{check_read_size, read_slice},
};
use js_sys::{Array, Uint8Array};
use lawnforge_worker::Connection;
use serde::de::DeserializeOwned;
use std::sync::Arc;
use wasm_bindgen::{JsCast, JsValue};

pub(crate) const WORKER: &str = "./assets/rsb/worker/rsb-catalog-worker.js?v=7";

/// Keep an immutable browser-owned copy of each selected manifest, not a
/// potentially stale path and not another copy in the UI's Wasm heap.
#[derive(Clone)]
pub struct ExternalManifest {
    pub name: String,
    bytes: web_sys::Blob,
}

impl ExternalManifest {
    pub async fn from_file(file: web_sys::File) -> Result<Self, String> {
        let length = file.size();
        if length > MAX_MANIFEST_BYTES as f64 {
            return Err("资源清单超过 128 MiB 限制".into());
        }
        let array = read_slice(&file, 0, length as usize).await?;
        let bytes = web_sys::Blob::new_with_u8_array_sequence(&Array::of1(array.as_ref()))
            .map_err(|error| format!("无法保留导入的资源清单：{error:?}"))?;
        Ok(Self {
            name: file.name(),
            bytes,
        })
    }
}

/// Each scan, including a scan prepared by validating an import, owns its
/// Worker. It can be dropped independently while another archive is opened.
pub struct PreparedScan(Connection);

impl PreparedScan {
    pub async fn new(imports: &[ExternalManifest]) -> Result<Self, String> {
        let mut stage = Self(open_worker(WORKER)?);
        for file in imports {
            stage.add_import(file).await?;
        }
        Ok(stage)
    }

    pub async fn add_import(&mut self, file: &ExternalManifest) -> Result<usize, String> {
        let args = Array::of2(&JsValue::from_str(&file.name), file.bytes.as_ref());
        dispatch(&mut self.0, "external_manifest", args.into())
            .await?
            .as_f64()
            .map(|count| count as usize)
            .ok_or_else(|| "资源目录 Worker 未返回导入数量".to_string())
    }

    pub async fn finish(
        self,
        archive: Arc<ArchiveDocument>,
        edits: PacketEdits,
        removed: RemovedPackets,
    ) -> Result<(CatalogData, usize), String> {
        scan(self.0, archive, edits, removed).await
    }
}

async fn scan(
    mut worker: Connection,
    archive: Arc<ArchiveDocument>,
    edits: PacketEdits,
    removed: RemovedPackets,
) -> Result<(CatalogData, usize), String> {
    if archive.metadata_override.is_some()
        || archive.header.part1_begin_offset != 0
        || archive.header.part2_begin_offset != 0
        || archive.header.part3_begin_offset != 0
    {
        let metadata = if let Some(metadata) = &archive.metadata_override {
            Ok(metadata.clone())
        } else if let ArchiveSource::WebFile { metadata, .. } = &archive.source {
            Ok(metadata.clone())
        } else {
            archive.metadata_bytes().map(Arc::new)
        };
        match metadata {
            Ok(metadata) => {
                check_read_size(metadata.len())?;
                dispatch(
                    &mut worker,
                    "embedded",
                    Uint8Array::from(metadata.as_slice()).into(),
                )
                .await?;
            }
            Err(error) => {
                dispatch(
                    &mut worker,
                    "warning",
                    JsValue::from_str(&format!("内嵌资源描述读取失败：{error}")),
                )
                .await?;
            }
        }
    }
    let files = resources::physical_files(&archive, &edits, &removed);
    let file_count = files.len();
    let candidates = resources::manifest_candidates(&archive, &files, &removed);
    for (index, selected) in candidates {
        if let Some(edit) = edits.get(&index) {
            for file in edit.document.files.iter() {
                if resources::matches_manifest(&file.path, &selected) {
                    check_read_size(file.data.len())?;
                    let args = Array::new();
                    args.push(&JsValue::from_str(&file.path));
                    args.push(Uint8Array::from(file.data.as_slice()).as_ref());
                    dispatch(&mut worker, "manifest", args.into()).await?;
                }
            }
            continue;
        }
        match read_packet(&archive, index).await {
            Ok(data) => {
                let args = Array::new();
                args.push(&JsValue::from_f64(index as f64));
                args.push(data.as_ref());
                args.push(
                    &serde_wasm_bindgen::to_value(&selected).map_err(|error| error.to_string())?,
                );
                dispatch(&mut worker, "packet", args.into()).await?;
            }
            Err(error) => {
                dispatch(
                    &mut worker,
                    "warning",
                    JsValue::from_str(&format!("RSG #{index}：{error}")),
                )
                .await?;
            }
        }
    }

    let sizes = load_sizes_for(&archive, &edits, &files).await;
    let inputs = catalog::encode(&CatalogInputs { files, sizes })?;
    let mut header: CatalogHeader = receive(
        &mut worker,
        "finish",
        Uint8Array::from(inputs.as_slice()).into(),
    )
    .await?;
    if !header.data.catalog.rows.is_empty() || !header.data.tree.paths.is_empty() {
        return Err("资源目录消息头未分批".into());
    }
    header
        .data
        .catalog
        .rows
        .try_reserve_exact(header.row_count)
        .map_err(|_| "浏览器内存不足，无法建立资源目录".to_string())?;
    header
        .data
        .tree
        .paths
        .try_reserve_exact(header.row_count)
        .map_err(|_| "浏览器内存不足，无法建立资源路径".to_string())?;
    while header.data.catalog.rows.len() < header.row_count {
        let mut next: CatalogBatch = receive(&mut worker, "next", JsValue::NULL).await?;
        let remaining = header.row_count - header.data.catalog.rows.len();
        let expected = remaining.min(BATCH_ROWS);
        if next.rows.len() != expected || next.paths.len() != expected {
            return Err("资源目录分批结果不完整".into());
        }
        header.data.catalog.rows.append(&mut next.rows);
        header.data.tree.paths.append(&mut next.paths);
    }
    Ok((header.data, file_count))
}

async fn read_packet(archive: &ArchiveDocument, index: usize) -> Result<Uint8Array, String> {
    let record = archive.packets.get(index).ok_or("RSG 包索引已失效")?;
    let offset = u64::from(record.info.rsg_offset);
    let length = record.info.rsg_length as usize;
    if let Some(file) = archive.browser_file() {
        // Do not copy the packed manifest into the UI's Wasm heap.
        read_slice(file, offset, length).await
    } else {
        check_read_size(length)?;
        let bytes = archive.source.read_range(offset, length)?;
        Ok(Uint8Array::from(bytes.as_slice()))
    }
}

async fn dispatch(worker: &mut Connection, kind: &str, input: JsValue) -> Result<JsValue, String> {
    web_worker_response(worker.request(kind, input)?).await
}

async fn receive<T: DeserializeOwned>(
    worker: &mut Connection,
    kind: &str,
    input: JsValue,
) -> Result<T, String> {
    let bytes = dispatch(worker, kind, input)
        .await?
        .dyn_into::<Uint8Array>()
        .map_err(|_| "资源目录 Worker 未返回二进制数据".to_string())?;
    if bytes.length() as usize > MAX_WIRE_BYTES {
        return Err("资源目录消息超过 128 MiB".into());
    }
    catalog::decode(&bytes.to_vec())
}

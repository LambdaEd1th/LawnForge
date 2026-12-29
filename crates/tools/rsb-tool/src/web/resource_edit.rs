//! Definition synchronization and RSG packing use an isolated Worker; the
//! browser retains only the file handle and the transaction's edited packets.

use crate::{
    archive::domain::PacketDocument,
    archive::editing,
    archive::save::{self, PacketSource, SavePlan},
    processing::{open_worker, unpacked_file, web_worker_response},
    resources::manifest_edit::{DefinitionChange, DefinitionPatch, ManifestPatch},
    web::catalog::WORKER,
    web::file::check_read_size,
};
use js_sys::{Array, Uint8Array};
use lawnforge_worker::Connection;
use rsb_archive::{
    RsbArchiveEdit, RsbPtxInfo, RsgPacketAddition, RsgPacketEdit, RsgPacketGroup, UnpackedFile,
};
use rsb_preview_worker::PacketFile;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wasm_bindgen::{JsCast, JsValue};

#[derive(Default)]
pub(crate) struct EditWorker(Option<Connection>);

impl EditWorker {
    async fn call(&mut self, kind: &str, args: Array) -> Result<JsValue, String> {
        if self.0.is_none() {
            self.0 = Some(open_worker(WORKER)?);
        }
        let client = self.0.as_mut().expect("resource edit Worker initialized");
        web_worker_response(client.request(kind, args.into())?).await
    }

    pub async fn add(
        &mut self,
        packet: usize,
        file: usize,
        path: &str,
        data: &[u8],
    ) -> Result<(), String> {
        if data.len() > crate::resources::manifest_edit::MAX_MANIFEST_BYTES {
            return Err(format!("{path} 无法安全同步：资源清单超过 128 MiB"));
        }
        let args = Array::new();
        args.push(&JsValue::from(packet as u32));
        args.push(&JsValue::from(file as u32));
        args.push(&JsValue::from_str(path));
        args.push(Uint8Array::from(data).as_ref());
        self.call("definition_add", args).await?;
        Ok(())
    }

    pub async fn apply(
        &mut self,
        change: &DefinitionChange,
        metadata: &[u8],
    ) -> Result<DefinitionPatch, String> {
        check_read_size(metadata.len())?;
        let args = Array::new();
        args.push(&serde_wasm_bindgen::to_value(change).map_err(|error| error.to_string())?);
        args.push(Uint8Array::from(metadata).as_ref());
        let response = array(self.call("definition_apply", args).await?, 2)?;
        let count = index(response.get(0))?;
        let metadata = response.get(1);
        let metadata = if metadata.is_null() {
            None
        } else {
            Some(bytes(metadata)?)
        };
        let mut files = Vec::new();
        files
            .try_reserve_exact(count)
            .map_err(|_| out_of_memory())?;
        for _ in 0..count {
            let patch = array(self.call("definition_next", Array::new()).await?, 3)?;
            files.push(ManifestPatch {
                packet: index(patch.get(0))?,
                file: index(patch.get(1))?,
                data: bytes(patch.get(2))?,
            });
        }
        // Release the decoder heap before starting the packet compressor.
        drop(self.0.take());
        Ok(DefinitionPatch { files, metadata })
    }

    pub async fn repack(
        &mut self,
        original: &PacketDocument,
        name: String,
        compression_flags: u32,
        files: Vec<UnpackedFile>,
    ) -> Result<PacketDocument, String> {
        let header = original
            .record
            .header
            .as_ref()
            .ok_or("RSG 包头不可用，无法编辑")?;
        self.repack_version(original, name, header.version, compression_flags, files)
            .await
    }

    pub async fn repack_version(
        &mut self,
        original: &PacketDocument,
        name: String,
        version: u32,
        compression_flags: u32,
        files: Vec<UnpackedFile>,
    ) -> Result<PacketDocument, String> {
        let length = files
            .iter()
            .fold(0_usize, |sum, file| sum.saturating_add(file.data.len()));
        check_read_size(length)?;
        let args = Array::new();
        args.push(&JsValue::from(version));
        args.push(&JsValue::from(compression_flags));
        let wire: Vec<_> = files.iter().map(PackFileRef::from).collect();
        args.push(&serde_wasm_bindgen::to_value(&wire).map_err(|error| error.to_string())?);
        let raw = bytes(self.call("repack", args).await?)?;
        editing::repacked_packet(original, name, raw, files)
    }

    pub async fn save_plan(
        &mut self,
        metadata: Vec<u8>,
        headers: Vec<Vec<u8>>,
        edit: &RsbArchiveEdit,
    ) -> Result<SavePlan, String> {
        check_read_size(metadata.len())?;
        let args = Array::new();
        args.push(Uint8Array::from(metadata.as_slice()).as_ref());
        drop(metadata);
        let raw_headers = Array::new();
        for header in headers {
            raw_headers.push(Uint8Array::from(header.as_slice()).as_ref());
        }
        args.push(&raw_headers);
        args.push(
            &serde_wasm_bindgen::to_value(&SaveEditWire::from(edit))
                .map_err(|error| error.to_string())?,
        );
        let response = array(self.call("save_plan", args).await?, 3)?;
        let layout: SaveLayoutWire =
            serde_wasm_bindgen::from_value(response.get(2)).map_err(|error| error.to_string())?;
        Ok(SavePlan {
            metadata: bytes(response.get(0))?,
            rebuilt: Arc::new(bytes(response.get(1))?),
            packets: layout.packets,
            byte_len: layout.byte_len,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct SaveLayoutWire {
    packets: Vec<PacketSource>,
    byte_len: u64,
}

#[derive(Deserialize, Serialize)]
struct SaveEditWire<F> {
    packets: Vec<EditPacketWire<F>>,
    added_packets: Vec<AddPacketWire<F>>,
    removed_packets: Vec<usize>,
    ptx_infos: Option<Vec<RsbPtxInfo>>,
}

#[derive(Deserialize, Serialize)]
struct EditPacketWire<F> {
    index: usize,
    original_paths: Vec<String>,
    name: String,
    version: u32,
    flags: u32,
    files: Vec<F>,
}

#[derive(Deserialize, Serialize)]
struct AddPacketWire<F> {
    name: String,
    version: u32,
    flags: u32,
    files: Vec<F>,
    group: Option<GroupWire>,
}

#[derive(Clone, Deserialize, Serialize)]
struct GroupWire {
    name: String,
    is_composite: bool,
    category: [String; 2],
}

impl From<RsgPacketGroup> for GroupWire {
    fn from(group: RsgPacketGroup) -> Self {
        Self {
            name: group.name,
            is_composite: group.is_composite,
            category: group.category,
        }
    }
}

impl From<GroupWire> for RsgPacketGroup {
    fn from(group: GroupWire) -> Self {
        Self {
            name: group.name,
            is_composite: group.is_composite,
            category: group.category,
        }
    }
}

impl<'a> From<&'a RsbArchiveEdit> for SaveEditWire<PackFileRef<'a>> {
    fn from(edit: &'a RsbArchiveEdit) -> Self {
        Self {
            packets: edit
                .packets
                .iter()
                .map(|packet| EditPacketWire {
                    index: packet.packet_index,
                    original_paths: packet.original_paths.clone(),
                    name: packet.name.clone(),
                    version: packet.version,
                    flags: packet.compression_flags,
                    files: packet.files.iter().map(PackFileRef::from).collect(),
                })
                .collect(),
            added_packets: edit
                .added_packets
                .iter()
                .map(|packet| AddPacketWire {
                    name: packet.name.clone(),
                    version: packet.version,
                    flags: packet.compression_flags,
                    files: packet.files.iter().map(PackFileRef::from).collect(),
                    group: packet.group.clone().map(GroupWire::from),
                })
                .collect(),
            removed_packets: edit.removed_packets.clone(),
            ptx_infos: edit.ptx_infos.clone(),
        }
    }
}

impl From<SaveEditWire<PacketFile>> for RsbArchiveEdit {
    fn from(edit: SaveEditWire<PacketFile>) -> Self {
        Self {
            packets: edit
                .packets
                .into_iter()
                .map(|packet| RsgPacketEdit {
                    packet_index: packet.index,
                    original_paths: packet.original_paths,
                    name: packet.name,
                    version: packet.version,
                    compression_flags: packet.flags,
                    files: packet.files.into_iter().map(unpacked_file).collect(),
                })
                .collect(),
            added_packets: edit
                .added_packets
                .into_iter()
                .map(|packet| RsgPacketAddition {
                    name: packet.name,
                    version: packet.version,
                    compression_flags: packet.flags,
                    files: packet.files.into_iter().map(unpacked_file).collect(),
                    group: packet.group.map(RsgPacketGroup::from),
                })
                .collect(),
            removed_packets: edit.removed_packets,
            ptx_infos: edit.ptx_infos,
        }
    }
}

/// Takes only the metadata and headers of the original archive, never the
/// unchanged packet payloads. The browser assembles those ranges as Blobs.
pub fn plan_wire(metadata: Vec<u8>, headers: Array, edit: JsValue) -> Result<Array, String> {
    let headers = headers.iter().map(bytes).collect::<Result<Vec<_>, _>>()?;
    let change: SaveEditWire<PacketFile> =
        serde_wasm_bindgen::from_value(edit).map_err(|error| error.to_string())?;
    let plan = save::plan(metadata, &headers, &change.into())?;
    let response = Array::new();
    response.push(Uint8Array::from(plan.metadata.as_slice()).as_ref());
    response.push(Uint8Array::from(plan.rebuilt.as_slice()).as_ref());
    response.push(
        &serde_wasm_bindgen::to_value(&SaveLayoutWire {
            packets: plan.packets,
            byte_len: plan.byte_len,
        })
        .map_err(|error| error.to_string())?,
    );
    Ok(response)
}

#[derive(Serialize)]
struct PackFileRef<'a> {
    path: &'a str,
    #[serde(with = "serde_bytes")]
    data: &'a [u8],
    is_part1: bool,
    texture_id: Option<u32>,
    width: Option<u32>,
    height: Option<u32>,
}

impl<'a> From<&'a UnpackedFile> for PackFileRef<'a> {
    fn from(file: &'a UnpackedFile) -> Self {
        let info = file.part1_info.as_ref();
        Self {
            path: &file.path,
            data: &file.data,
            is_part1: file.is_part1,
            texture_id: info.map(|extra| extra.id),
            width: info.map(|extra| extra.width),
            height: info.map(|extra| extra.height),
        }
    }
}

/// Worker entry for a batch of typed byte arrays, without copying each file
/// into a serialized buffer on the calling thread.
pub fn pack_wire_files(version: u32, flags: u32, files: JsValue) -> Result<Vec<u8>, String> {
    let files: Vec<PacketFile> =
        serde_wasm_bindgen::from_value(files).map_err(|error| error.to_string())?;
    let files: Vec<_> = files.into_iter().map(unpacked_file).collect();
    editing::pack_files(&files, version, flags)
}

fn array(value: JsValue, length: u32) -> Result<Array, String> {
    value
        .dyn_into::<Array>()
        .ok()
        .filter(|array| array.length() == length)
        .ok_or_else(|| "资源编辑 Worker 返回了无效的数据".into())
}

fn index(value: JsValue) -> Result<usize, String> {
    value
        .as_f64()
        .filter(|n| *n >= 0.0 && *n <= f64::from(u32::MAX) && n.fract() == 0.0)
        .map(|n| n as usize)
        .ok_or_else(|| "资源编辑 Worker 返回了无效的索引".into())
}

fn bytes(value: JsValue) -> Result<Vec<u8>, String> {
    let array = value
        .dyn_into::<Uint8Array>()
        .map_err(|_| "资源编辑 Worker 未返回二进制数据")?;
    let length = array.length() as usize;
    let mut output = Vec::new();
    output
        .try_reserve_exact(length)
        .map_err(|_| out_of_memory())?;
    output.resize(length, 0);
    array.copy_to(&mut output);
    Ok(output)
}

fn out_of_memory() -> String {
    "浏览器内存不足，无法应用资源修改".into()
}

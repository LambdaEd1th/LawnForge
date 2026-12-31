//! Browser archives retain a File handle, not a copy of every packet in WASM memory.
//! Reads are bounded. The metadata prefix lives in Wasm and one small,
//! frequently reused manifest packet may stay in JS-owned storage.
mod manifest;
use crate::archive::domain::ArchiveDocument;
use crate::archive::loader::{ArchiveSource, packet_record, read_archive_index};
pub use manifest::ManifestCache;
use rsb_archive::{Rsb, RsgHeader, RsgInfo};
use std::{io::Cursor, sync::Arc};
use wasm_bindgen_futures::JsFuture;

pub use lawnforge_archive::preview::check_read_size;

pub async fn read_range(
    file: &web_sys::Blob,
    offset: u64,
    length: usize,
) -> Result<Vec<u8>, String> {
    copy_slice(read_slice(file, offset, length).await?)
}

pub(crate) fn copy_slice(array: js_sys::Uint8Array) -> Result<Vec<u8>, String> {
    let length = array.length() as usize;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| "浏览器内存不足，请关闭其他归档后重试".to_string())?;
    bytes.resize(length, 0);
    array.copy_to(&mut bytes);
    Ok(bytes)
}

/// A bounded slice in JS-owned memory, transferable straight to a Worker.
pub(crate) async fn read_slice(
    file: &web_sys::Blob,
    offset: u64,
    length: usize,
) -> Result<js_sys::Uint8Array, String> {
    check_read_size(length)?;
    let end = offset
        .checked_add(length as u64)
        .filter(|end| *end <= file.size() as u64)
        .ok_or_else(|| "归档条目超出文件范围".to_string())?;
    let blob = file
        .slice_with_f64_and_f64(offset as f64, end as f64)
        .map_err(|error| format!("无法读取归档区段：{error:?}"))?;
    let buffer = JsFuture::from(blob.array_buffer())
        .await
        .map_err(|error| format!("读取归档区段失败：{error:?}"))?;
    let array = js_sys::Uint8Array::new(&buffer);
    if array.length() as usize != length {
        return Err("归档区段读取不完整".into());
    }
    Ok(array)
}

pub async fn open_browser(file: web_sys::File) -> Result<ArchiveDocument, String> {
    let size = file.size() as u64;
    let prefix = read_range(&file, 0, size.min(112) as usize).await?;
    let header = Rsb::open(Cursor::new(prefix))
        .map_err(|error| error.to_string())?
        .header;
    let length = crate::archive::loader::browser_metadata_length(&header, size)?;
    let metadata = Arc::new(read_range(&file, 0, length).await?);
    let source = ArchiveSource::WebFile {
        file: file.clone(),
        metadata: metadata.clone(),
        manifest: ManifestCache::default(),
    };
    let (mut document, infos) =
        read_archive_index(Cursor::new(metadata.as_slice()), file.name(), size, source)?;
    document.set_detection(crate::archive::checks::detect_profile(&document, &infos, &[]).await?);
    let mut records = Vec::with_capacity(infos.len());
    // Joining Blob slices reads only 80 bytes per RSG. Bound the temporary
    // Blob graph and the number of outstanding JS objects on large archives.
    let mut iter = infos.into_iter().enumerate();
    while iter.len() != 0 {
        let batch: Vec<_> = iter.by_ref().take(128).collect();
        match header_batch(&file, &batch).await {
            Ok(bytes) => {
                let mut cursor = Cursor::new(bytes);
                for (index, info) in batch {
                    let result = info
                        .packet_range(size)
                        .and_then(|_| RsgHeader::read_from(&mut cursor))
                        .map_err(|error| error.to_string());
                    records.push(packet_record(index, info, document.rsg_profile, result));
                }
            }
            Err(_) => {
                // Keep an unreadable slice local to that packet.
                for (index, info) in batch {
                    let result = match info.packet_range(size) {
                        Ok(range) => read_range(&file, range.start, RsgHeader::SIZE)
                            .await
                            .and_then(|bytes| {
                                RsgHeader::read_from(&mut bytes.as_slice())
                                    .map_err(|e| e.to_string())
                            }),
                        Err(error) => Err(error.to_string()),
                    };
                    records.push(packet_record(index, info, document.rsg_profile, result));
                }
            }
        }
    }
    document.packets = Arc::new(records);
    Ok(document)
}

async fn header_batch(file: &web_sys::File, infos: &[(usize, RsgInfo)]) -> Result<Vec<u8>, String> {
    let parts = js_sys::Array::new();
    let size = file.size() as u64;
    for (_, info) in infos {
        if let Ok(range) = info.packet_range(size) {
            let slice = file
                .slice_with_f64_and_f64(
                    range.start as f64,
                    (range.start + RsgHeader::SIZE as u64) as f64,
                )
                .map_err(|error| format!("{error:?}"))?;
            parts.push(&slice);
        }
    }
    let blob =
        web_sys::Blob::new_with_blob_sequence(&parts).map_err(|error| format!("{error:?}"))?;
    read_range(&blob, 0, parts.length() as usize * RsgHeader::SIZE).await
}

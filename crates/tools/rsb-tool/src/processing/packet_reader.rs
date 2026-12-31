//! Read-only access for logical resources and manifests. Edited packets already
//! own all files. An original packet keeps only its directory and the compressed
//! partitions actually requested, until the reader moves to another packet.
use crate::archive::{
    domain::{ArchiveDocument, PacketDocument, PacketRecord, TextureMetadata},
    editing::EditedPacket,
    loader::ArchiveSource,
};
use lawnforge_archive::export::safe_path;
use lawnforge_handoff::{EntryFile, ToolFile};
use rsb_archive::{RsgDirectory, RsgPart, RsgSection, UnpackedFile};
use std::{collections::HashMap, ops::Range, sync::Arc};

struct PacketEntry(Arc<Vec<UnpackedFile>>, usize);

impl AsRef<[u8]> for PacketEntry {
    fn as_ref(&self) -> &[u8] {
        &self.0[self.1].data
    }
}

pub fn packet_file(packet: &PacketDocument, index: usize) -> Result<EntryFile, String> {
    let file = packet.files.get(index).ok_or("包内文件索引已失效")?;
    Ok(EntryFile::view(
        safe_path(&file.path, "entry.bin"),
        PacketEntry(packet.files.clone(), index),
    ))
}

struct SectionEntry(Arc<Vec<u8>>, Range<usize>);
impl AsRef<[u8]> for SectionEntry {
    fn as_ref(&self) -> &[u8] {
        &self.0[self.1.clone()]
    }
}

pub(crate) struct SelectedFile {
    pub file: EntryFile,
    pub texture: Option<TextureMetadata>,
    pub is_part1: bool,
}

pub(crate) struct PacketReader {
    pub index: usize,
    files: Files,
}

enum Files {
    Edited {
        packet: Arc<PacketDocument>,
        lookup: HashMap<String, Option<usize>>,
    },
    Original {
        directory: RsgDirectory,
        general: Option<Arc<Vec<u8>>>,
        texture: Option<Arc<Vec<u8>>>,
    },
}

impl PacketReader {
    pub async fn open(
        archive: &ArchiveDocument,
        index: usize,
        edit: Option<&EditedPacket>,
    ) -> Result<Self, String> {
        let files = if let Some(edit) = edit {
            let packet = edit.document.clone();
            let mut lookup = HashMap::with_capacity(packet.files.len());
            for (i, file) in packet.files.iter().enumerate() {
                lookup
                    .entry(rsb_archive::path_key(&file.path))
                    .and_modify(|slot| *slot = None)
                    .or_insert(Some(i));
            }
            Files::Edited { packet, lookup }
        } else {
            Files::Original {
                directory: read_directory(archive, index).await?,
                general: None,
                texture: None,
            }
        };
        Ok(Self { index, files })
    }

    pub fn matching(&self, filter: impl Fn(&str) -> bool) -> Vec<(usize, String)> {
        let mut selected = Vec::new();
        let mut visit = |index, path: &str| {
            if filter(path) {
                selected.push((index, path.to_owned()));
            }
        };
        match &self.files {
            Files::Edited { packet, .. } => {
                for (i, file) in packet.files.iter().enumerate() {
                    visit(i, &file.path)
                }
            }
            Files::Original { directory, .. } => {
                for (i, file) in directory.entries().iter().enumerate() {
                    visit(i, &file.path)
                }
            }
        }
        selected
    }

    pub async fn read(
        &mut self,
        archive: &ArchiveDocument,
        path: &str,
    ) -> Result<SelectedFile, String> {
        let index = match &self.files {
            Files::Edited { lookup, .. } => {
                lookup.get(&rsb_archive::path_key(path)).copied().flatten()
            }
            Files::Original { directory, .. } => directory.index_of(path).ok(),
        }
        .ok_or("包内路径缺失或有重名，请重新扫描")?;
        self.read_at(archive, index).await
    }

    pub async fn read_at(
        &mut self,
        archive: &ArchiveDocument,
        index: usize,
    ) -> Result<SelectedFile, String> {
        match &mut self.files {
            Files::Edited { packet, .. } => {
                let item = packet.files.get(index).ok_or("包内文件索引已失效")?;
                Ok(SelectedFile {
                    file: packet_file(packet, index)?,
                    texture: archive.texture_metadata(&packet.record, item),
                    is_part1: item.is_part1,
                })
            }
            Files::Original {
                directory,
                general,
                texture,
            } => {
                let record = archive.packets.get(self.index).ok_or("RSG 包索引已失效")?;
                let header = record.header.as_ref().ok_or("RSG 包头不可用")?;
                let item = directory.entries().get(index).ok_or("包内文件索引已失效")?;
                let len = record.info.rsg_length as usize;
                let name = safe_path(&item.path, "entry.bin");
                let file = if let Some(range) =
                    item.direct_range(header, len).map_err(|e| e.to_string())?
                {
                    #[cfg(target_arch = "wasm32")]
                    if crate::resources::is_manifest_path(&item.path) {
                        crate::web::file::ManifestCache::prepare(
                            &archive.source,
                            record,
                            directory,
                        )
                        .await;
                    }
                    let offset = u64::from(record.info.rsg_offset) + range.start as u64;
                    let data = read_file(&archive.source, offset, range.len()).await?;
                    ToolFile::new(name, data).into()
                } else {
                    let slot = match item.part() {
                        RsgPart::General => general,
                        RsgPart::Texture => texture,
                    };
                    let data = match slot {
                        Some(data) => data,
                        None => slot.insert(Arc::new(
                            decode_section(&archive.source, record, header.section(item.part()))
                                .await?,
                        )),
                    };
                    let range = item.data_range(data.len()).map_err(|e| e.to_string())?;
                    EntryFile::view(name, SectionEntry(data.clone(), range))
                };
                Ok(SelectedFile {
                    file,
                    texture: item
                        .texture
                        .as_ref()
                        .and_then(|extra| archive.texture_for_entry(record, extra)),
                    is_part1: item.texture.is_some(),
                })
            }
        }
    }
}

pub(crate) async fn read_directory(
    archive: &ArchiveDocument,
    index: usize,
) -> Result<RsgDirectory, String> {
    let record = archive.packets.get(index).ok_or("RSG 包索引已失效")?;
    let header = record.header.as_ref().ok_or_else(|| {
        record
            .error
            .clone()
            .unwrap_or_else(|| "RSG 包头不可用".into())
    })?;
    let packet = record
        .info
        .packet_range(archive.byte_len)
        .map_err(|e| e.to_string())?;
    let range = header
        .directory_range(record.info.rsg_length as usize)
        .map_err(|e| e.to_string())?;
    let offset = packet.start + range.start as u64;
    let bytes = read_file(&archive.source, offset, range.len()).await?;
    RsgDirectory::parse(header, &bytes).map_err(|e| e.to_string())
}

async fn read_file(source: &ArchiveSource, offset: u64, len: usize) -> Result<Vec<u8>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let source = source.clone();
        super::background(move || source.read_range(offset, len)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        crate::web::file::check_read_size(len)?;
        source.read_range_async(offset, len).await
    }
}

async fn decode_section(
    source: &ArchiveSource,
    record: &PacketRecord,
    section: RsgSection,
) -> Result<Vec<u8>, String> {
    let range = section
        .stored_range(record.info.rsg_length as usize)
        .map_err(|e| e.to_string())?;
    let offset = u64::from(record.info.rsg_offset) + range.start as u64;
    #[cfg(not(target_arch = "wasm32"))]
    {
        let source = source.clone();
        super::background(move || {
            let bytes = source.read_range(offset, range.len())?;
            section
                .decode(&bytes)
                .map(|bytes| bytes.into_owned())
                .map_err(|e| e.to_string())
        })
        .await
    }
    #[cfg(target_arch = "wasm32")]
    {
        use crate::web::file::{check_read_size, read_slice};
        use js_sys::{Array, Uint8Array};
        use wasm_bindgen::JsCast;
        check_read_size(section.size as usize)?;
        check_read_size(range.len())?;
        let bytes = match source {
            ArchiveSource::WebFile { file, .. } => read_slice(file, offset, range.len()).await?,
            ArchiveSource::Memory(_) => {
                Uint8Array::from(source.read_range(offset, range.len())?.as_slice())
            }
        };
        let args = Array::new();
        args.push(&serde_wasm_bindgen::to_value(&section).map_err(|error| error.to_string())?);
        args.push(&bytes);
        let promise = super::MANIFEST_WORKER.with(|slot| {
            super::Connection::get_or_open(&mut slot.borrow_mut(), super::preview_worker)?
                .request("decode_section", args.into())
        })?;
        let decoded = super::web_worker_response(promise)
            .await?
            .dyn_into::<Uint8Array>()
            .map_err(|_| "RSG 分区响应无效")?;
        if decoded.length() != section.size {
            return Err("RSG 解压后的分区长度不匹配".into());
        }
        Ok(decoded.to_vec())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::edit_fixture;
    use std::io::Cursor;

    fn mixed_packet(flags: u32) -> ArchiveDocument {
        let mut doc = edit_fixture::archive().as_ref().clone();
        let files = vec![
            edit_fixture::file("DATA/ONE", vec![1; 128]),
            edit_fixture::file("DATA/TWO", vec![2; 48]),
            UnpackedFile {
                path: "ATLAS.PTX".into(),
                data: vec![5; 64],
                is_part1: true,
                part1_info: Some(rsb_archive::Part1Extra {
                    id: 0,
                    width: 4,
                    height: 4,
                }),
            },
        ];
        let mut output = Cursor::new(Vec::new());
        rsb_archive::pack_rsg(&mut output, &files, 4, flags).unwrap();
        let mut raw = output.into_inner();
        let header = rsb_archive::RsgHeader::read_from(&mut raw.as_slice()).unwrap();
        // Intentionally break the texture stream. Reading either ordinary file
        // must still work and the failing partition must not poison the cache.
        raw[header.part1_offset as usize] = 0;
        let record = &mut Arc::make_mut(&mut doc.packets)[0];
        record.info.rsg_offset = 0;
        record.info.rsg_length = raw.len() as u32;
        record.header = Some(header);
        doc.byte_len = raw.len() as u64;
        doc.source = ArchiveSource::Memory(Arc::new(raw));
        doc
    }

    #[test]
    fn reads_only_the_chosen_partition_and_reuses_its_decoded_buffer() {
        pollster::block_on(async {
            for flags in [1, 3] {
                let doc = mixed_packet(flags);
                assert!(doc.load_packet(0).is_err());
                let mut reader = PacketReader::open(&doc, 0, None).await.unwrap();
                let one = reader.read(&doc, "data\\one").await.unwrap();
                let cached = match &reader.files {
                    Files::Original {
                        general, texture, ..
                    } => {
                        assert!(texture.is_none());
                        general.clone()
                    }
                    _ => unreachable!(),
                };
                assert_eq!(cached.is_some(), flags == 3);
                assert!(reader.read(&doc, "ATLAS.PTX").await.is_err());
                let two = reader.read(&doc, "data/two").await.unwrap();
                if let Some(old) = cached {
                    let Files::Original {
                        general: Some(next),
                        texture: None,
                        ..
                    } = &reader.files
                    else {
                        panic!("missing cached partition")
                    };
                    assert!(Arc::ptr_eq(&old, next));
                }
                drop(reader);
                assert_eq!(one.file.bytes(), [1; 128]);
                assert_eq!(two.file.bytes(), [2; 48]);
            }
        });
    }
}

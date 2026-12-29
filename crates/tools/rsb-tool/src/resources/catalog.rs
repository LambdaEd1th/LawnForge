//! Shared resource catalog computation and wire format for the Web scanner.

use crate::{
    resources::browser::{DirectoryIndex, ResourcePath},
    resources::{
        self, FileSizeMap, ManifestData, MappedResource, ResourceCatalog, ResourceLocation,
    },
};
use postcard::{Error, ser_flavors::Flavor};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::BTreeSet, io::Cursor, mem, vec::IntoIter};

pub const BATCH_ROWS: usize = 2048;
pub const MAX_WIRE_BYTES: usize = 128 * 1024 * 1024;
// This version belongs to the browser transport, not the RSB file format.
const WIRE_HEADER: &[u8; 5] = b"RSBC\x01";

#[derive(Serialize, Deserialize)]
pub struct CatalogInputs {
    pub files: Vec<ResourceLocation>,
    pub sizes: FileSizeMap,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogData {
    pub catalog: ResourceCatalog,
    pub tree: DirectoryIndex,
    pub sources: Vec<String>,
    pub warnings: Vec<String>,
}

impl CatalogData {
    pub fn build(manifest: ManifestData, inputs: CatalogInputs) -> Self {
        let catalog = resources::build_catalog_with_sizes(&manifest, &inputs.files, &inputs.sizes);
        let tree = DirectoryIndex::build(&catalog);
        Self {
            catalog,
            tree,
            sources: manifest.sources,
            warnings: manifest.warnings,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct CatalogHeader {
    /// Statistics, directory information, and order. Rows and paths follow
    /// in separate messages so decoding never becomes a giant UI task.
    pub data: CatalogData,
    pub row_count: usize,
}

#[derive(Serialize, Deserialize)]
pub struct CatalogBatch {
    pub rows: Vec<MappedResource>,
    pub paths: Vec<ResourcePath>,
}

/// The expensive scan and its push-by-request output live off the UI thread.
#[derive(Default)]
pub struct CatalogJob {
    manifest: ManifestData,
    imported: ManifestData,
    rows: IntoIter<MappedResource>,
    paths: IntoIter<ResourcePath>,
}

impl CatalogJob {
    pub fn embedded(&mut self, metadata: &[u8]) {
        match resources::read_embedded_manifest(metadata) {
            Ok(data) => self.manifest = data,
            Err(error) => self.warning(format!("内嵌资源描述读取失败：{error}")),
        }
    }

    pub fn manifest(&mut self, name: &str, bytes: &[u8]) {
        match resources::parse_manifest(name, bytes) {
            Ok(data) => self.manifest.merge(data),
            Err(error) => self.warning(format!("{name}：{error}")),
        }
    }

    pub fn external_manifest(&mut self, name: &str, bytes: &[u8]) -> Result<usize, String> {
        let data = resources::parse_external_manifest(name, bytes)?;
        let count = data.resources.len();
        self.imported.merge(data);
        Ok(count)
    }

    pub fn packet(&mut self, index: usize, raw: &[u8], selected: &BTreeSet<String>) {
        match rsb_archive::unpack_rsg(&mut Cursor::new(raw)) {
            Ok(files) => {
                for file in files {
                    if resources::matches_manifest(&file.path, selected) {
                        self.manifest(&file.path, &file.data);
                    }
                }
            }
            Err(error) => self.warning(format!("RSG #{index}：RSG 解压失败：{error}")),
        }
    }

    pub fn warning(&mut self, message: String) {
        self.manifest.warnings.push(message);
    }

    pub fn finish(&mut self, inputs: CatalogInputs) -> CatalogHeader {
        let mut manifest = mem::take(&mut self.manifest);
        if !self.imported.sources.is_empty() {
            manifest.merge(mem::take(&mut self.imported));
        }
        let mut data = CatalogData::build(manifest, inputs);
        self.rows = mem::take(&mut data.catalog.rows).into_iter();
        self.paths = mem::take(&mut data.tree.paths).into_iter();
        CatalogHeader {
            row_count: self.rows.len(),
            data,
        }
    }

    pub fn next_batch(&mut self) -> CatalogBatch {
        CatalogBatch {
            rows: self.rows.by_ref().take(BATCH_ROWS).collect(),
            paths: self.paths.by_ref().take(BATCH_ROWS).collect(),
        }
    }
}

struct WireBuffer {
    bytes: Vec<u8>,
    limit: usize,
}

impl Flavor for WireBuffer {
    type Output = Vec<u8>;

    fn try_push(&mut self, byte: u8) -> postcard::Result<()> {
        self.try_extend(&[byte])
    }

    fn try_extend(&mut self, chunk: &[u8]) -> postcard::Result<()> {
        let len = self.bytes.len();
        let needed = len
            .checked_add(chunk.len())
            .filter(|&size| size <= self.limit)
            .ok_or(Error::SerializeBufferFull)?;
        let capacity = self.bytes.capacity();
        if needed > capacity {
            // Grow amortized while writing, without requesting a buffer over
            // the wire limit or doing a separate serialization size pass.
            let next = capacity
                .saturating_mul(2)
                .max(256)
                .max(needed)
                .min(self.limit);
            self.bytes
                .try_reserve_exact(next - len)
                .map_err(|_| Error::SerializeBufferFull)?;
        }
        self.bytes.extend_from_slice(chunk);
        Ok(())
    }

    fn finalize(self) -> postcard::Result<Self::Output> {
        Ok(self.bytes)
    }
}

fn encode_with_limit<T: Serialize>(value: &T, limit: usize) -> postcard::Result<Vec<u8>> {
    let mut buffer = WireBuffer {
        bytes: Vec::new(),
        limit,
    };
    buffer.try_extend(WIRE_HEADER)?;
    postcard::serialize_with_flavor(value, buffer)
}

pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    encode_with_limit(value, MAX_WIRE_BYTES).map_err(|error| match error {
        Error::SerializeBufferFull => "资源目录消息超过 128 MiB 或内存不足".into(),
        _ => format!("资源目录编码失败：{error}"),
    })
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    decode_with_limit(bytes, MAX_WIRE_BYTES)
}

fn decode_with_limit<T: DeserializeOwned>(bytes: &[u8], limit: usize) -> Result<T, String> {
    if bytes.len() > limit {
        return Err("资源目录消息超过 128 MiB".into());
    }
    let payload = bytes
        .strip_prefix(WIRE_HEADER)
        .ok_or("资源目录消息格式不匹配")?;
    let (value, tail) =
        postcard::take_from_bytes(payload).map_err(|error| format!("资源目录解码失败：{error}"))?;
    if !tail.is_empty() {
        return Err("资源目录消息含有多余数据".into());
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_size_limit_counts_the_header_and_rejects_oversize_frames() {
        let value = "catalog row";
        let limit = WIRE_HEADER.len() + 1 + value.len();
        let bytes = encode_with_limit(&value, limit).unwrap();
        assert_eq!(bytes.len(), limit);
        assert_eq!(decode_with_limit::<String>(&bytes, limit).unwrap(), value);
        assert_eq!(
            encode_with_limit(&value, limit - 1),
            Err(Error::SerializeBufferFull)
        );
        assert!(decode_with_limit::<String>(&bytes, limit - 1).is_err());
    }

    #[test]
    fn wire_decode_rejects_other_versions_truncation_and_trailing_bytes() {
        let mut frame = encode(&300_u16).unwrap();
        let mut stale = frame.clone();
        stale[WIRE_HEADER.len() - 1] ^= 1;
        assert!(decode::<u16>(&stale).is_err());
        assert!(decode::<u16>(&frame[..frame.len() - 1]).is_err());
        frame.push(0);
        assert!(decode::<u16>(&frame).is_err());
    }

    #[test]
    fn external_manifests_add_mappings_without_overwriting_embedded_definitions() {
        let embedded = br#"{"groups":[{"type":"simple","id":"Data","resources":[{"type":"File","id":"CONFIG","path":"data/settings.txt"}]}]}"#;
        let external = br#"{"groups":[{"type":"simple","id":"Data","resources":[{"type":"File","id":"CONFIG","path":"data/gameplay.txt"}]}]}"#;
        let mut job = CatalogJob::default();
        assert_eq!(job.external_manifest("extra.json", external).unwrap(), 1);
        assert!(job.external_manifest("invalid.json", b"{}").is_err());
        // Imports may be prepared before the main scan; built-in sources
        // still lead the merged catalog and conflicts retain both variants.
        job.manifest("RESOURCES.JSON", embedded);
        let header = job.finish(CatalogInputs {
            files: ["data/settings.txt", "data/gameplay.txt"]
                .into_iter()
                .map(|path| ResourceLocation {
                    packet_index: 0,
                    packet_name: "Data".into(),
                    path: path.into(),
                })
                .collect(),
            sizes: FileSizeMap::new(),
        });
        assert_eq!(header.row_count, 2);
        assert_eq!(
            header.data.sources,
            ["RESOURCES.JSON", "外部清单 · extra.json"]
        );
        assert_eq!(header.data.warnings.len(), 1);
        let rows = job.next_batch().rows;
        assert!(
            rows.iter()
                .all(|row| row.state == resources::MappingState::File)
        );
        for (path, source) in [
            ("data/settings.txt", "RESOURCES.JSON"),
            ("data/gameplay.txt", "外部清单 · extra.json"),
        ] {
            let row = rows.iter().find(|row| row.entry.path == path).unwrap();
            assert_eq!(row.entry.source, source);
            assert_eq!(row.locations[0].path, path);
        }
    }

    #[test]
    fn batch_round_trip_preserves_directory_order_and_mapping() {
        let manifest = br#"{"groups":[{"type":"simple","id":"Plants","resources":[{"type":"Image","id":"ATLAS","path":"atlases/plant","atlas":true},{"type":"Image","id":"LEAF","path":"images/leaf","parent":"ATLAS","ax":1,"ay":2,"aw":3,"ah":4}]}]}"#;
        let inputs = || CatalogInputs {
            files: (0..BATCH_ROWS + 1)
                .map(|i| ResourceLocation {
                    packet_index: 0,
                    packet_name: "Plants".into(),
                    path: format!("files/{i}.txt"),
                })
                .chain([ResourceLocation {
                    packet_index: 0,
                    packet_name: "Plants".into(),
                    path: "atlases/plant.ptx".into(),
                }])
                .collect(),
            sizes: FileSizeMap::from([((0, "ATLASES/PLANT.PTX".into()), 64)]),
        };
        let expected = CatalogData::build(
            resources::parse_manifest("resources.json", manifest).unwrap(),
            inputs(),
        );
        let mut job = CatalogJob::default();
        job.manifest("resources.json", manifest);
        let inputs: CatalogInputs = decode(&encode(&inputs()).unwrap()).unwrap();
        let mut header: CatalogHeader = decode(&encode(&job.finish(inputs)).unwrap()).unwrap();
        assert!(header.data.catalog.rows.is_empty());
        assert!(header.data.tree.paths.is_empty());
        assert_eq!(header.row_count, expected.catalog.rows.len());
        for count in [BATCH_ROWS, header.row_count - BATCH_ROWS] {
            let mut batch: CatalogBatch = decode(&encode(&job.next_batch()).unwrap()).unwrap();
            assert_eq!(batch.rows.len(), count);
            assert_eq!(batch.paths.len(), count);
            header.data.catalog.rows.append(&mut batch.rows);
            header.data.tree.paths.append(&mut batch.paths);
        }
        assert!(job.next_batch().rows.is_empty());
        assert_eq!(header.data, expected);
    }
}

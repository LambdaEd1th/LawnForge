//! Shared resource catalog computation and wire format for the Web scanner.

use crate::{
    resource_browser::{DirectoryIndex, ResourcePath},
    resources::{
        self, FileSizeMap, ManifestData, MappedResource, ResourceCatalog, ResourceLocation,
    },
};
use bincode::Options;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::BTreeSet, io::Cursor, mem, vec::IntoIter};

pub const BATCH_ROWS: usize = 2048;
const MAX_WIRE_BYTES: u64 = 128 * 1024 * 1024;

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
        let mut data = CatalogData::build(mem::take(&mut self.manifest), inputs);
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

pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    bincode::options()
        .with_limit(MAX_WIRE_BYTES)
        .serialize(value)
        .map_err(|error| format!("资源目录编码失败：{error}"))
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    if bytes.len() as u64 > MAX_WIRE_BYTES {
        return Err("资源目录消息超过 128 MiB".into());
    }
    bincode::options()
        .with_limit(MAX_WIRE_BYTES)
        .deserialize(bytes)
        .map_err(|error| format!("资源目录解码失败：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut header: CatalogHeader = decode(&encode(&job.finish(inputs())).unwrap()).unwrap();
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

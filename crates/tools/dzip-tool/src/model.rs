use std::sync::Arc;

use dzip::{Compression, RangeSettings};
use serde::{Deserialize, Serialize};

pub use lawnforge_archive::NamedBytes;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SegmentRecipe {
    pub length: usize,
    pub raw_flags: u16,
    pub volume: u16,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct EntrySummary {
    pub id: usize,
    pub path: String,
    pub size: u64,
    pub packed_size: Option<u64>,
    pub compression: Compression,
    pub volume: u16,
    pub chunks: usize,
    pub segments: Vec<SegmentRecipe>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ArchiveSummary {
    pub session_id: u64,
    pub name: String,
    pub entries: Vec<EntrySummary>,
    pub source_size: u64,
    pub source_complete: bool,
    pub unpacked_size: u64,
    pub chunk_count: usize,
    pub volume_count: usize,
    pub loaded_volume_count: usize,
    pub range_settings: RangeSettings,
    pub use_common_buffer: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DraftEntry {
    pub id: u64,
    pub source_id: Option<usize>,
    pub path: String,
    #[serde(with = "replacement_bytes")]
    pub bytes: Option<Arc<[u8]>>,
    pub size: u64,
    pub packed_size: Option<u64>,
    pub compression: Compression,
    pub volume: u16,
    pub segments: Option<Vec<SegmentRecipe>>,
}

impl DraftEntry {
    pub fn from_summary(entry: EntrySummary) -> Self {
        Self {
            id: entry.id as u64 + 1,
            source_id: Some(entry.id),
            path: entry.path,
            bytes: None,
            size: entry.size,
            packed_size: entry.packed_size,
            compression: entry.compression,
            volume: entry.volume,
            segments: Some(entry.segments),
        }
    }

    pub fn replacement(id: u64, path: String, bytes: Vec<u8>, compression: Compression) -> Self {
        let size = bytes.len() as u64;
        Self {
            id,
            source_id: None,
            path,
            bytes: Some(Arc::from(bytes)),
            size,
            packed_size: None,
            compression,
            volume: 0,
            segments: None,
        }
    }

    pub fn replace_bytes(&mut self, bytes: Vec<u8>) {
        self.size = bytes.len() as u64;
        self.bytes = Some(Arc::from(bytes));
        self.packed_size = None;
        self.segments = None;
    }

    pub fn replace_compression(&mut self, compression: Compression) {
        if self.compression != compression {
            self.compression = compression;
            self.packed_size = None;
            self.segments = None;
        }
    }

    pub fn replace_volume(&mut self, volume: u16) {
        if self.volume != volume {
            self.volume = volume;
            self.packed_size = None;
            self.segments = None;
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BuildRequest {
    pub source_session: Option<u64>,
    pub archive_name: String,
    pub volume_count: usize,
    pub alignment: u32,
    pub range_settings: RangeSettings,
    pub use_common_buffer: bool,
    pub entries: Vec<DraftEntry>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BuiltArchive {
    pub volumes: Vec<NamedBytes>,
    pub summary: ArchiveSummary,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MaterializeRequest {
    pub source_session: Option<u64>,
    pub entries: Vec<DraftEntry>,
}

// Draft snapshots share replacements. Send them as binary blobs, not arrays
// of individually encoded integers.
mod replacement_bytes {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use serde_bytes::{ByteBuf, Bytes};
    use std::sync::Arc;

    pub fn serialize<S: Serializer>(
        value: &Option<Arc<[u8]>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        value.as_deref().map(Bytes::new).serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Arc<[u8]>>, D::Error> {
        Ok(Option::<ByteBuf>::deserialize(deserializer)?.map(|b| b.into_vec().into()))
    }
}

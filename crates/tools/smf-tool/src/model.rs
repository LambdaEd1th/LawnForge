use std::sync::Arc;

use crate::codec::{DocumentMetadata, HeaderVariant, PreparedDocument, SourceKind};

#[derive(Clone)]
pub struct SmfDocument {
    pub name: String,
    pub source_kind: SourceKind,
    pub payload_kind: String,
    pub payload_name: String,
    pub smf_name: String,
    pub tag_name: String,
    pub payload: Arc<[u8]>,
    pub encoded: Arc<[u8]>,
    pub metadata: DocumentMetadata,
}

impl From<PreparedDocument> for SmfDocument {
    fn from(value: PreparedDocument) -> Self {
        Self {
            name: value.name,
            source_kind: value.source_kind,
            payload_kind: value.payload_kind,
            payload_name: value.payload_name,
            smf_name: value.smf_name,
            tag_name: value.tag_name,
            payload: Arc::from(value.payload),
            encoded: Arc::from(value.encoded),
            metadata: value.metadata,
        }
    }
}

#[derive(Clone)]
pub struct SmfTab {
    pub id: u64,
    pub document: Arc<SmfDocument>,
    pub variant: HeaderVariant,
    pub compression_level: u32,
    pub built_variant: HeaderVariant,
    pub built_level: u32,
}

impl PartialEq for SmfTab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && Arc::ptr_eq(&self.document, &other.document)
            && self.variant == other.variant
            && self.compression_level == other.compression_level
            && self.built_variant == other.built_variant
            && self.built_level == other.built_level
    }
}

impl SmfTab {
    pub fn new(id: u64, prepared: PreparedDocument) -> Self {
        let variant = prepared.metadata.variant;
        let compression_level = prepared.compression_level;
        Self {
            id,
            document: Arc::new(prepared.into()),
            variant,
            compression_level,
            built_variant: variant,
            built_level: compression_level,
        }
    }

    pub fn dirty(&self) -> bool {
        self.variant != self.built_variant || self.compression_level != self.built_level
    }
}

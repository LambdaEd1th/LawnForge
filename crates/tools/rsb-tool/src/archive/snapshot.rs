//! Immutable read state handed to background jobs. Texture descriptors share
//! storage until an editing operation needs a mutable copy.
use super::{
    domain::ArchiveDocument,
    editing::{self, PacketEdits, RemovedPackets},
};
use crate::resources::actions::ResourceReader;
use std::sync::Arc;

#[derive(Clone)]
pub struct ArchiveSnapshot {
    pub document: Arc<ArchiveDocument>,
    pub edits: PacketEdits,
    pub removed: RemovedPackets,
    pub ptx: Arc<Vec<rsb_archive::RsbPtxInfo>>,
}

impl ArchiveSnapshot {
    pub fn new(document: ArchiveDocument) -> Self {
        Self {
            ptx: document.ptx_infos.clone(),
            document: Arc::new(document),
            edits: PacketEdits::new(),
            removed: RemovedPackets::new(),
        }
    }

    pub fn dirty(&self) -> bool {
        !self.edits.is_empty()
            || !self.document.original_names.is_empty()
            || !self.removed.is_empty()
            || self.document.metadata_override.is_some()
            || self.ptx != self.document.ptx_infos
    }

    pub fn archive_edit(&self) -> super::save::SaveEdit {
        editing::archive_edit(&self.document, &self.edits, &self.removed, &self.ptx)
    }

    pub fn presentation_archive(&self) -> Arc<ArchiveDocument> {
        if Arc::ptr_eq(&self.ptx, &self.document.ptx_infos) {
            return self.document.clone();
        }
        let mut document = self.document.as_ref().clone();
        document.ptx_infos = self.ptx.clone();
        Arc::new(document)
    }

    pub fn same_files(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.document, &other.document)
            && self.edits == other.edits
            && self.removed == other.removed
    }

    pub fn reader(&self) -> ResourceReader {
        ResourceReader::new(
            self.presentation_archive(),
            self.edits.clone(),
            self.removed.clone(),
        )
    }
}

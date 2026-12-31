//! Document edits and companion policy. The format crate owns the binary
//! transaction. Only this tool knows which other banks are in the same group.
use std::sync::Arc;
use wwise_bnk::{
    AudioSourceType, BankChunk, BnkError, EmbeddedMediaLocation, HierarchyObject,
    HierarchyObjectLocation, SoundBank,
    media::{BankLinks, MediaCatalog, WemReplacement},
};

use crate::model::BankDocument;

#[derive(Debug)]
pub enum EditError {
    MissingChunk,
    MissingObject,
    DraftConflict,
    Prefetch,
    CodecMismatch,
    Ambiguous,
    Format(BnkError),
}

impl From<BnkError> for EditError {
    fn from(error: BnkError) -> Self {
        match error {
            BnkError::WemCodecMismatch { .. } => Self::CodecMismatch,
            BnkError::AmbiguousMedia { .. } => Self::Ambiguous,
            _ => Self::Format(error),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplacementReview {
    pub other_banks: bool,
    pub uncertain: bool,
}

fn review_companions<K: Copy + Eq>(
    edit: &WemReplacement<'_>,
    selected: EmbeddedMediaLocation,
    catalog: &MediaCatalog<K>,
    current: K,
) -> Result<ReplacementReview, EditError> {
    let mut review = ReplacementReview {
        other_banks: false,
        uncertain: edit.needs_review(),
    };
    for change in edit.changes() {
        let selected_entry = change.location == selected;
        let candidates = catalog.media(change.before.id);
        if selected_entry
            && candidates.iter().any(|(origin, item)| {
                *origin != current
                    && (item.entry.size == change.before.size
                        || item.entry.size == change.after.size)
            })
        {
            review.uncertain = true;
        }
        for &(origin, source) in catalog.references(change.before.id) {
            if origin == current || source.source_type == AudioSourceType::Streamed {
                continue;
            }
            if !selected_entry
                && (source.resource_offset.is_none() || change.before.offset == change.after.offset)
            {
                continue;
            }
            if !source.matches_entry(change.before) {
                review.uncertain |= source.matches_entry(change.after);
                continue;
            }
            // An equally plausible copy may belong to the referencing bank.
            // Do not let a different language's plug-in veto this occurrence.
            if candidates.iter().any(|(key, item)| {
                (*key != current || item.location != change.location)
                    && source.matches_entry(item.entry)
            }) {
                review.uncertain = true;
                continue;
            }
            if selected_entry {
                if source.source_type == AudioSourceType::Prefetched {
                    return Err(EditError::Prefetch);
                }
                match source.matches_codec(edit.codec()) {
                    Some(false) => return Err(EditError::CodecMismatch),
                    None => review.uncertain = true,
                    Some(true) => {}
                }
            }
            review.other_banks = true;
        }
    }
    Ok(review)
}

impl BankDocument {
    /// Keep readers of the previous snapshot valid. Most edits have exclusive
    /// access, so even very large DATA blocks can stay in their original buffer.
    /// Each closure must restore its own local changes before returning an error.
    fn edit<R>(
        &mut self,
        change: impl FnOnce(&mut SoundBank) -> Result<R, EditError>,
    ) -> Result<R, EditError> {
        if let Some(bank) = Arc::get_mut(&mut self.bank) {
            return change(bank);
        }
        let mut next = (*self.bank).clone();
        let result = change(&mut next)?;
        self.bank = Arc::new(next);
        Ok(result)
    }

    pub fn set_header(&mut self, id: u32, language: u32) -> Result<(), EditError> {
        // Both editable fields accept any u32 and do not affect link geometry.
        self.bank.validate()?;
        let bank = Arc::make_mut(&mut self.bank);
        bank.header.id = id;
        bank.header.language = language;
        Ok(())
    }

    pub fn set_hierarchy_object(
        &mut self,
        chunk: usize,
        index: usize,
        object: HierarchyObject,
    ) -> Result<(), EditError> {
        self.edit(|bank| {
            let Some(BankChunk::Hierarchy(objects)) = bank.chunks.get_mut(chunk) else {
                return Err(EditError::MissingChunk);
            };
            let slot = objects.get_mut(index).ok_or(EditError::MissingObject)?;
            let original = std::mem::replace(slot, object);
            if let Err(error) = bank.validate() {
                let BankChunk::Hierarchy(objects) = &mut bank.chunks[chunk] else {
                    unreachable!()
                };
                objects[index] = original;
                return Err(error.into());
            }
            Ok(())
        })?;
        self.links = Arc::new(BankLinks::new(&self.bank));
        Ok(())
    }

    pub fn replace_wem<K: Copy + Eq>(
        &mut self,
        location: EmbeddedMediaLocation,
        bytes: Vec<u8>,
        catalog: &MediaCatalog<K>,
        current: K,
        has_draft: impl Fn(HierarchyObjectLocation) -> bool,
    ) -> Result<ReplacementReview, EditError> {
        // The format transaction only rewrites fixed-width source fields and
        // a checked media pair. Reject pre-existing structural errors first.
        self.bank.validate()?;
        let review = self.edit(|bank| {
            let edit = bank.prepare_wem_replacement(location, bytes, 16)?;
            if edit.affected_objects().any(has_draft) {
                return Err(EditError::DraftConflict);
            }
            let review = review_companions(&edit, location, catalog, current)?;
            edit.commit();
            Ok(review)
        })?;
        self.links = Arc::new(BankLinks::new(&self.bank));
        Ok(review)
    }
}

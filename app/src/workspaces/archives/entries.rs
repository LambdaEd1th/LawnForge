//! Open one PAK or DZip entry from the current draft, without writing a file.
use dzip_tool::processing;
use lawnforge_archive::export::MAX_EXPORT_BYTES;
use lawnforge_handoff::{EntryAction, ToolFile, ToolKind};
use pak_archive::PakEntryKind;
use std::borrow::Cow;

use super::{
    model::{Data, Document, Target, leaf},
    workspace::{Tab, Workspace},
};
use crate::{
    file_io::Tone,
    i18n::{Message, message},
    workspaces::archive_browser::entry,
};

impl Document {
    /// Catalog order follows storage, unlike the sorted/filtered visible rows.
    /// DZip IDs survive removal of earlier entries and are not vector indices.
    fn entry_index(&self, target: &Target) -> Option<usize> {
        let Target::Entry(id) = target else {
            return None;
        };
        let index = match &self.data {
            Data::Pak(_) => usize::try_from(*id).ok()?,
            Data::Dzip(_) => self
                .catalog
                .entries
                .iter()
                .position(|row| row.target == *target)?,
        };
        let row = self.catalog.entries.get(index)?;
        (row.target == *target && row.kind == PakEntryKind::File).then_some(index)
    }

    async fn read_entry(&self, index: usize) -> Result<Cow<'_, [u8]>, Message> {
        let missing = || message!("archive.missing-entry");
        let row = self.catalog.entries.get(index).ok_or_else(missing)?;
        if row.size > MAX_EXPORT_BYTES as u64 {
            return Err(message!("archive.entry-limit"));
        }
        match &self.data {
            Data::Pak(archive) => Ok(Cow::Borrowed(
                archive.entry_at(index).ok_or_else(missing)?.data(),
            )),
            Data::Dzip(draft) => {
                let item = draft.entries.get(index).ok_or_else(missing)?;
                if let Some(bytes) = &item.bytes {
                    return Ok(Cow::Borrowed(bytes));
                }
                processing::materialize_entries(draft.materialize(&[index]))
                    .await
                    .map_err(|error| {
                        if draft.complete {
                            Message::Detail(error)
                        } else {
                            message!("archive.partial")
                        }
                    })?
                    .pop()
                    .map(|file| Cow::Owned(file.bytes))
                    .ok_or_else(missing)
            }
        }
    }

    async fn pam_files(&self, path: &str, mut file: ToolFile) -> Result<Vec<ToolFile>, String> {
        file.ensure_pam_extension();
        let entries = &self.catalog.entries;
        let images = pam_editor_formats::companion_indices(
            path,
            &file.bytes,
            entries
                .iter()
                .enumerate()
                .filter(|(_, row)| row.kind == PakEntryKind::File)
                .map(|(i, row)| (i, row.path.as_str())),
        )
        .map_err(|error| error.to_string())?;
        let mut remaining = MAX_EXPORT_BYTES.saturating_sub(file.bytes.len());
        let mut files = vec![file];
        for (index, name) in images {
            // A missing optional image must not block opening the animation.
            if entries[index].size <= remaining as u64
                && let Ok(bytes) = self.read_entry(index).await
                && bytes.len() <= remaining
            {
                remaining -= bytes.len();
                files.push(ToolFile::new(name, bytes.into_owned()));
            }
        }
        Ok(files)
    }
}

impl Workspace {
    pub(super) fn open_target(self, tab: Tab, target: Target) {
        self.open_as(tab, target, entry::Open::Auto);
    }

    pub(super) fn open_as(self, tab: Tab, target: Target, mode: entry::Open) {
        if self.io.busy.get_untracked()
            || self.dialog.get_untracked().is_some()
            || self.viewer.is_open()
        {
            return;
        }
        if let Target::Directory(path) = target {
            tab.navigate(self.kind, path);
            return;
        }
        let doc = tab.doc.get_untracked();
        let Some(index) = doc.entry_index(&target) else {
            self.io
                .notice(nsh_core::t!("archive.no-preview"), Tone::Normal);
            return;
        };
        let path = doc.catalog.entries[index].path.clone();
        let action = mode.apply(EntryAction::from_path(&path));
        if action == EntryAction::Archive {
            self.io.notice(nsh_core::t!("archive.nested"), Tone::Normal);
            return;
        }
        let name = leaf(&path).to_owned();
        if !self.begin("Open in tool", nsh_core::t!("rsb.reading-resource")) {
            return;
        }
        self.io.task(async move {
            let result = async {
                let bytes = doc.read_entry(index).await.map_err(Message::resolve)?;
                let action = entry::resolve(action, &path, &bytes);
                if self.active.get_untracked() != Some(tab) {
                    return Ok(None);
                }
                match action {
                    EntryAction::Archive => Ok(Some(nsh_core::t!("archive.nested"))),
                    EntryAction::Image
                    | EntryAction::Text
                    | EntryAction::Hex
                    | EntryAction::Audio(_)
                    | EntryAction::Unknown => {
                        self.viewer
                            .open(action, ToolFile::new(name, bytes.into_owned()));
                        Ok(None)
                    }
                    EntryAction::Tool(kind) => {
                        let file = ToolFile::new(name, bytes.into_owned());
                        let files = if kind == ToolKind::Pam {
                            doc.pam_files(&path, file).await?
                        } else {
                            vec![file]
                        };
                        if self.active.get_untracked() != Some(tab) {
                            return Ok(None);
                        }
                        self.handoff.enqueue(kind, files);
                        Ok(Some(nsh_core::t!("archive.sent", tool = kind.label())))
                    }
                }
            }
            .await;
            self.finish("Open in tool", result, Tone::Normal);
        });
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::super::{io::open_dzip, model::Selection};
    use super::*;
    use crate::{
        platform::files::Input,
        test_support::fixtures::archives::{dz, tv},
    };
    use lawnforge_archive::NamedBytes;
    use pollster::block_on;

    #[test]
    fn dzip_handoff_follows_edits_and_stable_ids_after_a_deletion() {
        let mut doc = Document::blank_dzip();
        let files = ["first.txt", "second.txt", "third.txt"]
            .into_iter()
            .map(|name| NamedBytes {
                name: name.to_owned(),
                bytes: name.as_bytes().to_vec(),
            })
            .collect();
        doc.add("", files).unwrap();
        let before = doc.clone();
        let removed = doc.catalog.entries[0].target.clone();
        let target = doc.catalog.entries[1].target.clone();
        doc.delete(&Selection::one(removed.clone())).unwrap();
        let Target::Entry(id) = target else {
            panic!("file entry expected")
        };
        let renamed = doc.rename(&target, "new.txt").unwrap();
        doc.replace(id, b"edited".to_vec()).unwrap();
        assert_eq!(doc.entry_index(&removed), None);
        assert_eq!(doc.entry_index(&renamed), Some(0));
        assert_eq!(doc.catalog.entries[0].path, "new.txt");
        assert_eq!(block_on(doc.read_entry(0)).unwrap().as_ref(), b"edited");
        assert_eq!(before.entry_index(&target), Some(1));
        assert_eq!(
            block_on(before.read_entry(1)).unwrap().as_ref(),
            b"second.txt"
        );
    }

    #[test]
    fn missing_dzip_volume_only_blocks_its_own_entries() {
        let names = ["test.dz", "test.001"];
        let parts = dz(&names);
        let partial = block_on(open_dzip(vec![Input::Extracted(ToolFile::new(
            names[0],
            parts[0].clone(),
        ))]))
        .unwrap();
        let inputs = names
            .into_iter()
            .zip(parts)
            .map(|(name, bytes)| Input::Extracted(ToolFile::new(name, bytes)))
            .collect();
        assert_eq!(
            block_on(partial.read_entry(0)).unwrap().as_ref(),
            b"base volume"
        );
        assert!(block_on(partial.read_entry(1)).is_err());
        let complete = block_on(open_dzip(inputs)).unwrap();
        assert_eq!(
            block_on(complete.read_entry(1)).unwrap().as_ref(),
            b"auxiliary volume"
        );
    }

    #[test]
    fn zip_directories_are_not_opened_as_file_payloads() {
        let doc = Document::pak("tv.zip".into(), tv());
        assert_eq!(doc.entry_index(&Target::Directory("empty".into())), None);
        assert_eq!(doc.entry_index(&Target::Entry(0)), None);
        assert_eq!(doc.entry_index(&Target::Entry(1)), Some(1));
        assert_eq!(
            block_on(doc.read_entry(1)).unwrap().as_ref(),
            b"TV metadata"
        );
    }
}

//! Read-only checks of the files and compression markers that will survive
//! an edit. No staging copy of the complete RSB is required.
use super::{
    domain::ArchiveDocument,
    editing::{PacketEdits, RemovedPackets, visible_packet_records},
    snapshot::ArchiveSnapshot,
};
pub use crate::resources::consistency::ManifestDifference;
use crate::{
    processing::PacketReader,
    resources::{self, consistency::pair_key},
};
use rsb_archive::{RsgInfo, RsgProfile};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveIssue {
    AmbiguousProfile(RsgProfile),
    Manifest(ManifestDifference),
    MissingManifest(String),
    Unchecked(String),
}

impl ArchiveSnapshot {
    pub async fn save_issues(&self) -> Vec<SaveIssue> {
        let mut issues = Vec::new();
        let doc = &self.document;
        if doc.header.version == 4 {
            let records = visible_packet_records(doc, &self.edits, &self.removed);
            // Only flag 2 changes the interpretation of the stored bytes.
            if records
                .iter()
                .any(|record| record.header.as_ref().is_some_and(|h| h.flags == 2))
            {
                let (infos, packed): (Vec<_>, Vec<_>) = records
                    .into_iter()
                    .map(|record| {
                        let bytes = self
                            .edits
                            .get(&record.index)
                            .map(|edit| edit.document.raw.as_slice());
                        (record.info, bytes)
                    })
                    .unzip();
                match detect_profile(doc, &infos, &packed).await {
                    Ok(Some(profile)) if profile == doc.rsg_profile => (),
                    Ok(_) => issues.push(SaveIssue::AmbiguousProfile(doc.rsg_profile)),
                    Err(error) => issues.push(SaveIssue::Unchecked(error)),
                }
            }
        }
        issues.extend(manifest_issues(doc, &self.edits, &self.removed).await);
        issues
    }
}

/// Web opens and preflight checks use the same bounded probes as native
/// opening. A pending packet may have grown past its original disk range.
pub(crate) async fn detect_profile(
    document: &ArchiveDocument,
    infos: &[RsgInfo],
    packed: &[Option<&[u8]>],
) -> Result<Option<RsgProfile>, String> {
    let size = if packed.is_empty() {
        document.byte_len
    } else {
        u64::MAX
    };
    let plan = RsgProfile::detection(document.header.version, infos, size);
    let mut result = Ok(plan.fallback);
    for probe in plan.probes {
        let range = probe.range();
        let length = (range.end - range.start) as usize;
        let index = probe.packet_index();
        let bytes = if let Some(Some(raw)) = packed.get(index) {
            let offset = (range.start - u64::from(infos[index].rsg_offset)) as usize;
            raw.get(offset..)
                .and_then(|slice| slice.get(..length))
                .map(<[u8]>::to_vec)
                .ok_or_else(|| "RSG 压缩标记越界".to_string())
        } else {
            #[cfg(target_arch = "wasm32")]
            let read = document.source.read_range_async(range.start, length).await;
            #[cfg(not(target_arch = "wasm32"))]
            let read = document.source.read_range(range.start, length);
            read
        };
        match bytes.and_then(|data| probe.check(&data).map_err(|e| e.to_string())) {
            Ok(true) if result.is_ok() || probe.profile() == RsgProfile::China => {
                return Ok(Some(probe.profile()));
            }
            Ok(_) => (),
            Err(error) => result = Err(error),
        }
    }
    result
}

pub async fn manifest_issues(
    archive: &ArchiveDocument,
    edits: &PacketEdits,
    removed: &RemovedPackets,
) -> Vec<SaveIssue> {
    let mut issues = Vec::new();
    if let Err(error) = check_pairs(archive, edits, removed, &mut issues).await {
        issues.push(SaveIssue::Unchecked(error));
    }
    issues
}

async fn check_pairs(
    archive: &ArchiveDocument,
    edits: &PacketEdits,
    removed: &RemovedPackets,
    issues: &mut Vec<SaveIssue>,
) -> Result<(), String> {
    let mut originals = BTreeMap::<_, [bool; 2]>::new();
    for file in archive.file_index.iter() {
        if let Some((stem, newton)) = pair_key(&file.name_path) {
            originals.entry(stem).or_default()[usize::from(newton)] = true;
        }
    }
    let files = resources::physical_files(archive, edits, removed);
    let mut pairs = BTreeMap::<_, [Option<_>; 2]>::new();
    for file in &files {
        if let Some((stem, newton)) = pair_key(&file.path) {
            pairs.entry(stem).or_default()[usize::from(newton)] = Some(file);
        }
    }
    let mut packets = BTreeMap::<usize, Vec<_>>::new();
    for (stem, pair) in pairs {
        if pair.iter().all(Option::is_some) {
            for file in pair.into_iter().flatten() {
                packets
                    .entry(file.packet_index)
                    .or_default()
                    .push(file.path.as_str());
            }
        } else if originals.get(&stem) == Some(&[true, true]) {
            issues.push(SaveIssue::MissingManifest(format!(
                "{stem}.{}",
                if pair[0].is_none() { "RTON" } else { "NEWTON" }
            )));
        }
    }
    if packets.is_empty() {
        return Ok(());
    }
    #[cfg(target_arch = "wasm32")]
    let mut worker = crate::web::catalog::PreparedScan::new(&[]).await?;
    #[cfg(not(target_arch = "wasm32"))]
    let mut worker = resources::catalog::CatalogJob::default();
    for (packet, paths) in packets {
        let mut reader = PacketReader::open(archive, packet, edits.get(&packet)).await?;
        for path in paths {
            let checked = async {
                let selected = reader.read(archive, path).await?;
                let bytes = selected.file.bytes();
                #[cfg(target_arch = "wasm32")]
                let result = worker.check_manifest(path, bytes).await;
                #[cfg(not(target_arch = "wasm32"))]
                let result = worker.check_manifest(path, bytes);
                result
            }
            .await;
            match checked {
                Ok(differences) => issues.extend(differences.into_iter().map(SaveIssue::Manifest)),
                Err(error) => issues.push(SaveIssue::Unchecked(format!("{path} · {error}"))),
            }
        }
    }
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

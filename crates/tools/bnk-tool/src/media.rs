//! UI-independent media rows and resolution of detached external audio.
use lawnforge_handoff::{EntryAction, ToolKind};
use std::collections::BTreeSet;
use wwise_bnk::{
    AudioSourceType, BankChunk, EmbeddedMediaLocation, SoundBank,
    media::{
        BankLinks, MediaEntry, MediaInfo, SourceReference, WemCodec, WemInfo, matches_external_wem,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MediaKey {
    Embedded {
        index_chunk: usize,
        entry_index: usize,
    },
    Stream(u32),
}

impl From<EmbeddedMediaLocation> for MediaKey {
    fn from(loc: EmbeddedMediaLocation) -> Self {
        Self::Embedded {
            index_chunk: loc.index_chunk,
            entry_index: loc.entry_index,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaSummary {
    pub key: MediaKey,
    pub id: u32,
    pub offset: u32,
    pub size: u32,
    pub location: Option<EmbeddedMediaLocation>,
    pub info: Option<MediaInfo>,
    pub action: EntryAction,
    pub extension: &'static str,
    pub title: String,
    pub type_label: String,
    pub search: String,
    pub prefetch: bool,
}

impl MediaSummary {
    pub fn streamed(&self) -> bool {
        matches!(self.key, MediaKey::Stream(_))
    }

    pub fn needs_external(&self) -> bool {
        self.streamed() || self.prefetch
    }

    pub fn readable(&self) -> bool {
        self.streamed() || self.location.is_some() && self.size != 0
    }

    pub fn replaceable(&self) -> bool {
        !self.prefetch
            && self.location.is_some()
            && matches!(&self.info,Some(MediaInfo::Wem(wem)) if wem.is_complete())
    }

    pub fn embedded<'a>(&self, bank: &'a SoundBank) -> Option<&'a [u8]> {
        let media = bank.media_at(self.location?).ok()?;
        (media.id == self.id && media.data.len() == self.size as usize).then_some(media.data)
    }
}

/// A numeric stream ID can be referenced by multiple tracks in the same bank.
/// Never guess when their known file plug-ins disagree.
pub fn stream_codec_matches(links: &BankLinks, id: u32, codec: WemCodec) -> bool {
    links
        .sources
        .iter()
        .filter(|s| s.media_id == id && s.source_type == AudioSourceType::Streamed)
        .all(|s| s.matches_codec(codec) != Some(false))
}

/// A short prefix and a complete copy can share an ID in separate banks.
/// Prefer complete geometry, then length, then ID for detached or edited banks.
pub fn linked_entries<K: Copy>(
    entries: &[(K, MediaEntry)],
    source: SourceReference,
) -> impl Iterator<Item = (K, MediaEntry)> + '_ {
    let exact = entries.iter().any(|(_, e)| source.matches_entry(e.entry));
    let size = source.resource_size.filter(|&size| {
        size != 0
            && entries
                .iter()
                .any(|(_, e)| e.entry.id == source.media_id && e.entry.size == size)
    });
    entries.iter().copied().filter(move |(_, e)| {
        if exact {
            return source.matches_entry(e.entry);
        }
        source.source_type != AudioSourceType::Streamed
            && e.entry.id == source.media_id
            && size.is_none_or(|n| n == e.entry.size)
    })
}

pub fn codec_name(codec: WemCodec) -> &'static str {
    match codec {
        WemCodec::Pcm | WemCodec::ExtensiblePcm => "PCM",
        WemCodec::FloatPcm => "IEEE Float PCM",
        WemCodec::Vorbis => "Vorbis",
        WemCodec::ImaAdpcm => "IMA ADPCM",
        WemCodec::PtAdpcm => "PTADPCM",
        WemCodec::OpusNx => "Opus NX",
        WemCodec::OpusOgg => "Ogg Opus",
        WemCodec::Opus => "Opus",
        WemCodec::Aac => "AAC",
        _ => "WEM",
    }
}

pub(crate) fn summarize(
    bank: &SoundBank,
    links: &BankLinks,
    describe: fn(&MediaSummary) -> String,
) -> Vec<MediaSummary> {
    let mut rows = Vec::new();
    let prefetched: BTreeSet<_> = links
        .sources
        .iter()
        .filter(|s| s.source_type == AudioSourceType::Prefetched)
        .map(|s| {
            (
                s.media_id,
                s.resource_size.filter(|n| *n != 0),
                s.resource_offset,
            )
        })
        .collect();
    for (index_chunk, chunk) in bank.chunks.iter().enumerate() {
        let BankChunk::MediaIndex(entries) = chunk else {
            continue;
        };
        for (entry_index, entry) in entries.iter().enumerate() {
            let loc = EmbeddedMediaLocation {
                index_chunk,
                entry_index,
                data_chunk: index_chunk + 1,
            };
            let payload = bank.media_at(loc).ok().map(|m| m.data);
            let info = payload.map(MediaInfo::inspect);
            let (action, extension) = match &info {
                Some(MediaInfo::Midi { .. }) => (EntryAction::Hex, "wmid"),
                Some(MediaInfo::Adm3) => (EntryAction::Hex, "adm3"),
                Some(MediaInfo::Effect) => (EntryAction::Hex, "wfx"),
                Some(MediaInfo::InvalidWem) => (EntryAction::Hex, "wem"),
                Some(MediaInfo::Empty) | None => (EntryAction::Unknown, "wem"),
                _ => payload
                    .map(super::model::media_format)
                    .unwrap_or((EntryAction::Unknown, "bin")),
            };
            let prefetch = info.as_ref().is_some_and(MediaInfo::is_prefetch)
                || [Some(entry.size), None].into_iter().any(|size| {
                    prefetched.contains(&(entry.id, size, Some(entry.offset)))
                        || prefetched.contains(&(entry.id, size, None))
                });
            rows.push(MediaSummary {
                key: loc.into(),
                id: entry.id,
                offset: entry.offset,
                size: entry.size,
                location: payload.map(|_| loc),
                info,
                action,
                extension,
                prefetch,
                title: format!("{}.{extension}", entry.id),
                type_label: String::new(),
                search: String::new(),
            });
        }
    }
    let streams: BTreeSet<_> = links
        .sources
        .iter()
        .filter(|s| s.source_type == AudioSourceType::Streamed)
        .map(|s| s.media_id)
        .collect();
    for id in streams {
        rows.push(MediaSummary {
            key: MediaKey::Stream(id),
            id,
            offset: 0,
            size: 0,
            location: None,
            info: None,
            action: EntryAction::Tool(ToolKind::Wem),
            extension: "wem",
            prefetch: false,
            title: format!("{id}.wem"),
            type_label: String::new(),
            search: String::new(),
        });
    }
    for row in &mut rows {
        row.type_label = describe(row);
        let mode = if row.prefetch {
            "prefetch"
        } else if row.streamed() {
            "streamed"
        } else {
            "embedded"
        };
        row.search =
            format!("{} {:08x} {} {mode}", row.title, row.id, row.type_label).to_lowercase();
    }
    rows
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchError {
    Missing,
    Mismatch,
    Ambiguous,
    Unreadable,
}

/// Match a numbered external stream. RSB packets may be read asynchronously,
/// one at a time. Never keep more than one accepted candidate.
pub async fn resolve_external<K: Copy, B: AsRef<[u8]>, F: Future<Output = Result<B, String>>>(
    candidates: &[K],
    prefix: Option<&[u8]>,
    mut load: impl FnMut(K) -> F,
) -> Result<(K, B, WemInfo), MatchError> {
    if candidates.is_empty() {
        return Err(MatchError::Missing);
    }
    if prefix.is_none() && candidates.len() > 1 {
        return Err(MatchError::Ambiguous);
    }
    let mut found = None;
    let mut unreadable = false;
    for &key in candidates {
        let Ok(bytes) = load(key).await else {
            unreadable = true;
            continue;
        };
        let Some(info) = WemInfo::inspect(bytes.as_ref()) else {
            continue;
        };
        if !info.is_complete() || prefix.is_some_and(|p| !matches_external_wem(p, bytes.as_ref())) {
            continue;
        }
        if found.is_some() {
            return Err(MatchError::Ambiguous);
        }
        found = Some((key, bytes, info));
    }
    if unreadable {
        return Err(MatchError::Unreadable);
    }
    found.ok_or(MatchError::Mismatch)
}

#[cfg(test)]
mod tests;

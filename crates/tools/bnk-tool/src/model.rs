//! Framework-independent SoundBank indexes and browser presentation data.

use lawnforge_browser::compare_text;
pub use lawnforge_browser::{BrowserSort, BrowserSortDirection, BrowserSortKey};
use lawnforge_handoff::EntryAction;
use std::{collections::BTreeMap, sync::Arc};

use bnk_archive::{BankChunk, ChunkId, HierarchyBody, HierarchyKind, HierarchyObject, SoundBank};

pub const ROW_PAGE_SIZE: usize = 160;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ParseMode {
    #[default]
    Strict,
    LosslessFallback,
}

impl ParseMode {
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Strict => "bnk.strict",
            Self::LosslessFallback => "bnk.lossless",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrowserSection {
    #[default]
    Overview,
    Chunks,
    Hierarchy,
    Media,
}

impl BrowserSection {
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Overview => "bnk.overview",
            Self::Chunks => "common.chunks",
            Self::Hierarchy => "bnk.objects",
            Self::Media => "bnk.media",
        }
    }

    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Overview => "bank",
            Self::Chunks => "chunks",
            Self::Hierarchy => "hierarchy",
            Self::Media => "audio",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BankSelection {
    #[default]
    Overview,
    Chunk(usize),
    Hierarchy {
        chunk_index: usize,
        object_index: usize,
    },
    Media {
        index_chunk: usize,
        entry_index: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChunkSummary {
    pub index: usize,
    pub title: String,
    pub detail: String,
    pub search: String,
    pub type_label: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HierarchySummary {
    pub chunk_index: usize,
    pub object_index: usize,
    pub type_code: u8,
    pub kind: HierarchyKind,
    pub title: String,
    pub detail: String,
    pub search: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MediaSummary {
    pub index_chunk: usize,
    pub entry_index: usize,
    pub id: u32,
    pub offset: u32,
    pub size: u32,
    pub data_chunk: Option<usize>,
    pub action: EntryAction,
    pub extension: &'static str,
    pub title: String,
    pub search: String,
}

#[derive(Clone, Debug)]
pub struct BankDocument {
    pub name: String,
    pub source_bytes: Arc<[u8]>,
    pub bank: Arc<SoundBank>,
    pub parse_mode: ParseMode,
    pub strict_error: Option<String>,
    sizes: SerializedSizeIndex,
}

#[derive(Debug, PartialEq)]
pub struct BankIndex {
    media_label: String,
    pub chunks: Vec<ChunkSummary>,
    pub hierarchy: Vec<HierarchySummary>,
    pub media: Vec<MediaSummary>,
}

impl PartialEq for BankDocument {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && Arc::ptr_eq(&self.source_bytes, &other.source_bytes)
            && Arc::ptr_eq(&self.bank, &other.bank)
            && self.parse_mode == other.parse_mode
            && self.strict_error == other.strict_error
    }
}

impl BankDocument {
    pub fn new(
        name: String,
        source_bytes: Arc<[u8]>,
        bank: SoundBank,
        parse_mode: ParseMode,
        strict_error: Option<String>,
    ) -> Self {
        Self {
            sizes: SerializedSizeIndex::from_source(&source_bytes, &bank),
            name,
            source_bytes,
            bank: Arc::new(bank),
            parse_mode,
            strict_error,
        }
    }

    /// Index the same text the browser displays, without depending on a UI framework.
    pub fn index(
        &self,
        describe_chunk: fn(&BankChunk) -> (String, String),
        describe_object: fn(&HierarchyObject, bnk_archive::BankVersion) -> String,
        media_label: String,
    ) -> BankIndex {
        BankIndex {
            chunks: summarize_chunks(&self.bank, &self.sizes, describe_chunk),
            hierarchy: summarize_hierarchy(&self.bank, &self.sizes, describe_object),
            media: summarize_media(&self.bank),
            media_label,
        }
    }

    pub fn with_bank(&self, bank: SoundBank) -> Self {
        Self::new(
            self.name.clone(),
            self.source_bytes.clone(),
            bank,
            self.parse_mode,
            self.strict_error.clone(),
        )
    }

    pub fn with_saved_bytes(&self, bytes: Arc<[u8]>) -> Self {
        Self {
            sizes: SerializedSizeIndex::from_source(&bytes, &self.bank),
            name: self.name.clone(),
            source_bytes: bytes,
            bank: self.bank.clone(),
            parse_mode: self.parse_mode,
            strict_error: self.strict_error.clone(),
        }
    }
}

#[derive(Clone, Debug, Default)]
struct SerializedSizeIndex {
    chunk_sizes: Vec<u64>,
    hierarchy_sizes: BTreeMap<(usize, usize), u64>,
}

impl SerializedSizeIndex {
    fn from_source(source: &[u8], bank: &SoundBank) -> Self {
        let payloads = top_level_chunk_payloads(source);
        let mut chunk_sizes = Vec::with_capacity(bank.chunks.len());
        let mut hierarchy_sizes = BTreeMap::new();

        for (chunk_index, chunk) in bank.chunks.iter().enumerate() {
            let payload = payloads.get(chunk_index).copied();
            chunk_sizes.push(
                payload
                    .map(|bytes| bytes.len() as u64)
                    .unwrap_or_else(|| chunk_size_hint(chunk)),
            );
            if matches!(chunk, BankChunk::Hierarchy(_))
                && let Some(payload) = payload
            {
                for (object_index, size) in hierarchy_payload_sizes(payload).into_iter().enumerate()
                {
                    hierarchy_sizes.insert((chunk_index, object_index), size);
                }
            }
        }

        Self {
            chunk_sizes,
            hierarchy_sizes,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowModel {
    pub key: String,
    pub selection: BankSelection,
    pub glyph: &'static str,
    pub title: String,
    pub detail: String,
    pub type_label: String,
    pub meta: String,
}

fn top_level_chunk_payloads(source: &[u8]) -> Vec<&[u8]> {
    let mut payloads = Vec::new();
    let mut offset = 0_usize;
    let mut saw_header = false;
    while offset.saturating_add(8) <= source.len() {
        let id = &source[offset..offset + 4];
        let size = u32::from_le_bytes([
            source[offset + 4],
            source[offset + 5],
            source[offset + 6],
            source[offset + 7],
        ]) as usize;
        let payload_start = offset + 8;
        let Some(payload_end) = payload_start.checked_add(size) else {
            break;
        };
        if payload_end > source.len() {
            break;
        }
        if !saw_header && id == b"BKHD" {
            saw_header = true;
        } else if saw_header {
            payloads.push(&source[payload_start..payload_end]);
        }
        offset = payload_end;
    }
    payloads
}

fn hierarchy_payload_sizes(payload: &[u8]) -> Vec<u64> {
    if payload.len() < 4 {
        return Vec::new();
    }
    let count = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
    let mut sizes = Vec::with_capacity(count.min(ROW_PAGE_SIZE));
    let mut offset = 4_usize;
    for _ in 0..count {
        if offset.saturating_add(5) > payload.len() {
            break;
        }
        let size = u32::from_le_bytes([
            payload[offset + 1],
            payload[offset + 2],
            payload[offset + 3],
            payload[offset + 4],
        ]) as usize;
        let Some(end) = offset
            .checked_add(5)
            .and_then(|value| value.checked_add(size))
        else {
            break;
        };
        if end > payload.len() {
            break;
        }
        sizes.push(size as u64);
        offset = end;
    }
    sizes
}

fn chunk_size_hint(chunk: &BankChunk) -> u64 {
    match chunk {
        BankChunk::MediaIndex(entries) => entries.len().saturating_mul(12) as u64,
        BankChunk::MediaData(data) => data.len() as u64,
        BankChunk::Hierarchy(objects) => 4_u64.saturating_add(
            objects
                .iter()
                .map(|object| 5_u64.saturating_add(hierarchy_object_size_hint(object)))
                .sum::<u64>(),
        ),
        BankChunk::Unknown(raw) => raw.data.len() as u64,
        _ => 0,
    }
}

fn hierarchy_object_size_hint(object: &HierarchyObject) -> u64 {
    match &object.body {
        HierarchyBody::Raw(bytes) => 4_u64.saturating_add(bytes.len() as u64),
        _ => 4,
    }
}

fn summarize_chunks(
    bank: &SoundBank,
    sizes: &SerializedSizeIndex,
    describe: fn(&BankChunk) -> (String, String),
) -> Vec<ChunkSummary> {
    bank.chunks
        .iter()
        .enumerate()
        .map(|(index, chunk)| {
            let title = chunk_id_label(chunk.id());
            let (type_label, detail) = describe(chunk);
            ChunkSummary {
                index,
                search: format!("{title} {type_label} {detail}").to_lowercase(),
                title,
                detail,
                type_label,
                size: sizes
                    .chunk_sizes
                    .get(index)
                    .copied()
                    .unwrap_or_else(|| chunk_size_hint(chunk)),
            }
        })
        .collect()
}

fn summarize_hierarchy(
    bank: &SoundBank,
    sizes: &SerializedSizeIndex,
    describe: fn(&HierarchyObject, bnk_archive::BankVersion) -> String,
) -> Vec<HierarchySummary> {
    let mut summaries = Vec::new();
    for (chunk_index, chunk) in bank.chunks.iter().enumerate() {
        let BankChunk::Hierarchy(objects) = chunk else {
            continue;
        };
        for (object_index, object) in objects.iter().enumerate() {
            let kind = hierarchy_kind_label(object.kind);
            let title = format!("{kind} #{}", object.id);
            let detail = describe(object, bank.version());
            summaries.push(HierarchySummary {
                chunk_index,
                object_index,
                type_code: object.type_code,
                kind: object.kind,
                search: format!(
                    "{} {} {:02x} {}",
                    kind.to_lowercase(),
                    object.id,
                    object.type_code,
                    detail.to_lowercase()
                ),
                title,
                detail,
                size: sizes
                    .hierarchy_sizes
                    .get(&(chunk_index, object_index))
                    .copied()
                    .unwrap_or_else(|| hierarchy_object_size_hint(object)),
            });
        }
    }
    summaries
}

fn summarize_media(bank: &SoundBank) -> Vec<MediaSummary> {
    let mut summaries = Vec::new();
    for (index_chunk, chunk) in bank.chunks.iter().enumerate() {
        let BankChunk::MediaIndex(entries) = chunk else {
            continue;
        };
        let data = match bank.chunks.get(index_chunk + 1) {
            Some(BankChunk::MediaData(data)) => Some(data.as_slice()),
            _ => None,
        };
        for (entry_index, entry) in entries.iter().enumerate() {
            let (action, extension) = data
                .and_then(|data| media_slice(data, entry.offset, entry.size).ok())
                .filter(|bytes| !bytes.is_empty())
                .map_or((EntryAction::Unknown, "wem"), |bytes| {
                    // DIDX identifies PCM WEMs even when the bytes are also valid WAV.
                    if looks_like_wem(bytes) {
                        (EntryAction::Tool(lawnforge_handoff::ToolKind::Wem), "wem")
                    } else {
                        EntryAction::identify(bytes)
                    }
                });
            summaries.push(MediaSummary {
                index_chunk,
                entry_index,
                id: entry.id,
                offset: entry.offset,
                size: entry.size,
                data_chunk: data.map(|_| index_chunk + 1),
                action,
                extension,
                title: format!("{}.{extension}", entry.id),
                search: format!("{} {extension} {:08x}", entry.id, entry.id),
            });
        }
    }
    summaries
}

pub fn hierarchy_kind_label(kind: HierarchyKind) -> &'static str {
    match kind {
        HierarchyKind::Unknown => "Unknown",
        HierarchyKind::StatefulPropertySetting => "Stateful Property",
        HierarchyKind::EventAction => "Event Action",
        HierarchyKind::Event => "Event",
        HierarchyKind::DialogueEvent => "Dialogue Event",
        HierarchyKind::Attenuation => "Attenuation",
        HierarchyKind::LowFrequencyOscillatorModulator => "LFO Modulator",
        HierarchyKind::EnvelopeModulator => "Envelope Modulator",
        HierarchyKind::TimeModulator => "Time Modulator",
        HierarchyKind::Effect => "Effect",
        HierarchyKind::Source => "Source",
        HierarchyKind::AudioDevice => "Audio Device",
        HierarchyKind::AudioBus => "Audio Bus",
        HierarchyKind::AuxiliaryAudioBus => "Auxiliary Bus",
        HierarchyKind::Sound => "Sound",
        HierarchyKind::SoundPlaylistContainer => "Playlist Container",
        HierarchyKind::SoundSwitchContainer => "Switch Container",
        HierarchyKind::SoundBlendContainer => "Blend Container",
        HierarchyKind::ActorMixer => "Actor Mixer",
        HierarchyKind::MusicTrack => "Music Track",
        HierarchyKind::MusicSegment => "Music Segment",
        HierarchyKind::MusicPlaylistContainer => "Music Playlist",
        HierarchyKind::MusicSwitchContainer => "Music Switch",
    }
}

#[derive(Clone, Copy)]
enum RowCandidate<'a> {
    Chunk(&'a ChunkSummary),
    Hierarchy(&'a HierarchySummary),
    Media(&'a MediaSummary),
}

impl RowCandidate<'_> {
    fn name(&self) -> &str {
        match self {
            Self::Chunk(summary) => &summary.title,
            Self::Hierarchy(summary) => &summary.title,
            Self::Media(summary) => &summary.title,
        }
    }

    fn type_label(&self) -> &str {
        match self {
            Self::Chunk(summary) => &summary.type_label,
            Self::Hierarchy(summary) => hierarchy_kind_label(summary.kind),
            Self::Media(_) => "WEM",
        }
    }

    fn size(self) -> u64 {
        match self {
            Self::Chunk(summary) => summary.size,
            Self::Hierarchy(summary) => summary.size,
            Self::Media(summary) => u64::from(summary.size),
        }
    }

    fn into_model(self, media_label: &str) -> RowModel {
        match self {
            Self::Chunk(summary) => RowModel {
                key: format!("chunk-{}", summary.index),
                selection: BankSelection::Chunk(summary.index),
                glyph: "chunks",
                title: summary.title.clone(),
                detail: format!("#{} · {}", summary.index + 1, summary.detail),
                type_label: summary.type_label.clone(),
                meta: format_bytes(summary.size as usize),
            },
            Self::Hierarchy(summary) => RowModel {
                key: format!("hirc-{}-{}", summary.chunk_index, summary.object_index),
                selection: BankSelection::Hierarchy {
                    chunk_index: summary.chunk_index,
                    object_index: summary.object_index,
                },
                glyph: "hierarchy",
                title: summary.title.clone(),
                detail: format!("0x{:02X} · {}", summary.type_code, summary.detail),
                type_label: hierarchy_kind_label(summary.kind).to_string(),
                meta: format_bytes(summary.size as usize),
            },
            Self::Media(summary) => RowModel {
                key: format!("media-{}-{}", summary.index_chunk, summary.entry_index),
                selection: BankSelection::Media {
                    index_chunk: summary.index_chunk,
                    entry_index: summary.entry_index,
                },
                glyph: "audio",
                title: summary.title.clone(),
                detail: format!("DATA + {}", summary.offset),
                type_label: if summary.extension == "wem" {
                    media_label.to_owned()
                } else {
                    summary.extension.to_ascii_uppercase()
                },
                meta: format_bytes(summary.size as usize),
            },
        }
    }
}

pub fn visible_rows(
    index: &BankIndex,
    section: BrowserSection,
    query: &str,
    sort: BrowserSort,
    page: usize,
) -> (Vec<RowModel>, usize) {
    let query = query.trim().to_lowercase();
    let mut candidates = match section {
        BrowserSection::Overview => Vec::new(),
        BrowserSection::Chunks => index
            .chunks
            .iter()
            .filter(|summary| query.is_empty() || summary.search.contains(&query))
            .map(RowCandidate::Chunk)
            .collect::<Vec<_>>(),
        BrowserSection::Hierarchy => index
            .hierarchy
            .iter()
            .filter(|summary| query.is_empty() || summary.search.contains(&query))
            .map(RowCandidate::Hierarchy)
            .collect::<Vec<_>>(),
        BrowserSection::Media => index
            .media
            .iter()
            .filter(|summary| query.is_empty() || summary.search.contains(&query))
            .map(RowCandidate::Media)
            .collect::<Vec<_>>(),
    };
    candidates.sort_by(|left, right| {
        let primary = match sort.key {
            BrowserSortKey::Name => compare_text(left.name(), right.name()),
            BrowserSortKey::Type => compare_text(left.type_label(), right.type_label()),
            BrowserSortKey::Size => left.size().cmp(&right.size()),
        };
        sort.apply(primary)
            .then_with(|| compare_text(left.name(), right.name()))
    });

    let total = candidates.len();
    let start = page.saturating_mul(ROW_PAGE_SIZE);
    let rows = candidates
        .into_iter()
        .skip(start)
        .take(ROW_PAGE_SIZE)
        .map(|row| row.into_model(&index.media_label))
        .collect();
    (rows, total)
}

pub fn hierarchy_object(
    bank: &SoundBank,
    chunk_index: usize,
    object_index: usize,
) -> Option<&HierarchyObject> {
    let BankChunk::Hierarchy(objects) = bank.chunks.get(chunk_index)? else {
        return None;
    };
    objects.get(object_index)
}

pub fn media_bytes<'a>(
    document: &'a BankDocument,
    media: &MediaSummary,
) -> Result<&'a [u8], String> {
    let BankChunk::MediaIndex(entries) = document
        .bank
        .chunks
        .get(media.index_chunk)
        .ok_or_else(|| "DIDX 块已经不存在".to_string())?
    else {
        return Err("所选块不再是 DIDX".to_string());
    };
    let entry = entries
        .get(media.entry_index)
        .ok_or_else(|| "媒体索引已经不存在".to_string())?;
    if entry.id == 0 && entry.offset == 1 && entry.size == 0 {
        return Ok(&[]);
    }
    let data_chunk = media
        .data_chunk
        .ok_or_else(|| "DIDX 后没有相邻 DATA 块".to_string())?;
    let BankChunk::MediaData(data) = document
        .bank
        .chunks
        .get(data_chunk)
        .ok_or_else(|| "DATA 块已经不存在".to_string())?
    else {
        return Err("所选数据块不再是 DATA".to_string());
    };
    media_slice(data, entry.offset, entry.size)
}

fn media_slice(data: &[u8], offset: u32, size: u32) -> Result<&[u8], String> {
    let begin = offset as usize;
    let end = begin
        .checked_add(size as usize)
        .ok_or_else(|| "媒体范围溢出".to_string())?;
    data.get(begin..end)
        .ok_or_else(|| "媒体范围超出 DATA 块".to_string())
}

pub fn looks_like_wem(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && matches!(&bytes[..4], b"RIFF" | b"RIFX") && &bytes[8..12] == b"WAVE"
}

pub fn user_facing_validation_error(message: &str) -> String {
    message
        .replace("Twinning chunk sequence", "strict chunk sequence")
        .replace("Twinning's model", "the strict format model")
        .replace("Twinning requires", "the format specification requires")
        .replace("Twinning's", "the format specification's")
        .replace("Twinning", "the format specification")
}

pub fn hierarchy_json(object: &HierarchyObject) -> String {
    match serde_json::to_string_pretty(object) {
        Ok(text) => text,
        Err(error) => format!("无法生成结构化视图：{error}"),
    }
}

pub fn chunk_id_label(id: ChunkId) -> String {
    if let Some(label) = id.as_str() {
        return label.to_string();
    }
    let bytes = id.as_bytes();
    if bytes.iter().all(u8::is_ascii_graphic) {
        String::from_utf8_lossy(&bytes).into_owned()
    } else {
        bytes
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub fn normalized_bnk_name(name: &str) -> String {
    let stem = name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .filter(|stem| !stem.is_empty())
        .unwrap_or(name);
    format!("{stem}.bnk")
}

pub fn format_bytes(bytes: usize) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let value = bytes as f64;
    if value >= GIB {
        format!("{:.2} GiB", value / GIB)
    } else if value >= MIB {
        format!("{:.2} MiB", value / MIB)
    } else if value >= KIB {
        format!("{:.1} KiB", value / KIB)
    } else {
        format!("{bytes} B")
    }
}

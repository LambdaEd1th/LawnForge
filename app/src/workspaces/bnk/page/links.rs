//! Direct Sound and MusicTrack references. The original media occurrence
//! stays addressable even when a full stream is available.
use super::super::workspace::{Origin, Target, reason};
use super::*;
use bnk_tool::media::{codec_name, linked_entries};
use std::collections::HashSet;
use wwise_bnk::{
    AudioSourceType, HierarchyObjectLocation,
    media::{MediaInfo, WemInfo},
};

pub(super) fn folder(state: Workspace, tab: Tab, p: Palette) -> View {
    studio::action(
        p,
        nsh_core::t!("bnk.link-folder"),
        OPEN_BNK,
        false,
        move || state.link_folder(tab),
    )
    .test_id("bnk-link-folder")
    .disabled(move || state.io.busy.get())
}

pub(super) fn progress(tab: Tab, p: Palette) -> Option<View> {
    let skipped = tab.group.skipped.get();
    if tab.group.scanning.get() {
        Some(studio::badge(p, nsh_core::t!("bnk.linking")).test_id("bnk-indexing"))
    } else if skipped != 0 {
        Some(note(p, nsh_core::t!("bnk.skipped", count = skipped)))
    } else {
        None
    }
}

struct Link {
    bank: Origin,
    target: Target,
    title: String,
}

fn destinations(state: Workspace, tab: Tab, p: Palette, title: String, links: Vec<Link>) -> View {
    const STEP: usize = 6;
    let count = links.len();
    let limit = signal(STEP);
    section_card(p, format!("{title} · {count}"))
        .test_id("bnk-links")
        .child(dynamic(move || {
            let shown = limit.get();
            view()
                .gap(px(4.0))
                .children(links.iter().take(shown).map(|link| {
                    let Link {
                        bank,
                        target,
                        ref title,
                    } = *link;
                    let name = tab.group.bank_name(state, bank);
                    let (glyph, id) = match target {
                        Target::Object(_) => (TREE, "bnk-link-object"),
                        _ => (AUDIO, "bnk-link-media"),
                    };
                    let hint = format!("{title} · {name}");
                    button(hint.clone(), move || state.navigate(tab, bank, target))
                        .test_id(id)
                        .tooltip(crate::ui::tooltip(hint))
                        .focusable(true)
                        .disabled(move || state.io.busy.get())
                        .w_full()
                        .min_w(px(0.0))
                        .h(px(52.0))
                        .rounded(px(13.0))
                        .px(px(10.0))
                        .gap(px(8.0))
                        .bg(rgb(p.control))
                        .hover(move |s| s.bg(rgb(p.accent_soft)))
                        .child(icon(glyph, p.accent_text, 17.0).flex_shrink_0())
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(2.0))
                                .child(label(title.clone(), 13.0, 620, p.ink).truncate())
                                .child(label(name, 11.0, 440, p.muted).truncate()),
                        )
                        .child(icon(NEXT, p.muted, 14.0).flex_shrink_0())
                }))
                .child((shown < count).then(|| {
                    studio::action(p, nsh_core::t!("bnk.more-links"), None, false, move || {
                        limit.update(|n| *n += STEP)
                    })
                }))
        }))
}

pub(super) fn targets(
    state: Workspace,
    tab: Tab,
    p: Palette,
    object: HierarchyObjectLocation,
) -> Option<View> {
    let doc = tab.doc.get();
    let sources = doc.links.for_object(object);
    if sources.is_empty() {
        return None;
    }
    let catalog = tab.group.catalog.get();
    let mut targets = Vec::new();
    let mut missing = Vec::new();
    let mut seen = HashSet::new();
    for &source in sources {
        let id = source.media_id;
        if source.source_type == AudioSourceType::Streamed {
            if seen.insert((Origin::Tab(tab.id), MediaKey::Stream(id))) {
                targets.push(Link {
                    bank: Origin::Tab(tab.id),
                    target: Target::Stream(id),
                    title: format!("{id}.wem · {}", nsh_core::t!("bnk.streamed")),
                });
            }
            continue;
        }
        let mut matched = false;
        for (bank, entry) in linked_entries(catalog.media(id), source) {
            matched = true;
            if !seen.insert((bank, entry.location.into())) {
                continue;
            }
            targets.push(Link {
                bank,
                target: Target::Media(entry),
                title: format!("#{id} · {}", format_bytes(entry.entry.size as usize)),
            });
        }
        if !matched && !missing.contains(&id) {
            missing.push(id);
        }
    }
    let unresolved = !missing.is_empty() && !tab.group.scanning.get();
    Some(
        view()
            .gap(px(8.0))
            .child(
                (!targets.is_empty())
                    .then(|| destinations(state, tab, p, nsh_core::t!("bnk.sources"), targets)),
            )
            .child(progress(tab, p))
            .child(unresolved.then(|| {
                note(
                    p,
                    nsh_core::t!(
                        "bnk.missing-source",
                        ids = missing
                            .iter()
                            .map(u32::to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                )
            }))
            .child(unresolved.then(|| folder(state, tab, p))),
    )
}

fn references(state: Workspace, tab: Tab, p: Palette, media: &MediaSummary) -> Option<View> {
    let catalog = tab.group.catalog.get();
    let mut seen = HashSet::new();
    let mut links = Vec::new();
    for &(bank, source) in catalog.references(media.id) {
        let matches = match media.key {
            MediaKey::Stream(_) => source.source_type == AudioSourceType::Streamed,
            _ => linked_entries(catalog.media(media.id), source).any(|(origin, entry)| {
                origin == Origin::Tab(tab.id) && Some(entry.location) == media.location
            }),
        };
        if !matches || !seen.insert((bank, source.object.chunk_index, source.object.object_index)) {
            continue;
        }
        links.push(Link {
            bank,
            target: Target::Object(source),
            title: format!(
                "{} #{}",
                hierarchy_kind_label(source.kind),
                source.object_id
            ),
        });
    }
    (!links.is_empty()).then(|| destinations(state, tab, p, nsh_core::t!("bnk.used-by"), links))
}

fn audio(p: Palette, info: &WemInfo) -> View {
    let mut facts = vec![
        (
            nsh_core::t!("wem.codec"),
            codec_name(info.header.codec).to_owned(),
        ),
        (
            nsh_core::t!("wem.channels"),
            info.header.channels.to_string(),
        ),
        (
            nsh_core::t!("wem.rate"),
            format!("{} Hz", info.sample_rate()),
        ),
    ];
    if let Some(ms) = info.duration_ms() {
        let approx = if info.samples.is_some() { "" } else { "≈ " };
        facts.push((
            nsh_core::t!("bnk.duration"),
            format!(
                "{approx}{}:{:02}.{:03}",
                ms / 60000,
                ms / 1000 % 60,
                ms % 1000
            ),
        ));
    }
    if let Some(range) = &info.loop_range {
        facts.push((
            nsh_core::t!("bnk.loop"),
            format!("[{}, {})", range.start, range.end),
        ));
    }
    properties(p, nsh_core::t!("wem.source"), facts).test_id("bnk-audio-info")
}

pub(super) fn media(
    content: View,
    state: Workspace,
    tab: Tab,
    p: Palette,
    media: &MediaSummary,
) -> View {
    let status = media
        .needs_external()
        .then(|| state.stream_status(tab, media))
        .flatten();
    let full = status.as_ref().and_then(|r| r.as_ref().ok());
    let mut facts = vec![(nsh_core::t!("bnk.media-id"), media.id.to_string())];
    if !media.streamed() {
        facts.push((nsh_core::t!("bnk.offset"), media.offset.to_string()));
        facts.push((
            nsh_core::t!("archive-size"),
            format_bytes(media.size as usize),
        ));
        if !media.prefetch {
            let label = if media.location.is_none() {
                nsh_core::t!("bnk.missing-data")
            } else if media.size == 0 {
                nsh_core::t!("bnk.placeholder")
            } else {
                nsh_core::t!("bnk.readable")
            };
            facts.push((nsh_core::t!("bnk.data-status"), label));
        }
    }
    if let Some(MediaInfo::Midi {
        milli_bpm: Some(bpm),
    }) = media.info
    {
        facts.push(("BPM".into(), (f64::from(bpm) / 1000.0).to_string()));
    }
    let embedded = match &media.info {
        Some(MediaInfo::Wem(info)) => Some(info),
        _ => None,
    };
    if media.needs_external() {
        if let Some(full) = full {
            facts.push((nsh_core::t!("bnk.external"), full.path.clone()));
        }
        if let Some(info) = full.map(|f| &f.info).or(embedded) {
            facts.push((
                nsh_core::t!("bnk.full-size"),
                ui::units(info.header.declared_riff_size),
            ));
        }
    }
    let title = if media.replaceable() {
        nsh_core::t!("bnk.embedded-wem")
    } else {
        media.type_label.clone()
    };
    content
        .child(properties(p, title, facts).test_id("bnk-media-properties"))
        .child(media.needs_external().then(|| match &status {
            None => studio::badge(p, nsh_core::t!("bnk.matching")),
            Some(Err(e)) => note(p, reason(*e)).test_id("bnk-match-error"),
            Some(Ok(_)) => {
                studio::badge(p, nsh_core::t!("bnk.verified")).test_id("bnk-match-verified")
            }
        }))
        .child(media_actions(state, tab, p, media, full.is_some()))
        .child(media.replaceable().then(|| media_note(p)))
        .child(
            media
                .prefetch
                .then(|| note(p, nsh_core::t!("bnk.prefetch-note"))),
        )
        .child(matches!(status, Some(Err(_))).then(|| folder(state, tab, p)))
        .child(progress(tab, p))
        .child(references(state, tab, p, media))
        .child(
            full.map(|f| &f.info)
                .or(embedded)
                .map(|info| audio(p, info)),
        )
}

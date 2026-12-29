//! SoundBank descriptions participate in filtering and sorting. Rebuild them
//! only when the document or language changes, never for each keystroke.
use bnk_archive::{BankChunk, HierarchyBody, HierarchyObject};
use bnk_tool::model::{BankDocument, BankIndex, format_bytes};

pub(super) fn index(document: &BankDocument) -> BankIndex {
    document.index(
        |chunk| (chunk_kind_label(chunk), chunk_detail(chunk)),
        hierarchy_object_detail,
        nsh_core::t!("bnk.wem-audio"),
    )
}

fn chunk_detail(chunk: &BankChunk) -> String {
    match chunk {
        BankChunk::MediaIndex(entries) => nsh_core::t!("bnk.indexes", count = entries.len()),
        BankChunk::MediaData(data) => {
            nsh_core::t!("bnk.data-size", size = format_bytes(data.len()))
        }
        BankChunk::Plugins(plugins) => nsh_core::t!("bnk.plugin-count", count = plugins.len()),
        BankChunk::GameSynchronization(settings) => nsh_core::t!(
            "bnk.groups",
            states = settings.state_groups.len(),
            switches = settings.switch_groups.len(),
            parameters = settings.game_parameters.len()
        ),
        BankChunk::Hierarchy(objects) => nsh_core::t!("bnk.hierarchy", count = objects.len()),
        BankChunk::References(references) => {
            nsh_core::t!("bnk.references", count = references.entries.len())
        }
        BankChunk::Environments(_) => nsh_core::t!("bnk.curves"),
        BankChunk::Platform(platform) => nsh_core::t!("bnk.platform-name", name = platform.name),
        BankChunk::Unknown(raw) => {
            nsh_core::t!("bnk.unknown-data", size = format_bytes(raw.data.len()))
        }
    }
}

fn chunk_kind_label(chunk: &BankChunk) -> String {
    match chunk {
        BankChunk::MediaIndex(_) => nsh_core::t!("bnk.media-index"),
        BankChunk::MediaData(_) => nsh_core::t!("bnk.media-data"),
        BankChunk::Plugins(_) => nsh_core::t!("bnk.plugin-refs"),
        BankChunk::GameSynchronization(_) => nsh_core::t!("bnk.sync"),
        BankChunk::Hierarchy(_) => nsh_core::t!("bnk.hierarchy-objects"),
        BankChunk::References(_) => nsh_core::t!("bnk.bank-refs"),
        BankChunk::Environments(_) => nsh_core::t!("bnk.environment"),
        BankChunk::Platform(_) => nsh_core::t!("bnk.platform-settings"),
        BankChunk::Unknown(_) => nsh_core::t!("bnk.unknown"),
    }
}

pub(crate) fn hierarchy_object_detail(
    object: &HierarchyObject,
    version: bnk_archive::BankVersion,
) -> String {
    match &object.body {
        HierarchyBody::StatefulPropertySetting(value) => {
            nsh_core::t!("bnk.values", count = value.values.len())
        }
        HierarchyBody::EventAction(value) => nsh_core::t!(
            "bnk.target",
            action = value.action_type_name(version).unwrap_or("Action"),
            target = value.target
        ),
        HierarchyBody::Event(value) => nsh_core::t!("bnk.actions", count = value.actions.len()),
        HierarchyBody::DialogueEvent(value) => {
            nsh_core::t!("bnk.associations", count = value.association.fields.len())
        }
        HierarchyBody::Sound(value) => nsh_core::t!(
            "bnk.sound",
            source = format!("{:?}", value.source.source_type),
            resource = value.source.resource,
            plugin = value.source.plugin
        ),
        HierarchyBody::Effect(value)
        | HierarchyBody::Source(value)
        | HierarchyBody::AudioDevice(value) => {
            nsh_core::t!(
                "bnk.plugin",
                plugin = value.plugin,
                count = value.settings.fields.len()
            )
        }
        HierarchyBody::AudioBus(value) | HierarchyBody::AuxiliaryAudioBus(value) => {
            nsh_core::t!(
                "bnk.parent",
                parent = value.parent,
                count = value.settings.fields.len()
            )
        }
        HierarchyBody::Attenuation(fields)
        | HierarchyBody::LowFrequencyOscillatorModulator(fields)
        | HierarchyBody::EnvelopeModulator(fields)
        | HierarchyBody::TimeModulator(fields)
        | HierarchyBody::SoundPlaylistContainer(fields)
        | HierarchyBody::SoundSwitchContainer(fields)
        | HierarchyBody::SoundBlendContainer(fields)
        | HierarchyBody::ActorMixer(fields)
        | HierarchyBody::MusicTrack(fields)
        | HierarchyBody::MusicSegment(fields)
        | HierarchyBody::MusicPlaylistContainer(fields)
        | HierarchyBody::MusicSwitchContainer(fields) => {
            nsh_core::t!("bnk.fields", count = fields.fields.len())
        }
        HierarchyBody::Raw(bytes) => nsh_core::t!("bnk.raw-data", size = format_bytes(bytes.len())),
    }
}

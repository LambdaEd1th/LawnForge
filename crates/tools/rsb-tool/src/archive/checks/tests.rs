use super::*;
use crate::{
    archive::{
        domain::ArchiveChannelOrderMode,
        editing::{self, record_edit},
        loader::open_memory,
        save::rebuild_native,
    },
    edit_fixture, preview,
};
use rsb_archive::ChannelOrder;
use std::sync::Arc;

#[test]
fn trimming_the_last_china_marker_warns_before_save_and_keeps_the_session_profile() {
    let doc = open_memory("china.rsb".into(), edit_fixture::china_bytes()).unwrap();
    let mut state = ArchiveSnapshot::new(doc);
    assert!(pollster::block_on(state.save_issues()).is_empty());
    state.removed.insert(1);
    assert!(pollster::block_on(state.save_issues()).is_empty());
    state.removed.insert(0);
    assert_eq!(
        pollster::block_on(state.save_issues()),
        vec![SaveIssue::AmbiguousProfile(RsgProfile::China)]
    );
    let rebuilt = rebuild_native(&state.document, &state.archive_edit()).unwrap();
    let mut reopened = open_memory("trimmed.rsb".into(), rebuilt).unwrap();
    assert!(reopened.profile_ambiguous);
    assert!(
        reopened.warnings.is_empty(),
        "profile ambiguity is not an index error"
    );
    assert_eq!(reopened.rsg_profile, RsgProfile::Standard);
    assert!(reopened.load_packet(0).is_err());
    let original_view = reopened.clone();
    reopened.inherit_settings(&state.document).unwrap();
    assert_eq!(reopened.rsg_profile, RsgProfile::China);
    assert_eq!(
        reopened.load_packet(0).unwrap().files[0].data,
        b"original config"
    );
    assert!(original_view.load_packet(0).is_err());
    reopened.choose_profile(RsgProfile::Standard).unwrap();
    assert!(reopened.load_packet(0).is_err());
    assert!(
        state
            .document
            .as_ref()
            .clone()
            .choose_profile(RsgProfile::Standard)
            .is_err()
    );
}

#[test]
fn preflight_detects_replaced_manifest_bytes_before_the_catalog_has_been_opened() {
    for (remove, rton_only, slots) in [(false, 0, 2), (true, 1, 0)] {
        let mut state =
            ArchiveSnapshot::new(open_memory("test.rsb".into(), edit_fixture::bytes()).unwrap());
        assert!(pollster::block_on(state.save_issues()).is_empty());
        let original = state.document.load_packet(0).unwrap();
        let mut files = original.files.as_ref().clone();
        let mut data = edit_fixture::manifest();
        let rows = data["groups"][1]["resources"].as_array_mut().unwrap();
        if remove {
            rows.pop();
        } else {
            rows[0]["slot"] = 1.into();
            rows[1]["slot"] = 0.into();
        }
        let manifest = serde_json::from_value(data).unwrap();
        let newton = files
            .iter_mut()
            .find(|f| f.path.ends_with("newton"))
            .unwrap();
        newton.data = newton_manifest::to_bytes(&manifest).unwrap();
        let keep = newton.data.clone();
        let edited =
            editing::repack_packet(&original, original.record.info.name.clone(), 3, files).unwrap();
        record_edit(&mut state.edits, &original, edited);
        let issues = pollster::block_on(state.save_issues());
        let [SaveIssue::Manifest(diff)] = issues.as_slice() else {
            panic!("unexpected checks: {issues:?}")
        };
        assert_eq!(
            (diff.rton_only, diff.newton_only, diff.changed_slots),
            (rton_only, 0, slots)
        );
        let bytes = rebuild_native(&state.document, &state.archive_edit()).unwrap();
        let reopened = open_memory("saved.rsb".into(), bytes).unwrap();
        let packet = reopened.load_packet(0).unwrap();
        assert_eq!(
            packet
                .files
                .iter()
                .find(|f| f.path.ends_with("newton"))
                .unwrap()
                .data,
            keep
        );
        let manifest = pollster::block_on(resources::load_manifests(
            Arc::new(reopened),
            Default::default(),
            Default::default(),
        ));
        assert_eq!(manifest.resources.len(), 3);
        assert_eq!(manifest.warnings.len(), 1);
    }
}

#[test]
fn one_deleted_manifest_is_reported_but_removing_both_is_allowed() {
    let mut state =
        ArchiveSnapshot::new(open_memory("test.rsb".into(), edit_fixture::bytes()).unwrap());
    let original = state.document.load_packet(0).unwrap();
    let files = original
        .files
        .iter()
        .filter(|file| file.path.ends_with(".rton"))
        .cloned()
        .collect();
    let edited =
        editing::repack_packet(&original, original.record.info.name.clone(), 3, files).unwrap();
    record_edit(&mut state.edits, &original, edited);
    assert_eq!(
        pollster::block_on(state.save_issues()),
        vec![SaveIssue::MissingManifest(
            "PROPERTIES/RESOURCES.NEWTON".into()
        )]
    );
    state.edits.clear();
    state.removed.insert(0);
    assert!(pollster::block_on(state.save_issues()).is_empty());
}

#[test]
fn ios_bundle_evidence_survives_save_as_and_respects_explicit_channel_order() {
    let mut generic = open_memory("china.rsb".into(), edit_fixture::china_bytes()).unwrap();
    let ios = open_memory("Game.app/main.rsb".into(), edit_fixture::china_bytes()).unwrap();
    assert_eq!(preview::archive_channel_order(&generic), ChannelOrder::Rgba);
    assert_eq!(preview::archive_channel_order(&ios), ChannelOrder::Bgra);
    generic.inherit_settings(&ios).unwrap();
    assert_eq!(preview::archive_channel_order(&generic), ChannelOrder::Bgra);
    generic.channel_order_mode = ArchiveChannelOrderMode::Rgba;
    assert_eq!(preview::archive_channel_order(&generic), ChannelOrder::Rgba);
    generic.channel_order_mode = ArchiveChannelOrderMode::Apple;
    assert_eq!(preview::archive_channel_order(&generic), ChannelOrder::Bgra);
}

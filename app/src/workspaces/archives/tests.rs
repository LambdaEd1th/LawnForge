use super::model::{Document, Selection, Target};
use crate::test_support::fixtures::archives::{dz, flat, tv};
use pak_archive::{EncodeOptions, PakCompression, PakEntry, PakFormat};

#[test]
fn directory_edits_leave_similar_prefixes_alone() {
    let mut model = Document::pak("sample.pak".into(), flat());
    let renamed = model
        .rename(&Target::Directory("assets".into()), "changed")
        .unwrap();
    assert_eq!(renamed, Target::Directory("changed".into()));
    assert!(model.catalog.directories.contains("assets_extra"));
    assert_eq!(model.catalog.entries_in("changed"), 2);
    assert!(model.dirty);
    model.delete(&Selection::one(renamed)).unwrap();
    assert_eq!(model.catalog.entries.len(), 1);
    assert_eq!(model.catalog.entries[0].path, "assets_extra/keep.txt");
}

#[test]
fn lossless_pak_model_protects_zip_specific_metadata() {
    let mut model = Document::pak("tvsample.zip".into(), tv());
    let result = model.pak_options(EncodeOptions {
        format: PakFormat::plain(PakCompression::None),
        ..Default::default()
    });
    assert!(result.is_err());
    assert!(!model.dirty);
    assert_eq!(model.format(), "TV ZIP · Stored");
}

#[test]
fn dzip_session_is_released_after_the_last_document_is_dropped() {
    use dzip_tool::processing;
    use lawnforge_handoff::ToolFile;

    let input = crate::platform::files::Input::Extracted(ToolFile::new(
        "test.dz",
        dz(&["test.dz"]).pop().unwrap(),
    ));
    let doc = pollster::block_on(super::io::open_dzip(vec![input])).unwrap();
    let super::model::Data::Dzip(draft) = &doc.data else {
        panic!("expected DZip");
    };
    let read = draft.materialize(&[0]);
    let snapshot = doc.clone();
    drop(doc);
    assert!(pollster::block_on(processing::materialize_entries(read.clone())).is_ok());
    drop(snapshot);
    assert!(
        pollster::block_on(processing::materialize_entries(read))
            .unwrap_err()
            .contains("已失效")
    );
}

#[test]
fn shift_selection_follows_the_original_entry_after_sorting() {
    use super::model::Scope;
    let doc = Document::pak("sample.pak".into(), flat());
    let mut rows = doc.catalog.rows("", "", Default::default(), Scope::Files);
    let mut selection = Selection::default();
    selection.select(&rows, 0, false, false);
    rows.reverse();
    selection.select(&rows, 1, false, true);
    assert_eq!(selection.targets.len(), 2);
    assert!(selection.targets.contains(&rows[2].target));
    assert!(selection.targets.contains(&rows[1].target));
    selection.select(&rows, 0, true, true);
    assert_eq!(selection.targets.len(), 3);
    assert!(!selection.press(&rows, 0, 1, true, false));
    assert!(!selection.press(&rows, 0, 2, true, false));
    assert!(!selection.press(&rows, 0, 3, false, false));
    assert_eq!(selection.only(), Some(&rows[0].target));
}

#[test]
fn directory_and_file_selection_expands_once_in_storage_order() {
    use super::model::{Data, Scope};
    let mut archive = tv();
    archive
        .push_entry(PakEntry::new("empty/leaf.txt", vec![2]))
        .unwrap();
    archive
        .push_entry(PakEntry::new("empty/dir/tile.png", vec![3]))
        .unwrap();
    archive
        .push_entry(PakEntry::new("empty_extra/keep.txt", vec![4]))
        .unwrap();
    let mut doc = Document::pak("tv.zip".into(), archive);
    let matches = doc
        .catalog
        .rows("", "empty", Default::default(), Scope::Directory);
    assert_eq!(matches[0].target, Target::Directory("empty".into()));
    let mut picked = Selection::one(matches[0].target.clone());
    picked.targets.insert(Target::Entry(2));
    picked.targets.insert(Target::Directory("empty/dir".into()));
    assert_eq!(doc.catalog.selected_indices(&picked), [0, 2, 3]);
    assert!(doc.delete(&Selection::default()).is_err());
    assert!(!doc.dirty);
    doc.delete(&picked).unwrap();
    let Data::Pak(archive) = &doc.data else {
        unreachable!()
    };
    assert_eq!(archive.zip_comment(), b"keep the archive comment");
    assert_eq!(archive.len(), 2);
    assert_eq!(
        archive.entries()[0].zip_metadata().unwrap().comment(),
        "keep this entry comment"
    );
    assert_eq!(archive.entries()[1].data(), &[4]);
}

#[test]
fn dzip_selected_entries_keep_their_ids_after_an_earlier_deletion() {
    use super::model::{Data, Scope};
    use dzip_tool::model::NamedBytes;

    let mut doc = Document::blank_dzip();
    for (folder, name) in [
        ("a", "a.bin"),
        ("b", "b.bin"),
        ("b", "keep"),
        ("c", "c.bin"),
    ] {
        doc.add(
            folder,
            vec![NamedBytes {
                name: name.into(),
                bytes: vec![1, 2, 3],
            }],
        )
        .unwrap();
    }
    doc.delete(&Selection::one(Target::Directory("a".into())))
        .unwrap();
    let matches = doc
        .catalog
        .rows("", ".bin", Default::default(), Scope::Files);
    let selected = Selection::all(&matches);
    let indices = doc.catalog.selected_indices(&selected);
    assert_eq!(indices, [0, 2]);
    let Data::Dzip(draft) = &doc.data else {
        unreachable!()
    };
    let request = draft.materialize(&indices);
    let paths: Vec<_> = request
        .entries
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(paths, ["b/b.bin", "c/c.bin"]);
    doc.delete(&selected).unwrap();
    assert_eq!(doc.catalog.entries.len(), 1);
    assert_eq!(doc.catalog.entries[0].path, "b/keep");
}

#[test]
fn batch_add_preserves_each_formats_matching_order_and_identity() {
    use super::model::Data;
    use dzip_tool::model::NamedBytes;

    let files = |items: &[(&str, u8)]| {
        items
            .iter()
            .map(|&(name, byte)| NamedBytes {
                name: name.to_owned(),
                bytes: vec![byte],
            })
            .collect::<Vec<_>>()
    };
    let batch = || {
        files(&[
            ("New.bin", 1),
            ("config.txt", 2),
            ("NEW.bin", 3),
            ("New.bin", 4),
            ("tail.bin", 5),
        ])
    };

    let mut pak = Document::pak("batch.pak".into(), flat());
    pak.add("assets", batch()).unwrap();
    let Data::Pak(archive) = &pak.data else {
        unreachable!()
    };
    let bytes = |name: &str| archive.entry(name).unwrap().data()[0];
    assert_eq!(bytes("assets/config.txt"), 2);
    assert_eq!(bytes("assets/New.bin"), 4);
    assert_eq!(bytes("assets/NEW.bin"), 3);
    assert_eq!(archive.entries().len(), 6);
    assert_eq!(archive.find_entry("assets/tail.bin"), Some(5));

    let mut dz = Document::blank_dzip();
    dz.add("Assets", files(&[("Config.txt", 0)])).unwrap();
    dz.add("assets", batch()).unwrap();
    let Data::Dzip(draft) = &dz.data else {
        unreachable!()
    };
    let actual: Vec<_> = draft
        .entries
        .iter()
        .map(|entry| {
            (
                entry.id,
                entry.path.as_str(),
                entry.bytes.as_ref().unwrap()[0],
            )
        })
        .collect();
    assert_eq!(
        actual,
        [
            (1, "Assets/Config.txt", 2),
            (2, "assets/New.bin", 4),
            (3, "assets/tail.bin", 5),
        ]
    );
}

#[test]
fn invalid_batch_name_is_rejected_before_any_files_are_changed() {
    use dzip_tool::model::NamedBytes;
    let mut doc = Document::blank_dzip();
    let batch = ["first.bin", "../invalid"].map(|name| NamedBytes {
        name: name.to_owned(),
        bytes: Vec::new(),
    });
    assert!(doc.add("", Vec::from(batch)).is_err());
    assert!(!doc.dirty);
    assert!(doc.catalog.entries.is_empty());
    let super::model::Data::Dzip(draft) = &doc.data else {
        unreachable!()
    };
    assert!(draft.entries.is_empty());
}

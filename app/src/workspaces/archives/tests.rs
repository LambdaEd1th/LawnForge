use super::model::{Document, Selection, Target};
use crate::test_support::fixtures::archives::{dz, flat, ps3, xbox360};
use pak_archive::{EncodeOptions, PakCompression, PakEntry, PakFormat};

#[test]
fn xbox_pak_edits_and_raw_conversion_keep_the_texture_and_path() {
    use super::model::Data;
    use lawnforge_archive::NamedBytes;
    use lawnforge_handoff::EntryAction;

    let input = pak_archive::to_bytes(&xbox360()).unwrap();
    let archive = pak_archive::from_bytes(&input).unwrap();
    let mut doc = Document::pak("xbox360.pak".into(), archive);
    assert_eq!(doc.format(), "Xbox 360 · XCTD (LZX)");
    assert_eq!(doc.catalog.entries_in("images"), 1);
    doc.add(
        "",
        vec![NamedBytes {
            name: "NOTES.TXT".into(),
            bytes: b"changed".to_vec(),
        }],
    )
    .unwrap();
    assert!(doc.dirty);
    let Data::Pak(original) = &doc.data else {
        unreachable!()
    };
    let options = original.options();
    let saved = pak_archive::to_bytes(original).unwrap();
    let reopened = pak_archive::from_bytes(&saved).unwrap();
    assert_eq!(reopened.options().format, PakFormat::Xbox360Xctd);
    assert_eq!(reopened.len(), 2);
    assert_eq!(
        reopened.entries()[0].timestamp(),
        pak_archive::PakTimestamp::PopCap(42)
    );
    assert_eq!(reopened.entries()[0].data(), b"changed");
    let texture = reopened.entry(r"images\grid.ptx").unwrap().data();
    assert_eq!(
        EntryAction::from_path("grid.ptx").resolve(texture),
        EntryAction::Image
    );
    doc.pak_options(EncodeOptions {
        format: PakFormat::xbox360(PakCompression::None),
        ..options
    })
    .unwrap();
    assert_eq!(doc.format(), "Xbox 360 · Raw");
    let Data::Pak(flat) = &doc.data else {
        unreachable!()
    };
    let output = pak_archive::to_bytes(flat).unwrap();
    assert_eq!(&output[4096..], texture);
}

#[test]
fn ps3_archive_keeps_per_file_storage_and_marks_only_changes_dirty() {
    use super::model::Data;
    use pak_archive::PakCompression::{None as Raw, Zlib};

    let input = pak_archive::to_bytes(&ps3()).unwrap();
    let archive = pak_archive::from_seekable_reader(std::io::Cursor::new(input)).unwrap();
    let mut doc = Document::pak("ps3.pak".into(), archive);
    assert_eq!(doc.format(), "PS3 · PvZ");
    assert_eq!(doc.catalog.entries_in("images"), 1);
    doc.pak_storage(0, Raw).unwrap();
    assert!(!doc.dirty);
    let original = doc.clone();
    doc.pak_storage(0, Zlib).unwrap();
    doc.pak_storage(1, Raw).unwrap();
    assert!(doc.dirty);
    let (Data::Pak(before), Data::Pak(after)) = (&original.data, &doc.data) else {
        unreachable!()
    };
    assert_eq!(before.entry_flat_compression(0), Some(Raw));
    let reopened = pak_archive::from_bytes(&pak_archive::to_bytes(after).unwrap()).unwrap();
    for (index, expected) in [Zlib, Raw, Raw, Zlib].into_iter().enumerate() {
        assert_eq!(reopened.entry_flat_compression(index), Some(expected));
        assert_eq!(
            reopened.entries()[index].data(),
            before.entries()[index].data()
        );
    }
}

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
fn pak_picker_and_opener_reject_zip_even_with_a_pak_extension() {
    use super::model::Kind;
    use crate::platform::files::Input;
    use lawnforge_handoff::ToolFile;

    assert!(!Kind::Pak.accept().contains("zip"));
    let mut empty_zip = vec![0; 22];
    empty_zip[..4].copy_from_slice(b"PK\x05\x06");
    for name in ["sample.zip", "renamed.pak"] {
        let input = Input::Extracted(ToolFile::new(name, empty_zip.clone()));
        assert!(
            matches!(
                super::io::read_pak(input),
                Err(pak_archive::PakError::InvalidMagic { .. })
            ),
            "{name}"
        );
    }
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
    selection.select(&rows, 0, true, false);
    selection.select(&rows, 0, true, false);
    selection.select(&rows, 0, false, false);
    assert_eq!(selection.only(), Some(&rows[0].target));
}

#[test]
fn directory_and_file_selection_expands_once_in_storage_order() {
    use super::model::{Data, Scope};
    let mut archive = flat();
    archive
        .push_entry(PakEntry::new("assets/dir/tile.png", [3]))
        .unwrap();
    // A file may have the same name as an implicit directory.
    archive.push_entry(PakEntry::new("assets", [4])).unwrap();
    let mut doc = Document::pak("sample.pak".into(), archive);
    let rows = doc
        .catalog
        .rows("", "", Default::default(), Scope::Directory);
    assert_eq!(rows[0].target, Target::Directory("assets".into()));
    assert_eq!(doc.catalog.entries_in(""), 5);
    assert_eq!(doc.catalog.entries_in("assets"), 3);
    assert_eq!(doc.catalog.entries_in("assets/dir"), 1);
    let mut picked = Selection::one(rows[0].target.clone());
    picked.targets.insert(Target::Entry(1));
    picked
        .targets
        .insert(Target::Directory("assets/dir".into()));
    assert_eq!(doc.catalog.selected_indices(&picked), [0, 1, 3]);
    assert!(doc.delete(&Selection::default()).is_err());
    assert!(!doc.dirty);
    doc.delete(&picked).unwrap();
    let Data::Pak(archive) = &doc.data else {
        unreachable!()
    };
    assert_eq!(archive.len(), 2);
    assert_eq!(
        archive.entries()[0].path().as_bytes(),
        b"assets_extra/keep.txt"
    );
    assert_eq!(archive.entries()[1].data(), &[4]);
    assert!(!doc.catalog.directories.contains("assets"));
    assert_eq!(doc.catalog.entries_in("assets"), 0);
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

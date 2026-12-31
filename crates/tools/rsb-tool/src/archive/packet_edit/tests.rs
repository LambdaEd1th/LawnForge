use super::*;
use crate::{archive::editing::RemovedPackets, archive::loader::open_memory};

fn loaded(archive: &ArchiveDocument, name: &str) -> PacketDocument {
    let index = archive
        .packets
        .iter()
        .find(|packet| packet.info.name == name)
        .unwrap()
        .index;
    archive.load_packet(index).unwrap()
}

fn fixture(name: &str) -> FileEdit {
    fixture_bytes(name, crate::edit_fixture::bytes())
}

fn fixture_bytes(name: &str, bytes: Vec<u8>) -> FileEdit {
    let archive = Arc::new(open_memory("original.rsb".into(), bytes).unwrap());
    FileEdit {
        packet: Arc::new(loaded(&archive, name)),
        ptx: archive.ptx_infos.as_ref().clone(),
        archive,
        edits: PacketEdits::new(),
        directories: VirtualDirectories::new(),
    }
}

#[test]
fn virtual_folder_only_becomes_part_of_the_archive_when_it_has_files() {
    pollster::block_on(async {
        let source = fixture("Data_Common");
        let created = source
            .apply(FileChange::CreateDirectory {
                parent: vec![],
                name: "Draft".into(),
            })
            .await
            .unwrap();
        assert!(!created.packed);
        assert!(created.edit.edits.is_empty());
        let added = created
            .edit
            .apply(FileChange::Add {
                directory: vec!["Draft".into()],
                files: vec![AddedFile {
                    name: "contents.txt".into(),
                    data: b"unchanged bytes".to_vec(),
                }],
            })
            .await
            .unwrap();
        let renamed = added
            .edit
            .apply(FileChange::RenameDirectory {
                path: vec!["Draft".into()],
                name: "Saved".into(),
            })
            .await
            .unwrap();
        assert!(renamed.packed);
        let loaded = loaded(&saved(&renamed.edit), "Data_Common");
        assert!(
            loaded
                .files
                .iter()
                .any(|file| file.path.eq_ignore_ascii_case("Saved/contents.txt")
                    && file.data == b"unchanged bytes")
        );
        assert!(
            !loaded
                .files
                .iter()
                .any(|file| file.path.to_ascii_lowercase().starts_with("draft/"))
        );
    });
}

fn saved(result: &FileEdit) -> ArchiveDocument {
    let archive = &result.archive;
    let edit = editing::archive_edit(archive, &result.edits, &RemovedPackets::new(), &result.ptx);
    open_memory(
        "modified.rsb".into(),
        editing::rebuild_archive(archive, &edit).unwrap(),
    )
    .unwrap()
}

#[test]
fn mixed_deletion_deduplicates_descendants_and_keeps_unselected_siblings() {
    pollster::block_on(async {
        let mut edit = fixture("Data_Common")
            .apply(FileChange::Add {
                directory: vec![],
                files: vec![
                    AddedFile {
                        name: "memo.txt".into(),
                        data: vec![42],
                    },
                    AddedFile {
                        name: "keep.bin".into(),
                        data: vec![99],
                    },
                ],
            })
            .await
            .unwrap()
            .edit;
        let index = |name: &str| {
            edit.packet
                .files
                .iter()
                .position(|file| file.path.eq_ignore_ascii_case(name))
                .unwrap()
        };
        let config = index("data/config.txt");
        let folder = archive_path_components(&edit.packet.files[config].path)[..1].to_vec();
        edit.directories
            .insert(vec!["draft".into(), "empty".into()]);
        edit.directories.insert(vec!["other".into()]);
        let targets = BTreeSet::from([
            RowSelection::Directory(folder),
            RowSelection::File(config),
            RowSelection::Directory(vec!["draft".into()]),
            RowSelection::File(index("memo.txt")),
        ]);
        assert_eq!(
            selected_file_indices(&edit.packet, &targets).unwrap().len(),
            2
        );
        let result = edit
            .apply(FileChange::DeleteMany { targets })
            .await
            .unwrap();
        assert!(result.packed);
        assert_eq!(
            result.edit.directories,
            BTreeSet::from([vec!["other".to_string()]])
        );
        let kept = loaded(&saved(&result.edit), "Data_Common");
        assert_eq!(kept.files.len(), 1);
        assert!(kept.files[0].path.eq_ignore_ascii_case("keep.bin"));
        assert_eq!(kept.files[0].data, [99]);
    });
}

#[test]
fn deleting_only_virtual_folders_does_not_repack_or_dirty_the_archive() {
    let mut edit = fixture("Data_Common");
    let packet = edit.packet.clone();
    edit.directories = BTreeSet::from([vec!["first".into()], vec!["second".into()]]);
    let targets = edit
        .directories
        .iter()
        .cloned()
        .map(RowSelection::Directory)
        .collect();
    let result = pollster::block_on(edit.apply(FileChange::DeleteMany { targets })).unwrap();
    assert!(!result.packed);
    assert!(result.edit.edits.is_empty());
    assert!(result.edit.directories.is_empty());
    assert!(Arc::ptr_eq(&packet, &result.edit.packet));
}

#[test]
fn rejects_invalid_targets_in_a_file_batch() {
    for target in [
        RowSelection::Packet(0),
        RowSelection::File(usize::MAX),
        RowSelection::Directory(vec![]),
        RowSelection::Directory(vec!["missing".into()]),
    ] {
        let targets = BTreeSet::from([RowSelection::File(0), target]);
        assert!(
            pollster::block_on(fixture("Data_Common").apply(FileChange::DeleteMany { targets }))
                .is_err()
        );
    }
}

#[test]
fn deleting_a_texture_subtree_reindexes_several_local_ids_and_later_packets() {
    pollster::block_on(async {
        let source = fixture_bytes("Textures_768", crate::edit_fixture::wide_preview_bytes());
        let mut folder = archive_path_components(&source.packet.files[0].path);
        folder.pop();
        let wide = loaded(&source.archive, "Preview_Wide");
        let attrs = TextureAttributes {
            width: 4,
            height: 4,
            format: 0,
            pitch: 16,
            ..Default::default()
        };
        let raw = [9, 21, 63, 255].repeat(16);
        let duplicate = source
            .apply(FileChange::AddTexture {
                path: join_archive_path(&folder, "raw.ptx"),
                data: raw.clone(),
                encoding: None,
                attributes: attrs,
            })
            .await
            .unwrap()
            .edit;
        let fresh = duplicate
            .apply(FileChange::AddTexture {
                path: "keep/retained.ptx".into(),
                data: raw.clone(),
                encoding: None,
                attributes: attrs,
            })
            .await
            .unwrap()
            .edit;
        let edited = fresh
            .apply(FileChange::Properties {
                index: 2,
                path: "keep/reviewed.ptx".into(),
                texture: Some(TextureAttributes {
                    width: 2,
                    height: 8,
                    pitch: 8,
                    alpha_format: Some(100),
                    ..attrs
                }),
            })
            .await
            .unwrap()
            .edit;
        assert_eq!(
            edited.archive.packets[wide.record.index]
                .info
                .ptx_before_number,
            3
        );
        let result = edited
            .apply(FileChange::DeleteDirectory { path: folder })
            .await
            .unwrap()
            .edit;
        let rebuilt = saved(&result);
        let file = loaded(&rebuilt, "Textures_768");
        assert_eq!(file.files.len(), 1);
        assert_eq!(file.files[0].data, raw);
        assert!(file.files[0].path.eq_ignore_ascii_case("keep/reviewed.ptx"));
        let local = file.files[0].part1_info.as_ref().unwrap();
        assert_eq!((local.id, local.width, local.height), (0, 2, 8));
        let info = &rebuilt.ptx_infos[0];
        assert_eq!(
            (info.ptx_index, info.pitch, info.alpha_format),
            (0, 8, Some(100))
        );
        let after = loaded(&rebuilt, "Preview_Wide");
        assert_eq!(after.record.info.ptx_before_number, 1);
        assert_eq!(&*after.raw, &*wide.raw);
    });
}

#[test]
fn edits_physical_files_and_keeps_the_logical_manifest_byte_exact() {
    pollster::block_on(async {
        let source = fixture("Data_Common");
        let base_manifest = loaded(&source.archive, "__MANIFESTGROUP__");
        let base = source.packet.clone();
        let edit = source
            .apply(FileChange::Add {
                directory: vec!["data".into()],
                files: vec![AddedFile {
                    name: "extra.txt".into(),
                    data: b"extra bytes".to_vec(),
                }],
            })
            .await
            .unwrap()
            .edit;
        let change = edit
            .apply(FileChange::Rename {
                index: 1,
                name: "reviewed.txt".into(),
            })
            .await
            .unwrap()
            .edit;
        let edit = change
            .apply(FileChange::Replace {
                index: 0,
                data: b"replacement".to_vec(),
            })
            .await
            .unwrap()
            .edit;
        assert_eq!(base.files[0].data, b"original config");
        let rebuilt = saved(&edit);
        let files = loaded(&rebuilt, "Data_Common").files;
        assert!(
            files
                .iter()
                .any(|file| file.path.eq_ignore_ascii_case("data/reviewed.txt")
                    && file.data == b"extra bytes")
        );
        assert!(
            files
                .iter()
                .any(|file| file.path.eq_ignore_ascii_case("data/config.txt")
                    && file.data == b"replacement")
        );
        assert_eq!(
            &*loaded(&rebuilt, "__MANIFESTGROUP__").raw,
            &*base_manifest.raw
        );
        let edited = edit
            .apply(FileChange::Delete { index: 1 })
            .await
            .unwrap()
            .edit;
        assert_eq!(loaded(&saved(&edited), "Data_Common").files.len(), 1);
    });
}

#[test]
fn rejects_invalid_texture_replacements_and_updates_the_table_when_deleting() {
    pollster::block_on(async {
        let edit = fixture("Textures_768");
        let error = edit
            .apply(FileChange::Replace {
                index: 0,
                data: vec![1],
            })
            .await
            .err()
            .expect("invalid payload must be rejected");
        assert!(error.starts_with("替换 PTX 与当前尺寸/格式不匹配"));
        let edit = fixture("Textures_768");
        let edit = edit
            .apply(FileChange::Replace {
                index: 0,
                data: [10, 20, 30, 255].repeat(16),
            })
            .await
            .unwrap()
            .edit;
        assert_eq!(edit.ptx.len(), 1);
        assert_eq!(edit.packet.files[0].data[..4], [10, 20, 30, 255]);
        let edited = edit
            .apply(FileChange::Delete { index: 0 })
            .await
            .unwrap()
            .edit;
        assert!(edited.ptx.is_empty());
        assert_eq!(edited.archive.header.ptx_number, 0);
        let archive = saved(&edited);
        assert!(archive.ptx_infos.is_empty());
        assert!(loaded(&archive, "Textures_768").files.is_empty());
    });
}

#[test]
fn rejects_unrepresentable_file_and_directory_names_without_repacking() {
    for change in [
        FileChange::Rename {
            index: 0,
            name: "測試.txt".into(),
        },
        FileChange::Add {
            directory: vec![],
            files: vec![AddedFile {
                name: "测试.txt".into(),
                data: vec![1],
            }],
        },
        FileChange::CreateDirectory {
            parent: vec![],
            name: "目录".into(),
        },
    ] {
        assert!(pollster::block_on(fixture("Data_Common").apply(change)).is_err());
    }
}

#[test]
fn new_files_keep_display_names_while_the_packet_uses_the_source_key_style() {
    let mut edit = fixture("Data_Common");
    let original = Arc::make_mut(&mut edit.archive);
    for file in Arc::make_mut(&mut original.file_index) {
        file.name_path = file.name_path.to_ascii_uppercase().replace('/', "\\");
    }
    let result = pollster::block_on(edit.apply(FileChange::Add {
        directory: vec!["data".into()],
        files: vec![AddedFile {
            name: "NewName.txt".into(),
            data: vec![12],
        }],
    }))
    .unwrap();
    assert_eq!(
        result.edit.packet.files.last().unwrap().path,
        "data/NewName.txt"
    );
    let (_, directory) = rsb_archive::RsgDirectory::from_packet(&result.edit.packet.raw).unwrap();
    assert!(
        directory
            .entries()
            .iter()
            .any(|item| item.path == r"DATA\NEWNAME.TXT")
    );
    assert!(
        directory
            .entries()
            .iter()
            .any(|item| item.path == r"DATA\CONFIG.TXT")
    );
}

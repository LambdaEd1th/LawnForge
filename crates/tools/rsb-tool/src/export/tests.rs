use super::{native::commit_temp, *};
use crate::archive::editing::{create_empty_packet, repack_packet};
use lawnforge_archive::export::MAX_EXPORT_BYTES;
use std::io::{Read as _, Write as _};

fn sample_packet() -> PacketDocument {
    let empty = create_empty_packet(0, "Review".into(), 4, 0).unwrap();
    repack_packet(
        &empty,
        "Review".into(),
        0,
        vec![rsb_archive::UnpackedFile {
            path: "data/file.txt".into(),
            data: b"archive copy".to_vec(),
            is_part1: false,
            part1_info: None,
        }],
    )
    .unwrap()
}

#[test]
fn physical_zip_reads_unsaved_packet_bytes_and_preserves_original_files() {
    let archive = crate::archive::loader::open_memory(
        "sample.rsb".into(),
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../scripts/ui-tests/fixtures/rsb-sort.rsb"
        ))
        .to_vec(),
    )
    .unwrap();
    let mut snapshot = ArchiveSnapshot::new(archive);
    let original = snapshot.document.read_packet_raw(0).unwrap();
    let mut addition = sample_packet();
    let added = snapshot.document.packets.len();
    addition.record.index = added;
    let changed = editing::record_addition(&mut snapshot.edits, addition);
    let PacketExport::File(single) = pollster::block_on(packet(snapshot.clone(), added)).unwrap();
    assert_eq!(single.name, "Review.rsg");
    assert_eq!(single.bytes().as_ptr(), changed.raw.as_ptr());
    let mut deleted = snapshot.clone();
    deleted.removed.insert(added);
    assert!(matches!(
        pollster::block_on(packet(deleted, added)),
        Err(ExportError::StalePacket)
    ));
    let selected = BTreeSet::from([RowSelection::Packet(0), RowSelection::Packet(added)]);
    let request = Batch::physical(&snapshot, None, &selected).unwrap();
    let out = tempfile::tempdir().unwrap();
    let path = out.path().join(&request.name);
    let result = pollster::block_on(native_zip(request, &path, &AtomicBool::new(false))).unwrap();
    assert!(matches!(
        result,
        Outcome::Saved {
            resources: 2,
            skipped: 0,
            parts: 1
        }
    ));
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    for (name, expected) in [
        (original.0.info.name, original.1.as_slice()),
        ("Review".into(), changed.raw.as_slice()),
    ] {
        let mut bytes = Vec::new();
        zip.by_name(&format!("{name}.rsg"))
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes, expected);
    }
}

#[test]
fn selected_directory_keeps_paths_and_does_not_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let packet = sample_packet();
    let path = vec!["data".to_string()];
    extract_physical_to(dir.path(), &packet, &path).unwrap();
    let file = dir.path().join("data/file.txt");
    assert_eq!(std::fs::read(&file).unwrap(), b"archive copy");
    std::fs::write(&file, b"existing local contents").unwrap();
    assert!(extract_physical_to(dir.path(), &packet, &path).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), b"existing local contents");
}

#[cfg(unix)]
#[test]
fn selected_directory_cannot_escape_through_a_symlink() {
    let destination = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(external.path(), destination.path().join("data")).unwrap();
    assert!(extract_physical_to(destination.path(), &sample_packet(), &["data".into()]).is_err());
    assert!(!external.path().join("file.txt").exists());
}

#[test]
fn browser_parts_split_only_above_the_payload_limit() {
    let limit = 512 * 1024 * 1024;
    assert_eq!(MAX_EXPORT_BYTES, limit);
    assert!(!starts_new_part(0, 0, limit));
    assert!(!starts_new_part(3, limit - 1, 1));
    assert!(!starts_new_part(4, limit, 0));
    assert!(starts_new_part(4, limit, 1));
    assert!(starts_new_part(2, limit - 1, 2));
    assert_eq!(
        part_name("archive-resources.zip", 1),
        "archive-resources.zip"
    );
    assert_eq!(
        part_name("archive-resources.zip", 2),
        "archive-resources-part02.zip"
    );
}

#[test]
fn desktop_zip_streams_extracted_resources_and_reports_skipped_entries() {
    use crate::{
        archive::editing::{PacketEdits, RemovedPackets},
        processing,
        resources::actions,
        resources::catalog::{CatalogData, CatalogInputs},
        resources::{self, MappedResource, MappingState, ResourceEntry},
    };
    pollster::block_on(async {
        let archive = Arc::new(
            processing::open_memory(
                "sample.rsb".into(),
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../scripts/ui-tests/fixtures/rsb-sort.rsb"
                ))
                .to_vec(),
            )
            .await
            .unwrap(),
        );
        let edits = PacketEdits::new();
        let removed = RemovedPackets::new();
        let manifest =
            resources::load_manifests(archive.clone(), edits.clone(), removed.clone()).await;
        let files = resources::physical_files(&archive, &edits, &removed);
        let mut catalog = CatalogData::build(
            manifest,
            CatalogInputs {
                files,
                sizes: Default::default(),
            },
        )
        .catalog;
        let mut indices: Vec<_> = catalog
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| actions::can_extract(row))
            .take(2)
            .map(|(index, _)| index)
            .collect();
        assert_eq!(indices.len(), 2);
        let mut reader = ResourceReader::new(archive, edits, removed);
        let mut expected = Vec::new();
        for &index in &indices {
            expected.push(reader.extract(&catalog.rows[index]).await.unwrap());
        }
        indices.push(catalog.rows.len());
        catalog.rows.push(MappedResource {
            entry: ResourceEntry {
                id: "MISSING".into(),
                path: "missing/file".into(),
                ..Default::default()
            },
            locations: Vec::new(),
            state: MappingState::Missing,
            size: None,
            parent_issue: None,
            search: String::new(),
        });
        let batch = Batch::new(
            Source::Resources(Box::new(reader), Arc::new(catalog)),
            Arc::new(indices),
            "archive-resources.zip".into(),
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("archive-resources.zip");
        let result = native_zip(batch, &path, &AtomicBool::new(false))
            .await
            .unwrap();
        assert!(matches!(
            result,
            Outcome::Saved {
                resources: 2,
                skipped: 1,
                parts: 1
            }
        ));
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
        assert_eq!(zip.len(), 3);
        for file in expected {
            let mut bytes = Vec::new();
            zip.by_name(&file.name)
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            assert_eq!(bytes, *file.bytes);
        }
        let mut issues = String::new();
        zip.by_name("_export-errors.txt")
            .unwrap()
            .read_to_string(&mut issues)
            .unwrap();
        assert!(issues.contains("missing/file"));
    });
}

#[test]
fn cancellation_before_commit_preserves_an_existing_download_and_cleans_the_temp() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("resources.zip");
    std::fs::write(&path, b"previous").unwrap();
    let mut temp = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
    temp.write_all(b"new").unwrap();
    let temporary_path = temp.path().to_owned();
    assert!(!commit_temp(temp, &path, &AtomicBool::new(true)).unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), b"previous");
    assert!(!temporary_path.exists());

    let mut temp = tempfile::NamedTempFile::new_in(directory.path()).unwrap();
    temp.write_all(b"new").unwrap();
    assert!(commit_temp(temp, &path, &AtomicBool::new(false)).unwrap());
    assert_eq!(std::fs::read(path).unwrap(), b"new");
}

#[test]
fn empty_and_overlapping_selections_only_export_existing_files_once() {
    let snapshot = ArchiveSnapshot::new((*crate::edit_fixture::archive()).clone());
    let packet = Arc::new(sample_packet());
    let empty = BTreeSet::from([RowSelection::Directory(vec!["empty".into()])]);
    assert!(matches!(
        Batch::physical(&snapshot, Some(packet.clone()), &empty),
        Err(ExportError::EmptyFolder)
    ));
    let overlap = BTreeSet::from([
        RowSelection::Directory(vec!["data".into()]),
        RowSelection::File(0),
    ]);
    let mut batch = Batch::physical(&snapshot, Some(packet.clone()), &overlap).unwrap();
    assert!(
        pollster::block_on(batch.single_resource())
            .unwrap()
            .is_none()
    );
    assert_eq!(*batch.indices, [0]);
    let file = pollster::block_on(batch.source.read(0)).unwrap();
    assert_eq!(file.leaf_name(), "file.txt");
    assert_eq!(file.bytes().as_ptr(), packet.files[0].data.as_ptr());
}

#[test]
fn empty_or_cancelled_zip_does_not_publish_an_output() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("output.zip");
    std::fs::write(&path, b"previous").unwrap();
    for cancel in [false, true] {
        let batch = Batch::new(
            Source::Files(Arc::new(sample_packet())),
            Arc::new(if cancel { vec![0] } else { vec![] }),
            "output.zip".into(),
        );
        let result = pollster::block_on(native_zip(batch, &path, &AtomicBool::new(cancel)));
        if cancel {
            assert!(matches!(result, Ok(Outcome::Cancelled { parts: 0 })));
        } else {
            assert!(matches!(result, Err(ExportError::NothingToExtract)));
        }
        assert_eq!(std::fs::read(&path).unwrap(), b"previous");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

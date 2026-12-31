//! Lossless edits on a candidate PAK. The caller publishes it only on success.
use lawnforge_archive::{
    NamedBytes,
    editing::{Rename, insertion_indices, normalized, prepare_paths},
};
use pak_archive::{
    EncodeOptions, PakArchive, PakCompression, PakEntry, PakError, PathSeparator,
    validate_entry_for_write,
};
use std::borrow::Cow;

use crate::model::{ps3_default, uses_console_paths};

#[derive(Debug)]
pub enum EditError {
    InvalidName,
    MissingEntry,
    Archive(PakError),
}

impl From<PakError> for EditError {
    fn from(error: PakError) -> Self {
        Self::Archive(error)
    }
}

pub fn validate(archive: &PakArchive) -> Result<(), EditError> {
    archive.validate_for_write()?;
    Ok(())
}

// Both console games fold ASCII case and treat slash variants as the same path.
fn import_key(path: &[u8], options: EncodeOptions) -> Cow<'_, [u8]> {
    let console = uses_console_paths(options.format);
    if !console && (options.path_separator == PathSeparator::Preserve || !path.contains(&b'\\')) {
        return Cow::Borrowed(path);
    }
    Cow::Owned(
        path.iter()
            .map(|&byte| match byte {
                b'\\' => b'/',
                _ if console => byte.to_ascii_uppercase(),
                _ => byte,
            })
            .collect(),
    )
}

pub fn add(
    archive: &mut PakArchive,
    directory: &str,
    mut files: Vec<NamedBytes>,
) -> Result<(), EditError> {
    prepare_paths(directory, &mut files).map_err(|_| EditError::InvalidName)?;
    // Compare original path bytes. Lossy display text is not a file identity.
    let options = archive.options();
    let paths = archive
        .entries()
        .iter()
        .map(|entry| import_key(entry.path().as_bytes(), options));
    let targets = insertion_indices(paths, &files, |path| import_key(path.as_bytes(), options));
    for (&index, file) in targets.iter().zip(&files) {
        validate_entry_for_write(index, file.name.as_bytes(), file.bytes.len() as u64)?;
    }
    let ps3 = ps3_default(options.format);
    for (index, file) in targets.into_iter().zip(files) {
        if index < archive.entries().len() {
            archive.set_entry_data(index, file.bytes)?;
        } else {
            let path = if uses_console_paths(options.format) {
                file.name.replace('/', "\\")
            } else {
                file.name
            };
            let mut entry = PakEntry::new(path, file.bytes);
            if let Some(default) = ps3 {
                entry = entry.with_ps3_compression(default);
            }
            archive.push_entry(entry)?;
        }
    }
    Ok(())
}

pub fn replace(archive: &mut PakArchive, index: usize, bytes: Vec<u8>) -> Result<(), EditError> {
    let entry = archive.entry_at(index).ok_or(EditError::MissingEntry)?;
    validate_entry_for_write(index, entry.path(), bytes.len() as u64)?;
    archive.set_entry_data(index, bytes)?;
    Ok(())
}

pub fn rename(
    archive: &mut PakArchive,
    indices: &[usize],
    rename: Rename<'_>,
) -> Result<(), EditError> {
    // A directory rename may push only its longest descendant over the wire limit.
    let mut changes = Vec::with_capacity(indices.len());
    for &index in indices {
        let entry = archive.entry_at(index).ok_or(EditError::MissingEntry)?;
        let mut path = rename.apply(&normalized(&entry.path().to_string_lossy()));
        if uses_console_paths(archive.options().format) {
            path = path.replace('/', "\\");
        }
        validate_entry_for_write(index, path.as_bytes(), entry.data().len() as u64)?;
        changes.push((index, path));
    }
    for (index, path) in changes {
        archive.rename_entry(index, path)?;
    }
    Ok(())
}

pub fn delete(archive: &mut PakArchive, indices: Vec<usize>) -> Result<(), EditError> {
    archive.remove_entries(indices)?;
    Ok(())
}

pub fn set_options(archive: &mut PakArchive, options: EncodeOptions) -> Result<(), EditError> {
    archive.set_options(options);
    if let Some(default) = ps3_default(options.format) {
        // Attach a method once on conversion. Later changes to the new-file
        // default must not rewrite entries already in the document.
        for index in 0..archive.len() {
            if archive.entries()[index].ps3_compression().is_none() {
                set_storage(archive, index, default)?;
            }
        }
    }
    Ok(())
}

pub fn set_storage(
    archive: &mut PakArchive,
    index: usize,
    method: PakCompression,
) -> Result<(), EditError> {
    archive.set_entry_ps3_compression(index, Some(method))?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use pak_archive::{PakCompression, PakFormat, PakPath, PakTimestamp};

    fn flat() -> PakArchive {
        PakArchive::new(
            EncodeOptions {
                format: PakFormat::pc(PakCompression::None),
                ..Default::default()
            },
            vec![
                PakEntry::new(PakPath::new(b"raw-\xff".to_vec()), [1]),
                PakEntry::new("saved", [2]).with_popcap_time(116_444_736_000_000_001),
            ],
        )
        .unwrap()
    }

    fn file(name: &str, value: u8) -> NamedBytes {
        NamedBytes {
            name: name.into(),
            bytes: vec![value],
        }
    }

    #[test]
    fn batch_matches_raw_paths_and_preserves_existing_timestamps() {
        let mut archive = flat();
        add(
            &mut archive,
            "",
            vec![file("raw-�", 3), file("saved", 4), file("saved", 5)],
        )
        .unwrap();
        assert_eq!(archive.entries().len(), 3);
        assert_eq!(archive.entry(b"raw-\xff").unwrap().data(), [1]);
        assert_eq!(archive.entry("raw-�").unwrap().data(), [3]);
        let saved = archive.entry("saved").unwrap();
        assert_eq!(saved.data(), [5]);
        assert_eq!(
            saved.timestamp(),
            PakTimestamp::PopCap(116_444_736_000_000_001)
        );
    }

    #[test]
    fn xbox_imports_use_game_paths_without_duplicating_existing_entries() {
        for format in [
            PakFormat::xbox360(PakCompression::None),
            PakFormat::xbox360_xctd(),
        ] {
            let mut archive = PakArchive::new(
                EncodeOptions {
                    format,
                    ..Default::default()
                },
                vec![PakEntry::new(r"Images\Grid.ptx", [1]).with_popcap_time(99)],
            )
            .unwrap();
            add(
                &mut archive,
                "Images",
                vec![file("GRID.PTX", 2), file("new.bin", 3), file("NEW.BIN", 4)],
            )
            .unwrap();
            assert_eq!(archive.len(), 2);
            assert_eq!(archive.entry(r"Images\Grid.ptx").unwrap().data(), [2]);
            assert_eq!(archive.entry(r"Images\new.bin").unwrap().data(), [4]);
            rename(
                &mut archive,
                &[0],
                Rename::new(None, "renamed.ptx").unwrap(),
            )
            .unwrap();
            let saved = pak_archive::to_bytes(&archive).unwrap();
            let reopened = pak_archive::from_bytes(&saved).unwrap();
            assert_eq!(reopened.options().format, format);
            let entry = reopened.entry(r"Images\renamed.ptx").unwrap();
            assert_eq!(entry.timestamp(), PakTimestamp::PopCap(99));
            assert!(entry.ps3_compression().is_none());
        }
    }

    #[test]
    fn importing_into_an_all_zlib_console_pak_replaces_the_backslash_path() {
        use PakCompression::Zlib;
        let pak = PakArchive::new(
            EncodeOptions {
                format: PakFormat::ps3(Zlib),
                ..Default::default()
            },
            vec![PakEntry::new(r"data\file", [1]).with_popcap_time(123)],
        )
        .unwrap();
        let mut archive = pak_archive::from_bytes(&pak_archive::to_bytes(&pak).unwrap()).unwrap();
        assert_eq!(archive.options().format, PakFormat::xbox360(Zlib));
        assert_eq!(
            crate::model::document_format_label(&archive),
            "Xbox 360 / PS3 · zlib"
        );
        add(&mut archive, "data", vec![file("file", 2)]).unwrap();
        assert_eq!(archive.len(), 1);
        let entry = archive.entry(r"data\file").unwrap();
        assert_eq!(entry.data(), [2]);
        assert_eq!(entry.timestamp(), PakTimestamp::PopCap(123));
        let mut options = archive.options();
        options.format = PakFormat::ps3(Zlib);
        set_options(&mut archive, options).unwrap();
        assert_eq!(crate::model::document_format_label(&archive), "PS3 · PvZ");
        set_storage(&mut archive, 0, PakCompression::None).unwrap();
        let raw = pak_archive::from_bytes(&pak_archive::to_bytes(&archive).unwrap()).unwrap();
        assert_eq!(raw.options().format, PakFormat::ps3(PakCompression::None));
        assert_eq!(raw.entry(r"data\file").unwrap().data(), [2]);
    }

    #[test]
    fn ps3_imports_match_backslashes_and_preserve_case_time_and_storage() {
        use PakCompression::{None as Raw, Zlib};
        let mut archive = PakArchive::new(
            EncodeOptions {
                format: PakFormat::ps3(Zlib),
                ..Default::default()
            },
            vec![
                PakEntry::new(r"Data\Test.xml", b"before")
                    .with_popcap_time(123)
                    .with_ps3_compression(Raw),
            ],
        )
        .unwrap();
        add(
            &mut archive,
            "Data",
            vec![file("test.XML", 1), file("new", 2), file("NEW", 3)],
        )
        .unwrap();
        assert_eq!(archive.len(), 2);
        assert_eq!(archive.entry(r"Data\Test.xml").unwrap().data(), [1]);
        assert_eq!(archive.entry(r"Data\new").unwrap().data(), [3]);
        let options = EncodeOptions {
            format: PakFormat::ps3(Raw),
            ..archive.options()
        };
        set_options(&mut archive, options).unwrap();
        add(&mut archive, "Data", vec![file("later", 4)]).unwrap();
        rename(&mut archive, &[0], Rename::new(None, "renamed").unwrap()).unwrap();
        let actual = pak_archive::from_bytes(&pak_archive::to_bytes(&archive).unwrap()).unwrap();
        assert_eq!(
            actual.entry(r"Data\renamed").unwrap().timestamp(),
            PakTimestamp::PopCap(123)
        );
        for (index, expected) in [Raw, Zlib, Raw].into_iter().enumerate() {
            assert_eq!(actual.entry_flat_compression(index), Some(expected));
        }
    }

    #[test]
    fn ps3_conversion_freezes_the_initial_method_and_preserves_other_formats() {
        use PakCompression::{None as Raw, Zlib};
        let mut archive = flat();
        for default in [Raw, Zlib] {
            let options = EncodeOptions {
                format: PakFormat::ps3(default),
                ..archive.options()
            };
            set_options(&mut archive, options).unwrap();
        }
        assert_eq!(archive.entry_flat_compression(0), Some(Raw));
        set_storage(&mut archive, 1, Zlib).unwrap();
        let decoded = pak_archive::from_bytes(&pak_archive::to_bytes(&archive).unwrap()).unwrap();
        assert_eq!(decoded.entry_flat_compression(0), Some(Raw));
        assert_eq!(decoded.entry_flat_compression(1), Some(Zlib));
        assert_eq!(decoded.entries()[0].path().as_bytes(), b"raw-\xff");
    }

    #[test]
    fn invalid_batch_does_not_replace_earlier_files() {
        let mut archive = flat();
        let input = vec![file("saved", 3), file("../invalid", 4)];
        assert!(matches!(
            add(&mut archive, "", input),
            Err(EditError::InvalidName)
        ));
        assert_eq!(archive.entry("saved").unwrap().data(), [2]);
    }

    #[test]
    fn checks_all_encoded_path_lengths_before_editing() {
        let mut archive = flat();
        let original = archive.clone();
        let too_long = "箱".repeat(86);
        assert!(add(&mut archive, "", vec![file("saved", 8), file(&too_long, 9)]).is_err());
        assert_eq!(archive, original);
        assert!(rename(&mut archive, &[1], Rename::new(None, &too_long).unwrap()).is_err());
        assert_eq!(archive, original);
        assert!(delete(&mut archive, vec![0, 0, 2]).is_err());
        assert_eq!(archive, original);
        add(&mut archive, "", vec![file(&"箱".repeat(85), 7)]).unwrap();
        validate(&archive).unwrap();
    }

    #[test]
    fn directory_rename_checks_the_last_descendant_before_changing_the_first() {
        let mut archive = PakArchive::new(
            EncodeOptions::default(),
            vec![
                PakEntry::new("a/small", [3]),
                PakEntry::new(format!("a/{}", "b".repeat(250)), [4]),
            ],
        )
        .unwrap();
        let original = archive.clone();
        assert!(
            rename(
                &mut archive,
                &[0, 1],
                Rename::new(Some("a"), "longer").unwrap()
            )
            .is_err()
        );
        assert_eq!(archive, original);
    }

    #[test]
    fn renaming_an_implicit_folder_keeps_payloads_and_timestamps() {
        let mut archive = PakArchive::new(
            EncodeOptions::default(),
            vec![
                PakEntry::new("assets/sound", [1]).with_popcap_time(22),
                PakEntry::new("assets/fx/other", [2]),
                PakEntry::new("keep", []),
            ],
        )
        .unwrap();
        rename(
            &mut archive,
            &[0, 1],
            Rename::new(Some("assets"), "audio").unwrap(),
        )
        .unwrap();
        let renamed = archive.entry("audio/sound").unwrap();
        assert_eq!(renamed.timestamp(), PakTimestamp::PopCap(22));
        assert_eq!(renamed.data(), [1]);
        assert_eq!(archive.entry("audio/fx/other").unwrap().data(), [2]);
        delete(&mut archive, vec![1, 0, 1]).unwrap();
        assert_eq!(archive.len(), 1);
        assert_eq!(archive.entries()[0].path().as_bytes(), b"keep");
    }
}

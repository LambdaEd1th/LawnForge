//! Lossless edits on a candidate PAK. The caller publishes it only on success.
use lawnforge_archive::{
    NamedBytes,
    editing::{Rename, component, insertion_indices, join, normalized, prepare_paths},
};
use pak_archive::{
    EncodeOptions, MetadataConversion, PakArchive, PakEntry, PakEntryKind, PakError, PakFormat,
};

#[derive(Debug)]
pub enum EditError {
    InvalidName,
    MissingEntry,
    FlatDirectory,
    Conversion(PakError),
    Archive(PakError),
}

impl From<PakError> for EditError {
    fn from(error: PakError) -> Self {
        Self::Archive(error)
    }
}

pub fn validate(archive: &PakArchive) -> Result<(), EditError> {
    archive.validate()?;
    Ok(())
}

pub fn add(
    archive: &mut PakArchive,
    directory: &str,
    mut files: Vec<NamedBytes>,
) -> Result<(), EditError> {
    prepare_paths(directory, &mut files).map_err(|_| EditError::InvalidName)?;
    // Compare original path bytes. Lossy display text is not a file identity.
    let targets = insertion_indices(
        archive
            .entries()
            .iter()
            .map(|entry| entry.path().as_bytes()),
        &files,
        str::as_bytes,
    );
    for (index, file) in targets.into_iter().zip(files) {
        if index < archive.entries().len() {
            archive.replace_entry_data(index, file.bytes)?;
        } else {
            archive.push_entry(PakEntry::new(file.name, file.bytes))?;
        }
    }
    Ok(())
}

pub fn add_folder(archive: &mut PakArchive, directory: &str, name: &str) -> Result<(), EditError> {
    if !matches!(archive.options().format, PakFormat::TvZip { .. }) {
        return Err(EditError::FlatDirectory);
    }
    let name = component(name).map_err(|_| EditError::InvalidName)?;
    archive.push_entry(PakEntry::directory(join(directory, name)))?;
    Ok(())
}

pub fn replace(archive: &mut PakArchive, index: usize, bytes: Vec<u8>) -> Result<(), EditError> {
    archive.replace_entry_data(index, bytes)?;
    Ok(())
}

pub fn rename(
    archive: &mut PakArchive,
    indices: &[usize],
    rename: Rename<'_>,
) -> Result<(), EditError> {
    for &index in indices {
        let entry = archive.entry_at(index).ok_or(EditError::MissingEntry)?;
        let mut path = rename.apply(&normalized(&entry.path().to_string_lossy()));
        if entry.kind() == PakEntryKind::Directory {
            path.push('/');
        }
        archive.rename_entry(index, path)?;
    }
    validate(archive)
}

pub fn delete(archive: &mut PakArchive, mut indices: Vec<usize>) -> Result<(), EditError> {
    // PAK keys are positions. Remove each position only once, back to front.
    indices.sort_unstable();
    indices.dedup();
    for index in indices.into_iter().rev() {
        archive.remove_entry(index)?;
    }
    Ok(())
}

pub fn set_options(archive: &mut PakArchive, options: EncodeOptions) -> Result<(), EditError> {
    archive
        .set_options(options, MetadataConversion::RejectLossy)
        .map_err(EditError::Conversion)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use pak_archive::{PakCompression, PakPath, PakTimestamp, ZipCompression, ZipEntryMetadata};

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
    fn invalid_batch_does_not_replace_earlier_files() {
        let mut archive = flat();
        let input = vec![file("saved", 3), file("../invalid", 4)];
        assert!(matches!(
            add(&mut archive, "", input),
            Err(EditError::InvalidName)
        ));
        assert_eq!(archive.entry("saved").unwrap().data(), [2]);
        assert!(matches!(
            add_folder(&mut archive, "", "empty"),
            Err(EditError::FlatDirectory)
        ));
    }

    #[test]
    fn renamed_zip_folders_preserve_directory_markers_and_entry_metadata() {
        let mut metadata = ZipEntryMetadata::new(ZipCompression::Stored);
        metadata.set_comment("preserved");
        let mut archive = PakArchive::new(
            EncodeOptions {
                format: PakFormat::TvZip {
                    compression: ZipCompression::Stored,
                },
                ..Default::default()
            },
            vec![
                PakEntry::directory("assets"),
                PakEntry::new("assets/sound", [1])
                    .with_zip_metadata(Some((43_219, 0)), metadata.clone()),
            ],
        )
        .unwrap();
        rename(
            &mut archive,
            &[0, 1],
            Rename::new(Some("assets"), "audio").unwrap(),
        )
        .unwrap();
        assert_eq!(archive.entries()[0].path().as_bytes(), b"audio/");
        assert_eq!(
            archive.entry("audio/sound").unwrap().zip_metadata(),
            Some(&metadata)
        );
        add_folder(&mut archive, "", "keep").unwrap();
        delete(&mut archive, vec![1, 0, 1]).unwrap();
        assert_eq!(archive.entries().len(), 1);
        assert_eq!(archive.entries()[0].path().as_bytes(), b"keep/");
    }
}

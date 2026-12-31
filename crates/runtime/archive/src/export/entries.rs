use std::{collections::BTreeSet, path::PathBuf};

use super::exceeds_limit;
use crate::ZipRequest;

/// Validate the entire list before writing any files. Paths are already
/// normalized by the source format. File bodies stay borrowed until dispatch.
pub struct Entries<'a>(Vec<(PathBuf, &'a [u8])>);

impl<'a> Entries<'a> {
    pub fn new(entries: Vec<(PathBuf, &'a [u8])>) -> Result<Self, PathBuf> {
        let mut names = BTreeSet::new();
        for (path, _) in &entries {
            if !names.insert(path) {
                return Err(path.clone());
            }
        }
        Ok(Self(entries))
    }

    /// Single-download formats must fit in the browser budget as a whole.
    pub fn into_zip(self, deflate: bool) -> Option<ZipRequest<&'a serde_bytes::Bytes>> {
        let mut used = 0;
        let mut entries = Vec::with_capacity(self.0.len());
        for (path, data) in self.0 {
            if exceeds_limit(used, data.len()) {
                return None;
            }
            used += data.len();
            let name = path.to_string_lossy().replace('\\', "/");
            entries.push((name, Some(serde_bytes::Bytes::new(data))));
        }
        Some(ZipRequest { deflate, entries })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn write_to(self, directory: &super::Directory) -> Result<usize, super::DirectoryError> {
        let count = self.0.len();
        for (path, data) in self.0 {
            directory.write(&path, data)?;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::MAX_EXPORT_BYTES;

    #[test]
    fn rejects_duplicate_output_paths_before_dispatch() {
        let result = Entries::new(vec![("a/b".into(), b"1"), ("a/b".into(), b"2")]);
        assert!(matches!(result, Err(path) if path == std::path::Path::new("a/b")));
    }

    #[test]
    fn counts_payloads_without_overflow_and_borrows_zip_entries() {
        assert!(!exceeds_limit(MAX_EXPORT_BYTES - 1, 1));
        assert!(exceeds_limit(MAX_EXPORT_BYTES, 1));
        assert!(exceeds_limit(1, usize::MAX));
        let bytes = [4u8; 16];
        for deflate in [true, false] {
            let request = Entries::new(vec![(r"data\entry".into(), &bytes)])
                .unwrap()
                .into_zip(deflate)
                .unwrap();
            assert_eq!(request.deflate, deflate);
            assert_eq!(request.entries[0].0, "data/entry");
            assert_eq!(request.entries[0].1.unwrap().as_ptr(), bytes.as_ptr());
        }
    }
}

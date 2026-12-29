//! Portable member names and case-insensitive collision resolution.
use std::collections::HashSet;

use rton_editor_core::{BatchExportMode, batch_output_path};

fn archive_entry_path(source: &str, mode: BatchExportMode) -> Result<String, String> {
    let path = source.replace('\\', "/");
    if !path.split('/').all(portable_component) {
        return Err("The file path cannot be stored safely in a portable ZIP".into());
    }
    // Handle a dot-only stem using the shared fallback, without moving the
    // resulting member out of the selected file's relative directory.
    let (dir, name) = path
        .rsplit_once('/')
        .map_or(("", path.as_str()), |(dir, name)| (dir, name));
    let output = batch_output_path(name, mode);
    if !portable_component(&output) {
        return Err("The output path cannot be stored safely in a portable ZIP".into());
    }
    Ok(if dir.is_empty() {
        output
    } else {
        format!("{dir}/{output}")
    })
}

fn portable_component(segment: &str) -> bool {
    if segment.is_empty()
        || segment.ends_with(['.', ' '])
        || segment
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return false;
    }
    let stem = segment
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|s| {
                matches!(
                    s,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
}

#[derive(Default)]
pub struct ArchivePaths {
    files: HashSet<String>,
    dirs: HashSet<String>,
}

impl ArchivePaths {
    pub fn next_path(&self, source: &str, mode: BatchExportMode) -> Result<String, String> {
        self.choose(&archive_entry_path(source, mode)?)
    }

    pub fn exported(&self) -> usize {
        self.files.len()
    }

    fn choose(&self, path: &str) -> Result<String, String> {
        let canonical = path.to_lowercase();
        if parents(&canonical).any(|parent| self.files.contains(parent)) {
            return Err("A ZIP directory conflicts with a file already exported".into());
        }
        let in_use = |path: &str| self.files.contains(path) || self.dirs.contains(path);
        if !in_use(&canonical) {
            return Ok(path.to_owned());
        }
        let (stem, extension) = path
            .rsplit_once('.')
            .ok_or("Missing ZIP member extension")?;
        for number in 2..=u16::MAX as u32 + 1 {
            let candidate = format!("{stem}-{number}.{extension}");
            if !in_use(&candidate.to_lowercase()) {
                return Ok(candidate);
            }
        }
        Err("Too many ZIP members with the same name".into())
    }

    /// Only successful pushes reserve a ZIP path. Failed items may be retried.
    pub fn record(&mut self, path: &str) {
        let canonical = path.to_lowercase();
        self.dirs.extend(parents(&canonical).map(str::to_owned));
        self.files.insert(canonical);
    }
}

fn parents(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(index, _)| &path[..index])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_paths_keep_relative_directories_and_reject_unsafe_names() {
        assert_eq!(
            archive_entry_path("folder\\.toml", BatchExportMode::Json).unwrap(),
            "folder/rton.json"
        );
        assert_eq!(
            archive_entry_path("a.b/sub/leaf.yml", BatchExportMode::Yaml).unwrap(),
            "a.b/sub/leaf.yaml"
        );
        for bad in [
            "/absolute.json",
            "a/../escape.json",
            "a//file.json",
            "C:\\file.json",
            "dir/nul.toml",
            "a/./file.json",
            "bad\u{0000}name",
            "name.json:ads",
        ] {
            assert!(
                archive_entry_path(bad, BatchExportMode::Json).is_err(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn zip_names_do_not_overwrite_case_folded_entries_or_directories() {
        let mut paths = ArchivePaths::default();
        paths.record("root/level.json");
        paths.record("root/forest.json/item.json");
        assert_eq!(
            paths.choose("root/Level.json").unwrap(),
            "root/Level-2.json"
        );
        assert_eq!(
            paths.choose("root/forest.json").unwrap(),
            "root/forest-2.json"
        );
        assert!(paths.choose("root/level.json/nested.json").is_err());
        assert_eq!(
            paths.choose("root/level-2.json").unwrap(),
            "root/level-2.json",
            "failed or planned entries must not reserve names"
        );
    }
}

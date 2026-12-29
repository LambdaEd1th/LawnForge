//! Path operations shared by the PAK and DZip editors. The format chooses
//! how to compare file names. Browser selections and localization stay in the app.
use std::{collections::HashMap, hash::Hash};

use super::NamedBytes;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidName;

pub fn component(name: &str) -> Result<&str, InvalidName> {
    let name = name.trim();
    if name.is_empty() || matches!(name, "." | "..") || name.contains(['/', '\\', '\0']) {
        return Err(InvalidName);
    }
    Ok(name)
}

pub fn normalized(path: &str) -> String {
    let mut result = String::with_capacity(path.len());
    for part in path.split(['/', '\\']).filter(|part| !part.is_empty()) {
        if !result.is_empty() {
            result.push('/');
        }
        result.push_str(part);
    }
    result
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(root, _)| root)
}

pub fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub fn join(directory: &str, name: &str) -> String {
    if directory.is_empty() {
        name.into()
    } else {
        format!("{directory}/{name}")
    }
}

/// Validate the whole batch before either editor touches its entries.
pub fn prepare_paths(directory: &str, files: &mut [NamedBytes]) -> Result<(), InvalidName> {
    for file in files {
        file.name = join(directory, component(&file.name)?);
    }
    Ok(())
}

/// Renaming a folder changes its own component and preserves every descendant.
#[derive(Clone, Copy)]
pub struct Rename<'a> {
    directory: Option<&'a str>,
    name: &'a str,
}

impl<'a> Rename<'a> {
    pub fn new(directory: Option<&'a str>, name: &'a str) -> Result<Self, InvalidName> {
        Ok(Self {
            directory,
            name: component(name)?,
        })
    }

    pub fn apply(self, path: &str) -> String {
        if let Some(directory) = self.directory {
            let prefix = join(parent(directory), self.name);
            let suffix = path.strip_prefix(directory).unwrap_or_default();
            format!("{prefix}{suffix}")
        } else {
            join(parent(path), self.name)
        }
    }
}

/// Plan replacements against the original list in one pass. Only index the
/// incoming paths. For duplicates the first spelling and last payload win.
pub fn insertion_indices<'a, K: Eq + Hash>(
    existing: impl ExactSizeIterator<Item = K>,
    files: &'a [NamedBytes],
    key: impl Fn(&'a str) -> K,
) -> Vec<usize> {
    let mut next = existing.len();
    let mut targets: HashMap<K, Option<usize>> =
        files.iter().map(|file| (key(&file.name), None)).collect();
    let mut missing = targets.len();
    for (index, path) in existing.enumerate() {
        if let Some(slot @ None) = targets.get_mut(&path) {
            *slot = Some(index);
            missing -= 1;
            if missing == 0 {
                break;
            }
        }
    }
    files
        .iter()
        .map(|file| {
            let slot = targets.get_mut(&key(&file.name)).expect("indexed input");
            *slot.get_or_insert_with(|| {
                let index = next;
                next += 1;
                index
            })
        })
        .collect()
}

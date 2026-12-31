use std::{
    fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExistingFile {
    Replace,
    Refuse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectoryLinks {
    Reject,
    WithinRoot,
}

#[derive(Debug)]
pub enum DirectoryError {
    UnsafePath(PathBuf),
    Symlink(PathBuf),
    Outside(PathBuf),
    Conflict(PathBuf),
    Create(PathBuf, io::Error),
    Access(PathBuf, io::Error),
    Save(PathBuf, io::Error),
    Detail(String),
}

/// An export root selected by the user. Only intermediate directories may
/// resolve to links. The final name is never followed or written in place.
pub struct Directory {
    root: PathBuf,
    existing: ExistingFile,
    links: DirectoryLinks,
}

impl Directory {
    pub fn open(
        root: &Path,
        existing: ExistingFile,
        links: DirectoryLinks,
    ) -> Result<Self, DirectoryError> {
        let root = root
            .canonicalize()
            .map_err(|e| DirectoryError::Access(root.into(), e))?;
        if !root.is_dir() {
            return Err(DirectoryError::Conflict(root));
        }
        Ok(Self {
            root,
            existing,
            links,
        })
    }

    pub fn write(&self, relative: &Path, bytes: &[u8]) -> Result<(), DirectoryError> {
        let target = self.target(relative)?;
        match self.existing {
            ExistingFile::Replace => {
                super::write_atomic(&target, bytes).map_err(DirectoryError::Detail)
            }
            ExistingFile::Refuse => {
                // Check for collisions at publication, including files created
                // after the directory walk. The temp cleans up on every error.
                let save = |error| DirectoryError::Save(target.clone(), error);
                let parent = target
                    .parent()
                    .ok_or_else(|| DirectoryError::UnsafePath(relative.into()))?;
                let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(save)?;
                temp.write_all(bytes).map_err(save)?;
                temp.persist_noclobber(&target).map_err(|e| save(e.error))?;
                Ok(())
            }
        }
    }

    fn target(&self, relative: &Path) -> Result<PathBuf, DirectoryError> {
        use DirectoryError::*;
        let mut components = relative.components();
        let Some(Component::Normal(name)) = components.next_back() else {
            return Err(UnsafePath(relative.into()));
        };
        if !components
            .clone()
            .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(UnsafePath(relative.into()));
        }
        let mut target = self.root.clone();
        for component in components {
            target.push(component);
            match target.symlink_metadata() {
                Ok(meta) if meta.is_symlink() && self.links == DirectoryLinks::Reject => {
                    return Err(Symlink(target));
                }
                Ok(_) => {
                    let resolved = target
                        .canonicalize()
                        .map_err(|e| Access(target.clone(), e))?;
                    if !resolved.starts_with(&self.root) {
                        return Err(Outside(target));
                    }
                    if !resolved.is_dir() {
                        return Err(Conflict(target));
                    }
                    target = resolved;
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    fs::create_dir(&target).map_err(|e| Create(target.clone(), e))?;
                }
                Err(e) => return Err(Access(target, e)),
            }
        }
        target.push(name);
        if self.existing == ExistingFile::Replace {
            match target.symlink_metadata() {
                Ok(meta) if meta.is_symlink() => return Err(Symlink(target)),
                Ok(meta) if !meta.is_file() => return Err(Conflict(target)),
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(Access(target, e)),
                _ => {}
            }
        }
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::Entries;

    #[test]
    fn empty_and_invalid_paths_leave_the_root_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let out =
            Directory::open(dir.path(), ExistingFile::Replace, DirectoryLinks::Reject).unwrap();
        assert_eq!(Entries::new(vec![]).unwrap().write_to(&out).unwrap(), 0);
        for name in ["", ".", "../escape", "folder/../file", "/file"] {
            assert!(matches!(
                out.write(Path::new(name), b""),
                Err(DirectoryError::UnsafePath(_))
            ));
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn only_replace_can_overwrite_files_and_both_clean_up() {
        let dir = tempfile::tempdir().unwrap();
        let name = Path::new("folder/file.txt");
        let first =
            Directory::open(dir.path(), ExistingFile::Refuse, DirectoryLinks::WithinRoot).unwrap();
        first.write(name, b"original").unwrap();
        assert!(matches!(
            first.write(name, b"other"),
            Err(DirectoryError::Save(_, _))
        ));
        assert_eq!(fs::read(dir.path().join(name)).unwrap(), b"original");
        let replace =
            Directory::open(dir.path(), ExistingFile::Replace, DirectoryLinks::Reject).unwrap();
        replace.write(name, b"updated").unwrap();
        assert_eq!(fs::read(dir.path().join(name)).unwrap(), b"updated");
        assert_eq!(fs::read_dir(dir.path().join("folder")).unwrap().count(), 1);
        assert!(matches!(
            replace.write(Path::new("folder"), b""),
            Err(DirectoryError::Conflict(_))
        ));
        assert!(matches!(
            replace.write(&name.join("nested"), b""),
            Err(DirectoryError::Conflict(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn internal_directory_links_require_opt_in_and_final_links_are_never_followed() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("data")).unwrap();
        symlink("data", dir.path().join("alias")).unwrap();
        symlink(other.path(), dir.path().join("outside")).unwrap();
        symlink(other.path().join("target"), dir.path().join("leaf")).unwrap();
        for (policy, links) in [
            (ExistingFile::Replace, DirectoryLinks::Reject),
            (ExistingFile::Refuse, DirectoryLinks::WithinRoot),
        ] {
            let out = Directory::open(dir.path(), policy, links).unwrap();
            assert_eq!(
                out.write(Path::new("alias/file"), b"ok").is_ok(),
                links == DirectoryLinks::WithinRoot
            );
            assert!(out.write(Path::new("outside/file"), b"").is_err());
            assert!(out.write(Path::new("leaf"), b"").is_err());
        }
        assert_eq!(fs::read(dir.path().join("data/file")).unwrap(), b"ok");
        assert_eq!(fs::read_dir(other.path()).unwrap().count(), 0);
        assert!(dir.path().join("leaf").is_symlink());
    }
}

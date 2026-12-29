#[cfg(any(unix, test))]
use std::fs;
use std::{
    borrow::Cow,
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};

/// Resolve links only for a file the user selected. A dangling link stays
/// untouched. Paths from archive entries must go straight to `write_atomic`
/// after validation and are never resolved through this helper.
pub fn document_target(path: &Path) -> Result<Cow<'_, Path>, String> {
    if path.is_symlink() {
        path.canonicalize()
            .map(Cow::Owned)
            .map_err(|error| format!("{}: {error}", path.display()))
    } else {
        Ok(Cow::Borrowed(path))
    }
}

/// Stage a whole file without copying the caller's buffer.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_verified(
        path,
        |writer| writer.write_all(bytes).map_err(|error| error.to_string()),
        |_| Ok(()),
    )
}

/// The temporary file owns cleanup on every early exit, including verification,
/// flush and replacement failures. Keep large archive writes streaming.
pub fn write_verified<T>(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<&File>) -> Result<(), String>,
    verify: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let report = |error: io::Error| format!("{}: {error}", path.display());
    let temp = stage(path).map_err(report)?;
    {
        let mut writer = BufWriter::new(temp.as_file());
        write(&mut writer)?;
        writer.flush().map_err(report)?;
    }
    let verified = verify(temp.path())?;
    temp.as_file().sync_all().map_err(report)?;
    temp.persist(path).map_err(|error| report(error.error))?;
    Ok(verified)
}

fn stage(path: &Path) -> io::Result<tempfile::NamedTempFile> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let existing = match path.symlink_metadata() {
        Ok(meta) => {
            // Renaming only needs directory access on Unix. Respect the same
            // file access restrictions as a write, without truncating it.
            if !meta.is_file() || meta.permissions().readonly() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            File::options().write(true).open(path)?;
            Some(meta.permissions())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let mut builder = tempfile::Builder::new();
    builder.prefix(".lawnforge-").suffix(".tmp");
    #[cfg(unix)]
    if existing.is_none() {
        use std::os::unix::fs::PermissionsExt;
        // New documents use the normal creation mode subject to the umask.
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let temp = builder.tempfile_in(parent)?;
    if let Some(permissions) = existing {
        #[cfg(unix)]
        let permissions = {
            use std::os::unix::fs::PermissionsExt;
            fs::Permissions::from_mode(permissions.mode() & 0o777)
        };
        temp.as_file().set_permissions(permissions)?;
    }
    Ok(temp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_flushed_bytes_before_replacing_the_document() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("document.rton");
        write_atomic(&path, b"original").unwrap();
        let length = write_verified(
            &path,
            |writer| {
                writer.write_all(b"new").unwrap();
                Ok(())
            },
            |temporary| {
                assert_eq!(temporary.parent(), path.parent());
                assert_eq!(fs::read(&path).unwrap(), b"original");
                assert_eq!(fs::read(temporary).unwrap(), b"new");
                Ok(3)
            },
        )
        .unwrap();
        assert_eq!(length, 3);
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_write_or_verification_preserves_original_and_removes_temporary() {
        for fail_write in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("saved.pam");
            let old = [b'A'; 8192];
            fs::write(&path, old).unwrap();
            let result = write_verified(
                &path,
                |writer| {
                    writer.write_all(&[b'B'; 4096]).unwrap();
                    writer.flush().unwrap();
                    if fail_write {
                        return Err("write failed".into());
                    }
                    Ok(())
                },
                |_| Err::<(), _>("verification failed".into()),
            );
            assert_eq!(
                result.unwrap_err(),
                if fail_write {
                    "write failed"
                } else {
                    "verification failed"
                }
            );
            assert_eq!(fs::read(&path).unwrap(), old);
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn failed_replacement_removes_the_staged_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("target");
        let result = write_verified(
            &path,
            |_| Ok(()),
            |_| {
                fs::create_dir(&path).unwrap();
                Ok(())
            },
        );
        assert!(result.is_err());
        assert!(path.is_dir());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn preserves_permissions_and_rejects_read_only_or_indirect_destinations() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("private");
        let link = dir.path().join("link");
        fs::write(&path, b"private").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        write_atomic(&path, b"updated").unwrap();
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o640);
        symlink(&path, &link).unwrap();
        assert!(write_atomic(&link, b"indirect").is_err());
        assert!(link.is_symlink());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(write_atomic(&path, b"read only").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"updated");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}

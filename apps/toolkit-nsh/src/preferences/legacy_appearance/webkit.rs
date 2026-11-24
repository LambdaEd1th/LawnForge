use rusqlite::{Connection, OpenFlags};
use std::{
    fs,
    io::{self, Read},
    path::Path,
    time::SystemTime,
};

const OLD_DB: &str = "dioxus_index.html_0.localstorage";
const MAX_BYTES: u64 = 8 * 1024 * 1024;

#[cfg(any(target_os = "linux", test))]
pub(super) fn linux<T>(data_home: &Path, key: &str, decode: fn(&[u8]) -> Option<T>) -> Option<T> {
    // The released Linux executable's name is used as WebKitGTK's data dir.
    query(
        &data_home
            .join("pvz-toolkit")
            .join("localstorage")
            .join(OLD_DB),
        key,
        decode,
    )
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn macos<T>(home: &Path, key: &str, decode: fn(&[u8]) -> Option<T>) -> Option<T> {
    let webkit = home.join("Library/WebKit");
    ["io.github.lambdaed1th.pvz-toolkit", "pvz-toolkit"]
        .into_iter()
        .find_map(|name| macos_store(&webkit.join(name).join("WebsiteData"), key, decode))
}

#[cfg(any(target_os = "macos", test))]
const ORIGIN: &[u8] = b"\x06\0\0\0\x01dioxus\x0a\0\0\0\x01index.html\0";

#[cfg(any(target_os = "macos", test))]
fn macos_store<T>(store: &Path, key: &str, decode: fn(&[u8]) -> Option<T>) -> Option<T> {
    // WebKit's partitioned layout uses a salted hash for the first-party
    // origin and repeats it for its own storage. Read the sidecar before
    // selecting a database so other sites in the old app are excluded.
    let hashed = fs::read_dir(store.join("Default"))
        .ok()
        .into_iter()
        .flatten()
        .take(64)
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name();
            let id = name.to_str()?;
            if !entry.file_type().ok()?.is_dir()
                || id.len() != 43
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return None;
            }
            let origin_dir = entry.path().join(name);
            let sidecar = origin_dir.join("origin");
            if regular_file(&sidecar).ok()?.len() != (2 * ORIGIN.len()) as u64 {
                return None;
            }
            let origin = fs::read(sidecar).ok()?;
            if origin.strip_prefix(ORIGIN)? != ORIGIN {
                return None;
            }
            Some(origin_dir.join("LocalStorage/localstorage.sqlite3"))
        });
    // The older flat layout names the origin in the file name. If both
    // layouts exist, favor the more recently written setting.
    hashed
        .chain(std::iter::once(store.join("LocalStorage").join(OLD_DB)))
        .filter_map(|path| Some((latest_write(&path)?, query(&path, key, decode)?)))
        .max_by_key(|(time, _)| *time)
        .map(|(_, mode)| mode)
}

#[cfg(any(target_os = "macos", test))]
fn latest_write(path: &Path) -> Option<std::time::SystemTime> {
    let database = fs::metadata(path).ok()?.modified().ok()?;
    Some(
        fs::metadata(wal_path(path)?)
            .and_then(|metadata| metadata.modified())
            .map_or(database, |wal| database.max(wal)),
    )
}

fn wal_path(path: &Path) -> Option<std::path::PathBuf> {
    let mut name = path.file_name()?.to_owned();
    name.push("-wal");
    Some(path.with_file_name(name))
}

fn regular_file(path: &Path) -> io::Result<fs::Metadata> {
    let info = fs::symlink_metadata(path)?;
    if !info.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a regular file",
        ));
    }
    Ok(info)
}

type Stamp = (u64, SystemTime);

fn snapshot_state(db: &Path, wal: &Path) -> Option<(Stamp, Option<Stamp>)> {
    let stamp = |path| {
        let info = regular_file(path)?;
        Ok::<_, io::Error>((info.len(), info.modified()?))
    };
    let journal = match stamp(wal) {
        Ok(wal) => Some(wal),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(_) => return None,
    };
    Some((stamp(db).ok()?, journal))
}

fn copy_file(source: &Path, destination: &Path, length: u64) -> Option<()> {
    let input = fs::File::open(source).ok()?;
    let mut output = fs::File::create_new(destination).ok()?;
    let copied = io::copy(&mut input.take(length + 1), &mut output).ok()?;
    (copied == length).then_some(())
}

fn query<T>(path: &Path, key: &str, decode: fn(&[u8]) -> Option<T>) -> Option<T> {
    let wal = wal_path(path)?;
    let before = snapshot_state(path, &wal)?;
    let ((database_len, _), journal) = before;
    let journal_len = journal.map_or(0, |(len, _)| len);
    if database_len.checked_add(journal_len)? > MAX_BYTES {
        return None;
    }

    // Immutable SQLite opens can miss committed WAL frames. Reconstruct the
    // WAL index only in a private snapshot, never using the old file locks.
    let staged = tempfile::tempdir().ok()?;
    let database = staged.path().join("localstorage.sqlite3");
    copy_file(path, &database, database_len)?;
    if journal_len != 0 {
        copy_file(&wal, &wal_path(&database)?, journal_len)?;
    }
    if snapshot_state(path, &wal)? != before {
        // The old app may still be writing. Leave the native setting unset
        // so the next launch can retry instead of persisting a stale value.
        return None;
    }
    let db = Connection::open_with_flags(
        database,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    db.query_row(
        "SELECT CAST(value AS BLOB) FROM ItemTable WHERE key = ?1 LIMIT 1",
        [key],
        |row| Ok(decode(row.get_ref(0)?.as_blob()?)),
    )
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::super::{KEY, decode};
    use super::*;
    use crate::preferences::{DRAWER_HANDLE_KEY, decode_legacy_drawer_handle};

    fn create(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let db = Connection::open(path).unwrap();
        db.execute_batch("CREATE TABLE ItemTable (key TEXT UNIQUE, value BLOB NOT NULL);")
            .unwrap();
        db.execute(
            "INSERT INTO ItemTable VALUES (?1, ?2)",
            rusqlite::params![KEY, bytes],
        )
        .unwrap();
    }

    #[test]
    fn reads_linux_webkit_and_does_not_modify_the_database() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("pvz-toolkit/localstorage").join(OLD_DB);
        create(&path, b"d\0a\0r\0k\0");
        Connection::open(&path)
            .unwrap()
            .execute(
                "INSERT INTO ItemTable VALUES (?1, ?2)",
                rusqlite::params![DRAWER_HANDLE_KEY, b"0.25"],
            )
            .unwrap();
        let bytes = fs::read(&path).unwrap();
        assert_eq!(linux(temp.path(), KEY, decode), Some("dark"));
        assert_eq!(
            linux(temp.path(), DRAWER_HANDLE_KEY, decode_legacy_drawer_handle).as_deref(),
            Some("0.25")
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert!(!wal_path(&path).unwrap().exists());
    }

    #[test]
    fn reads_the_latest_choice_from_an_uncheckpointed_wal() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("pvz-toolkit/localstorage").join(OLD_DB);
        create(&path, b"light");
        let writer = Connection::open(&path).unwrap();
        let mode: String = writer
            .query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        writer
            .execute(
                "UPDATE ItemTable SET value = ?1 WHERE key = ?2",
                rusqlite::params![b"dark", KEY],
            )
            .unwrap();
        let wal = wal_path(&path).unwrap();
        let raw = fs::read(&path).unwrap();
        let log = fs::read(&wal).unwrap();
        assert_eq!(linux(temp.path(), KEY, decode), Some("dark"));
        assert_eq!(fs::read(&path).unwrap(), raw);
        assert_eq!(fs::read(&wal).unwrap(), log);
    }

    #[test]
    fn chooses_only_the_legacy_macos_origin_within_the_production_bundle() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Library/WebKit");
        let valid = "b".repeat(43);
        let invalid = "a".repeat(43);
        for (id, marker, mode) in [
            (&valid, ORIGIN.repeat(2), b"light".as_slice()),
            (&invalid, vec![0; ORIGIN.len() * 2], b"dark".as_slice()),
        ] {
            let site = root
                .join("io.github.lambdaed1th.pvz-toolkit/WebsiteData/Default")
                .join(id)
                .join(id);
            create(&site.join("LocalStorage/localstorage.sqlite3"), mode);
            fs::write(site.join("origin"), marker).unwrap();
        }
        create(
            &root
                .join("pvz-toolkit/WebsiteData/LocalStorage")
                .join(OLD_DB),
            b"dark",
        );
        assert_eq!(macos(temp.path(), KEY, decode), Some("light"));
    }

    #[test]
    fn reads_captured_webkit_profiles_if_available() {
        if let Some(home) = std::env::var_os("NSH_TEST_LEGACY_MAC_HOME") {
            assert!(
                macos(Path::new(&home), KEY, decode).is_some(),
                "no old setting in supplied macOS profile"
            );
        }
        if let Some(data) = std::env::var_os("NSH_TEST_LEGACY_LINUX_DATA") {
            assert!(
                linux(Path::new(&data), KEY, decode).is_some(),
                "no old setting in supplied Linux profile"
            );
        }
    }
}

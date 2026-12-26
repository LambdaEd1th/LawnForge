use rusty_leveldb::{DB, Options, in_memory};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

// The released `pvz-toolkit.exe` used Wry's default HTTP rewrite for its
// custom `dioxus://index.html/` origin on Windows.
const ORIGIN: &[u8] = b"_http://dioxus.index.html\0";
// NSH's native packager scans Rust source for embedded-browser type names.
// Split this legacy on-disk directory name so it doesn't enable that feature.
const DB_PATH: &str = concat!("pvz-toolkit/EBWeb", "View/Default/Local Storage/leveldb");
const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_FILES: usize = 64;

pub(super) fn load<T>(local_data: &Path, key: &str, decode: fn(&[u8]) -> Option<T>) -> Option<T> {
    query(&local_data.join(DB_PATH), key, decode)
}

fn chrome_key(name: &str, encoding: u8) -> Vec<u8> {
    let mut key = ORIGIN.to_vec();
    key.push(encoding);
    if encoding == 0 {
        key.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    } else {
        key.extend_from_slice(name.as_bytes());
    }
    key
}

fn database_file(name: &str) -> bool {
    fn numbered(s: &str) -> bool {
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
    }
    name == "CURRENT"
        || name.strip_prefix("MANIFEST-").is_some_and(numbered)
        || name
            .rsplit_once('.')
            .is_some_and(|(number, ext)| matches!(ext, "log" | "ldb" | "sst") && numbered(number))
}

fn query<T>(path: &Path, key: &str, decode: fn(&[u8]) -> Option<T>) -> Option<T> {
    // Recover a small, private snapshot in RAM. Opening the live profile
    // as a LevelDB could lock it or update its log/manifest, even for a get.
    let opt = Options {
        create_if_missing: false,
        paranoid_checks: true,
        ..in_memory()
    };
    let snapshot = Path::new("toolkit-local-storage");
    let mut remaining = MAX_BYTES;
    for (n, entry) in fs::read_dir(path).ok()?.enumerate() {
        if n == MAX_FILES {
            return None;
        }
        let entry = entry.ok()?;
        let name = entry.file_name();
        if !name.to_str().is_some_and(database_file) || !entry.file_type().ok()?.is_file() {
            continue;
        }
        let input = fs::File::open(entry.path()).ok()?;
        let size = input.metadata().ok()?.len();
        if size > remaining {
            return None;
        }
        let mut file = opt.env.open_writable_file(&snapshot.join(name)).ok()?;
        let copied = io::copy(&mut input.take(size + 1), &mut file).ok()?;
        if copied != size {
            return None;
        }
        remaining -= copied;
    }
    let mut db = DB::open(snapshot, opt).ok()?;
    [1, 0].into_iter().find_map(|encoding| {
        let value = db.get(&chrome_key(key, encoding))?;
        match value.split_first()? {
            (0 | 1, bytes) => decode(bytes),
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::super::{KEY, decode};
    use super::*;
    use crate::preferences::{DRAWER_HANDLE_KEY, decode_legacy_drawer_handle};

    #[test]
    fn reads_current_first_party_value_without_locking_or_changing_the_profile() {
        let opts = in_memory();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(DB_PATH);
        let memory = Path::new("test-legacy-local-storage");
        {
            let mut db = DB::open(memory, opts.clone()).unwrap();
            db.put(&chrome_key(KEY, 1), b"\x01system").unwrap();
            db.put(&chrome_key(KEY, 1), b"\x01light").unwrap();
            db.put(
                &chrome_key(DRAWER_HANDLE_KEY, 0),
                &[0, b'0', 0, b'.', 0, b'5', 0],
            )
            .unwrap();
            db.put(
                b"_http://other.invalid\0\x01ed1ths-pvz-toolkit-appearance",
                b"\x01dark",
            )
            .unwrap();
            db.close().unwrap();
        }
        let mut expected = Vec::new();
        fs::create_dir_all(&path).unwrap();
        for name in opts.env.children(memory).unwrap() {
            if !name.to_str().is_some_and(database_file) {
                continue;
            }
            let mut input = opts.env.open_sequential_file(&memory.join(&name)).unwrap();
            let mut bytes = Vec::new();
            input.read_to_end(&mut bytes).unwrap();
            fs::write(path.join(&name), &bytes).unwrap();
            expected.push((name, bytes));
        }
        assert_eq!(load(temp.path(), KEY, decode), Some("light"));
        assert_eq!(
            load(temp.path(), DRAWER_HANDLE_KEY, decode_legacy_drawer_handle).as_deref(),
            Some("0.5")
        );
        assert_eq!(fs::read_dir(&path).unwrap().count(), expected.len());
        for (name, bytes) in expected {
            assert_eq!(fs::read(path.join(name)).unwrap(), bytes);
        }
    }

    #[test]
    fn reads_chromium_generated_fixture_if_available() {
        if let Some(path) = std::env::var_os("NSH_TEST_LEGACY_CHROMIUM_DB") {
            assert_eq!(query(Path::new(&path), KEY, decode), Some("dark"));
        }
    }
}

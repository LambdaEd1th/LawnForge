//! Reuse the player's backing store only when the converter needs this exact WAV.
//! No decoded buffer is kept alive in the tab.
#[derive(Clone)]
pub(super) struct Media {
    #[cfg(not(target_arch = "wasm32"))]
    pub file: std::sync::Arc<tempfile::TempPath>,
    #[cfg(not(target_arch = "wasm32"))]
    wav: Option<(usize, u64)>,
    #[cfg(target_arch = "wasm32")]
    pub blob: web_sys::Blob,
}

#[cfg(not(target_arch = "wasm32"))]
impl Media {
    pub fn new(path: tempfile::TempPath, wav: Option<&[u8]>) -> Self {
        Self {
            file: std::sync::Arc::new(path),
            wav: wav.map(|bytes| (bytes.len(), fingerprint(bytes))),
        }
    }

    pub async fn read_wav(self) -> Option<Vec<u8>> {
        nsh_core::prelude::blocking(move || self.read_file())
            .await
            .ok()
            .flatten()
    }

    // A cleaned or changed preview must fall back to the original source.
    fn read_file(&self) -> Option<Vec<u8>> {
        use std::io::Read;
        let (len, expected) = self.wav?;
        let file = std::fs::File::open(self.file.as_ref()).ok()?;
        if file.metadata().ok()?.len() != len as u64 {
            return None;
        }
        let mut bytes = vec![0; len];
        file.take(len as u64).read_exact(&mut bytes).ok()?;
        (fingerprint(&bytes) == expected).then_some(bytes)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn fingerprint(bytes: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    hash.write(bytes);
    hash.finish()
}

#[cfg(target_arch = "wasm32")]
impl Media {
    pub async fn read_wav(self) -> Option<Vec<u8>> {
        if self.blob.type_() != "audio/wav" {
            return None;
        }
        let buffer = wasm_bindgen_futures::JsFuture::from(self.blob.array_buffer())
            .await
            .ok()?;
        Some(js_sys::Uint8Array::new(&buffer).to_vec())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn only_reuses_the_original_wav_bytes() {
        let path = tempfile::NamedTempFile::new().unwrap().into_temp_path();
        let bytes = b"cached WAV";
        std::fs::write(&path, bytes).unwrap();
        let cache = Media::new(path, Some(bytes));
        assert_eq!(cache.read_file().unwrap(), bytes);
        std::fs::write(cache.file.as_ref(), b"edited WAV").unwrap();
        assert!(cache.read_file().is_none());
        std::fs::remove_file(cache.file.as_ref()).unwrap();
        assert!(cache.read_file().is_none());
    }
}

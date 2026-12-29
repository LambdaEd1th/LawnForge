//! A Worker message carries one transferable buffer, even for a PAK with
//! thousands of byte arrays. MessagePack preserves raw paths and 64-bit timestamps
//! without passing their values through JavaScript numbers.
use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub mod editing;
pub mod export;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct NamedBytes {
    pub name: String,
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
}

pub const OPEN_PAK: &str = "open-pak";
pub const SAVE_PAK: &str = "save-pak";
pub const OPEN_BNK: &str = "open-bnk";
pub const SAVE_BNK: &str = "save-bnk";
pub const DZIP: &str = "dzip";
pub const ZIP: &str = "zip";

/// The sender borrows file data. Only the receiving worker owns a copy.
#[derive(Serialize, Deserialize)]
pub struct ZipRequest<B> {
    pub deflate: bool,
    pub entries: Vec<(String, Option<B>)>,
}

pub fn encode<T: Serialize>(message: &T) -> Result<Vec<u8>, String> {
    rmp_serde::to_vec_named(message).map_err(|e| e.to_string())
}

/// Avoid repeating field names in a flat catalog. Use named encoding for
/// enums whose struct variants require a map, including ZIP timestamps.
pub fn encode_positional<T: Serialize>(message: &T) -> Result<Vec<u8>, String> {
    rmp_serde::to_vec(message).map_err(|e| e.to_string())
}

pub fn decode<T: DeserializeOwned>(data: &[u8]) -> Result<T, String> {
    rmp_serde::from_slice(data).map_err(|e| e.to_string())
}

/// One lazy, ordered connection. DZip sessions and their original volume
/// bytes stay with the worker until the corresponding document is released.
#[cfg(target_arch = "wasm32")]
pub async fn request(kind: &str, bytes: impl AsRef<[u8]>) -> Result<Vec<u8>, String> {
    use lawnforge_worker::WorkerClient;

    // Keep ownership until serialization, so the client can release the
    // Rust allocation immediately after copying the transferable buffer.
    struct Payload<B>(B);
    impl<B: AsRef<[u8]>> Serialize for Payload<B> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.serialize_bytes(self.0.as_ref())
        }
    }
    thread_local! {
        static WORKER: WorkerClient = const {
            WorkerClient::new(
                "./assets/archive/worker/archive-worker.js?v=2",
                "Could not load the archive worker",
                "Archive task failed",
            )
        };
    }
    let response: serde_bytes::ByteBuf =
        WorkerClient::request(&WORKER, kind, Payload(bytes)).await?;
    Ok(response.into_vec())
}

#[cfg(target_arch = "wasm32")]
pub async fn open<T: DeserializeOwned>(kind: &str, bytes: impl AsRef<[u8]>) -> Result<T, String> {
    decode(&request(kind, bytes).await?)
}

#[cfg(target_arch = "wasm32")]
pub async fn save<T: Serialize>(kind: &str, value: &T) -> Result<Vec<u8>, String> {
    request(kind, encode(value)?).await
}

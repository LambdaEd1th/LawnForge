pub use crate::codec::{
    DecodeRequest, DecodeResponse, DocumentMetadata, EncodeRequest, EncodeResponse, HeaderVariant,
    WorkerError,
};
use lawnforge_worker::TaskError;

#[cfg(target_arch = "wasm32")]
use lawnforge_worker::WorkerClient;
#[cfg(not(target_arch = "wasm32"))]
use lawnforge_worker::WorkerPool;

#[cfg(not(target_arch = "wasm32"))]
static POOL: WorkerPool = WorkerPool::new(
    2,
    |index| format!("compiled-text-{index}"),
    "compiled-text task disconnected",
);

pub async fn decode_document(
    request: DecodeRequest,
) -> Result<DecodeResponse, TaskError<WorkerError>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || crate::codec::decode(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::run(&WORKER, "decode", request).await
    }
}

pub async fn encode_document(
    request: EncodeRequest,
) -> Result<EncodeResponse, TaskError<WorkerError>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || crate::codec::encode(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::run(&WORKER, "encode", request).await
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WORKER: WorkerClient = const {
        WorkerClient::new(
            lawnforge_worker::assets::COMPILED_TEXT,
            "compiled-text worker could not load",
            "compiled-text worker request failed",
        )
    };
}

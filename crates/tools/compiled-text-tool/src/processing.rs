pub use compiled_text_worker::{
    DecodeRequest, DecodeResponse, DocumentMetadata, EncodeRequest, EncodeResponse, HeaderVariant,
};

#[cfg(target_arch = "wasm32")]
use lawnforge_worker::WorkerClient;
#[cfg(not(target_arch = "wasm32"))]
use lawnforge_worker::WorkerPool;

#[cfg(not(target_arch = "wasm32"))]
static POOL: WorkerPool = WorkerPool::new(
    2,
    |index| format!("compiled-text-{index}"),
    "Compiled Text 后台任务意外终止",
);

pub async fn decode_document(request: DecodeRequest) -> Result<DecodeResponse, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || compiled_text_worker::decode(request))
            .await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "decode", request).await
    }
}

pub async fn encode_document(request: EncodeRequest) -> Result<EncodeResponse, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || compiled_text_worker::encode(request))
            .await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "encode", request).await
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WORKER: WorkerClient = const {
        WorkerClient::new(
            "./assets/compiled-text/worker/compiled-text-worker.js?v=20260824-compiled-text-1",
            "Compiled Text Worker 加载失败",
            "Compiled Text Worker 执行失败",
        )
    };
}

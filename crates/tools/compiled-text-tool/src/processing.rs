use compiled_text_worker::{DecodeRequest, DecodeResponse, EncodeRequest, EncodeResponse};

#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

#[cfg(target_arch = "wasm32")]
use web_worker_client::WorkerClient;

pub async fn decode_document(request: DecodeRequest) -> Result<DecodeResponse, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        worker_pool().spawn(move || {
            let result = compiled_text_worker::decode(request).map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        receiver
            .await
            .map_err(|_| "Compiled Text 后台任务意外终止".to_string())?
    }

    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "decode", request).await
    }
}

pub async fn encode_document(request: EncodeRequest) -> Result<EncodeResponse, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        worker_pool().spawn(move || {
            let result = compiled_text_worker::encode(request).map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        receiver
            .await
            .map_err(|_| "Compiled Text 后台任务意外终止".to_string())?
    }

    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "encode", request).await
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn worker_pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .thread_name(|index| format!("compiled-text-{index}"))
            .build()
            .expect("failed to create Compiled Text worker pool")
    })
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

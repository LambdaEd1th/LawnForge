use smf_worker::{PrepareRequest, PreparedDocument, RebuildRequest, RebuiltDocument};

#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

#[cfg(target_arch = "wasm32")]
use web_worker_client::WorkerClient;

pub async fn prepare_document(request: PrepareRequest) -> Result<PreparedDocument, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        worker_pool().spawn(move || {
            let result = smf_worker::prepare(request).map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        receiver
            .await
            .map_err(|_| "SMF 后台任务意外终止".to_string())?
    }

    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "prepare", request).await
    }
}

pub async fn rebuild_document(request: RebuildRequest) -> Result<RebuiltDocument, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        worker_pool().spawn(move || {
            let result = smf_worker::rebuild(request).map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        receiver
            .await
            .map_err(|_| "SMF 后台任务意外终止".to_string())?
    }

    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "rebuild", request).await
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn worker_pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .thread_name(|index| format!("smf-container-{index}"))
            .build()
            .expect("failed to create SMF worker pool")
    })
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WORKER: WorkerClient = const {
        WorkerClient::new(
            "./assets/smf/worker/smf-worker.js?v=20260822-smf-1",
            "SMF Worker 加载失败",
            "SMF Worker 执行失败",
        )
    };
}

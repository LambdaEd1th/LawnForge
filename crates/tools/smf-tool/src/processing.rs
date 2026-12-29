pub use smf_worker::{
    HeaderVariant, PrepareRequest, PreparedDocument, RebuildRequest, RebuiltDocument, SourceKind,
};

#[cfg(target_arch = "wasm32")]
use lawnforge_worker::WorkerClient;
#[cfg(not(target_arch = "wasm32"))]
use lawnforge_worker::WorkerPool;

#[cfg(not(target_arch = "wasm32"))]
static POOL: WorkerPool = WorkerPool::new(
    2,
    |index| format!("smf-container-{index}"),
    "SMF 后台任务意外终止",
);

pub async fn prepare_document(request: PrepareRequest) -> Result<PreparedDocument, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || smf_worker::prepare(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "prepare", request).await
    }
}

pub async fn rebuild_document(request: RebuildRequest) -> Result<RebuiltDocument, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || smf_worker::rebuild(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "rebuild", request).await
    }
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

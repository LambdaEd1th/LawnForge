pub use rsb_patch_worker::{
    AppliedArchive, ApplyRequest, CreateRequest, CreatedPatch, InspectRequest, InspectedPatch,
    PatchMode, PatchRecordSummary, PatchSummary,
};

#[cfg(target_arch = "wasm32")]
use lawnforge_worker::WorkerClient;
#[cfg(not(target_arch = "wasm32"))]
use lawnforge_worker::WorkerPool;

#[cfg(not(target_arch = "wasm32"))]
static POOL: WorkerPool = WorkerPool::new(
    1,
    |_| "rsb-patch-worker".to_string(),
    "RSBP 后台任务意外终止",
);

pub async fn inspect_patch(request: InspectRequest) -> Result<InspectedPatch, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || rsb_patch_worker::inspect(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "inspect", request).await
    }
}

pub async fn create_patch(request: CreateRequest) -> Result<CreatedPatch, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || rsb_patch_worker::create(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "create", request).await
    }
}

pub async fn apply_patch(request: ApplyRequest) -> Result<AppliedArchive, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || rsb_patch_worker::apply(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "apply", request).await
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WORKER: WorkerClient = const {
        WorkerClient::new(
            "./assets/rsb-patch/worker/rsb-patch-worker.js?v=20260822-rsb-patch-1",
            "RSBP Worker 加载失败",
            "RSBP Worker 执行失败",
        )
    };
}

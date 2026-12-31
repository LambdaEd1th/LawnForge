pub use crate::codec::{
    AppliedArchive, ApplyRequest, CreateRequest, CreatedPatch, InspectRequest, InspectedPatch,
    PatchMode, PatchRecordSummary, PatchSummary, WorkerError,
};
use lawnforge_worker::TaskError;

#[cfg(target_arch = "wasm32")]
use lawnforge_worker::WorkerClient;
#[cfg(not(target_arch = "wasm32"))]
use lawnforge_worker::WorkerPool;

#[cfg(not(target_arch = "wasm32"))]
static POOL: WorkerPool = WorkerPool::new(
    1,
    |_| "rsb-patch-worker".to_string(),
    "rsb-patch task disconnected",
);

pub async fn inspect_patch(
    request: InspectRequest,
) -> Result<InspectedPatch, TaskError<WorkerError>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || crate::codec::inspect(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::run(&WORKER, "inspect", request).await
    }
}

pub async fn create_patch(request: CreateRequest) -> Result<CreatedPatch, TaskError<WorkerError>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || crate::codec::create(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::run(&WORKER, "create", request).await
    }
}

pub async fn apply_patch(request: ApplyRequest) -> Result<AppliedArchive, TaskError<WorkerError>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || crate::codec::apply(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::run(&WORKER, "apply", request).await
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WORKER: WorkerClient = const {
        WorkerClient::new(
            lawnforge_worker::assets::RSB_PATCH,
            "rsb-patch worker could not load",
            "rsb-patch worker request failed",
        )
    };
}

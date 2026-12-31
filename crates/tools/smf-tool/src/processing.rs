pub use crate::codec::{
    HeaderVariant, PrepareRequest, PreparedDocument, RebuildRequest, RebuiltDocument, SourceKind,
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
    |index| format!("smf-container-{index}"),
    "smf task disconnected",
);

pub async fn prepare_document(
    request: PrepareRequest,
) -> Result<PreparedDocument, TaskError<WorkerError>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || crate::codec::prepare(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::run(&WORKER, "prepare", request).await
    }
}

pub async fn rebuild_document(
    request: RebuildRequest,
) -> Result<RebuiltDocument, TaskError<WorkerError>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || crate::codec::rebuild(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::run(&WORKER, "rebuild", request).await
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WORKER: WorkerClient = const {
        WorkerClient::new(
            lawnforge_worker::assets::SMF,
            "smf worker could not load",
            "smf worker request failed",
        )
    };
}

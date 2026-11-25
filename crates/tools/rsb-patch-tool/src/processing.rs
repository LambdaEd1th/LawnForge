use rsb_patch_worker::{
    AppliedArchive, ApplyRequest, CreateRequest, CreatedPatch, InspectRequest, InspectedPatch,
};

#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

#[cfg(target_arch = "wasm32")]
use web_worker_client::WorkerClient;

pub async fn inspect_patch(request: InspectRequest) -> Result<InspectedPatch, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_native(move || rsb_patch_worker::inspect(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "inspect", request).await
    }
}

pub async fn create_patch(request: CreateRequest) -> Result<CreatedPatch, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_native(move || rsb_patch_worker::create(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "create", request).await
    }
}

pub async fn apply_patch(request: ApplyRequest) -> Result<AppliedArchive, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        run_native(move || rsb_patch_worker::apply(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "apply", request).await
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn run_native<T: Send + 'static>(
    task: impl FnOnce() -> rsb_patch_worker::Result<T> + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = futures_channel::oneshot::channel();
    worker_pool().spawn(move || {
        let result = task().map_err(|error| error.to_string());
        let _ = sender.send(result);
    });
    receiver
        .await
        .map_err(|_| "RSBP 后台任务意外终止".to_string())?
}

#[cfg(not(target_arch = "wasm32"))]
fn worker_pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .thread_name(|_| "rsb-patch-worker".to_string())
            .build()
            .expect("failed to create RSBPatch worker pool")
    })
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

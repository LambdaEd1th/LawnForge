pub use wem_audio_worker::{
    AudioInfo, ConvertRequest, ConvertedAudio, ExportTarget, PrepareRequest, PreparedAudio,
    SourceFormat,
};

#[cfg(target_arch = "wasm32")]
use lawnforge_worker::WorkerClient;
#[cfg(not(target_arch = "wasm32"))]
use lawnforge_worker::WorkerPool;

#[cfg(not(target_arch = "wasm32"))]
static POOL: WorkerPool = WorkerPool::new(
    2,
    |index| format!("wem-audio-{index}"),
    "音频后台任务意外终止",
);

pub async fn prepare_audio(request: PrepareRequest) -> Result<PreparedAudio, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || wem_audio_worker::prepare(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "prepare", request).await
    }
}

pub async fn convert_audio(request: ConvertRequest) -> Result<ConvertedAudio, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || wem_audio_worker::convert(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "convert", request).await
    }
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WORKER: WorkerClient = const {
        WorkerClient::new(
            "./assets/wem/worker/wem-worker.js?v=20260729-wem-audio-1",
            "WEM Audio Worker 加载失败",
            "WEM Audio Worker 执行失败",
        )
    };
}

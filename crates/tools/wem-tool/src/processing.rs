use wem_audio_worker::{ConvertRequest, ConvertedAudio, PrepareRequest, PreparedAudio};

#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

#[cfg(target_arch = "wasm32")]
use web_worker_client::WorkerClient;

pub async fn prepare_audio(request: PrepareRequest) -> Result<PreparedAudio, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        audio_pool().spawn(move || {
            let result = wem_audio_worker::prepare(request).map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        receiver
            .await
            .map_err(|_| "音频后台任务意外终止".to_string())?
    }

    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "prepare", request).await
    }
}

pub async fn convert_audio(request: ConvertRequest) -> Result<ConvertedAudio, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        audio_pool().spawn(move || {
            let result = wem_audio_worker::convert(request).map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        receiver
            .await
            .map_err(|_| "音频后台任务意外终止".to_string())?
    }

    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::request(&WORKER, "convert", request).await
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn audio_pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .thread_name(|index| format!("wem-audio-{index}"))
            .build()
            .expect("failed to create WEM audio thread pool")
    })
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

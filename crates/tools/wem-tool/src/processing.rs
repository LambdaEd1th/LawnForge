pub use crate::codec::{
    AudioInfo, ConvertRequest, ConvertedAudio, ExportTarget, PrepareRequest, PreparedAudio,
    SourceFormat, WorkerError, is_ogg_opus,
};
use lawnforge_worker::TaskError;

#[cfg(target_arch = "wasm32")]
use lawnforge_worker::WorkerClient;
#[cfg(not(target_arch = "wasm32"))]
use lawnforge_worker::WorkerPool;

#[cfg(not(target_arch = "wasm32"))]
static POOL: WorkerPool = WorkerPool::new(
    2,
    |index| format!("wem-audio-{index}"),
    "wem task disconnected",
);

pub async fn prepare_audio(
    request: PrepareRequest,
) -> Result<PreparedAudio, TaskError<WorkerError>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || crate::codec::prepare(request)).await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::run(&WORKER, "prepare", request).await
    }
}

pub async fn convert_audio(
    request: ConvertRequest,
) -> Result<ConvertedAudio, TaskError<WorkerError>> {
    convert_shared(request.name, request.data, request.target).await
}

/// Native jobs keep the document or archive owner alive. Web requests serialize
/// its slice directly into the existing worker message.
pub async fn prepare_shared(
    name: String,
    data: impl AsRef<[u8]> + Send + 'static,
) -> Result<PreparedAudio, TaskError<WorkerError>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || {
            crate::codec::prepare_source(&name, std::borrow::Cow::Borrowed(data.as_ref()))
        })
        .await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::run(
            &WORKER,
            "prepare",
            SharedRequest {
                name,
                data: data.as_ref(),
                target: None,
            },
        )
        .await
    }
}

pub async fn convert_shared(
    name: String,
    data: impl AsRef<[u8]> + Send + 'static,
    target: ExportTarget,
) -> Result<ConvertedAudio, TaskError<WorkerError>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        POOL.run(move || crate::codec::convert_source(&name, data.as_ref(), target))
            .await
    }
    #[cfg(target_arch = "wasm32")]
    {
        WorkerClient::run(
            &WORKER,
            "convert",
            SharedRequest {
                name,
                data: data.as_ref(),
                target: Some(target),
            },
        )
        .await
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(serde::Serialize)]
struct SharedRequest<'a> {
    name: String,
    #[serde(with = "serde_bytes")]
    data: &'a [u8],
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<ExportTarget>,
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static WORKER: WorkerClient = const {
        WorkerClient::new(
            lawnforge_worker::assets::WEM,
            "wem worker could not load",
            "wem worker request failed",
        )
    };
}

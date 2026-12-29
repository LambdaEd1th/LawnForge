//! Archive session operations shared by the desktop and Web frontends.
use crate::model::{ArchiveSummary, BuildRequest, BuiltArchive, MaterializeRequest, NamedBytes};
use crate::service::ArchiveService;

#[derive(serde::Serialize, serde::Deserialize)]
enum ArchiveTask {
    Open {
        main_name: String,
        #[serde(with = "serde_bytes")]
        main_bytes: Vec<u8>,
        auxiliary_files: Vec<NamedBytes>,
    },
    Materialize(MaterializeRequest),
    Build(BuildRequest),
    Close(u64),
}

#[derive(serde::Serialize, serde::Deserialize)]
enum ArchiveResponse {
    Opened(ArchiveSummary),
    Files(Vec<NamedBytes>),
    Built(BuiltArchive),
    Closed,
}

impl ArchiveResponse {
    fn new_session(&self) -> Option<u64> {
        match self {
            Self::Opened(summary) => Some(summary.session_id),
            Self::Built(archive) => Some(archive.summary.session_id),
            _ => None,
        }
    }
}

// A send can succeed before the caller polls its receiver one last time.
// Keep ownership of any new session with the queued reply until then.
struct PendingReply(Option<ArchiveResponse>);

impl PendingReply {
    fn new(response: ArchiveResponse) -> Self {
        Self(Some(response))
    }

    fn claim(mut self) -> ArchiveResponse {
        self.0.take().expect("queued archive reply")
    }
}

impl Drop for PendingReply {
    fn drop(&mut self) {
        if let Some(id) = self.0.as_ref().and_then(ArchiveResponse::new_session) {
            release_archive(id);
        }
    }
}

pub async fn open_archive(
    main_name: String,
    main_bytes: Vec<u8>,
    auxiliary_files: Vec<NamedBytes>,
) -> Result<ArchiveSummary, String> {
    match run_task(ArchiveTask::Open {
        main_name,
        main_bytes,
        auxiliary_files,
    })
    .await?
    {
        ArchiveResponse::Opened(summary) => Ok(summary),
        _ => Err("DZip 后端返回了错误的打开结果".to_string()),
    }
}

pub async fn materialize_entries(request: MaterializeRequest) -> Result<Vec<NamedBytes>, String> {
    match run_task(ArchiveTask::Materialize(request)).await? {
        ArchiveResponse::Files(files) => Ok(files),
        _ => Err("DZip 后端返回了错误的提取结果".to_string()),
    }
}

pub async fn build_archive(request: BuildRequest) -> Result<BuiltArchive, String> {
    match run_task(ArchiveTask::Build(request)).await? {
        ArchiveResponse::Built(archive) => Ok(archive),
        _ => Err("DZip 后端返回了错误的构建结果".to_string()),
    }
}

pub async fn close_archive(session_id: u64) {
    let _ = run_task(ArchiveTask::Close(session_id)).await;
}

/// Queue cleanup from a document's Drop without waiting on the UI thread.
pub fn release_archive(session_id: u64) {
    #[cfg(not(target_arch = "wasm32"))]
    drop(submit(ArchiveTask::Close(session_id)));
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        let _ = web_request(ArchiveTask::Close(session_id)).await;
    });
}

fn execute_task(
    service: &mut ArchiveService,
    task: ArchiveTask,
) -> Result<ArchiveResponse, String> {
    match task {
        ArchiveTask::Open {
            main_name,
            main_bytes,
            auxiliary_files,
        } => service
            .open(main_name, main_bytes, auxiliary_files)
            .map(ArchiveResponse::Opened),
        ArchiveTask::Materialize(request) => {
            service.materialize(request).map(ArchiveResponse::Files)
        }
        ArchiveTask::Build(request) => service.build(request).map(ArchiveResponse::Built),
        ArchiveTask::Close(session_id) => {
            service.close(session_id);
            Ok(ArchiveResponse::Closed)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn submit(
    task: ArchiveTask,
) -> Result<futures_channel::oneshot::Receiver<Result<PendingReply, String>>, String> {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::{OnceLock, mpsc};

    struct Message {
        task: ArchiveTask,
        reply: futures_channel::oneshot::Sender<Result<PendingReply, String>>,
    }

    static WORKER: OnceLock<mpsc::Sender<Message>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<Message>();
        std::thread::Builder::new()
            .name("lawnforge-dzip-backend".to_string())
            .spawn(move || {
                let mut service = ArchiveService::default();
                for message in receiver {
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        execute_task(&mut service, message.task)
                    }))
                    .unwrap_or_else(|_| Err("DZip 后台任务意外终止".to_string()));
                    let _ = message.reply.send(result.map(PendingReply::new));
                }
            })
            .expect("failed to start DZip archive worker");
        sender
    });
    let (reply, receiver) = futures_channel::oneshot::channel();
    worker
        .send(Message { task, reply })
        .map_err(|_| "DZip 后台服务不可用".to_string())?;
    Ok(receiver)
}

#[cfg(not(target_arch = "wasm32"))]
async fn run_task(task: ArchiveTask) -> Result<ArchiveResponse, String> {
    submit(task)?
        .await
        .map_err(|_| "DZip 后台服务已断开".to_string())?
        .map(PendingReply::claim)
}

/// The worker keeps volume readers across operations. The UI receives only
/// the catalog and requested output bytes.
#[derive(Default)]
pub struct ArchiveWorker(ArchiveService);

impl ArchiveWorker {
    pub fn process(&mut self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let (sequence, task) = lawnforge_archive::decode(bytes)?;
        self.0.reserve_session_ids_through(sequence);
        let response = execute_task(&mut self.0, task)?;
        let encoded = lawnforge_archive::encode(&response);
        if encoded.is_err()
            && let Some(id) = response.new_session()
        {
            self.0.close(id);
        }
        encoded
    }
}

#[cfg(target_arch = "wasm32")]
async fn web_request(task: ArchiveTask) -> Result<ArchiveResponse, String> {
    use lawnforge_archive::{DZIP, decode, encode, request};

    thread_local! {
        static SEQUENCE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    let sequence = SEQUENCE.with(|n| {
        let id = n.get();
        n.set(id + 1);
        id
    });
    let data = encode(&(sequence, task))?;
    decode(&request(DZIP, data).await?)
}

#[cfg(target_arch = "wasm32")]
async fn run_task(task: ArchiveTask) -> Result<ArchiveResponse, String> {
    // Keep receiving even if the UI closed while the worker was reading a
    // volume. No document will own a returned session in that case.
    let (tx, rx) = futures_channel::oneshot::channel();
    wasm_bindgen_futures::spawn_local(async move {
        let _ = tx.send(web_request(task).await.map(PendingReply::new));
    });
    rx.await
        .map_err(|_| "DZip worker disconnected".to_owned())?
        .map(PendingReply::claim)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DraftEntry;
    use lawnforge_archive::{decode, encode};

    fn split_archive() -> ArchiveTask {
        let mut entry = DraftEntry::replacement(
            1,
            "data/one.bin".into(),
            vec![0, 255, 42],
            dzip::Compression::Copy,
        );
        entry.replace_volume(1);
        ArchiveTask::Build(BuildRequest {
            source_session: None,
            archive_name: "demo.dz".into(),
            volume_count: 2,
            alignment: 0,
            range_settings: Default::default(),
            use_common_buffer: false,
            entries: vec![entry],
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn dropping_a_queued_reply_releases_the_new_session() {
        let ArchiveResponse::Built(archive) =
            pollster::block_on(run_task(split_archive())).unwrap()
        else {
            panic!("expected an archive");
        };
        let request = MaterializeRequest {
            source_session: Some(archive.summary.session_id),
            entries: archive
                .summary
                .entries
                .iter()
                .cloned()
                .map(DraftEntry::from_summary)
                .collect(),
        };
        let (tx, rx) = futures_channel::oneshot::channel();
        assert!(
            tx.send(PendingReply::new(ArchiveResponse::Built(archive)))
                .is_ok()
        );
        assert!(pollster::block_on(materialize_entries(request.clone())).is_ok());

        // The receiver is cancelled after the send, before claiming its reply.
        drop(rx);
        assert!(pollster::block_on(materialize_entries(request)).is_err());
    }

    #[test]
    fn worker_retains_volumes_and_never_reuses_a_stale_session_after_restart() {
        let mut sequence = 0u64;
        let mut send =
            |worker: &mut ArchiveWorker, task: ArchiveTask| -> Result<ArchiveResponse, String> {
                let request = encode(&(sequence, task))?;
                sequence += 1;
                decode(&worker.process(&request)?)
            };
        let mut worker = ArchiveWorker::default();
        let build = split_archive();
        let ArchiveResponse::Built(built) = send(&mut worker, build).unwrap() else {
            panic!()
        };
        assert_eq!(built.volumes.len(), 2);
        let mut volumes = built.volumes.into_iter();
        let main = volumes.next().unwrap();
        let open = || ArchiveTask::Open {
            main_name: main.name.clone(),
            main_bytes: main.bytes.clone(),
            auxiliary_files: volumes.clone().collect(),
        };
        let ArchiveResponse::Opened(summary) = send(&mut worker, open()).unwrap() else {
            panic!()
        };
        let extract = |id| {
            ArchiveTask::Materialize(MaterializeRequest {
                source_session: Some(id),
                entries: summary
                    .entries
                    .iter()
                    .cloned()
                    .map(DraftEntry::from_summary)
                    .collect(),
            })
        };
        let ArchiveResponse::Files(files) = send(&mut worker, extract(summary.session_id)).unwrap()
        else {
            panic!()
        };
        assert_eq!(files[0].bytes, [0, 255, 42]);
        let old = built.summary.session_id;
        send(&mut worker, ArchiveTask::Close(old)).unwrap();
        assert!(send(&mut worker, extract(old)).is_err());

        let mut restarted = ArchiveWorker::default();
        let ArchiveResponse::Opened(fresh) = send(&mut restarted, open()).unwrap() else {
            panic!()
        };
        assert_ne!(fresh.session_id, old);
        assert!(send(&mut restarted, extract(summary.session_id)).is_err());
        assert!(send(&mut restarted, extract(fresh.session_id)).is_ok());
    }
}

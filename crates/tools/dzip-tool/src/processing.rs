//! Archive session operations shared by the desktop and Web frontends.
use crate::model::{ArchiveSummary, BuildRequest, BuiltArchive, MaterializeRequest, NamedBytes};
use crate::service::ArchiveService;

enum ArchiveTask {
    Open {
        main_name: String,
        main_bytes: Vec<u8>,
        auxiliary_files: Vec<NamedBytes>,
    },
    Materialize(MaterializeRequest),
    Build(BuildRequest),
    Close(u64),
}

enum ArchiveResponse {
    Opened(ArchiveSummary),
    Files(Vec<NamedBytes>),
    Built(BuiltArchive),
    Closed,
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
    let _ = SERVICE.try_with(|service| service.borrow_mut().close(session_id));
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
) -> Result<futures_channel::oneshot::Receiver<Result<ArchiveResponse, String>>, String> {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::{OnceLock, mpsc};

    struct Message {
        task: ArchiveTask,
        reply: futures_channel::oneshot::Sender<Result<ArchiveResponse, String>>,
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
                    if let Err(Ok(result)) = message.reply.send(result) {
                        match result {
                            ArchiveResponse::Opened(summary) => service.close(summary.session_id),
                            ArchiveResponse::Built(archive) => {
                                service.close(archive.summary.session_id)
                            }
                            _ => {}
                        }
                    }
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
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static SERVICE: std::cell::RefCell<ArchiveService> = std::cell::RefCell::new(ArchiveService::default());
}

#[cfg(target_arch = "wasm32")]
async fn run_task(task: ArchiveTask) -> Result<ArchiveResponse, String> {
    SERVICE.with(|service| execute_task(&mut service.borrow_mut(), task))
}

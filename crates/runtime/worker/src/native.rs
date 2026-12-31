use crate::TaskError;
use std::sync::OnceLock;

/// A separate lazy Rayon pool per tool keeps CPU-heavy conversions isolated.
pub struct WorkerPool {
    pool: OnceLock<rayon::ThreadPool>,
    threads: usize,
    name: fn(usize) -> String,
    disconnected: &'static str,
}

impl WorkerPool {
    pub const fn new(
        threads: usize,
        name: fn(usize) -> String,
        disconnected: &'static str,
    ) -> Self {
        Self {
            pool: OnceLock::new(),
            threads,
            name,
            disconnected,
        }
    }

    pub async fn run<T, E>(
        &'static self,
        job: impl FnOnce() -> Result<T, E> + Send + 'static,
    ) -> Result<T, TaskError<E>>
    where
        T: Send + 'static,
        E: Send + 'static,
    {
        let pool = self.pool.get_or_init(|| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(self.threads)
                .thread_name(self.name)
                .build()
                .expect("failed to create tool worker pool")
        });
        let (sender, receiver) = futures_channel::oneshot::channel();
        pool.spawn(move || {
            let _ = sender.send(job());
        });
        receiver
            .await
            .map_err(|_| TaskError::Transport(self.disconnected.to_string()))?
            .map_err(TaskError::Job)
    }
}

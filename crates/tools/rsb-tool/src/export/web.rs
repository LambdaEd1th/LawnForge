use super::{
    Batch, ExportError, Issue, Outcome, PacketDocument, part_name, starts_new_part, stopped,
};
use crate::web::zip::{ZipClient, ZipDownload};
use lawnforge_archive::export::MAX_EXPORT_BYTES;
use std::sync::atomic::AtomicBool;

type Download = fn(&str, ZipDownload) -> Result<(), String>;

pub async fn physical_zip(packet: &PacketDocument, path: &[String]) -> Result<ZipDownload, String> {
    let mut zip = ZipClient::new()?;
    for (_, file) in packet.directory_index.files_below(&packet.files, path) {
        zip.add(&file.path, &file.data).await?;
    }
    zip.finish().await
}

pub async fn web_zip(
    mut batch: Batch,
    stop: &AtomicBool,
    download: Download,
    describe: fn(Issue) -> String,
) -> Result<Outcome, ExportError> {
    let name = std::mem::take(&mut batch.name);
    let mut zip = WebPart::new()?;
    let mut resources = 0;
    let mut parts = 0;
    batch.group_by_location();
    while let Some(Some(file)) = stop_or(stop, batch.next_file(stop, describe)).await {
        let bytes = file.bytes();
        if bytes.len() > MAX_EXPORT_BYTES {
            batch.issues.push(describe(Issue::LargeFile(file.name)));
            continue;
        }
        if starts_new_part(zip.count, zip.bytes, bytes.len()) {
            let count = zip.count;
            if !zip.download(&name, parts + 1, stop, download).await? {
                return Ok(Outcome::Cancelled { parts });
            }
            resources += count;
            parts += 1;
            zip = WebPart::new()?;
        }
        if !zip.add(&file.name, bytes, stop).await? {
            return Ok(Outcome::Cancelled { parts });
        }
    }
    if stopped(stop) {
        return Ok(Outcome::Cancelled { parts });
    }
    if zip.count == 0 {
        return Err(batch.empty_error());
    }
    resources += zip.count;
    if !batch.issues.is_empty()
        && !zip
            .add(
                "_export-errors.txt",
                batch.issues.join("\n").as_bytes(),
                stop,
            )
            .await?
    {
        return Ok(Outcome::Cancelled { parts });
    }
    if !zip.download(&name, parts + 1, stop, download).await? {
        return Ok(Outcome::Cancelled { parts });
    }
    Ok(Outcome::Saved {
        resources,
        skipped: batch.issues.len(),
        parts: parts + 1,
    })
}

struct WebPart {
    zip: ZipClient,
    count: usize,
    bytes: usize,
}

impl WebPart {
    fn new() -> Result<Self, String> {
        Ok(Self {
            zip: ZipClient::new()?,
            count: 0,
            bytes: 0,
        })
    }

    async fn add(&mut self, name: &str, bytes: &[u8], stop: &AtomicBool) -> Result<bool, String> {
        let Some(result) = stop_or(stop, self.zip.add(name, bytes)).await else {
            return Ok(false);
        };
        result?;
        self.count += 1;
        self.bytes += bytes.len();
        Ok(true)
    }

    async fn download(
        self,
        name: &str,
        part: usize,
        stop: &AtomicBool,
        download: Download,
    ) -> Result<bool, String> {
        let Some(blob) = stop_or(stop, self.zip.finish()).await else {
            return Ok(false);
        };
        download(&part_name(name, part), blob?)?;
        Ok(true)
    }
}

/// The current part is owned by this operation; dropping it on cancellation
/// releases its worker even if a chunk or the final ZIP is still pending.
async fn stop_or<T>(stop: &AtomicBool, work: impl std::future::Future<Output = T>) -> Option<T> {
    use futures_util::future::{Either, select};
    use std::pin::pin;

    if stopped(stop) {
        return None;
    }
    let cancelled = async {
        while !stopped(stop) {
            gloo_timers::future::TimeoutFuture::new(16).await;
        }
    };
    match select(pin!(work), pin!(cancelled)).await {
        Either::Left((result, _)) if !stopped(stop) => Some(result),
        _ => None,
    }
}

//! Reactive file picker, task and drag/drop state for document workspaces.
use std::{future::Future, sync::Arc};

use nsh_core::prelude::*;

use crate::platform::files::{SelectedFile, pick_files, save_file};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Warning,
    Error,
}

pub(crate) fn log_file_name(name: &str) -> String {
    name.rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or("unnamed file")
        .chars()
        .filter(|character| !character.is_control())
        .take(160)
        .collect()
}

pub(crate) enum ExportOutcome {
    Saved,
    Failed,
}

#[derive(Clone, Copy)]
pub struct FileIo {
    owner: Owner,
    pub busy: Signal<bool>,
    pub drag_over: Signal<bool>,
    pub status: Signal<Option<(String, Tone)>>,
}

impl FileIo {
    pub fn new() -> Self {
        Self {
            owner: Owner::current(),
            busy: signal(false),
            drag_over: signal(false),
            status: signal(None),
        }
    }

    pub fn task(self, future: impl Future<Output = ()> + 'static) {
        self.owner.run(|| drop(spawn(future)));
    }

    pub fn begin(self, status: impl Into<String>) -> bool {
        if self.busy.get_untracked() {
            return false;
        }
        batch(|| {
            self.busy.set(true);
            self.notice(status, Tone::Normal);
        });
        true
    }

    pub fn notice(self, message: impl Into<String>, tone: Tone) {
        self.status.set(Some((message.into(), tone)));
    }

    pub fn pick(self, accept: &'static str, opened: impl Fn(Vec<SelectedFile>) + 'static) {
        self.pick_files(accept, true, opened);
    }

    pub fn pick_one(self, accept: &'static str, opened: impl Fn(SelectedFile) + 'static) {
        self.pick_files(accept, false, move |files| {
            if let Some(file) = files.into_iter().next() {
                opened(file);
            }
        });
    }

    fn pick_files(
        self,
        accept: &'static str,
        multiple: bool,
        opened: impl Fn(Vec<SelectedFile>) + 'static,
    ) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        let selection = pick_files(accept, multiple);
        self.task(async move {
            let selection = selection.await;
            batch(|| {
                self.busy.set(false);
                match selection {
                    Ok(files) if !files.is_empty() => opened(files),
                    Ok(_) => {}
                    Err(error) => self.notice(error, Tone::Error),
                }
            });
        });
    }

    pub fn export(
        self,
        name: String,
        filter: &'static str,
        extensions: &'static [&'static str],
        data: Arc<[u8]>,
        saved: impl FnOnce() + 'static,
    ) {
        self.export_observed(name, filter, extensions, data, move |outcome| {
            if matches!(outcome, ExportOutcome::Saved) {
                saved();
            }
        });
    }

    pub(crate) fn export_observed(
        self,
        name: String,
        filter: &'static str,
        extensions: &'static [&'static str],
        data: Arc<[u8]>,
        finished: impl FnOnce(ExportOutcome) + 'static,
    ) {
        if !self.begin("正在导出…") {
            return;
        }
        self.task(async move {
            let result = save_file(&name, filter, extensions, data).await;
            batch(|| {
                self.busy.set(false);
                match result {
                    Ok(true) => {
                        finished(ExportOutcome::Saved);
                        self.notice(format!("已导出 {name}。"), Tone::Normal);
                    }
                    Ok(false) => self.status.set(None),
                    Err(error) => {
                        finished(ExportOutcome::Failed);
                        self.notice(error, Tone::Error);
                    }
                }
            });
        });
    }
}

pub fn with_drop(
    page: View,
    test_id: &'static str,
    io: FileIo,
    opened: impl Fn(Vec<SelectedFile>) + 'static,
) -> View {
    #[cfg(target_arch = "wasm32")]
    {
        use crate::browser_files::{FileDrag, drops};
        use futures_util::StreamExt;
        let selector = match test_id {
            "lawnforge-dashboard" => "[data-testid='lawnforge-dashboard']",
            "smf-workspace" => "[data-testid='smf-workspace']",
            "compiled-workspace" => "[data-testid='compiled-workspace']",
            "rsb-patch-workspace" => "[data-testid='rsb-patch-workspace']",
            "pak-workspace" => "[data-testid='pak-workspace']",
            "dzip-workspace" => "[data-testid='dzip-workspace']",
            "wem-workspace" => "[data-testid='wem-workspace']",
            "bnk-workspace" => "[data-testid='bnk-workspace']",
            "newton-workspace" => "[data-testid='newton-workspace']",
            "particle-workspace" => "[data-testid='particle-workspace']",
            "reanim-workspace" => "[data-testid='reanim-workspace']",
            _ => unreachable!("unregistered converter workspace"),
        };
        if let Ok(mut events) = drops(selector, false) {
            drop(spawn(async move {
                while let Some(event) = events.next().await {
                    match event {
                        FileDrag::Hovered(hovered) => io.drag_over.set(hovered && !io.busy.get()),
                        FileDrag::Dropped(files) => {
                            io.drag_over.set(false);
                            opened(files.files);
                        }
                    }
                }
            }));
        }
        page.test_id(test_id)
    }
    #[cfg(not(target_arch = "wasm32"))]
    page.test_id(test_id)
        .on_file_drag_enter(move || io.drag_over.set(!io.busy.get()))
        .on_file_drag_leave(move || io.drag_over.set(false))
        .on_file_drop(move |event: &FileDropEvent| {
            io.drag_over.set(false);
            opened(
                event
                    .uris
                    .iter()
                    .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
                    .collect(),
            );
        })
}

#[cfg(test)]
mod tests {
    use super::log_file_name;

    #[test]
    fn operation_logs_keep_only_bounded_single_line_file_names() {
        assert_eq!(
            log_file_name("/private/user/folder/example.smf"),
            "example.smf"
        );
        assert_eq!(log_file_name("C:\\private\\pa\ny\rload.bin"), "payload.bin");
        assert_eq!(log_file_name(&"長".repeat(300)).chars().count(), 160);
    }
}

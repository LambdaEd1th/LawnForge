use nsh_core::prelude::*;
use rton_editor_core::{BinaryEncoding, ByteDocument, WorkerEditorMode, WorkerRtonSizeRequest};

use super::{I18n, RtonTab, RtonWorkspace, Surface, mode_name, rton_processing};

#[derive(Clone, Copy, PartialEq)]
struct EstimateKey {
    revision: u64,
    encoding: BinaryEncoding,
}

#[derive(Clone, Copy, PartialEq)]
struct Estimate {
    key: EstimateKey,
    bytes: Option<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct InspectorOutput {
    estimate: Signal<Option<Estimate>>,
    task: Stored<Option<Spawned<()>>>,
}

impl InspectorOutput {
    pub(super) fn new() -> Self {
        Self {
            estimate: signal(None),
            task: stored(None),
        }
    }

    pub(super) fn clear(self) {
        if let Some(task) = self.task.replace(None) {
            task.cancel();
        }
        if self.estimate.with_untracked(Option::is_some) {
            self.estimate.set(None);
        }
    }
}

impl RtonWorkspace {
    pub(crate) fn inspector_input(self, tab: RtonTab, i18n: I18n) -> String {
        if let Some(bytes) = tab
            .hex
            .current
            .with(|doc| doc.as_ref().map(ByteDocument::len))
        {
            format_panel_bytes(bytes)
        } else if tab.surface.with(Surface::mode).text_format().is_some() {
            i18n.t("summary-text-input")
        } else {
            i18n.t("summary-not-generated")
        }
    }

    pub(crate) fn inspector_output(self, tab: RtonTab, i18n: I18n) -> String {
        let mode = tab.surface.with(Surface::mode);
        if mode != WorkerEditorMode::RtonHex {
            let bytes = tab.text_byte_count.get();
            return if bytes == 0 {
                i18n.t("summary-not-generated")
            } else {
                format!("{} · {}", format_panel_bytes(bytes), mode_name(mode))
            };
        }

        let options = self.options();
        let name = match options.encoding {
            BinaryEncoding::Standard => "Standard",
            BinaryEncoding::Compact => "Compact",
        };
        let encoding = if options.encrypted {
            format!("{name} · {} RTON", i18n.t("toolbar-encrypted"))
        } else {
            options.encoding.label().to_owned()
        };
        let bytes = if options.encrypted {
            let key = EstimateKey {
                revision: tab.revision.get(),
                encoding: options.encoding,
            };
            tab.inspector.output.estimate.with(|estimate| {
                estimate
                    .filter(|estimate| estimate.key == key)
                    .and_then(|estimate| estimate.bytes)
            })
        } else {
            tab.hex
                .current
                .with(|doc| doc.as_ref().map(ByteDocument::len))
        };
        match bytes {
            Some(bytes) => format!("{} · {encoding}", format_panel_bytes(bytes)),
            None if options.encrypted => encoding,
            None => i18n.t("summary-not-generated"),
        }
    }

    // Called from the mounted Properties section. Don't serialize on the UI
    // thread, and cache a failed estimate too (e.g. the user is editing bytes).
    pub(crate) fn request_inspector_output_size(self, tab: RtonTab) {
        let options = self.options();
        let mode = tab.surface.with(Surface::mode);
        let output = tab.inspector.output;
        if !options.encrypted || mode != WorkerEditorMode::RtonHex {
            output.clear();
            return;
        }
        let key = EstimateKey {
            revision: tab.revision.get(),
            encoding: options.encoding,
        };
        let same_request =
            move |estimate: &Option<Estimate>| estimate.is_some_and(|estimate| estimate.key == key);
        if output.estimate.with_untracked(same_request) {
            return;
        }
        output.clear();
        output.estimate.set(Some(Estimate { key, bytes: None }));
        let task = tab.owner.run(|| {
            spawn(async move {
                let bytes = match tab.inspector_source() {
                    Ok(source) => rton_processing::rton_size(WorkerRtonSizeRequest {
                        document_id: None,
                        source: Some(source),
                        encode_options: options,
                    })
                    .await
                    .ok(),
                    Err(_) => None,
                };
                if tab.owner.is_live() && output.estimate.with_untracked(same_request) {
                    output.task.replace(None);
                    output.estimate.set(Some(Estimate { key, bytes }));
                }
            })
        });
        output.task.replace(Some(task));
    }
}

fn format_panel_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / 1024.0 / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::format_panel_bytes;

    #[test]
    fn displays_sizes_using_the_legacy_properties_units() {
        assert_eq!(format_panel_bytes(1023), "1023 B");
        assert_eq!(format_panel_bytes(1536), "1.5 KB");
        assert_eq!(format_panel_bytes(1_310_720), "1.25 MB");
    }
}

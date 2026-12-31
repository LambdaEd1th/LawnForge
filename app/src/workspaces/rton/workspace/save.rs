use super::*;

impl RtonWorkspace {
    pub fn save(self, export_as: Option<WorkerEditorMode>, i18n: I18n) {
        let Some(tab) = self.active.get() else {
            return;
        };
        if self.busy.get() || tab.opening_mode.get_untracked().is_some() {
            return;
        }
        let revision = tab.revision.get();
        let mode = export_as.unwrap_or_else(|| tab.surface.with(Surface::mode));
        let binary_baseline = (export_as.is_none() && mode == WorkerEditorMode::RtonHex)
            .then(|| tab.hex.current.get_untracked())
            .flatten();
        let source = if binary_baseline.is_none() {
            match tab.conversion_source(mode) {
                Ok(source) => Some(source),
                Err(error) => {
                    self.notice(error, true);
                    return;
                }
            }
        } else {
            None
        };
        let cipher_origin = if binary_baseline.is_some() {
            tab.cipher_origin.with(|original| original.clone())
        } else {
            None
        };
        let source_name = tab.name.get();
        let name = match mode.text_format() {
            Some(format)
                if export_as.is_none()
                    && matches!(
                        SourceFormat::from_file_name(&source_name),
                        SourceFormat::Yaml
                    )
                    && format == TextFormat::Yaml =>
            {
                file_paths::leaf_display_name(&source_name)
            }
            Some(format) => file_paths::export_text_name(&source_name, format),
            None => file_paths::export_rton_name(&source_name),
        };
        let options = self.options();
        self.busy.set(true);
        self.task(async move {
            let mut compatibility = None;
            let payload = match (binary_baseline.clone(), source, export_as.is_none()) {
                (Some(bytes), _, true) => encoded::hex_save_bytes(cipher_origin, bytes)
                    .await
                    .map(|bytes| (bytes, None)),
                (None, Some(WorkerDocumentSource::Text { text, .. }), true) => {
                    let baseline = SharedString::from(text.as_str().to_owned());
                    Ok((SaveBytes::Owned(text.into_bytes()), Some(baseline)))
                }
                (_, Some(source), false) => processing::convert(WorkerModeSwitchRequest {
                    source,
                    target_mode: mode,
                    encode_options: options,
                })
                .await
                .map(|output| {
                    compatibility = output.compatibility;
                    let bytes = match output.surface {
                        WorkerSurface::RtonBytes(bytes) => bytes,
                        WorkerSurface::Text { text, .. } => text.into_bytes(),
                    };
                    (SaveBytes::Owned(bytes), None)
                }),
                _ => Err(i18n.t("status-no-export-value")),
            };
            let result = match payload {
                Ok((bytes, clean)) => save_bytes(&name, bytes).await.map(|saved| (saved, clean)),
                Err(error) => Err(error),
            };
            batch(|| {
                self.busy.set(false);
                match result {
                    Ok((true, clean)) => {
                        if export_as.is_none() && tab.owner.is_live() {
                            tab.saved_as(revision, clean, binary_baseline);
                        }
                        log_status(
                            Tone::Normal,
                            if export_as.is_some() {
                                "Exported document"
                            } else {
                                "Saved document"
                            },
                        );
                        self.conversion_notice(
                            i18n,
                            i18n.t_args("status-exported-file", &[("name", name)]),
                            compatibility,
                        );
                    }
                    Ok((false, _)) => self.notice(i18n.t("status-export-cancelled"), false),
                    Err(error) => {
                        log_status(Tone::Error, "Could not save or export document");
                        self.notice(error, true);
                    }
                }
            });
        });
    }
}

pub(super) async fn save_bytes(
    name: &str,
    bytes: impl AsRef<[u8]> + Send + 'static,
) -> Result<bool, String> {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    let title = extension.unwrap_or_default().to_uppercase();
    crate::platform::files::save_file(name, &title, extension.as_slice(), bytes).await
}

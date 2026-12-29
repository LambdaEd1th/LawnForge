use std::sync::atomic::Ordering;
#[cfg(target_arch = "wasm32")]
use std::{cell::RefCell, rc::Rc};

use pam_editor_core::{ExportRequest, PamDocument};

use super::*;

#[derive(Clone)]
pub(super) struct Job {
    kind: ExportKind,
    cancelled: Arc<AtomicBool>,
    cancellable: bool,
    progress_visible: bool,
    #[cfg(target_arch = "wasm32")]
    notify: Rc<RefCell<Option<futures_channel::oneshot::Sender<()>>>>,
}

impl Job {
    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        #[cfg(target_arch = "wasm32")]
        if let Some(notify) = self.notify.borrow_mut().take() {
            let _ = notify.send(());
        }
    }
}

#[derive(Clone, Copy)]
enum Outcome {
    Saved,
    Cancelled,
    #[cfg(not(target_arch = "wasm32"))]
    Dismissed,
}

fn format_name(kind: ExportKind) -> &'static str {
    match kind {
        ExportKind::Png => "PNG",
        ExportKind::Apng => "APNG",
        ExportKind::Webp => "WebP",
        ExportKind::Json => "JSON",
        ExportKind::Yaml => "YAML",
        ExportKind::Toml => "TOML",
        ExportKind::Pam => "PAM",
        ExportKind::ImagesZip => "ZIP",
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn extension(kind: ExportKind) -> &'static str {
    match kind {
        ExportKind::Png => "png",
        ExportKind::Apng => "apng",
        ExportKind::Webp => "webp",
        ExportKind::Json => "json",
        ExportKind::Yaml => "yaml",
        ExportKind::Toml => "toml",
        ExportKind::Pam => "pam",
        ExportKind::ImagesZip => "zip",
    }
}

impl PamWorkspace {
    pub(in crate::workspaces::pam) fn exporting(self) -> Option<&'static str> {
        self.export
            .with(|job| job.as_ref().map(|job| format_name(job.kind)))
    }

    pub(in crate::workspaces::pam) fn can_cancel_export(self) -> bool {
        self.export.with(|job| {
            job.as_ref()
                .is_some_and(|job| job.cancellable && !job.cancelled.load(Ordering::Relaxed))
        })
    }

    pub(in crate::workspaces::pam) fn export_progress(self) -> Option<&'static str> {
        self.export.with(|job| {
            let job = job.as_ref().filter(|job| job.progress_visible)?;
            Some(match job.kind {
                ExportKind::Png => "Png",
                ExportKind::Apng => "Apng",
                ExportKind::Webp => "Webp",
                ExportKind::Json => "Json",
                ExportKind::Yaml => "Yaml",
                ExportKind::Toml => "Toml",
                ExportKind::Pam => "Pam",
                ExportKind::ImagesZip => "ImagesZip",
            })
        })
    }

    pub(in crate::workspaces::pam) fn export_cancel_requested(self) -> bool {
        self.export.with(|job| {
            job.as_ref()
                .is_some_and(|job| job.cancelled.load(Ordering::Relaxed))
        })
    }

    pub(in crate::workspaces::pam) fn cancel_export(self) {
        self.export.update(|job| {
            if let Some(job) = job.as_mut().filter(|job| job.cancellable) {
                job.cancel();
            }
        });
    }

    fn set_cancellable(self, can_cancel: bool) {
        self.export.update(|job| {
            if let Some(job) = job {
                job.cancellable = can_cancel;
                // On desktop the first cancellable phase starts after the
                // native file picker. Keep progress visible through writing.
                job.progress_visible |= can_cancel;
            }
        });
    }

    pub(in crate::workspaces::pam) fn set_export_scale(self, tab: PamTab, scale: Option<u32>) {
        if self.busy.get_untracked() || self.active.get_untracked() != Some(tab) {
            return;
        }
        tab.model.update(|model| {
            model.export_scale = scale.filter(|scale| (1..=4).contains(scale));
            if let Some(scale) = model.export_scale {
                model.export_size = model
                    .document
                    .pam
                    .size
                    .map(|side| (side * f64::from(scale)).round().clamp(1.0, 99_999.0) as u32);
            }
        });
    }

    pub(in crate::workspaces::pam) fn set_export_dimension(
        self,
        tab: PamTab,
        axis: usize,
        value: u32,
    ) {
        if self.busy.get_untracked() || self.active.get_untracked() != Some(tab) {
            return;
        }
        tab.model.update(|model| {
            model.export_size[axis.min(1)] = value.clamp(1, 99_999);
            model.export_scale = infer_scale(model.document.pam.size, model.export_size);
        });
    }

    pub(in crate::workspaces::pam) fn export_format(self, kind: ExportKind, locale: I18n) {
        if matches!(kind, ExportKind::Pam | ExportKind::ImagesZip) {
            self.save(kind == ExportKind::ImagesZip, locale);
            return;
        }
        if self.busy.get_untracked() {
            return;
        }
        let Some(tab) = self.active.get_untracked() else {
            return;
        };
        let frame = tab.frame.get_untracked();
        let (name, document, request) = tab.model.with_untracked(|model| {
            (
                file_name(model, kind),
                model.document.clone(),
                ExportRequest {
                    document_id: model.id,
                    operation_id: 1, // Each disposable worker handles one export.
                    kind,
                    sprite: model.active_sprite,
                    current_frame: frame,
                    frame_range: [model.frame_range.begin, model.frame_range.end],
                    image_filter: model.image_filter.clone(),
                    sprite_filter: model.sprite_filter.clone(),
                    size: model.export_size,
                    render_scale: model.export_scale.unwrap_or(1),
                    fps: model.speed_fps,
                },
            )
        });
        if matches!(kind, ExportKind::Png | ExportKind::Apng | ExportKind::Webp)
            && let Err(error) = (pam_editor_renderer::ExportTarget {
                size: request.size,
                scale: request.render_scale as f32,
            })
            .validate()
        {
            self.error(error.to_string());
            return;
        }
        self.stop();
        let cancelled = Arc::new(AtomicBool::new(false));
        #[cfg(target_arch = "wasm32")]
        let (notify, cancellation) = futures_channel::oneshot::channel();
        self.export.set(Some(Job {
            kind,
            cancelled: cancelled.clone(),
            cancellable: cfg!(target_arch = "wasm32"),
            progress_visible: cfg!(target_arch = "wasm32"),
            #[cfg(target_arch = "wasm32")]
            notify: Rc::new(RefCell::new(Some(notify))),
        }));
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let result = self
                .run_web_export(&name, document, request, cancellation, &cancelled)
                .await;
            #[cfg(not(target_arch = "wasm32"))]
            let result = self
                .run_native_export(&name, document, request, cancelled.clone())
                .await;
            let result = if cancelled.load(Ordering::Relaxed) {
                Ok(Outcome::Cancelled)
            } else {
                result
            };
            batch(|| {
                self.export.set(None);
                match result {
                    Ok(Outcome::Saved) => self.status.set(Some((
                        format!("{} · {name}", locale.pam("export_complete")),
                        false,
                    ))),
                    Ok(Outcome::Cancelled) => {
                        self.status
                            .set(Some((locale.pam("export_cancelled"), false)));
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    Ok(Outcome::Dismissed) => {}
                    Err(error) => self.error(error),
                }
            });
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn run_native_export(
        self,
        name: &str,
        document: Arc<PamDocument>,
        request: ExportRequest,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Outcome, String> {
        let filter = FileFilter::new(format_name(request.kind), [extension(request.kind)]);
        let Some(path) = FileDialog::new()
            .file_name(name)
            .filter(filter)
            .save_file()
            .await?
        else {
            return Ok(Outcome::Dismissed);
        };
        self.set_cancellable(true);
        let flag = cancelled.clone();
        let bytes = blocking(move || {
            pollster::block_on(pam_tool::processing::export_document(
                document, request, &flag,
            ))
        })
        .await
        .map_err(|error| error.to_string())?;
        if cancelled.load(Ordering::Relaxed) {
            return Ok(Outcome::Cancelled);
        }
        let bytes = bytes?;
        self.set_cancellable(false);
        blocking(move || crate::platform::files::write_path(&path, &bytes))
            .await
            .map_err(|error| error.to_string())??;
        Ok(Outcome::Saved)
    }

    #[cfg(target_arch = "wasm32")]
    async fn run_web_export(
        self,
        name: &str,
        document: Arc<PamDocument>,
        request: ExportRequest,
        cancellation: futures_channel::oneshot::Receiver<()>,
        cancelled: &AtomicBool,
    ) -> Result<Outcome, String> {
        let Some(bytes) = super::super::export_web::export(document, request, cancellation).await?
        else {
            return Ok(Outcome::Cancelled);
        };
        if cancelled.load(Ordering::Relaxed) {
            return Ok(Outcome::Cancelled);
        }
        self.set_cancellable(false);
        crate::platform::files::web::download(name, &bytes)?;
        Ok(Outcome::Saved)
    }
}

fn infer_scale(source: [f64; 2], target: [u32; 2]) -> Option<u32> {
    if source
        .into_iter()
        .any(|side| !side.is_finite() || side <= 0.0)
    {
        return None;
    }
    let [x, y] = [
        f64::from(target[0]) / source[0],
        f64::from(target[1]) / source[1],
    ];
    let nearest = x.round();
    ((x - y).abs() <= 0.01 && (1.0..=4.0).contains(&nearest) && (x - nearest).abs() <= 0.01)
        .then_some(nearest as u32)
}

pub(super) fn file_name(tab: &EditorTab, kind: ExportKind) -> String {
    let name = tab.display_name();
    let lower = name.to_ascii_lowercase();
    let suffixes = [
        ".pam.json",
        ".pam.yaml",
        ".pam.yml",
        ".pam.toml",
        ".json",
        ".yaml",
        ".yml",
        ".toml",
        ".pam",
    ];
    let base = suffixes
        .into_iter()
        .find(|suffix| lower.ends_with(suffix))
        .map_or(name.as_str(), |suffix| &name[..name.len() - suffix.len()]);
    let base = safe_name_piece(base);
    match kind {
        ExportKind::Json => format!("{base}.pam.json"),
        ExportKind::Yaml => format!("{base}.pam.yaml"),
        ExportKind::Toml => format!("{base}.pam.toml"),
        ExportKind::Pam => format!("{base}.pam"),
        ExportKind::ImagesZip => format!("{base}_sprites.zip"),
        ExportKind::Png | ExportKind::Apng | ExportKind::Webp => {
            let sprite = match tab.active_sprite {
                SpriteKey::Main => "main".to_owned(),
                SpriteKey::Sprite(index) => tab
                    .active_sprite_info()
                    .and_then(|sprite| sprite.name.clone())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| format!("sprite_{index}")),
            };
            let suffix = match kind {
                ExportKind::Png => "png",
                ExportKind::Apng => "apng",
                _ => "webp",
            };
            format!("{base}_{}.{suffix}", safe_name_piece(&sprite))
        }
    }
}

fn safe_name_piece(name: &str) -> String {
    let name = name.trim_matches(|ch: char| ch == '.' || ch.is_whitespace());
    let mut clean = String::new();
    for ch in name.chars() {
        let ch = if ch.is_control() || r#"/\<>:"|?*"#.contains(ch) {
            '_'
        } else {
            ch
        };
        if clean.len() + ch.len_utf8() > 100 {
            break;
        }
        clean.push(ch);
    }
    let clean = clean.trim_end_matches([' ', '.']);
    if clean.is_empty() {
        "animation".into()
    } else {
        clean.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimensions_keep_uniform_presets_and_distinguish_custom_canvas() {
        assert_eq!(infer_scale([32.0, 24.0], [64, 48]), Some(2));
        assert_eq!(infer_scale([32.0, 24.0], [64, 24]), None);
        assert_eq!(infer_scale([32.0, 24.0], [160, 120]), None);
        assert_eq!(infer_scale([0.0, 24.0], [1, 24]), None);
    }

    #[test]
    fn export_names_keep_dotted_stems_and_sprite_names_without_path_segments() {
        let mut tab = EditorTab::new_document(1, &Default::default()).unwrap();
        Arc::make_mut(&mut tab.document).source_name = "sun.flower.PAM.JSON".into();
        assert_eq!(file_name(&tab, ExportKind::Json), "sun.flower.pam.json");
        assert_eq!(file_name(&tab, ExportKind::Png), "sun.flower_main.png");
        tab.add_sprite().unwrap();
        Arc::make_mut(&mut tab.document).pam.sprite[0].name = Some("红/花".into());
        assert_eq!(file_name(&tab, ExportKind::Apng), "sun.flower_红_花.apng");
    }
}

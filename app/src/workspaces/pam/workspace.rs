use std::{
    future::Future,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use lawnforge_handoff::ToolFile;
use nsh_core::{
    element::{LinkedSignal, create_root, linked_signal},
    prelude::*,
};
use pam_editor_core::{ExportKind, PamInfo, SpecialLayerIndices, SpriteKey};
use pam_editor_formats::{InputFile, LoadedPam, load_pam_document};
use pam_editor_renderer::StageScene;
use pam_tool::model::{EditorTab, FrameRange, Locale};

use crate::{app_logs::push_application_log, i18n::pam as tr};

use super::stage::Presentation;

mod export;
mod preferences;

use preferences::PlaybackPreferences;

const PAM_EXTENSIONS: &[&str] = &["pam", "json", "yaml", "yml", "toml", "png"];
const MAX_INPUT_BYTES: u64 = 512 * 1024 * 1024;

fn log_file_outcome(action: &'static str, succeeded: bool) {
    // The on-screen status may name a path or show a detailed codec/IO error.
    let (level, outcome) = if succeeded {
        ("INFO", "succeeded")
    } else {
        ("ERROR", "failed")
    };
    push_application_log("PAM", level, "STATUS", format!("{action}: {outcome}"));
}

#[derive(Clone, Copy)]
pub(super) struct PamTab {
    pub(super) id: u64,
    owner: Owner,
    pub(super) model: Signal<EditorTab>,
    pub(super) frame: Signal<usize>,
    // The shell can replace both side panels while keeping this document open.
    pub(super) clip_pane: Signal<ClipPane>,
    pub(super) clip_query: Signal<String>,
    pub(super) property_group: Signal<PropertyGroup>,
    pub(super) frame_draft: LinkedSignal<Option<String>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ClipPane {
    Sprites,
    Labels,
    Layers,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PropertyGroup {
    All,
    Instance,
    Frame,
}

impl PartialEq for PamTab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum CloseTarget {
    Tab(PamTab),
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResourceKind {
    Images,
    Sprites,
}

#[derive(Clone, Copy)]
pub(crate) struct PamWorkspace {
    owner: Owner,
    pub(super) tabs: Signal<Vec<PamTab>>,
    pub(super) active: Signal<Option<PamTab>>,
    pub(super) pending_close: Signal<Option<CloseTarget>>,
    pub(super) clear_trigger: ElementRef,
    next_id: Signal<u64>,
    pub(super) busy: Memo<bool>,
    file_busy: Signal<bool>,
    export: Signal<Option<export::Job>>,
    pub(super) status: Signal<Option<(String, bool)>>,
    pub(super) cursor_world: Signal<Option<[f64; 2]>>,
    pub(super) drag_over: Signal<bool>,
    pub(super) properties: Signal<bool>,
    pub(super) show_scenes: Signal<bool>,
    pub(super) show_details: Signal<bool>,
    pub(super) resource_focus: ElementRef,
    pub(super) loaded: Memo<bool>,
    pub(super) condensed: Memo<bool>,
    pub(super) stage_focus: LinkedSignal<bool>,
    pub(super) stage: Presentation,
    // A hidden desktop selection must never open a modal on its own.
    pub(super) resource_dock: Signal<Option<ResourceKind>>,
    pub(super) resource_sheet: Signal<Option<ResourceKind>>,
    resource_trigger: Stored<Option<ElementRef>>,
    pub(super) playing: Signal<bool>,
    play_generation: Signal<u64>,
    pub(super) loop_playback: Signal<bool>,
    pub(super) reverse: Signal<bool>,
    pub(super) autoplay: Signal<bool>,
    pub(super) keep_speed: Signal<bool>,
    pub(super) boundary: Signal<bool>,
    speed_fps: Signal<Option<u32>>,
}

impl crate::session::Session for PamWorkspace {
    fn count(&self) -> usize {
        self.tabs.with(Vec::len)
    }
    fn documents(&self) -> Vec<crate::session::Document> {
        let workspace = *self;
        self.tabs.with(|tabs| {
            crate::session::ordered(tabs, self.active.get().map(|tab| tab.id), move |tab| {
                let tab = *tab;
                crate::session::Document::new(
                    tab.id,
                    tab.model.with(EditorTab::display_name),
                    tab.model.with(EditorTab::is_dirty),
                    move || workspace.activate(tab),
                )
            })
        })
    }
}

impl PamWorkspace {
    pub(crate) fn new(height: Memo<f32>) -> Self {
        let preferences = PlaybackPreferences::load();
        let tabs = signal(Vec::<PamTab>::new());
        let active = signal(None);
        let loaded = computed(move || active.get().is_some());
        let condensed = computed(move || height.get() < 540.0);
        cleanup(move || {
            for tab in tabs.get() {
                tab.owner.dispose();
            }
        });
        let file_busy = signal(false);
        let export = signal_with(None::<export::Job>, SignalEquals::Never);
        cleanup(move || {
            export.with_untracked(|job| {
                if let Some(job) = job {
                    job.cancel();
                }
            });
        });
        Self {
            owner: Owner::current(),
            tabs,
            active,
            pending_close: signal(None),
            clear_trigger: element_ref(),
            next_id: signal(1),
            busy: computed(move || file_busy.get() || export.with(Option::is_some)),
            file_busy,
            export,
            status: signal(None),
            cursor_world: signal(None),
            drag_over: signal(false),
            properties: signal(false),
            show_scenes: signal(true),
            show_details: signal(true),
            resource_focus: element_ref(),
            loaded,
            condensed,
            // The shell remounts the layout on width changes. Keep the user's
            // choice until the stage closes or the height crosses the breakpoint.
            stage_focus: linked_signal(move || loaded.get() && condensed.get()),
            stage: Presentation::new(),
            resource_dock: signal(None),
            resource_sheet: signal(None),
            resource_trigger: stored(None),
            playing: signal(false),
            play_generation: signal(0),
            loop_playback: signal(preferences.loop_playback),
            reverse: signal(preferences.reverse),
            autoplay: signal(preferences.autoplay),
            keep_speed: signal(preferences.keep_speed),
            boundary: signal(preferences.boundary),
            speed_fps: signal(preferences.speed_fps),
        }
    }

    pub(crate) fn is_busy(self) -> bool {
        self.busy.get()
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn park_stage(self) {
        self.stage.park();
    }

    fn preferences(self) -> pam_tool::model::Preferences {
        self.playback_preferences().into()
    }

    fn playback_preferences(self) -> PlaybackPreferences {
        PlaybackPreferences {
            loop_playback: self.loop_playback.get_untracked(),
            reverse: self.reverse.get_untracked(),
            autoplay: self.autoplay.get_untracked(),
            keep_speed: self.keep_speed.get_untracked(),
            boundary: self.boundary.get_untracked(),
            speed_fps: self.speed_fps.get_untracked(),
        }
    }

    fn set_playback_flag(self, flag: Signal<bool>, value: bool) {
        if flag.get_untracked() != value {
            flag.set(value);
            self.playback_preferences().save();
        }
    }

    pub(super) fn set_loop(self, value: bool) {
        self.set_playback_flag(self.loop_playback, value);
    }

    pub(super) fn set_reverse(self, value: bool) {
        self.set_playback_flag(self.reverse, value);
    }

    pub(super) fn set_autoplay(self, value: bool) {
        self.set_playback_flag(self.autoplay, value);
    }

    pub(super) fn set_keep_speed(self, value: bool) {
        if self.keep_speed.get_untracked() == value {
            return;
        }
        // The previous editor remembers the active document's FPS at the
        // moment the switch is enabled; disabling it clears that value.
        let speed_fps = if value {
            self.active
                .get_untracked()
                .map(|tab| tab.model.with_untracked(|model| model.speed_fps))
        } else {
            None
        };
        batch(|| {
            self.keep_speed.set(value);
            self.speed_fps.set(speed_fps);
        });
        self.playback_preferences().save();
    }

    pub(super) fn set_boundary(self, value: bool) {
        self.set_playback_flag(self.boundary, value);
    }

    fn task(self, task: impl Future<Output = ()> + 'static) {
        self.owner.run(move || drop(spawn(task)));
    }

    pub(super) fn toggle_scenes(self) {
        batch(|| {
            if self.resource_dock.get_untracked().is_some() {
                self.resource_trigger.replace(None);
                self.resource_dock.set(None);
                self.show_scenes.set(true);
            } else {
                self.show_scenes.update(|value| *value = !*value);
            }
        });
    }

    pub(super) fn resource(self, docked: bool) -> Signal<Option<ResourceKind>> {
        if docked {
            self.resource_dock
        } else {
            self.resource_sheet
        }
    }

    pub(super) fn toggle_resource(self, kind: ResourceKind, trigger: ElementRef, docked: bool) {
        let selection = self.resource(docked);
        if selection.get_untracked() == Some(kind) {
            self.close_resource();
            return;
        }
        if docked {
            after_answer(move || self.resource_focus.focus());
        }
        self.resource_trigger.replace(Some(trigger));
        selection.set(Some(kind));
    }

    pub(super) fn close_resource(self) {
        let selection = if self.resource_sheet.get_untracked().is_some() {
            self.resource_sheet
        } else {
            self.resource_dock
        };
        selection.set(None);
        let Some(trigger) = self.resource_trigger.replace(None) else {
            return;
        };
        self.owner.run(move || {
            after_answer(move || {
                if selection.get_untracked().is_none() {
                    trigger.focus();
                }
            });
        });
    }

    fn append(self, tab: EditorTab, play: bool) {
        let id = tab.id;
        let (_, tab) = self.owner.run(|| {
            create_root(|| {
                let frame = signal(tab.current_frame);
                let model = signal_with(tab, SignalEquals::Never);
                // Changing the stage zoom or layout must not reset an unapplied
                // frame edit. A different sprite, revision or frame must.
                let source =
                    computed(move || model.with(|m| (m.document_revision, m.active_sprite)));
                PamTab {
                    id,
                    owner: Owner::current(),
                    model,
                    frame,
                    clip_pane: signal(ClipPane::Sprites),
                    clip_query: signal(String::new()),
                    property_group: signal(PropertyGroup::All),
                    frame_draft: linked_signal(move || {
                        frame.get();
                        source.get();
                        None
                    }),
                }
            })
        });
        self.next_id.set(id.wrapping_add(1).max(1));
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.switch_to(Some(tab), play);
            self.status.set(None);
        });
    }

    pub(crate) fn new_document(self) {
        match EditorTab::new_document(self.next_id.get(), &self.preferences()) {
            Ok(tab) => self.append(tab, false),
            Err(error) => self.error(error),
        }
    }

    fn loaded(self, result: Result<Option<LoadedPam>, String>) {
        batch(|| {
            self.file_busy.set(false);
            match result {
                Ok(Some(loaded)) => {
                    let preferences = self.preferences();
                    self.append(
                        EditorTab::from_document(
                            self.next_id.get(),
                            loaded.document,
                            loaded.loaded_images,
                            loaded.original_pam_bytes,
                            &preferences,
                            Vec::new(),
                        ),
                        preferences.autoplay,
                    );
                    log_file_outcome("Open PAM", true);
                }
                Ok(None) => {}
                Err(error) => {
                    log_file_outcome("Open PAM", false);
                    self.error(error);
                }
            }
        });
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        self.file_busy.set(true);
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let result = read_extracted(files);
            #[cfg(not(target_arch = "wasm32"))]
            let result = blocking(move || read_extracted(files))
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result);
            self.loaded(result.map(Some));
        });
    }

    pub(super) fn activate(self, tab: PamTab) {
        if self.active.get_untracked() != Some(tab) {
            self.switch_to(Some(tab), self.playing.get_untracked());
        }
        self.status.set(None);
    }

    fn switch_to(self, next: Option<PamTab>, play: bool) {
        batch(|| {
            // The running timer is bound to a tab. Only restart it when
            // switching an already playing workspace or loading with autoplay.
            self.stop();
            self.cursor_world.set(None);
            self.active.set(next);
            if next.is_none() {
                self.resource_trigger.replace(None);
                self.resource_dock.set(None);
                self.resource_sheet.set(None);
                self.properties.set(false);
                self.status.set(None);
            }
            #[cfg(target_arch = "wasm32")]
            if next.is_none() {
                self.stage.park();
            }
            if next.is_some() && play {
                self.toggle_play();
            }
        });
    }

    pub(super) fn request_close(self, tab: PamTab) {
        if tab.model.with(EditorTab::is_dirty) {
            self.pending_close.set(Some(CloseTarget::Tab(tab)));
        } else {
            self.close(tab);
        }
    }

    pub(super) fn close(self, tab: PamTab) {
        self.pending_close.set(None);
        let next = self.tabs.with(|tabs| {
            let index = tabs.iter().position(|current| *current == tab)?;
            tabs.get(index + 1)
                .copied()
                .or_else(|| index.checked_sub(1).map(|i| tabs[i]))
        });
        batch(|| {
            if self.active.get() == Some(tab) {
                self.switch_to(next, self.playing.get_untracked());
            }
            self.tabs
                .update(|tabs| tabs.retain(|current| *current != tab));
        });
        // Dispose the model after its last tab/stage bindings have unmounted.
        after_answer(move || tab.owner.dispose());
    }

    pub(super) fn request_clear(self) {
        if self.busy.get_untracked() || self.tabs.with_untracked(Vec::is_empty) {
            return;
        }
        if self.tabs.with_untracked(|tabs| {
            tabs.iter()
                .any(|tab| tab.model.with_untracked(EditorTab::is_dirty))
        }) {
            self.pending_close.set(Some(CloseTarget::All));
        } else {
            self.clear_tabs();
        }
    }

    pub(super) fn cancel_close(self, target: CloseTarget) {
        if self.pending_close.get_untracked() != Some(target) {
            return;
        }
        self.pending_close.set(None);
        if target == CloseTarget::All {
            self.owner.run(move || {
                after_answer(move || {
                    if self.pending_close.get_untracked().is_none() {
                        self.clear_trigger.focus();
                    }
                });
            });
        }
    }

    pub(super) fn confirm_close(self, target: CloseTarget) {
        if self.pending_close.get_untracked() == Some(target) {
            match target {
                CloseTarget::Tab(tab) => self.close(tab),
                CloseTarget::All => self.clear_tabs(),
            }
        }
    }

    fn clear_tabs(self) {
        let tabs = self.tabs.get_untracked();
        batch(|| {
            self.pending_close.set(None);
            self.switch_to(None, false);
            self.tabs.set(Vec::new());
        });
        after_answer(move || {
            for tab in tabs {
                tab.owner.dispose();
            }
        });
    }

    fn error(self, error: String) {
        self.status.set(Some((error, true)));
    }

    pub(super) fn open(self, directory: bool) {
        if self.busy.get() {
            return;
        }
        self.file_busy.set(true);
        #[cfg(target_arch = "wasm32")]
        match crate::browser_files::pick_filtered(".pam,.json,.yaml,.yml,.toml,.png", directory) {
            Ok(pick) => self.task(async move {
                let files = pick
                    .await
                    .into_iter()
                    .map(crate::browser_files::named_file)
                    .collect();
                self.loaded(read_browser(files).await);
            }),
            Err(error) => self.loaded(Err(error)),
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dialog = FileDialog::new();
            let pick = if directory {
                dialog.open_folders()
            } else {
                dialog
                    .filter(FileFilter::new(
                        "PAM / JSON / YAML / TOML / PNG",
                        PAM_EXTENSIONS.iter().copied(),
                    ))
                    .open_files()
            };
            self.task(async move {
                let result = match pick.await {
                    Ok(paths) if paths.is_empty() => Ok(None),
                    Ok(paths) => read_native(paths).await,
                    Err(error) => Err(error),
                };
                self.loaded(result);
            });
        }
    }

    pub(crate) fn open_selected(self, files: Vec<crate::platform::files::SelectedFile>) {
        if self.busy.get_untracked() || files.is_empty() {
            return;
        }
        self.file_busy.set(true);
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let result = read_browser(
                files
                    .into_iter()
                    .map(crate::browser_files::named_file)
                    .collect(),
            )
            .await;
            #[cfg(not(target_arch = "wasm32"))]
            let result = read_native(files).await;
            self.loaded(result);
        });
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn drop_browser(self, files: crate::browser_files::DroppedFiles) {
        if !self.busy.get() {
            self.file_busy.set(true);
            self.task(async move {
                let result = match files.named().await {
                    Ok(files) => read_browser(files).await,
                    Err(error) => Err(error),
                };
                self.loaded(result);
            });
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn drop_native(self, event: &FileDropEvent) {
        self.drag_over.set(false);
        if self.busy.get() {
            return;
        }
        let paths = event
            .uris
            .iter()
            .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
            .collect::<Vec<_>>();
        self.open_selected(paths);
    }

    pub(super) fn save(self, images: bool, locale: Locale) {
        if self.busy.get() {
            return;
        }
        let Some(tab) = self.active.get() else {
            return;
        };
        let action = if images { "Export sprites" } else { "Save PAM" };
        let (document, name, unchanged, loaded_images) = tab.model.with(|tab| {
            let kind = if images {
                ExportKind::ImagesZip
            } else {
                ExportKind::Pam
            };
            let name = export::file_name(tab, kind);
            let saved = tab.unchanged_pam_bytes();
            (tab.document.clone(), name, saved, tab.loaded_images)
        });
        if images && loaded_images == 0 {
            log_file_outcome(action, false);
            self.error(tr(locale, "export_images_empty"));
            return;
        }
        self.file_busy.set(true);
        self.task(async move {
            let pam = document.clone();
            let encode = async move {
                if images {
                    pam_editor_worker::export_images(&pam, &AtomicBool::new(false))
                        .await
                        .map(Arc::<[u8]>::from)
                } else if let Some(unchanged) = unchanged {
                    Ok(unchanged)
                } else {
                    pam_editor_core::encode_pam_bytes(&pam.pam)
                        .map(Arc::<[u8]>::from)
                        .map_err(|err| err.to_string())
                }
            };
            #[cfg(target_arch = "wasm32")]
            let bytes = encode.await;
            #[cfg(not(target_arch = "wasm32"))]
            let bytes = blocking(move || pollster::block_on(encode))
                .await
                .map_err(|error| error.to_string())
                .and_then(|output| output);
            let result = match bytes {
                Ok(bytes) => save_bytes(&name, images, bytes.clone())
                    .await
                    .map(|saved| (saved, bytes)),
                Err(error) => Err(error),
            };
            batch(|| {
                self.file_busy.set(false);
                match result {
                    Ok((true, bytes)) => {
                        log_file_outcome(action, true);
                        if !images && tab.owner.is_live() {
                            tab.model.update(|tab| {
                                tab.saved_pam = document.pam.clone();
                                tab.original_pam_bytes = Some(bytes);
                                tab.never_saved = false;
                            });
                        }
                        let key = if images {
                            "export_images_complete"
                        } else {
                            "saved"
                        };
                        self.status
                            .set(Some((format!("{} · {name}", tr(locale, key)), false)));
                    }
                    Ok((false, _)) => {}
                    Err(error) => {
                        log_file_outcome(action, false);
                        self.error(error);
                    }
                }
            });
        });
    }

    pub(crate) fn stop(self) {
        self.playing.set(false);
        self.play_generation
            .update(|current| *current = current.wrapping_add(1));
    }

    pub(super) fn toggle_play(self) {
        if self.playing.get() {
            self.stop();
            return;
        }
        let Some(tab) = self
            .active
            .get()
            .filter(|tab| tab.model.with(EditorTab::frame_count) > 0)
        else {
            return;
        };
        let generation = self.play_generation.get();
        self.playing.set(true);
        self.task(async move {
            loop {
                let fps = tab.model.with(|tab| tab.speed_fps).clamp(1, 120);
                timer(Duration::from_secs_f64(1.0 / f64::from(fps))).await;
                if self.play_generation.get() != generation || self.active.get() != Some(tab) {
                    break;
                }
                self.advance(1, false);
            }
        });
    }

    pub(super) fn seek(self, frame: usize) {
        self.stop();
        if let Some(tab) = self.active.get() {
            let range = tab.model.with(|tab| tab.frame_range);
            tab.frame.set(frame.clamp(range.begin, range.end));
        }
    }

    pub(super) fn advance(self, amount: isize, manual: bool) {
        if manual {
            self.stop();
        }
        let Some(tab) = self.active.get() else {
            return;
        };
        let range = tab.model.with(|tab| tab.frame_range);
        let direction = if self.reverse.get() { -amount } else { amount };
        let next = tab.frame.get() as isize + direction;
        let loop_playback = manual || self.loop_playback.get();
        let frame = if next > range.end as isize {
            if loop_playback {
                range.begin
            } else {
                self.stop();
                range.end
            }
        } else if next < range.begin as isize {
            if loop_playback {
                range.end
            } else {
                self.stop();
                range.begin
            }
        } else {
            next as usize
        };
        tab.frame.set(frame);
    }

    pub(super) fn set_range(self, begin: bool, value: usize) {
        self.stop();
        let Some(tab) = self.active.get() else {
            return;
        };
        batch(|| {
            tab.model.update(|tab| {
                let value = value.min(tab.frame_count().saturating_sub(1));
                if begin {
                    tab.frame_range.begin = value;
                    tab.frame_range.end = tab.frame_range.end.max(value);
                } else {
                    tab.frame_range.end = value;
                    tab.frame_range.begin = tab.frame_range.begin.min(value);
                }
                tab.selected_label = None;
            });
            let FrameRange { begin, end } = tab.model.with(|tab| tab.frame_range);
            tab.frame.set(tab.frame.get().clamp(begin, end));
        });
    }

    pub(super) fn set_speed(self, value: u32) {
        let value = value.clamp(1, 120);
        if let Some(tab) = self.active.get() {
            tab.model.update(|tab| tab.speed_fps = value);
            if self.keep_speed.get_untracked() && self.speed_fps.get_untracked() != Some(value) {
                self.speed_fps.set(Some(value));
                self.playback_preferences().save();
            }
        }
    }

    pub(super) fn select_sprite(self, key: SpriteKey) {
        self.stop();
        if let Some(tab) = self.active.get() {
            batch(|| {
                tab.model.update(|tab| {
                    tab.active_sprite = key;
                    tab.selected_label = None;
                    tab.frame_range = FrameRange {
                        begin: 0,
                        end: tab.frame_count().saturating_sub(1),
                    };
                    if !self.keep_speed.get() {
                        tab.speed_fps = tab
                            .active_sprite_info()
                            .and_then(|sprite| sprite.frame_rate)
                            .unwrap_or(tab.document.pam.frame_rate as f64)
                            .round()
                            .clamp(1.0, 120.0) as u32;
                    }
                });
                tab.frame.set(if self.reverse.get() {
                    tab.model.with(|tab| tab.frame_range.end)
                } else {
                    0
                });
            });
        }
    }

    pub(super) fn select_label(self, index: Option<usize>) {
        self.stop();
        if let Some(tab) = self.active.get() {
            batch(|| {
                tab.model.update(|model| {
                    let label = index.and_then(|index| model.labels().into_iter().nth(index));
                    model.selected_label = index.filter(|_| label.is_some());
                    model.frame_range = label.map_or_else(
                        || FrameRange {
                            begin: 0,
                            end: model.frame_count().saturating_sub(1),
                        },
                        |label| FrameRange {
                            begin: label.begin,
                            end: label.end,
                        },
                    );
                });
                let FrameRange { begin, end } = tab.model.with(|model| model.frame_range);
                tab.frame.set(if self.reverse.get() { end } else { begin });
            });
        }
    }

    pub(super) fn select_special_layer(
        self,
        indices: fn(&SpecialLayerIndices) -> &[usize],
        selected: Option<usize>,
    ) {
        if let Some(tab) = self.active.get() {
            tab.model.update(|model| {
                for &index in indices(&model.special_layers) {
                    if let Some(visible) = model.sprite_filter.get_mut(index) {
                        *visible = Some(index) == selected;
                    }
                }
            });
        }
    }

    pub(super) fn set_ground_swatch(self, visible: bool) {
        if let Some(tab) = self.active.get() {
            tab.model.update(|model| {
                for &index in &model.special_layers.ground_swatch_layers {
                    if let Some(visible_filter) = model.sprite_filter.get_mut(index) {
                        *visible_filter = visible;
                    }
                }
            });
        }
    }

    pub(super) fn edit(self, change: impl FnOnce(&mut EditorTab) -> Result<bool, String>) {
        if self.busy.get() {
            return;
        }
        self.stop();
        let Some(tab) = self.active.get() else {
            return;
        };
        batch(|| {
            let frame = tab.frame.get();
            let mut next = frame;
            let mut error = None;
            tab.model.update(|model| {
                model.current_frame = frame;
                if let Err(failure) = change(model) {
                    error = Some(failure);
                }
                next = model.current_frame;
            });
            tab.frame.set(next);
            if let Some(error) = error {
                self.error(error);
            }
        });
    }

    pub(super) fn edit_pam(self, edit: impl FnOnce(&mut PamInfo, SpriteKey, usize)) {
        self.edit(|tab| tab.edit(false, edit));
    }

    pub(super) fn resize_stage(
        self,
        target: PamTab,
        position: [f64; 2],
        dimensions: [f64; 2],
        viewport: [f32; 2],
        locked_scale: f32,
    ) {
        if self.active.get_untracked() != Some(target)
            || target.model.with_untracked(|model| {
                model.document.pam.position == position && model.document.pam.size == dimensions
            })
        {
            return;
        }
        self.edit(|model| {
            let changed = model.edit(true, |pam, _, _| {
                pam.position = position;
                pam.size = dimensions;
            })?;
            if changed {
                // Fit changes with the document bounds. Keep the opposite
                // edge and content stationary while dragging the handle.
                model.zoom = (locked_scale / camera_fit(model, viewport)).clamp(0.0001, 10_000.0);
            }
            Ok(changed)
        });
    }

    pub(super) fn finish_stage_edit(self, target: PamTab) {
        if target.owner.is_live()
            && untracked(|| self.tabs.try_get()).is_some_and(|tabs| tabs.contains(&target))
            && target
                .model
                .with_untracked(|model| model.pending_edit.is_some())
        {
            target.model.update(EditorTab::finish_edit_gesture);
        }
    }

    pub(super) fn add_sprite(self) {
        self.edit(|tab| {
            let changed = tab.add_sprite()?;
            if changed && !self.keep_speed.get_untracked() {
                tab.speed_fps = u32::try_from(tab.document.pam.frame_rate)
                    .unwrap_or(30)
                    .clamp(1, 120);
            }
            Ok(changed)
        });
    }

    pub(super) fn reset_view(self) {
        if let Some(tab) = self.active.get() {
            tab.model.update(|tab| {
                let bounds = tab.document.stage_bounds();
                tab.zoom = 1.0;
                tab.pan = [
                    -bounds.x - bounds.width / 2.0,
                    -bounds.y - bounds.height / 2.0,
                ];
            });
        }
    }

    pub(super) fn zoom(self, size: [f32; 2], point: [f32; 2], factor: f32) {
        if let Some(tab) = self.active.get() {
            tab.model.update(|tab| {
                let scale = camera_scale(tab, size);
                let offset = [point[0] - size[0] / 2.0, point[1] - size[1] / 2.0];
                tab.zoom = (tab.zoom * factor).clamp(0.05, 64.0);
                let next = camera_scale(tab, size);
                for (i, offset) in offset.into_iter().enumerate() {
                    tab.pan[i] += offset / next - offset / scale;
                }
            });
        }
    }

    pub(super) fn pan_stage(self, target: PamTab, size: [f32; 2], pan: [f32; 2], delta: [f32; 2]) {
        if self.active.get_untracked() == Some(target) {
            target.model.update(|tab| {
                let scale = camera_scale(tab, size);
                tab.pan = std::array::from_fn(|i| pan[i] + delta[i] / scale);
            });
        }
    }

    pub(super) fn scene(self, dark: bool) -> StageScene {
        let boundary = self.boundary.get();
        if let Some(tab) = self.active.get() {
            let mut scene = tab.model.with(|tab| tab.stage_scene(boundary, dark));
            scene.frame = tab.frame.get();
            scene
        } else {
            StageScene {
                dark_background: dark,
                ..StageScene::default()
            }
        }
    }
}

pub(super) fn camera_scale(tab: &EditorTab, size: [f32; 2]) -> f32 {
    camera_fit(tab, size) * tab.zoom
}

fn camera_fit(tab: &EditorTab, size: [f32; 2]) -> f32 {
    StageScene::fit_scale(tab.document.stage_bounds(), size)
}

fn supported(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        PAM_EXTENSIONS
            .iter()
            .any(|candidate| ext.eq_ignore_ascii_case(candidate))
    })
}

fn file_budget(total: &mut u64, next: u64) -> Result<(), String> {
    *total = total.saturating_add(next);
    if *total > MAX_INPUT_BYTES {
        Err("PAM and its assets exceed the 512 MiB input limit".into())
    } else {
        Ok(())
    }
}

fn read_extracted(files: Vec<ToolFile>) -> Result<LoadedPam, String> {
    let mut total = 0;
    let mut inputs = Vec::with_capacity(files.len());
    for file in files {
        file_budget(&mut total, file.bytes.len() as u64)?;
        let (path, bytes) = file.into_bytes();
        inputs.push(InputFile::new(path, bytes));
    }
    load_pam_document(&inputs).map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
async fn read_browser(files: Vec<(String, web_sys::File)>) -> Result<Option<LoadedPam>, String> {
    use wasm_bindgen_futures::JsFuture;

    if files.is_empty() {
        return Ok(None);
    }
    let mut bytes = 0;
    let mut inputs = Vec::new();
    for (path, file) in files {
        if !supported(&path) {
            continue;
        }
        file_budget(&mut bytes, file.size() as u64)?;
        let array = JsFuture::from(file.array_buffer())
            .await
            .map_err(crate::browser_files::js_error)?;
        inputs.push(InputFile::new(
            path,
            js_sys::Uint8Array::new(&array).to_vec(),
        ));
    }
    inputs.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    load_pam_document(&inputs)
        .map(Some)
        .map_err(|error| error.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
async fn read_native(paths: Vec<std::path::PathBuf>) -> Result<Option<LoadedPam>, String> {
    blocking(move || {
        let mut queue = paths;
        let mut inputs = Vec::new();
        let mut bytes = 0;
        while let Some(path) = queue.pop() {
            let error = |error: std::io::Error| format!("{}: {error}", path.display());
            let metadata = std::fs::symlink_metadata(&path).map_err(error)?;
            if metadata.is_dir() {
                for entry in std::fs::read_dir(&path).map_err(error)? {
                    queue.push(entry.map_err(error)?.path());
                }
            } else if metadata.is_file() && supported(&path.to_string_lossy()) {
                file_budget(&mut bytes, metadata.len())?;
                inputs.push(InputFile::new(
                    path.to_string_lossy(),
                    std::fs::read(&path).map_err(error)?,
                ));
            }
        }
        inputs.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        load_pam_document(&inputs)
            .map(Some)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(not(target_arch = "wasm32"))]
async fn save_bytes(name: &str, images: bool, bytes: Arc<[u8]>) -> Result<bool, String> {
    let filter = if images {
        FileFilter::new("PNG ZIP", ["zip"])
    } else {
        FileFilter::new("PAM", ["pam"])
    };
    let Some(path) = FileDialog::new()
        .file_name(name)
        .filter(filter)
        .save_file()
        .await?
    else {
        return Ok(false);
    };
    blocking(move || std::fs::write(path, bytes))
        .await
        .map_err(|error| error.to_string())?
        .map(|()| true)
        .map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
async fn save_bytes(name: &str, _images: bool, bytes: Arc<[u8]>) -> Result<bool, String> {
    crate::browser_files::download(name, &bytes).map(|()| true)
}

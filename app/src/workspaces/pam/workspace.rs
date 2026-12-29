use crate::i18n::I18n;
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
use pam_tool::model::{EditorTab, FrameRange};

use crate::app_logs::push_application_log;

use super::stage::Presentation;

mod documents;
mod editing;
mod export;
mod playback;
mod preferences;

use preferences::PlaybackPreferences;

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
    pub(super) property_draft: LinkedSignal<Option<(Property, String)>>,
    pub(super) frame_draft: LinkedSignal<Option<String>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Property {
    Size(usize),
    Fps,
    SpriteName,
    SpriteFps,
    Label(usize),
    Instance {
        frame: usize,
        index: i32,
        component: &'static str,
    },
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
    fn handoff_blocked(&self) -> bool {
        self.busy.get()
    }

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
                    property_draft: linked_signal(move || {
                        source.get();
                        None
                    }),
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
        batch(|| {
            if crate::session::close(self.tabs, self.active, tab) {
                self.switch_to(self.active.get_untracked(), self.playing.get_untracked());
            }
        });
        // Dispose the model after its last tab/stage bindings have unmounted.
        crate::session::dispose_tab(tab.owner);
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
        for tab in tabs {
            crate::session::dispose_tab(tab.owner);
        }
    }

    fn error(self, error: String) {
        self.status.set(Some((error, true)));
    }
}

pub(super) fn camera_scale(tab: &EditorTab, size: [f32; 2]) -> f32 {
    camera_fit(tab, size) * tab.zoom
}

fn camera_fit(tab: &EditorTab, size: [f32; 2]) -> f32 {
    StageScene::fit_scale(tab.document.stage_bounds(), size)
}

use super::*;

impl PamWorkspace {
    pub(in crate::workspaces::pam) fn set_ground_swatch(self, visible: bool) {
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

    pub(in crate::workspaces::pam) fn edit(
        self,
        change: impl FnOnce(&mut EditorTab) -> Result<bool, String>,
    ) {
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

    pub(in crate::workspaces::pam) fn edit_pam(
        self,
        edit: impl FnOnce(&mut PamInfo, SpriteKey, usize),
    ) {
        self.edit(|tab| tab.edit(false, edit));
    }

    pub(in crate::workspaces::pam) fn resize_stage(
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

    pub(in crate::workspaces::pam) fn finish_stage_edit(self, target: PamTab) {
        if target.owner.is_live()
            && untracked(|| self.tabs.try_get()).is_some_and(|tabs| tabs.contains(&target))
            && target
                .model
                .with_untracked(|model| model.pending_edit.is_some())
        {
            target.model.update(EditorTab::finish_edit_gesture);
        }
    }

    pub(in crate::workspaces::pam) fn add_sprite(self) {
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

    pub(in crate::workspaces::pam) fn reset_view(self) {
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

    pub(in crate::workspaces::pam) fn zoom(self, size: [f32; 2], point: [f32; 2], factor: f32) {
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

    pub(in crate::workspaces::pam) fn pan_stage(
        self,
        target: PamTab,
        size: [f32; 2],
        pan: [f32; 2],
        delta: [f32; 2],
    ) {
        if self.active.get_untracked() == Some(target) {
            target.model.update(|tab| {
                let scale = camera_scale(tab, size);
                tab.pan = std::array::from_fn(|i| pan[i] + delta[i] / scale);
            });
        }
    }

    pub(in crate::workspaces::pam) fn scene(self, dark: bool) -> StageScene {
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

use super::*;

impl PamWorkspace {
    pub(crate) fn stop(self) {
        self.playing.set(false);
        self.play_generation
            .update(|current| *current = current.wrapping_add(1));
    }

    pub(in crate::workspaces::pam) fn toggle_play(self) {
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

    pub(in crate::workspaces::pam) fn seek(self, frame: usize) {
        self.stop();
        if let Some(tab) = self.active.get() {
            let range = tab.model.with(|tab| tab.frame_range);
            tab.frame.set(frame.clamp(range.begin, range.end));
        }
    }

    pub(in crate::workspaces::pam) fn advance(self, amount: isize, manual: bool) {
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

    pub(in crate::workspaces::pam) fn set_range(self, begin: bool, value: usize) {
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

    pub(in crate::workspaces::pam) fn set_speed(self, value: u32) {
        let value = value.clamp(1, 120);
        if let Some(tab) = self.active.get() {
            tab.model.update(|tab| tab.speed_fps = value);
            if self.keep_speed.get_untracked() && self.speed_fps.get_untracked() != Some(value) {
                self.speed_fps.set(Some(value));
                preferences::save(self.preferences());
            }
        }
    }

    pub(in crate::workspaces::pam) fn select_sprite(self, key: SpriteKey) {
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

    pub(in crate::workspaces::pam) fn select_label(self, index: Option<usize>) {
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

    pub(in crate::workspaces::pam) fn select_special_layer(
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
}

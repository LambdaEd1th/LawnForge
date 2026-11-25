use std::sync::Arc;

use pam_editor_core::{FrameInfo, PamDocument, PamInfo, SpriteInfo, SpriteKey};

use super::{EditorTab, Preferences};

const HISTORY_LIMIT: usize = 100;

impl EditorTab {
    pub fn new_document(id: u64, preferences: &Preferences) -> Result<Self, String> {
        let pam = PamInfo {
            version: 6,
            frame_rate: 30,
            position: [0.0; 2],
            size: [640.0, 480.0],
            image: vec![],
            sprite: vec![],
            main_sprite: Some(SpriteInfo {
                name: Some("main".into()),
                frame_rate: Some(30.0),
                work_area: Some([0, 1]),
                frame: vec![FrameInfo::default()],
            }),
        };
        let document = PamDocument::new(format!("untitled-{id}.pam"), pam, vec![])
            .map_err(|error| error.to_string())?;
        let mut tab = Self::from_document(id, document, 0, None, preferences, vec![]);
        tab.never_saved = true;
        Ok(tab)
    }

    /// Validate PAM limits and compile the edited timeline atomically.
    pub fn edit(
        &mut self,
        gesture: bool,
        update: impl FnOnce(&mut PamInfo, SpriteKey, usize),
    ) -> Result<bool, String> {
        // Do not replace the shared render document on a rejected or no-op edit.
        let mut document = (*self.document).clone();
        update(&mut document.pam, self.active_sprite, self.current_frame);
        if document.pam == self.document.pam {
            return Ok(false);
        }
        validate_edit(&document.pam)?;
        pam_editor_core::encode_pam_bytes(&document.pam)
            .and_then(|_| document.rebuild())
            .map_err(|error| error.to_string())?;
        if gesture {
            if self.pending_edit.is_none() {
                self.pending_edit = Some(self.document.pam.clone());
                self.redo_stack.clear();
            }
        } else {
            push_history(&mut self.undo_stack, self.document.pam.clone());
            self.redo_stack.clear();
        }
        self.replace_edited_document(document);
        Ok(true)
    }

    pub fn finish_edit_gesture(&mut self) {
        if let Some(before) = self.pending_edit.take()
            && before != self.document.pam
        {
            push_history(&mut self.undo_stack, before);
        }
    }

    pub fn undo(&mut self) -> Result<bool, String> {
        self.step_history(false)
    }

    pub fn redo(&mut self) -> Result<bool, String> {
        self.step_history(true)
    }

    fn step_history(&mut self, redo: bool) -> Result<bool, String> {
        self.pending_edit = None;
        let (source, destination) = if redo {
            (&mut self.redo_stack, &mut self.undo_stack)
        } else {
            (&mut self.undo_stack, &mut self.redo_stack)
        };
        let Some(next) = source.pop() else {
            return Ok(false);
        };
        let mut document = (*self.document).clone();
        let previous = std::mem::replace(&mut document.pam, next);
        if let Err(error) = document.rebuild() {
            source.push(document.pam);
            return Err(error.to_string());
        }
        push_history(destination, previous);
        self.replace_edited_document(document);
        Ok(true)
    }

    fn replace_edited_document(&mut self, document: PamDocument) {
        self.document = Arc::new(document);
        self.document_revision = self.document_revision.wrapping_add(1).max(1);
        refresh_tab_after_edit(self);
    }

    pub fn insert_frame(&mut self, duplicate_current: bool) -> Result<bool, String> {
        let changed = self.edit(false, move |pam, key, frame_index| {
            let Some(sprite) = active_sprite_mut(pam, key) else {
                return;
            };
            let insert_at = frame_index.min(sprite.frame.len().saturating_sub(1)) + 1;
            let frame = duplicate_current
                .then(|| sprite.frame.get(frame_index).cloned())
                .flatten()
                .unwrap_or_default();
            sprite
                .frame
                .insert(insert_at.min(sprite.frame.len()), frame);
            if let Some(area) = &mut sprite.work_area {
                area[1] = sprite.frame.len().min(i16::MAX as usize) as i32;
            }
        })?;
        if changed {
            self.current_frame = (self.current_frame + 1).min(self.frame_count().saturating_sub(1));
            self.frame_range.end = self.frame_count().saturating_sub(1);
        }
        Ok(changed)
    }

    pub fn add_sprite(&mut self) -> Result<bool, String> {
        let key = SpriteKey::Sprite(self.document.pam.sprite.len());
        let changed = self.edit(false, |pam, _, _| {
            pam.sprite.push(SpriteInfo {
                name: (pam.version >= 4).then(|| format!("sprite_{}", pam.sprite.len())),
                frame_rate: (pam.version >= 4).then_some(f64::from(pam.frame_rate)),
                work_area: (pam.version >= 5).then_some([0, 1]),
                frame: vec![FrameInfo::default()],
            });
        })?;
        if changed {
            self.active_sprite = key;
            self.current_frame = 0;
            self.frame_range = super::FrameRange { begin: 0, end: 0 };
        }
        Ok(changed)
    }

    pub fn delete_frame(&mut self) -> Result<bool, String> {
        self.edit(false, |pam, key, frame_index| {
            let Some(sprite) = active_sprite_mut(pam, key) else {
                return;
            };
            if sprite.frame.len() > 1 && frame_index < sprite.frame.len() {
                sprite.frame.remove(frame_index);
                if let Some(area) = &mut sprite.work_area {
                    area[0] = area[0].min(sprite.frame.len().saturating_sub(1) as i32);
                    area[1] = sprite.frame.len().min(i16::MAX as usize) as i32;
                }
            }
        })
    }

    /// Untouched binary input is saved without normalizing the file encoding.
    pub fn unchanged_pam_bytes(&self) -> Option<Arc<[u8]>> {
        if self.is_dirty() {
            None
        } else {
            self.original_pam_bytes.clone()
        }
    }
}

fn validate_edit(pam: &PamInfo) -> Result<(), String> {
    if !(1..=255).contains(&pam.frame_rate)
        || pam
            .size
            .iter()
            .any(|v| !v.is_finite() || *v <= 0.0 || *v > 3276.75)
        || pam
            .position
            .iter()
            .any(|v| !v.is_finite() || *v < -1638.4 || *v > 1638.35)
    {
        return Err("Canvas dimensions, position or frame rate exceed PAM limits".into());
    }
    for sprite in pam.sprite.iter().chain(pam.main_sprite.iter()) {
        for frame in &sprite.frame {
            for append in &frame.append {
                let count = if append.sprite {
                    pam.sprite.len()
                } else {
                    pam.image.len()
                };
                if append.resource as usize >= count {
                    return Err(format!(
                        "Instance #{} references a missing resource",
                        append.index
                    ));
                }
            }
            for change in &frame.change {
                if change.transform.iter().any(|v| !v.is_finite())
                    || change.color.is_some_and(|rgba| {
                        rgba.iter()
                            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
                    })
                {
                    return Err(
                        "Transforms must be finite and RGBA channels must be between 0 and 1"
                            .into(),
                    );
                }
            }
        }
    }
    let mut incoming = vec![0usize; pam.sprite.len()];
    let edges: Vec<Vec<usize>> = pam
        .sprite
        .iter()
        .map(|sprite| {
            sprite
                .frame
                .iter()
                .flat_map(|f| &f.append)
                .filter(|a| a.sprite)
                .map(|a| a.resource as usize)
                .collect()
        })
        .collect();
    for targets in &edges {
        for &target in targets {
            incoming[target] += 1;
        }
    }
    let mut ready: Vec<usize> = incoming
        .iter()
        .enumerate()
        .filter_map(|(i, &n)| (n == 0).then_some(i))
        .collect();
    let mut visited = 0;
    while let Some(index) = ready.pop() {
        visited += 1;
        for &target in &edges[index] {
            incoming[target] -= 1;
            if incoming[target] == 0 {
                ready.push(target);
            }
        }
    }
    if visited != pam.sprite.len() {
        return Err("Sprite references cannot form a cycle".into());
    }
    Ok(())
}

pub fn active_sprite_mut(pam: &mut PamInfo, key: SpriteKey) -> Option<&mut SpriteInfo> {
    match key {
        SpriteKey::Main => pam.main_sprite.as_mut(),
        SpriteKey::Sprite(index) => pam.sprite.get_mut(index),
    }
}

fn push_history(stack: &mut Vec<PamInfo>, value: PamInfo) {
    if stack.len() == HISTORY_LIMIT {
        stack.remove(0);
    }
    stack.push(value);
}

pub(crate) fn refresh_tab_after_edit(tab: &mut EditorTab) {
    if let Some(scale) = tab.export_scale {
        tab.export_size =
            tab.document.pam.size.map(|dimension| {
                (dimension * f64::from(scale)).round().clamp(1.0, 99_999.0) as u32
            });
    }
    if matches!(tab.active_sprite, SpriteKey::Main) && tab.document.pam.main_sprite.is_none() {
        tab.active_sprite = SpriteKey::Sprite(0);
    }
    if let SpriteKey::Sprite(index) = tab.active_sprite
        && index >= tab.document.pam.sprite.len()
    {
        tab.active_sprite = if tab.document.pam.main_sprite.is_some() {
            SpriteKey::Main
        } else {
            SpriteKey::Sprite(tab.document.pam.sprite.len().saturating_sub(1))
        };
    }
    let frame_count = tab.frame_count();
    tab.current_frame = tab.current_frame.min(frame_count.saturating_sub(1));
    tab.frame_range.begin = tab.frame_range.begin.min(frame_count.saturating_sub(1));
    tab.frame_range.end = tab.frame_range.end.min(frame_count.saturating_sub(1));
    if tab.frame_range.begin > tab.frame_range.end {
        tab.frame_range.begin = tab.frame_range.end;
    }
    tab.image_filter.resize(tab.document.pam.image.len(), true);
    tab.sprite_filter
        .resize(tab.document.pam.sprite.len(), true);
    tab.selected_image = tab
        .selected_image
        .filter(|index| *index < tab.document.pam.image.len())
        .or_else(|| (!tab.document.pam.image.is_empty()).then_some(0));
    tab.special_layers =
        pam_editor_core::special_layer_indices(&tab.document.pam, &tab.document.source_name);
    tab.selected_label = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn added_sprite_matches_each_wire_version_and_uses_document_history() {
        for version in 3..=6 {
            let mut tab = EditorTab::new_document(1, &Preferences::default()).unwrap();
            tab.edit(false, |pam, _, _| {
                pam.version = version;
                pam.frame_rate = 24;
                pam.main_sprite
                    .as_mut()
                    .unwrap()
                    .frame
                    .push(FrameInfo::default());
            })
            .unwrap();
            tab.current_frame = 1;
            assert!(tab.add_sprite().unwrap());
            assert_eq!(tab.active_sprite, SpriteKey::Sprite(0));
            assert_eq!(tab.current_frame, 0);
            assert_eq!(tab.frame_count(), 1);
            let sprite = &tab.document.pam.sprite[0];
            assert_eq!(sprite.name.as_deref(), (version >= 4).then_some("sprite_0"));
            assert_eq!(sprite.frame_rate, (version >= 4).then_some(24.0));
            assert_eq!(sprite.work_area, (version >= 5).then_some([0, 1]));
            pam_editor_core::encode_pam_bytes(&tab.document.pam).unwrap();
            assert!(tab.undo().unwrap());
            assert_eq!(tab.active_sprite, SpriteKey::Main);
            assert!(tab.document.pam.sprite.is_empty());
            assert!(tab.redo().unwrap());
            assert_eq!(tab.document.pam.sprite.len(), 1);
        }
    }

    #[test]
    fn editing_and_history_preserve_the_exact_saved_state() {
        let mut tab = EditorTab::new_document(1, &Preferences::default()).unwrap();
        let original: Arc<[u8]> = pam_editor_core::encode_pam_bytes(&tab.document.pam)
            .unwrap()
            .into();
        tab.never_saved = false;
        tab.original_pam_bytes = Some(original.clone());
        assert!(Arc::ptr_eq(&tab.unchanged_pam_bytes().unwrap(), &original));

        assert!(tab.insert_frame(false).unwrap());
        assert_eq!((tab.frame_count(), tab.current_frame), (2, 1));
        assert!(tab.is_dirty());
        assert!(tab.unchanged_pam_bytes().is_none());
        assert!(tab.undo().unwrap());
        assert_eq!((tab.frame_count(), tab.current_frame), (1, 0));
        assert!(Arc::ptr_eq(&tab.unchanged_pam_bytes().unwrap(), &original));
        assert!(tab.redo().unwrap());
        assert_eq!(tab.frame_count(), 2);
        assert!(tab.is_dirty());
    }

    #[test]
    fn rejected_changes_leave_the_stage_and_history_untouched() {
        let mut tab = EditorTab::new_document(1, &Preferences::default()).unwrap();
        let document = tab.document.clone();
        assert!(tab.edit(false, |pam, _, _| pam.size[0] = 0.0).is_err());
        assert!(Arc::ptr_eq(&tab.document, &document));
        assert_eq!(tab.document_revision, 0);
        assert!(tab.undo_stack.is_empty());
    }

    #[test]
    fn boundary_gesture_has_one_history_step_and_preserves_export_scale() {
        let mut tab = EditorTab::new_document(1, &Preferences::default()).unwrap();
        let original_size = tab.document.pam.size;
        tab.export_scale = Some(2);
        for width in [660.0, 670.0, 680.0] {
            assert!(
                tab.edit(true, |pam, _, _| {
                    pam.position[0] = width - original_size[0];
                    pam.size[0] = width;
                })
                .unwrap()
            );
        }
        assert!(tab.undo_stack.is_empty());
        tab.finish_edit_gesture();
        assert_eq!(tab.undo_stack.len(), 1);
        assert_eq!(tab.export_size, [1360, 960]);
        assert!(tab.undo().unwrap());
        assert_eq!(tab.document.pam.position, [0.0, 0.0]);
        assert_eq!(tab.document.pam.size, original_size);
        assert_eq!(tab.export_size, [1280, 960]);
        assert!(tab.redo().unwrap());
        assert_eq!(tab.export_size, [1360, 960]);

        tab.export_scale = None;
        tab.export_size = [101, 202];
        assert!(tab.undo().unwrap());
        assert_eq!(tab.export_size, [101, 202]);
    }
}

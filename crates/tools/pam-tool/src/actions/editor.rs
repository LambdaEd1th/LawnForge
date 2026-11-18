use dioxus::prelude::*;
use std::sync::Arc;

use pam_editor_core::{FrameInfo, PamInfo, SpriteInfo, SpriteKey};

use crate::state::{AppContext, EditorTab, Status, Tone};

pub use crate::model::active_sprite_mut;
use crate::model::refresh_tab_after_edit;

pub fn new_document(mut context: AppContext) {
    let id = *context.next_tab_id.read();
    match EditorTab::new_document(id, &context.preferences.read()) {
        Ok(tab) => {
            context.next_tab_id.set(id.wrapping_add(1).max(1));
            context.tabs.write().push(tab);
            context.active_tab.set(Some(id));
            context.playing.set(false);
            context.sync_stage();
        }
        Err(error) => context.set_status(Status::new(error, Tone::Error)),
    }
}

pub fn edit_document(context: AppContext, update: impl FnOnce(&mut PamInfo, SpriteKey, usize)) {
    edit_tab(context, move |tab| tab.edit(false, update));
}

pub fn edit_document_gesture(
    context: AppContext,
    update: impl FnOnce(&mut PamInfo, SpriteKey, usize),
) {
    edit_tab(context, move |tab| tab.edit(true, update));
}

pub fn finish_edit_gesture(mut context: AppContext) {
    if let Some(index) = context.active_tab_index() {
        context.tabs.write()[index].finish_edit_gesture();
    }
}

fn edit_tab(mut context: AppContext, edit: impl FnOnce(&mut EditorTab) -> Result<bool, String>) {
    context.playing.set(false);
    let Some(index) = context.active_tab_index() else {
        return;
    };
    let result = edit(&mut context.tabs.write()[index]);
    match result {
        Ok(true) => context.sync_stage(),
        Ok(false) => {}
        Err(error) => context.set_status(Status::new(error, Tone::Error)),
    }
}

pub fn undo(context: AppContext) {
    edit_tab(context, EditorTab::undo);
}

pub fn redo(context: AppContext) {
    edit_tab(context, EditorTab::redo);
}

pub fn add_frame(context: AppContext, duplicate_current: bool) {
    edit_tab(context, move |tab| tab.insert_frame(duplicate_current));
}

pub fn delete_current_frame(context: AppContext) {
    edit_tab(context, EditorTab::delete_frame);
}

pub fn add_sprite(context: AppContext) {
    let version = context
        .active_tab_snapshot()
        .map(|tab| tab.document.pam.version)
        .unwrap_or(6);
    edit_document(context, move |pam, _, _| {
        let index = pam.sprite.len();
        pam.sprite.push(SpriteInfo {
            name: (version >= 4).then(|| format!("sprite_{index}")),
            frame_rate: (version >= 4).then_some(pam.frame_rate as f64),
            work_area: (version >= 5).then_some([0, 1]),
            frame: vec![FrameInfo::default()],
        });
    });
    context.update_active_tab(|tab| {
        if !tab.document.pam.sprite.is_empty() {
            tab.active_sprite = SpriteKey::Sprite(tab.document.pam.sprite.len() - 1);
            refresh_tab_after_edit(tab);
        }
    });
}

#[allow(dead_code)] // Reserved for the sprite-management UI.
pub fn delete_active_sprite(context: AppContext) {
    let Some(tab) = context.active_tab_snapshot() else {
        return;
    };
    let SpriteKey::Sprite(removed_index) = tab.active_sprite else {
        return;
    };
    edit_document(context, move |pam, _, _| {
        if removed_index >= pam.sprite.len() {
            return;
        }
        pam.sprite.remove(removed_index);
        visit_sprites_mut(pam, |sprite| {
            for frame in &mut sprite.frame {
                frame
                    .append
                    .retain(|append| !(append.sprite && append.resource as usize == removed_index));
                for append in &mut frame.append {
                    if append.sprite && append.resource as usize > removed_index {
                        append.resource -= 1;
                    }
                }
            }
        });
    });
    context.update_active_tab(|tab| {
        tab.active_sprite = if tab.document.pam.sprite.is_empty() {
            SpriteKey::Main
        } else {
            SpriteKey::Sprite(removed_index.min(tab.document.pam.sprite.len() - 1))
        };
        refresh_tab_after_edit(tab);
    });
}

#[allow(dead_code)] // Reserved for synchronous save integrations.
pub fn mark_saved(mut context: AppContext, tab_id: u64, bytes: Vec<u8>) {
    let mut tabs = context.tabs.write();
    let Some(tab) = tabs.iter_mut().find(|tab| tab.id == tab_id) else {
        return;
    };
    tab.saved_pam = tab.document.pam.clone();
    tab.original_pam_bytes = Some(Arc::<[u8]>::from(bytes));
}

#[allow(dead_code)] // Reserved for explicit PAM version conversion.
pub fn migrate_version(pam: &mut PamInfo, version: i32) {
    let version = version.clamp(1, 6);
    if version == pam.version {
        return;
    }
    for image in &mut pam.image {
        if version == 1 {
            image.transform = matrix_to_rotation(&image.transform);
        } else {
            image.transform = transform_to_matrix(&image.transform);
        }
        if version >= 4 && image.size.is_none() {
            image.size = Some([0, 0]);
        }
    }
    let default_fps = pam.frame_rate as f64;
    visit_sprites_mut(pam, |sprite| {
        if version >= 4 {
            if sprite.name.is_none() {
                sprite.name = Some("sprite".to_string());
            }
            if sprite.frame_rate.is_none() {
                sprite.frame_rate = Some(default_fps);
            }
        }
        if version >= 5 && sprite.work_area.is_none() {
            sprite.work_area = Some([0, sprite.frame.len().min(i16::MAX as usize) as i32]);
        }
    });
    if version <= 3 && pam.main_sprite.is_none() {
        pam.main_sprite = Some(SpriteInfo {
            frame: vec![FrameInfo::default()],
            ..SpriteInfo::default()
        });
    }
    pam.version = version;
}

fn visit_sprites_mut(pam: &mut PamInfo, mut visit: impl FnMut(&mut SpriteInfo)) {
    for sprite in &mut pam.sprite {
        visit(sprite);
    }
    if let Some(main) = pam.main_sprite.as_mut() {
        visit(main);
    }
}

fn matrix_to_rotation(values: &[f64]) -> Vec<f64> {
    match values {
        [angle, x, y] => vec![*angle, *x, *y],
        [x, y] => vec![0.0, *x, *y],
        [a, b, _, _, x, y] => vec![b.atan2(*a), *x, *y],
        _ => vec![0.0, 0.0, 0.0],
    }
}

fn transform_to_matrix(values: &[f64]) -> Vec<f64> {
    match values {
        [a, b, c, d, x, y] => vec![*a, *b, *c, *d, *x, *y],
        [angle, x, y] => {
            let (sin, cos) = angle.sin_cos();
            vec![cos, sin, -sin, cos, *x, *y]
        }
        [x, y] => vec![1.0, 0.0, 0.0, 1.0, *x, *y],
        _ => vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_migration_produces_required_v6_fields() {
        let mut pam = PamInfo {
            version: 1,
            frame_rate: 30,
            position: [0.0; 2],
            size: [100.0; 2],
            image: vec![pam_editor_core::ImageInfo {
                name: "image".into(),
                size: None,
                transform: vec![0.0, 1.0, 2.0],
            }],
            sprite: vec![SpriteInfo {
                frame: vec![FrameInfo::default()],
                ..SpriteInfo::default()
            }],
            main_sprite: Some(SpriteInfo {
                frame: vec![FrameInfo::default()],
                ..SpriteInfo::default()
            }),
        };
        migrate_version(&mut pam, 6);
        assert_eq!(pam.image[0].transform.len(), 6);
        assert!(pam.image[0].size.is_some());
        assert!(pam.sprite[0].name.is_some());
        assert!(pam.sprite[0].frame_rate.is_some());
        assert!(pam.sprite[0].work_area.is_some());
        pam_editor_core::encode_pam_bytes(&pam).unwrap();
    }
}

use std::sync::Arc;

use pam_editor_core::{PamDocument, Rect, SpriteKey};
use parking_lot::RwLock;

#[derive(Clone, Debug)]
pub struct StageScene {
    pub document: Option<Arc<PamDocument>>,
    pub document_revision: u64,
    pub sprite: SpriteKey,
    pub frame: usize,
    pub image_filter: Vec<bool>,
    pub sprite_filter: Vec<bool>,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub boundary: bool,
    pub dark_background: bool,
}

impl PartialEq for StageScene {
    fn eq(&self, other: &Self) -> bool {
        same_document(&self.document, &other.document)
            && self.document_revision == other.document_revision
            && self.sprite == other.sprite
            && self.frame == other.frame
            && self.image_filter == other.image_filter
            && self.sprite_filter == other.sprite_filter
            && self.zoom == other.zoom
            && self.pan == other.pan
            && self.boundary == other.boundary
            && self.dark_background == other.dark_background
    }
}

fn same_document(left: &Option<Arc<PamDocument>>, right: &Option<Arc<PamDocument>>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (None, None) => true,
        _ => false,
    }
}

impl Default for StageScene {
    fn default() -> Self {
        Self {
            document: None,
            document_revision: 0,
            sprite: SpriteKey::Main,
            frame: 0,
            image_filter: Vec::new(),
            sprite_filter: Vec::new(),
            zoom: 1.0,
            pan: [0.0, 0.0],
            boundary: true,
            dark_background: true,
        }
    }
}

impl StageScene {
    pub fn replace(&mut self, mut next: Self) {
        let same_document = same_document(&self.document, &next.document);
        next.document_revision = if same_document {
            self.document_revision
        } else {
            self.document_revision.wrapping_add(1)
        };
        *self = next;
    }

    pub fn set_document(&mut self, document: Option<Arc<PamDocument>>) {
        self.document_revision = self.document_revision.wrapping_add(1);
        self.image_filter = document
            .as_ref()
            .map(|document| vec![true; document.pam.image.len()])
            .unwrap_or_default();
        self.sprite_filter = document
            .as_ref()
            .map(|document| vec![true; document.pam.sprite.len()])
            .unwrap_or_default();
        self.sprite = SpriteKey::Main;
        self.frame = 0;
        self.zoom = 1.0;
        self.pan = document
            .as_ref()
            .map(|document| {
                let bounds = document.stage_bounds();
                [
                    -bounds.x - bounds.width / 2.0,
                    -bounds.y - bounds.height / 2.0,
                ]
            })
            .unwrap_or([0.0, 0.0]);
        self.document = document;
    }

    /// Uniform preview scale in logical points, shared with pointer hit testing.
    /// Keep the usual 36-point margin on each edge. In very small viewports
    /// preserve 72 points for artwork before reducing the margin to 8 points.
    pub fn fit_scale(bounds: Rect, size: [f32; 2]) -> f32 {
        let [width, height] = size.map(|side| {
            let padding = ((side - 72.0) / 2.0).clamp(8.0, 36.0);
            (side - 2.0 * padding).max(1.0)
        });
        (width / bounds.width.max(1.0))
            .min(height / bounds.height.max(1.0))
            .max(0.0001)
    }

    pub fn stage_bounds(&self) -> Option<Rect> {
        self.document
            .as_ref()
            .map(|document| document.stage_bounds())
    }
}

#[derive(Clone, Default)]
pub struct SharedStage(pub Arc<RwLock<StageScene>>);

impl SharedStage {
    pub fn snapshot(&self) -> StageScene {
        self.0.read().clone()
    }

    pub fn update(&self, update: impl FnOnce(&mut StageScene)) {
        update(&mut self.0.write());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pam_editor_core::PamInfo;

    fn document(name: &str) -> Arc<PamDocument> {
        Arc::new(
            PamDocument::new(
                name,
                PamInfo {
                    version: 6,
                    frame_rate: 30,
                    position: [0.0, 0.0],
                    size: [64.0, 64.0],
                    image: Vec::new(),
                    sprite: Vec::new(),
                    main_sprite: None,
                },
                Vec::new(),
            )
            .unwrap(),
        )
    }

    #[test]
    fn document_revision_advances_when_a_document_is_reopened() {
        let first = document("first.pam");
        let reopened = document("first.pam");
        let mut scene = StageScene::default();

        scene.replace(StageScene {
            document: Some(first.clone()),
            ..StageScene::default()
        });
        let first_revision = scene.document_revision;

        scene.replace(StageScene {
            document: Some(first),
            frame: 1,
            ..StageScene::default()
        });
        assert_eq!(scene.document_revision, first_revision);

        scene.set_document(None);
        let empty_revision = scene.document_revision;

        scene.replace(StageScene {
            document: Some(reopened),
            ..StageScene::default()
        });
        assert_eq!(scene.document_revision, empty_revision.wrapping_add(1));
    }

    #[test]
    fn stage_equality_tracks_frame_visibility_camera_and_document_identity() {
        let scene = StageScene {
            document: Some(document("sample.pam")),
            image_filter: vec![true],
            sprite_filter: vec![true],
            ..Default::default()
        };
        assert_eq!(scene, scene.clone());
        let mut next = scene.clone();
        next.image_filter[0] = false;
        assert_ne!(scene, next);
        let mut next = scene.clone();
        next.sprite_filter[0] = false;
        assert_ne!(scene, next);
        assert_ne!(
            scene,
            StageScene {
                frame: 1,
                ..scene.clone()
            }
        );
        assert_ne!(
            scene,
            StageScene {
                zoom: 1.5,
                ..scene.clone()
            }
        );
        assert_ne!(
            scene,
            StageScene {
                document: Some(document("sample.pam")),
                ..scene.clone()
            }
        );
    }

    #[test]
    fn replacing_an_edited_snapshot_updates_geometry_without_mutating_the_previous_one() {
        let original = document("sample.pam");
        let mut scene = StageScene {
            document: Some(original.clone()),
            document_revision: 7,
            ..StageScene::default()
        };
        let mut edited = scene.clone();
        let pam = &mut Arc::make_mut(edited.document.as_mut().unwrap()).pam;
        pam.position = [12.0, 18.0];
        pam.size = [96.0, 128.0];
        scene.replace(edited);
        let current = scene.document.as_ref().unwrap();
        assert_eq!(current.pam.position, [12.0, 18.0]);
        assert_eq!(current.pam.size, [96.0, 128.0]);
        assert_eq!(original.pam.size, [64.0, 64.0]);
        assert_eq!(scene.document_revision, 8);
    }
}

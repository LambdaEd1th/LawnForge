use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{CompiledAnimation, ImageAsset, PamDocument, PamInfo, Rect, SpriteKey};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImageAssetPayload {
    pub name: String,
    pub width: u32,
    pub height: u32,
    #[serde(with = "serde_bytes")]
    pub rgba: Vec<u8>,
}

impl From<ImageAssetPayload> for ImageAsset {
    fn from(asset: ImageAssetPayload) -> Self {
        Self::new(
            asset.name,
            asset.width,
            asset.height,
            Arc::<[u8]>::from(asset.rgba),
            Arc::<[u8]>::from([]),
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PamDocumentPayload {
    pub source_name: String,
    pub pam: PamInfo,
    pub images: Vec<Option<ImageAssetPayload>>,
    pub compiled: CompiledAnimation,
    pub content_bounds: Option<Rect>,
}

impl PamDocumentPayload {
    pub fn into_document(self) -> PamDocument {
        PamDocument::from_compiled(
            self.source_name,
            self.pam,
            self.images
                .into_iter()
                .map(|asset| asset.map(ImageAsset::from))
                .collect(),
            self.compiled,
            self.content_bounds,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportKind {
    Png,
    Apng,
    Webp,
    Json,
    Yaml,
    Toml,
    Pam,
    /// All loaded PAM image assets, not rendered animation frames.
    ImagesZip,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportRequest {
    pub kind: ExportKind,
    pub sprite: SpriteKey,
    pub current_frame: usize,
    pub frame_range: [usize; 2],
    pub image_filter: Vec<bool>,
    pub sprite_filter: Vec<bool>,
    pub size: [u32; 2],
    pub render_scale: u32,
    pub fps: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkerRequest {
    RegisterDocument { document: PamDocumentPayload },
    Export(ExportRequest),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkerResponse {
    Registered,
    Exported {
        #[serde(with = "serde_bytes")]
        bytes: Vec<u8>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_payload_preserves_compiled_timeline() {
        let document = PamDocument::new(
            "sample.pam",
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
        .unwrap();

        let wire = serde_json::json!({
            "type":"register_document",
            "document":{
                "source_name":document.source_name,
                "pam": document.pam,
                "images": [],
                "compiled":document.compiled,
                "content_bounds":document.content_bounds()
            }
        });
        let WorkerRequest::RegisterDocument { document: payload } =
            serde_json::from_value(wire).unwrap()
        else {
            panic!("expected document registration")
        };
        let rebuilt = payload.into_document();
        assert_eq!(rebuilt.source_name, "sample.pam");
        assert_eq!(rebuilt.pam, document.pam);
        assert_eq!(rebuilt.compiled, document.compiled);
        assert_eq!(rebuilt.content_bounds(), document.content_bounds());
    }
}

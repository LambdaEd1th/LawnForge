use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage, imageops};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

use super::{
    PreviewSpec, PreviewWorkerError, Result, TextureEncodeRequest, TextureEncodeResponse,
    TextureEncoding, decode_ptx, encode_png, encode_texture_image, validate_source_dimensions,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtlasRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Use a borrowed slice on the sending side, a Vec in the Web Worker. Only the
/// encoded texture crosses the boundary, never a whole archive or RGBA atlas.
#[derive(Debug, Serialize, Deserialize)]
#[serde(bound(
    serialize = "B: serde_bytes::Serialize",
    deserialize = "B: serde_bytes::Deserialize<'de>"
))]
pub struct AtlasSource<B> {
    #[serde(with = "serde_bytes")]
    pub data: B,
    pub ptx: Option<PreviewSpec>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(bound(
    serialize = "B: serde_bytes::Serialize",
    deserialize = "B: serde_bytes::Deserialize<'de>"
))]
pub struct ResourceImageRequest<B> {
    pub source: Option<AtlasSource<B>>,
    pub region: Option<AtlasRegion>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(bound(
    serialize = "B: serde_bytes::Serialize",
    deserialize = "B: serde_bytes::Deserialize<'de>"
))]
pub struct ResourceImageReplaceRequest<B> {
    pub source: AtlasSource<B>,
    pub region: Option<AtlasRegion>,
    #[serde(with = "serde_bytes")]
    pub replacement: B,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ResourcePng {
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "image", rename_all = "snake_case")]
pub enum ResourceImageReplacement {
    Png(ResourcePng),
    Ptx(TextureEncodeResponse),
}

/// Exactly one decoded atlas per export/preview. If a new source fails, no
/// subsequent cached request can accidentally crop from the previous atlas.
#[derive(Default)]
pub struct ResourceImageCache {
    atlas: Option<RgbaImage>,
}

impl ResourceImageCache {
    pub fn render(
        &mut self,
        request: ResourceImageRequest<impl AsRef<[u8]>>,
    ) -> Result<ResourcePng> {
        if let Some(source) = request.source {
            self.atlas = None;
            self.atlas = Some(decode_source(&source)?);
        }
        let atlas = self
            .atlas
            .as_ref()
            .ok_or(PreviewWorkerError::AtlasNotLoaded)?;
        if let Some(region) = request.region {
            png(&crop_atlas(atlas, &region)?)
        } else {
            png(atlas)
        }
    }
}

fn png(image: &RgbaImage) -> Result<ResourcePng> {
    Ok(ResourcePng {
        bytes: encode_png(image)?,
        width: image.width(),
        height: image.height(),
    })
}

fn decode_raster(bytes: &[u8]) -> Result<RgbaImage> {
    decode_raster_with_limits(bytes, Limits::default(), false)
}

pub(super) fn decode_texture_raster(bytes: &[u8]) -> Result<RgbaImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    decode_raster_with_limits(bytes, limits, true)
}

fn decode_raster_with_limits(bytes: &[u8], mut limits: Limits, texture: bool) -> Result<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| PreviewWorkerError::Image(error.to_string()))?;
    reader.limits(limits.clone());
    let mut decoder = reader
        .into_decoder()
        .map_err(|error| PreviewWorkerError::Image(error.to_string()))?;
    let (width, height) = decoder.dimensions();
    if texture {
        validate_source_dimensions(width, height)?;
    }
    // Preserve ImageReader::decode's default allocation guard, but apply it
    // before decoding and also account for conversion to 8-bit RGBA. A thin
    // PNG need not obey PTX encoder edge limits just to show/crop it.
    let rgba_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_mul(4);
    if limits.max_alloc.is_some_and(|limit| rgba_bytes > limit) {
        return Err(PreviewWorkerError::RasterTooLarge);
    }
    limits
        .reserve(decoder.total_bytes())
        .map_err(|_| PreviewWorkerError::RasterTooLarge)?;
    decoder
        .set_limits(limits)
        .map_err(|error| PreviewWorkerError::Image(error.to_string()))?;
    let image = DynamicImage::from_decoder(decoder)
        .map_err(|error| PreviewWorkerError::Image(error.to_string()))?;
    Ok(image.into_rgba8())
}

fn decode_source(source: &AtlasSource<impl AsRef<[u8]>>) -> Result<RgbaImage> {
    match &source.ptx {
        Some(spec) => decode_ptx(source.data.as_ref(), spec),
        None => decode_raster(source.data.as_ref()),
    }
}

fn validate_crop(atlas: &RgbaImage, region: &AtlasRegion) -> Result<()> {
    if region.width == 0
        || region.height == 0
        || region
            .x
            .checked_add(region.width)
            .is_none_or(|right| right > atlas.width())
        || region
            .y
            .checked_add(region.height)
            .is_none_or(|bottom| bottom > atlas.height())
    {
        return Err(PreviewWorkerError::CropBounds {
            x: region.x,
            y: region.y,
            width: region.width,
            height: region.height,
            atlas_width: atlas.width(),
            atlas_height: atlas.height(),
        });
    }
    Ok(())
}

pub fn crop_atlas(atlas: &RgbaImage, region: &AtlasRegion) -> Result<RgbaImage> {
    validate_crop(atlas, region)?;
    Ok(imageops::crop_imm(atlas, region.x, region.y, region.width, region.height).to_image())
}

pub fn replace_resource_image(
    request: ResourceImageReplaceRequest<impl AsRef<[u8]>>,
) -> Result<ResourceImageReplacement> {
    let (mut atlas, ptx) = {
        let source = request.source;
        (decode_source(&source)?, source.ptx)
    };
    let replacement = {
        let bytes = request.replacement;
        decode_raster(bytes.as_ref())?
    };
    if let Some(region) = request.region {
        if replacement.dimensions() != (region.width, region.height) {
            return Err(PreviewWorkerError::ReplacementSize {
                label: "子图",
                width: region.width,
                height: region.height,
            });
        }
        validate_crop(&atlas, &region)?;
        imageops::replace(
            &mut atlas,
            &replacement,
            i64::from(region.x),
            i64::from(region.y),
        );
    } else {
        if replacement.dimensions() != atlas.dimensions() {
            return Err(PreviewWorkerError::ReplacementSize {
                label: "图集",
                width: atlas.width(),
                height: atlas.height(),
            });
        }
        atlas = replacement;
    }
    if let Some(spec) = ptx {
        Ok(ResourceImageReplacement::Ptx(encode_texture_image(
            &atlas,
            &TextureEncodeRequest {
                source: Vec::new(),
                width: spec.width,
                height: spec.height,
                format: spec.format,
                alpha_size: spec.alpha_size,
                alpha_format: spec.alpha_format,
                pitch: spec.pitch,
                apple_channel_order: spec.apple_channel_order,
                encoding: TextureEncoding::Metadata,
            },
        )?))
    } else {
        Ok(ResourceImageReplacement::Png(png(&atlas)?))
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;
    use std::cell::RefCell;
    use wasm_bindgen::prelude::*;

    thread_local! {
        static CACHE: RefCell<ResourceImageCache> = RefCell::new(ResourceImageCache::default());
    }

    fn as_js_error(error: impl std::fmt::Display) -> JsValue {
        JsValue::from_str(&error.to_string())
    }

    #[wasm_bindgen]
    pub fn render_resource_png(request: JsValue) -> std::result::Result<JsValue, JsValue> {
        console_error_panic_hook::set_once();
        let request = serde_wasm_bindgen::from_value::<ResourceImageRequest<Vec<u8>>>(request)
            .map_err(as_js_error)?;
        let response = CACHE
            .with(|cache| cache.borrow_mut().render(request))
            .map_err(as_js_error)?;
        serde_wasm_bindgen::to_value(&response).map_err(as_js_error)
    }

    #[wasm_bindgen]
    pub fn edit_resource_image(request: JsValue) -> std::result::Result<JsValue, JsValue> {
        console_error_panic_hook::set_once();
        let request =
            serde_wasm_bindgen::from_value::<ResourceImageReplaceRequest<Vec<u8>>>(request)
                .map_err(as_js_error)?;
        let response = replace_resource_image(request).map_err(as_js_error)?;
        serde_wasm_bindgen::to_value(&response).map_err(as_js_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use rsb_archive::{ChannelOrder, PtxEncodeOptions, PtxEncoder, PtxFormat};

    fn atlas() -> RgbaImage {
        RgbaImage::from_fn(4, 3, |x, y| Rgba([x as u8 + 17, y as u8 + 41, 138, 173]))
    }

    fn region() -> AtlasRegion {
        AtlasRegion {
            x: 1,
            y: 1,
            width: 2,
            height: 1,
        }
    }

    #[test]
    fn plain_rasters_keep_their_codec_bounds_without_ptx_edge_limits() {
        let strip = RgbaImage::from_pixel(20_000, 2, Rgba([128, 45, 211, 255]));
        let bytes = encode_png(&strip).unwrap();
        assert_eq!(decode_raster(&bytes).unwrap(), strip);
        assert!(decode_texture_raster(&bytes).is_err());
    }

    #[test]
    fn caches_one_atlas_and_never_uses_a_stale_image_after_failed_refresh() {
        let original = atlas();
        let bytes = encode_png(&original).unwrap();
        let mut cache = ResourceImageCache::default();
        let crop = cache
            .render(ResourceImageRequest {
                source: Some(AtlasSource {
                    data: bytes.as_slice(),
                    ptx: None,
                }),
                region: Some(region()),
            })
            .unwrap();
        assert_eq!((crop.width, crop.height), (2, 1));
        assert_eq!(
            decode_raster(&crop.bytes).unwrap(),
            imageops::crop_imm(&original, 1, 1, 2, 1).to_image()
        );
        let next = cache
            .render(ResourceImageRequest::<&[u8]> {
                source: None,
                region: Some(AtlasRegion {
                    x: 3,
                    y: 2,
                    width: 1,
                    height: 1,
                }),
            })
            .unwrap();
        assert_eq!(
            decode_raster(&next.bytes).unwrap().get_pixel(0, 0),
            original.get_pixel(3, 2)
        );

        assert!(matches!(
            cache.render(ResourceImageRequest::<&[u8]> {
                source: None,
                region: Some(AtlasRegion {
                    x: u32::MAX,
                    ..region()
                }),
            }),
            Err(PreviewWorkerError::CropBounds { .. })
        ));
        assert!(
            cache
                .render(ResourceImageRequest {
                    source: Some(AtlasSource {
                        data: b"not a raster".as_slice(),
                        ptx: None
                    }),
                    region: None,
                })
                .is_err()
        );
        assert!(matches!(
            cache.render(ResourceImageRequest::<&[u8]> {
                source: None,
                region: None
            }),
            Err(PreviewWorkerError::AtlasNotLoaded)
        ));
    }

    #[test]
    fn replacement_retains_bgra_pitch_and_texels_outside_the_crop() {
        let original = atlas();
        let mut options = PtxEncodeOptions::new(PtxFormat::Rgba8888);
        options.channel_order = ChannelOrder::Bgra;
        options.row_pitch = Some(24);
        let input = PtxEncoder::encode_image(&original, options).unwrap();
        let spec = PreviewSpec {
            width: 4,
            height: 3,
            format: 0,
            alpha_size: Some(0),
            alpha_format: Some(0),
            pitch: 24,
            apple_channel_order: true,
            max_dimension: 0,
        };
        let child = RgbaImage::from_pixel(2, 1, Rgba([230, 50, 10, 102]));
        let child_data = encode_png(&child).unwrap();
        let result = replace_resource_image(ResourceImageReplaceRequest {
            source: AtlasSource {
                data: input.as_slice(),
                ptx: Some(spec.clone()),
            },
            region: Some(region()),
            replacement: child_data.as_slice(),
        })
        .unwrap();
        let ResourceImageReplacement::Ptx(result) = result else {
            panic!("expected a PTX")
        };
        assert_eq!(
            (result.format, result.alpha_size, result.alpha_format),
            (0, Some(0), Some(0))
        );
        assert_eq!(result.data.len(), input.len());
        let mut expected = original;
        imageops::replace(&mut expected, &child, 1, 1);
        assert_eq!(decode_ptx(&result.data, &spec).unwrap(), expected);

        let result = replace_resource_image(ResourceImageReplaceRequest {
            source: AtlasSource {
                data: input.as_slice(),
                ptx: Some(spec),
            },
            region: None,
            replacement: child_data.as_slice(),
        });
        assert!(matches!(
            result,
            Err(PreviewWorkerError::ReplacementSize {
                width: 4,
                height: 3,
                ..
            })
        ));
    }
}

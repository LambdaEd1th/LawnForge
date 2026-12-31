//! Bounded image decoding for ordinary entries, console textures and atlas sources.
use super::preview::PreviewPng;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage, imageops};
use lawnforge_handoff::Xbox360Ptx;
use std::io::{Cursor, Read};
use thiserror::Error;

const MAX_SOURCE_PIXELS: u64 = 64 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum RasterError {
    #[error("PTX 尺寸无效")]
    InvalidDimensions,
    #[error("PTX 像素数量超过安全预览上限")]
    TooLarge,
    #[error("无法读取源图片：{0}")]
    Image(String),
    #[error("图片像素占用超过解码内存上限")]
    RasterTooLarge,
    #[error("无法生成预览 PNG：{0}")]
    Png(String),
}

type Result<T> = std::result::Result<T, RasterError>;

pub fn render(bytes: &[u8]) -> Result<PreviewPng> {
    let image = decode_raster(bytes)?;
    Ok(PreviewPng {
        bytes: encode_png(&image)?,
        width: image.width(),
        height: image.height(),
    })
}

pub fn validate_source_dimensions(width: u32, height: u32) -> Result<()> {
    if width == 0 || height == 0 {
        return Err(RasterError::InvalidDimensions);
    }
    if u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS {
        return Err(RasterError::TooLarge);
    }
    Ok(())
}

pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>> {
    let mut output = Cursor::new(Vec::new());
    image
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|error| RasterError::Png(error.to_string()))?;
    Ok(output.into_inner())
}

pub fn decode_raster(bytes: &[u8]) -> Result<RgbaImage> {
    if let Some(texture) = Xbox360Ptx::parse(bytes) {
        return decode_xbox_ptx(texture);
    }
    if bytes.starts_with(b"DDS ") && bytes.get(84..88) == Some(b"DXT5") {
        return decode_dxt5(bytes);
    }
    decode_raster_with_limits(bytes, Limits::default(), false)
}

fn dxt5_dimensions(width: u32, height: u32) -> Result<(u32, u32)> {
    validate_source_dimensions(width, height)?;
    let (w, h) = (width.next_multiple_of(4), height.next_multiple_of(4));
    validate_source_dimensions(w, h)?;
    Ok((w, h))
}

// Feed the DDS decoder directly, without allocating another full texture.
struct BlockBytes<I>(I);

impl<I: Iterator<Item = u8>> Read for BlockBytes<I> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let mut count = 0;
        for (dest, byte) in out.iter_mut().zip(&mut self.0) {
            *dest = byte;
            count += 1;
        }
        Ok(count)
    }
}

fn decode_xbox_ptx(texture: Xbox360Ptx<'_>) -> Result<RgbaImage> {
    let (width, height) = texture.dimensions();
    let (w, h) = dxt5_dimensions(width, height)?;
    let mut dds = [0; 128];
    dds[..4].copy_from_slice(b"DDS ");
    for (offset, value) in [
        (4, 124),
        (8, 0x81007),
        (12, h),
        (16, w),
        (20, w * h),
        (76, 32),
        (80, 4),
        (108, 0x1000),
    ] {
        dds[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    dds[84..88].copy_from_slice(b"DXT5");
    // Strip pitch padding and swap every word, including alpha indices.
    let blocks = texture
        .block_rows()
        .flat_map(|row| row.as_chunks::<2>().0.iter().flat_map(|&[hi, lo]| [lo, hi]));
    render_dxt5(dds.as_slice().chain(BlockBytes(blocks)), width, height)
}

// PS3 PvZ stores ordinary DDS files with a .ptx suffix. The decoder expects
// complete 4x4 blocks even when the visible texture has a partial edge block.
fn decode_dxt5(bytes: &[u8]) -> Result<RgbaImage> {
    let (header, blocks) = bytes
        .split_first_chunk::<128>()
        .ok_or(RasterError::InvalidDimensions)?;
    let height = u32::from_le_bytes(header[12..16].try_into().unwrap());
    let width = u32::from_le_bytes(header[16..20].try_into().unwrap());
    let (w, h) = dxt5_dimensions(width, height)?;
    // One DXT5 block uses 16 bytes. Reject a short input before allocating pixels.
    if (blocks.len() as u64) < u64::from(w) * u64::from(h) {
        return Err(RasterError::InvalidDimensions);
    }
    let mut aligned = *header;
    aligned[12..16].copy_from_slice(&h.to_le_bytes());
    aligned[16..20].copy_from_slice(&w.to_le_bytes());
    render_dxt5(aligned.as_slice().chain(blocks), width, height)
}

fn render_dxt5(dds: impl Read, width: u32, height: u32) -> Result<RgbaImage> {
    let image = image::codecs::dds::DdsDecoder::new(dds)
        .and_then(DynamicImage::from_decoder)
        .map_err(|e| RasterError::Image(e.to_string()))?
        .into_rgba8();
    if image.dimensions() == (width, height) {
        Ok(image)
    } else {
        Ok(imageops::crop_imm(&image, 0, 0, width, height).to_image())
    }
}

pub fn decode_texture_raster(bytes: &[u8]) -> Result<RgbaImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    decode_raster_with_limits(bytes, limits, true)
}

fn decode_raster_with_limits(bytes: &[u8], mut limits: Limits, texture: bool) -> Result<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| RasterError::Image(error.to_string()))?;
    reader.limits(limits.clone());
    let mut decoder = reader
        .into_decoder()
        .map_err(|error| RasterError::Image(error.to_string()))?;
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
        return Err(RasterError::RasterTooLarge);
    }
    limits
        .reserve(decoder.total_bytes())
        .map_err(|_| RasterError::RasterTooLarge)?;
    decoder
        .set_limits(limits)
        .map_err(|error| RasterError::Image(error.to_string()))?;
    let image = DynamicImage::from_decoder(decoder)
        .map_err(|error| RasterError::Image(error.to_string()))?;
    Ok(image.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    #[test]
    fn xbox_ptx_swaps_alpha_and_color_words_skips_padding_and_crops_edges() {
        // 5x6 pixels, two block rows at a 512-byte pitch. Poison all
        // unoccupied space so treating it as part of the image fails.
        let mut bytes = vec![0xcd; 10 * 128];
        for (offset, color, alpha) in [
            (0, 0xf800u16, 255),
            (16, 0x07e0, 255),
            (512, 0x001f, 255),
            (528, 0xffe0, 128),
        ] {
            let block = &mut bytes[offset..offset + 16];
            block.fill(0);
            block[1] = alpha;
            block[8..10].copy_from_slice(&color.to_be_bytes());
        }
        bytes[3] = 8; // second pixel uses alpha 1
        bytes[13] = 4; // second pixel uses color 1
        for field in [5u32, 6, 512, 0x5400_201a] {
            bytes.extend_from_slice(&field.to_be_bytes());
        }
        let image = decode_raster(&bytes).unwrap();
        assert_eq!(image.dimensions(), (5, 6));
        assert_eq!(image[(0, 0)], Rgba([255, 0, 0, 255]));
        assert_eq!(image[(1, 0)], Rgba([0, 0, 0, 0]));
        assert_eq!(image[(4, 3)], Rgba([0, 255, 0, 255]));
        assert_eq!(image[(0, 4)], Rgba([0, 0, 255, 255]));
        assert_eq!(image[(4, 5)], Rgba([255, 255, 0, 128]));
        assert!(decode_raster(&bytes[1..]).is_err());
        bytes.pop();
        assert!(decode_raster(&bytes).is_err());
    }

    #[test]
    fn ps3_dds_crops_partial_blocks_and_rejects_short_or_oversize_images() {
        // Two solid DXT5 blocks, red and green. Only one column of green is visible.
        let mut dds = vec![0; 128];
        dds[..4].copy_from_slice(b"DDS ");
        for (offset, value) in [
            (4, 124u32),
            (8, 0x81007),
            (12, 3),
            (16, 5),
            (20, 32),
            (76, 32),
            (80, 4),
            (108, 0x1000),
        ] {
            dds[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        dds[84..88].copy_from_slice(b"DXT5");
        for color in [0xf800_u16, 0x07e0] {
            let mut block = [0; 16];
            block[0] = 255;
            block[8..10].copy_from_slice(&color.to_le_bytes());
            dds.extend_from_slice(&block);
        }
        let image = decode_raster(&dds).unwrap();
        assert_eq!(image.dimensions(), (5, 3));
        assert_eq!(image[(3, 2)], Rgba([255, 0, 0, 255]));
        assert_eq!(image[(4, 2)], Rgba([0, 255, 0, 255]));
        assert!(decode_raster(&dds[..159]).is_err());
        assert!(decode_raster(&dds[..90]).is_err());
        for width in [0_u32, u32::MAX] {
            dds[16..20].copy_from_slice(&width.to_le_bytes());
            assert!(decode_raster(&dds).is_err());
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
    fn raster_previews_decode_the_original_size_without_a_packet() {
        use image::{ImageFormat, Rgba, RgbaImage};
        use std::io::Cursor;
        let image =
            image::DynamicImage::from(RgbaImage::from_pixel(7, 5, Rgba([23, 91, 140, 255])));
        for format in [
            ImageFormat::Png,
            ImageFormat::Gif,
            ImageFormat::Ico,
            ImageFormat::Tiff,
            ImageFormat::Bmp,
            ImageFormat::WebP,
            ImageFormat::Jpeg,
        ] {
            let mut stream = Cursor::new(Vec::new());
            image.write_to(&mut stream, format).unwrap();
            let raw = stream.into_inner();
            let (kind, _) = lawnforge_handoff::EntryAction::identify(&raw);
            assert_eq!(kind, lawnforge_handoff::EntryAction::Image, "{format:?}");
            let png = render(&raw).unwrap();
            assert_eq!([png.width, png.height], [7, 5]);
            let decoded =
                image::load_from_memory_with_format(&png.bytes, ImageFormat::Png).unwrap();
            if format != ImageFormat::Jpeg {
                assert_eq!(decoded.to_rgba8(), image.to_rgba8());
            }
        }
        assert!(render(&[1, 2]).is_err());
    }
}

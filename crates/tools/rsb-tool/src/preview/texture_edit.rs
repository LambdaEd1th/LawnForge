//! Attribute defaults and codec integration for physical Part 1 resources.

use std::io::Cursor;

use rsb_archive::{
    ChannelOrder, PtxDescriptor, PtxFormat, PtxFormatCode, PtxPayload, PtxRsbMetadata, RsbPtxInfo,
    UnpackedFile,
};
use rsb_preview_worker::TextureEncodeRequest;
pub use rsb_preview_worker::TextureEncoding;

use crate::{
    archive::domain::{ArchiveDocument, PacketDocument},
    archive::editing::{AddedFile, join_archive_path},
    preview, processing,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureImport {
    Raw,
    Raster,
}

pub fn import_kind(name: &str) -> Option<TextureImport> {
    match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "ptx" => Some(TextureImport::Raw),
        "png" | "webp" | "jpg" | "jpeg" => Some(TextureImport::Raster),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextureAttributes {
    pub width: u32,
    pub height: u32,
    pub format: i32,
    pub pitch: i32,
    pub alpha_size: Option<i32>,
    pub alpha_format: Option<i32>,
}

impl TextureAttributes {
    pub fn for_file(
        packet: &PacketDocument,
        file: &UnpackedFile,
        ptx: &[RsbPtxInfo],
    ) -> Option<Self> {
        let part = file.part1_info.as_ref()?;
        if !file.is_part1 || part.id >= packet.record.info.ptx_number {
            return None;
        }
        let index = packet.record.info.ptx_before_number.checked_add(part.id)? as usize;
        let info = ptx.get(index)?;
        let width = if part.width != 0 {
            part.width
        } else {
            u32::try_from(info.width).ok()?
        };
        let height = if part.height != 0 {
            part.height
        } else {
            u32::try_from(info.height).ok()?
        };
        Some(Self {
            width,
            height,
            format: info.format,
            pitch: info.pitch,
            alpha_size: info.alpha_size,
            alpha_format: info.alpha_format,
        })
    }

    fn metadata(self, order: ChannelOrder) -> PtxRsbMetadata {
        PtxRsbMetadata {
            format_code: PtxFormatCode::new(self.format),
            alpha_size: self.alpha_size.and_then(|value| u32::try_from(value).ok()),
            alpha_format: self.alpha_format,
            row_pitch: u32::try_from(self.pitch).ok().filter(|pitch| *pitch > 0),
            channel_order: order,
        }
    }

    pub fn default_pitch(self) -> Result<i32, String> {
        let format = rsb_archive::resolve_rsb_format(
            self.format.into(),
            self.metadata(ChannelOrder::Rgba).alpha_size,
            self.alpha_format,
        )
        .map_err(|err| err.to_string())?;
        format
            .rsb_pitch(self.width, 0)
            .map_err(|err| err.to_string())
    }

    pub(crate) fn into_info(self, stride: u32, index: usize) -> Result<RsbPtxInfo, String> {
        if self.width == 0 || self.height == 0 {
            return Err("纹理宽度和高度必须大于 0".into());
        }
        if !matches!(stride, 16 | 20 | 24) {
            return Err("当前 RSB 的 PTX 记录宽度不支持编辑".into());
        }
        if stride < 20 && self.alpha_size.is_some_and(|value| value != 0) {
            return Err("此 RSB 的 PTX 表不包含附加字节字段".into());
        }
        if stride < 24 && self.alpha_format.is_some_and(|value| value != 0) {
            return Err("此 RSB 的 PTX 表不包含缩放字段".into());
        }
        Ok(RsbPtxInfo {
            ptx_index: i32::try_from(index).map_err(|_| "全局 PTX 序号超过 i32".to_string())?,
            width: i32::try_from(self.width).map_err(|_| "PTX 宽度超出范围".to_string())?,
            height: i32::try_from(self.height).map_err(|_| "PTX 高度超出范围".to_string())?,
            format: self.format,
            pitch: self.pitch,
            alpha_size: (stride >= 20).then_some(self.alpha_size.unwrap_or_default()),
            alpha_format: (stride >= 24).then_some(self.alpha_format.unwrap_or_default()),
        })
    }

    pub(crate) fn checked(self, data: &[u8]) -> Result<Self, String> {
        self.validate_payload(data)
            .map_err(|error| format!("PTX 数据与当前尺寸/格式不匹配：{error}"))
    }

    pub(crate) fn validate_payload(mut self, data: &[u8]) -> Result<Self, rsb_archive::PtxError> {
        let descriptor = PtxDescriptor::from_rsb_payload(
            self.width,
            self.height,
            self.metadata(ChannelOrder::Rgba),
            data,
        )?;
        self.pitch = descriptor.format.rsb_pitch(self.width, self.pitch)?;
        PtxPayload::parse(data, descriptor)?;
        Ok(self)
    }
}

pub struct TextureDefaults {
    pub path: String,
    pub attributes: TextureAttributes,
    pub encoding: TextureEncoding,
}

pub fn import_defaults(
    file: &AddedFile,
    kind: TextureImport,
    directory: &[String],
    packet: &PacketDocument,
    table: &[RsbPtxInfo],
) -> Result<TextureDefaults, String> {
    let template = packet
        .files
        .iter()
        .filter(|file| file.is_part1)
        .filter_map(|file| {
            Some((
                file.part1_info.as_ref()?.id,
                file,
                TextureAttributes::for_file(packet, file, table)?,
            ))
        })
        .max_by_key(|(id, _, _)| *id);
    let mut attributes = template.map_or_else(TextureAttributes::default, |(_, _, attrs)| attrs);
    let mut encoding = TextureEncoding::default();
    let name = if kind == TextureImport::Raster {
        if let Some((_, source, _)) = template
            && let Ok(descriptor) = PtxDescriptor::from_rsb_payload(
                attributes.width,
                attributes.height,
                attributes.metadata(ChannelOrder::Rgba),
                &source.data,
            )
        {
            encoding = match descriptor.format {
                PtxFormat::Etc1 => TextureEncoding::Etc1,
                PtxFormat::Etc1A8 => TextureEncoding::Etc1A8,
                PtxFormat::Etc1CompressedAlpha => TextureEncoding::Etc1CompressedAlpha,
                PtxFormat::Etc1Palette => TextureEncoding::Etc1Palette,
                _ => TextureEncoding::Metadata,
            };
        }
        (attributes.width, attributes.height) =
            image::ImageReader::new(Cursor::new(file.data.as_slice()))
                .with_guessed_format()
                .map_err(|error| format!("无法识别图片：{error}"))?
                .into_dimensions()
                .map_err(|error| format!("无法读取图片尺寸：{error}"))?;
        attributes.pitch = attributes.default_pitch().unwrap_or_default();
        format!(
            "{}.ptx",
            file.name
                .rsplit_once('.')
                .map_or(file.name.as_str(), |(stem, _)| stem)
        )
    } else {
        file.name.clone()
    };
    Ok(TextureDefaults {
        path: join_archive_path(directory, &name),
        attributes,
        encoding,
    })
}

pub(crate) async fn encode(
    data: Vec<u8>,
    attributes: &mut TextureAttributes,
    encoding: TextureEncoding,
    archive: &ArchiveDocument,
    ptx: &[RsbPtxInfo],
) -> Result<Vec<u8>, String> {
    let order = preview::effective_channel_order(
        archive.channel_order_mode,
        preview::archive_channel_order_detection(archive, ptx),
    );
    let result = processing::encode_texture(TextureEncodeRequest {
        source: data,
        width: attributes.width,
        height: attributes.height,
        format: attributes.format,
        alpha_size: attributes.alpha_size,
        alpha_format: attributes.alpha_format,
        pitch: attributes.pitch,
        apple_channel_order: order == ChannelOrder::Bgra,
        encoding,
    })
    .await?;
    attributes.format = result.format;
    attributes.pitch = result.pitch;
    attributes.alpha_size = result.alpha_size;
    attributes.alpha_format = result.alpha_format;
    Ok(result.data)
}

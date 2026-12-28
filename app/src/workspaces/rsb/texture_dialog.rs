//! File import and attribute dialogs shared by the archive browser layouts.

use std::sync::Arc;

use nsh_base::{SelectItem, input};
use nsh_core::prelude::*;
use rsb_tool::{
    domain::PacketDocument,
    editing::AddedFile,
    texture_edit::{TextureAttributes, TextureEncoding, TextureImport, import_kind},
};

use super::{page::FILE, resources::resource_select, session::RsbTab};
use crate::ui::{
    Palette, button,
    dialog::{self, Action},
    icon, label,
};

#[derive(Clone)]
pub(super) struct ImportDraft {
    pub packet: Arc<PacketDocument>,
    pub directory: Vec<String>,
    pub files: Vec<AddedFile>,
}

impl ImportDraft {
    pub fn texture(&self) -> Option<TextureImport> {
        let [file] = self.files.as_slice() else {
            return None;
        };
        import_kind(&file.name)
    }
}

#[derive(Clone)]
pub(super) enum AttributesTarget {
    Add {
        file: Arc<AddedFile>,
        kind: TextureImport,
    },
    File {
        index: usize,
        has_texture: bool,
    },
}

#[derive(Clone)]
pub(super) struct AttributesDialog {
    pub packet: Arc<PacketDocument>,
    pub target: AttributesTarget,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct AttributeForm {
    pub path: String,
    width: String,
    height: String,
    format: String,
    pitch: String,
    alpha_size: String,
    alpha_format: String,
}

impl AttributeForm {
    pub fn new(path: String, texture: Option<TextureAttributes>) -> Self {
        let Some(attrs) = texture else {
            return Self {
                path,
                ..Self::default()
            };
        };
        let number = |value: Option<i32>| value.map(|value| value.to_string()).unwrap_or_default();
        let dimension = |value: u32| {
            if value == 0 {
                String::new()
            } else {
                value.to_string()
            }
        };
        Self {
            path,
            width: dimension(attrs.width),
            height: dimension(attrs.height),
            format: attrs.format.to_string(),
            pitch: attrs.pitch.to_string(),
            alpha_size: number(attrs.alpha_size),
            alpha_format: number(attrs.alpha_format),
        }
    }

    pub fn texture(&self) -> Result<TextureAttributes, String> {
        fn dimension(value: &str, title: &str) -> Result<u32, String> {
            value
                .trim()
                .parse()
                .ok()
                .filter(|&value| value > 0)
                .ok_or_else(|| format!("{title}必须是正整数"))
        }
        fn number(value: &str, title: &str) -> Result<i32, String> {
            value
                .trim()
                .parse()
                .map_err(|_| format!("{title}必须是整数"))
        }
        fn optional(value: &str, title: &str) -> Result<Option<i32>, String> {
            (!value.trim().is_empty())
                .then(|| number(value, title))
                .transpose()
        }
        Ok(TextureAttributes {
            width: dimension(&self.width, "宽度")?,
            height: dimension(&self.height, "高度")?,
            format: number(&self.format, "格式代码")?,
            pitch: number(&self.pitch, "Pitch")?,
            alpha_size: optional(&self.alpha_size, "附加字节")?,
            alpha_format: optional(&self.alpha_format, "缩放")?,
        })
    }
}

const ENCODINGS: [(TextureEncoding, &str, &str); 5] = [
    (
        TextureEncoding::Metadata,
        "metadata",
        "根据格式代码与 Alpha 属性",
    ),
    (TextureEncoding::Etc1, "etc1", "ETC1"),
    (TextureEncoding::Etc1A8, "etc1-a8", "ETC1 + A8"),
    (
        TextureEncoding::Etc1CompressedAlpha,
        "etc1-compressed-alpha",
        "ETC1 + 压缩 Alpha",
    ),
    (
        TextureEncoding::Etc1Palette,
        "etc1-palette",
        "ETC1 + Alpha Palette",
    ),
];

pub(super) fn encoding_key(value: TextureEncoding) -> &'static str {
    ENCODINGS
        .iter()
        .find(|(encoding, _, _)| *encoding == value)
        .map_or("metadata", |(_, key, _)| *key)
}

pub(super) fn selected_encoding(key: &str) -> TextureEncoding {
    ENCODINGS
        .iter()
        .find(|(_, value, _)| *value == key)
        .map_or(TextureEncoding::Metadata, |(encoding, _, _)| *encoding)
}

pub(super) fn import_dialog(tab: RsbTab, palette: Palette, draft: &ImportDraft) -> Dialog {
    let count = draft.files.len();
    let title = if let [file] = draft.files.as_slice() {
        file.name.clone()
    } else {
        format!("{count} 个文件")
    };
    let directory = if draft.directory.is_empty() {
        "RSG 根目录".to_string()
    } else {
        draft.directory.join("/")
    };
    let texture = draft.texture();
    let option = |title: &'static str, note: &'static str, texture: bool| {
        button(title, move || tab.import_as_texture.set(texture))
            .label(title)
            .focusable(true)
            .h(px(55.0))
            .px(px(10.0))
            .gap(px(9.0))
            .justify_start()
            .rounded(px(8.0))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(move || {
                rgb(if tab.import_as_texture.get() == texture {
                    palette.accent_soft
                } else {
                    palette.surface
                })
            })
            .accessibility_state(move || AccessibilityState {
                pressed: Some(if tab.import_as_texture.get() == texture {
                    nsh_core::Checked::True
                } else {
                    nsh_core::Checked::False
                }),
                ..Default::default()
            })
            .child(icon(FILE, palette.accent_text, 18.0))
            .child(
                view()
                    .min_w(px(0.0))
                    .gap(px(3.0))
                    .child(label(title, 12.0, 650, palette.ink))
                    .child(label(note, 11.0, 530, palette.muted)),
            )
    };
    dialog::dialog_layer("导入文件", move || tab.dismiss_import_dialog()).child(
        dialog::panel(palette)
            .w_full()
            .max_w(px(520.0))
            .p(px(20.0))
            .gap(px(9.0))
            .test_id("rsb-packet-import-dialog")
            .child(label("导入文件", 20.0, 600, palette.ink).role(AccessibilityRole::Header))
            .child(label(title, 12.0, 640, palette.ink))
            .child(label(
                format!("目标：{directory}"),
                11.0,
                530,
                palette.muted,
            ))
            .child(option(
                "作为普通文件添加",
                "保留原始名称和字节内容，写入 RSG Part 0",
                false,
            ))
            .child(texture.map(|texture| match texture {
                TextureImport::Raw => option(
                    "作为 PTX 纹理添加",
                    "确认尺寸和格式后写入 RSG Part 1 与全局 PTX 表",
                    true,
                ),
                TextureImport::Raster => option(
                    "编码为 PTX 纹理",
                    "下一步选择编码布局与属性，再写入 RSG Part 1",
                    true,
                ),
            }))
            .child((count > 1).then(|| {
                label(
                    "多选文件统一按普通文件添加；纹理请单独选择。",
                    11.0,
                    530,
                    palette.muted,
                )
            }))
            .child(error(tab, palette))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(dialog::action(
                        palette,
                        "取消",
                        Action::Cancel,
                        move || tab.dismiss_import_dialog(),
                    ))
                    .child(dynamic(move || {
                        dialog::action(
                            palette,
                            if tab.import_as_texture.get() {
                                "继续"
                            } else {
                                "添加"
                            },
                            Action::Confirm,
                            move || tab.confirm_import_dialog(),
                        )
                    })),
            ),
    )
}

fn error(tab: RsbTab, palette: Palette) -> impl IntoElement {
    dynamic(move || {
        tab.file_error.get().map(|error| {
            view()
                .role(AccessibilityRole::Alert)
                .child(label(error, 11.0, 620, palette.error))
        })
    })
}

pub(super) fn attributes_dialog(tab: RsbTab, palette: Palette, draft: AttributesDialog) -> Dialog {
    let adding = matches!(draft.target, AttributesTarget::Add { .. });
    let encoding = matches!(
        draft.target,
        AttributesTarget::Add {
            kind: TextureImport::Raster,
            ..
        }
    );
    let texture = adding
        || matches!(
            draft.target,
            AttributesTarget::File {
                has_texture: true,
                ..
            }
        );
    let (title, confirm) = if adding {
        ("添加纹理", "添加")
    } else {
        ("文件属性", "应用")
    };
    let stride = tab
        .data
        .with_untracked(|data| data.document.header.ptx_info_each_length);
    dialog::dialog_layer(title, move || tab.dismiss_attributes_dialog()).child(
        dialog::panel(palette).w_full().max_w(px(520.0)).max_h(percentage(0.92)).min_h(px(0.0)).p(px(20.0)).gap(px(9.0))
            .test_id("rsb-packet-attributes-dialog")
            .child(label(title, 20.0, 600, palette.ink).role(AccessibilityRole::Header))
            .child(scroll().min_h(px(0.0)).flex_shrink(1.0).child(view().gap(px(8.0))
                .child(field(tab, palette, "归档路径", |f| &f.path, |f| &mut f.path))
                .child(encoding.then(|| resource_select(palette, "编码布局", tab.texture_encoding,
                    ENCODINGS.into_iter().map(|(_, key, label)| SelectItem::new(key, label)).collect(), || {}).searchable(false)))
                .child(texture.then(|| {
                    view().flex_row().flex_wrap().gap(px(8.0))
                        .child(field(tab, palette, "宽度", |f| &f.width, |f| &mut f.width).flex_1().min_w(px(125.0)))
                        .child(field(tab, palette, "高度", |f| &f.height, |f| &mut f.height).flex_1().min_w(px(125.0)))
                        .child(field(tab, palette, "格式代码", |f| &f.format, |f| &mut f.format).flex_1().min_w(px(125.0)))
                        .child(field(tab, palette, "Pitch", |f| &f.pitch, |f| &mut f.pitch).flex_1().min_w(px(125.0)))
                        .child((stride >= 20).then(|| field(tab, palette, "附加字节", |f| &f.alpha_size, |f| &mut f.alpha_size).flex_1().min_w(px(125.0))))
                        .child((stride >= 24).then(|| field(tab, palette, "缩放", |f| &f.alpha_format, |f| &mut f.alpha_format).flex_1().min_w(px(125.0))))
                }))
                .child(texture.then(|| label(if encoding { "图片在后台编码，修改宽高会缩放源图片。常用格式：0 RGBA8888、30 PVRTC、147 ETC1、148 PVRTC+A8、160–163 ASTC。" } else { "PTX 不包含文件头；将校验数据与尺寸、格式是否一致。" }, 11.0, 530, palette.muted)))
                .child(error(tab, palette))))
            .child(view().flex_row().justify_end().gap(px(8.0))
                .child(dialog::action(palette, "取消", Action::Cancel, move || tab.dismiss_attributes_dialog()).disabled(move || tab.busy()))
                .child(dialog::action(palette, confirm, Action::Confirm, move || tab.apply_attributes_dialog()).disabled(move || tab.busy()))),
    )
}

fn field(
    tab: RsbTab,
    palette: Palette,
    caption: &'static str,
    read: fn(&AttributeForm) -> &String,
    write: fn(&mut AttributeForm) -> &mut String,
) -> View {
    view()
        .gap(px(4.0))
        .child(label(caption, 11.0, 610, palette.muted))
        .child(
            input()
                .label(caption)
                .value(move || tab.attributes_form.with(|form| read(form).clone()))
                .on_change(move |value: &str| {
                    tab.attributes_form
                        .update(|form| *write(form) = value.to_string())
                })
                .disabled(move || tab.busy())
                .h(px(32.0))
                .min_w(px(0.0))
                .px(px(9.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.surface))
                .text_color(rgb(palette.ink))
                .text_size(px(12.0)),
        )
}

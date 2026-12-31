//! File import and attribute dialogs shared by the archive browser layouts.

use std::sync::Arc;

use nsh_base::SelectItem;
use nsh_core::prelude::*;
use rsb_tool::{
    archive::domain::PacketDocument,
    archive::editing::AddedFile,
    preview::texture_edit::{TextureAttributes, TextureEncoding, TextureImport, import_kind},
};

use super::{page::FILE, resources::resource_select, session::RsbTab};
use crate::ui::{
    Palette, button,
    dialog::{self, Action},
    form, icon, label,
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
    custom_pitch: bool,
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
            custom_pitch: attrs.pitch != 0 && attrs.default_pitch().ok() != Some(attrs.pitch),
            alpha_size: number(attrs.alpha_size),
            alpha_format: number(attrs.alpha_format),
        }
    }

    fn change(&mut self, write: fn(&mut Self) -> &mut String, value: &str) {
        let before = self.clone();
        *write(self) = value.to_owned();
        if before.pitch != self.pitch {
            self.custom_pitch = self.pitch.trim() != "0";
        } else if !self.custom_pitch
            && (before.width != self.width
                || before.height != self.height
                || before.format != self.format
                || before.alpha_size != self.alpha_size)
            && let Ok(pitch) = self.texture().and_then(TextureAttributes::default_pitch)
        {
            self.pitch = pitch.to_string();
        }
    }

    pub fn texture(&self) -> Result<TextureAttributes, String> {
        fn dimension(value: &str, title: &str) -> Result<u32, String> {
            value
                .trim()
                .parse()
                .ok()
                .filter(|&value| value > 0)
                .ok_or_else(|| nsh_core::t!("texture.positive", title = title))
        }
        fn number(value: &str, title: &str) -> Result<i32, String> {
            value
                .trim()
                .parse()
                .map_err(|_| nsh_core::t!("texture.integer", title = title))
        }
        fn optional(value: &str, title: &str) -> Result<Option<i32>, String> {
            (!value.trim().is_empty())
                .then(|| number(value, title))
                .transpose()
        }
        Ok(TextureAttributes {
            width: dimension(&self.width, &nsh_core::t!("common.width"))?,
            height: dimension(&self.height, &nsh_core::t!("common.height"))?,
            format: number(&self.format, &nsh_core::t!("rsb.format-code"))?,
            pitch: number(&self.pitch, "Pitch")?,
            alpha_size: optional(&self.alpha_size, &nsh_core::t!("texture.extra"))?,
            alpha_format: optional(&self.alpha_format, &nsh_core::t!("rsb-preview-zoom"))?,
        })
    }
}

const ENCODINGS: [(TextureEncoding, &str); 5] = [
    (TextureEncoding::Metadata, "metadata"),
    (TextureEncoding::Etc1, "etc1"),
    (TextureEncoding::Etc1A8, "etc1-a8"),
    (
        TextureEncoding::Etc1CompressedAlpha,
        "etc1-compressed-alpha",
    ),
    (TextureEncoding::Etc1Palette, "etc1-palette"),
];

fn encoding_label(encoding: TextureEncoding) -> String {
    match encoding {
        TextureEncoding::Metadata => nsh_core::t!("texture.automatic"),
        TextureEncoding::Etc1 => "ETC1".into(),
        TextureEncoding::Etc1A8 => "ETC1 + A8".into(),
        TextureEncoding::Etc1CompressedAlpha => nsh_core::t!("texture.etc1"),
        TextureEncoding::Etc1Palette => "ETC1 + Alpha Palette".into(),
    }
}

pub(super) fn encoding_key(value: TextureEncoding) -> &'static str {
    ENCODINGS
        .iter()
        .find(|(encoding, _)| *encoding == value)
        .map_or("metadata", |(_, key)| *key)
}

pub(super) fn selected_encoding(key: &str) -> TextureEncoding {
    ENCODINGS
        .iter()
        .find(|(_, value)| *value == key)
        .map_or(TextureEncoding::Metadata, |(encoding, _)| *encoding)
}

pub(super) fn import_dialog(tab: RsbTab, palette: Palette, draft: &ImportDraft) -> Dialog {
    let count = draft.files.len();
    let title = if let [file] = draft.files.as_slice() {
        file.name.clone()
    } else {
        nsh_core::t!("texture.files", count = count)
    };
    let directory = if draft.directory.is_empty() {
        nsh_core::t!("rsb.root")
    } else {
        draft.directory.join("/")
    };
    let texture = draft.texture();
    let option = |title: String, note: String, texture: bool| {
        button(title.clone(), move || tab.import_as_texture.set(texture))
            .label(title.clone())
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
    dialog::dialog_layer(nsh_core::t!("texture.import"), move || {
        tab.dismiss_import_dialog()
    })
    .child(
        dialog::panel(palette)
            .w_full()
            .max_w(px(520.0))
            .p(px(20.0))
            .gap(px(9.0))
            .test_id("rsb-packet-import-dialog")
            .child(
                label(nsh_core::t!("texture.import"), 20.0, 600, palette.ink)
                    .role(AccessibilityRole::Header),
            )
            .child(label(title, 12.0, 640, palette.ink))
            .child(label(
                nsh_core::t!("texture.destination", directory = directory),
                11.0,
                530,
                palette.muted,
            ))
            .child(option(
                nsh_core::t!("texture.raw"),
                nsh_core::t!("texture.raw-info"),
                false,
            ))
            .child(texture.map(|texture| match texture {
                TextureImport::Raw => option(
                    nsh_core::t!("texture.add-ptx"),
                    nsh_core::t!("texture.ptx-info"),
                    true,
                ),
                TextureImport::Raster => option(
                    nsh_core::t!("texture.encode"),
                    nsh_core::t!("texture.encode-info"),
                    true,
                ),
            }))
            .child(
                (count > 1)
                    .then(|| label(nsh_core::t!("texture.multiple"), 11.0, 530, palette.muted)),
            )
            .child(error(tab, palette))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(dialog::action(
                        palette,
                        nsh_core::t!("studio-cancel"),
                        Action::Cancel,
                        move || tab.dismiss_import_dialog(),
                    ))
                    .child(dynamic(move || {
                        dialog::action(
                            palette,
                            if tab.import_as_texture.get() {
                                nsh_core::t!("texture.continue")
                            } else {
                                nsh_core::t!("texture.add")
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
        (
            nsh_core::t!("texture.add-texture"),
            nsh_core::t!("texture.add"),
        )
    } else {
        (
            nsh_core::t!("texture.properties"),
            nsh_core::t!("common.apply"),
        )
    };
    let stride = tab
        .data
        .with_untracked(|data| data.document.header.ptx_info_each_length);
    let body = view()
        .gap(px(12.0))
        .child(field(
            tab,
            palette,
            nsh_core::t!("rsb.location"),
            |f| &f.path,
            |f| &mut f.path,
        ))
        .child(encoding.then(|| {
            let items = ENCODINGS
                .into_iter()
                .map(|(encoding, key)| SelectItem::new(key, encoding_label(encoding)))
                .collect();
            resource_select(
                palette,
                nsh_core::t!("texture.layout"),
                tab.texture_encoding,
                items,
                || {},
            )
            .searchable(false)
        }))
        .child(texture.then(|| {
            form::paired_fields()
                .child(field(
                    tab,
                    palette,
                    nsh_core::t!("common.width"),
                    |f| &f.width,
                    |f| &mut f.width,
                ))
                .child(field(
                    tab,
                    palette,
                    nsh_core::t!("common.height"),
                    |f| &f.height,
                    |f| &mut f.height,
                ))
                .child(field(
                    tab,
                    palette,
                    nsh_core::t!("rsb.format-code"),
                    |f| &f.format,
                    |f| &mut f.format,
                ))
                .child(field(
                    tab,
                    palette,
                    "Pitch".into(),
                    |f| &f.pitch,
                    |f| &mut f.pitch,
                ))
                .child((stride >= 20).then(|| {
                    field(
                        tab,
                        palette,
                        nsh_core::t!("texture.extra"),
                        |f| &f.alpha_size,
                        |f| &mut f.alpha_size,
                    )
                }))
                .child((stride >= 24).then(|| {
                    field(
                        tab,
                        palette,
                        nsh_core::t!("rsb-preview-zoom"),
                        |f| &f.alpha_format,
                        |f| &mut f.alpha_format,
                    )
                }))
        }))
        .child(texture.then(|| {
            let hint = if encoding {
                nsh_core::t!("texture.encode-help")
            } else {
                nsh_core::t!("texture.validate")
            };
            label(hint, 12.0, 500, palette.muted).line_height(px(18.0))
        }))
        .child(error(tab, palette));
    let footer = view()
        .flex_row()
        .flex_shrink_0()
        .justify_end()
        .gap(px(8.0))
        .child(
            dialog::action(
                palette,
                nsh_core::t!("studio-cancel"),
                Action::Cancel,
                move || tab.dismiss_attributes_dialog(),
            )
            .disabled(move || tab.busy()),
        )
        .child(
            dialog::action(palette, confirm, Action::Confirm, move || {
                tab.apply_attributes_dialog()
            })
            .disabled(move || tab.busy()),
        );
    dialog::dialog_layer(title.clone(), move || tab.dismiss_attributes_dialog()).child(
        dialog::panel(palette)
            .w_full()
            .max_w(px(520.0))
            .max_h(percentage(0.92))
            .min_h(px(0.0))
            .p(px(20.0))
            .gap(px(14.0))
            .test_id("rsb-packet-attributes-dialog")
            .child(
                label(title, 18.0, 640, palette.ink)
                    .role(AccessibilityRole::Header)
                    .flex_shrink_0(),
            )
            .child(scroll().min_h(px(0.0)).flex_shrink(1.0).child(body))
            .child(footer),
    )
}

fn field(
    tab: RsbTab,
    palette: Palette,
    caption: String,
    read: fn(&AttributeForm) -> &String,
    write: fn(&mut AttributeForm) -> &mut String,
) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(5.0))
        .child(form::field_label(palette, caption.clone()))
        .child(
            form::property_input(palette)
                .w_full()
                .label(caption)
                .value(move || tab.attributes_form.with(|form| read(form).clone()))
                .on_change(move |value: &str| {
                    tab.attributes_form.update(|form| form.change(write, value))
                })
                .disabled(move || tab.busy()),
        )
}

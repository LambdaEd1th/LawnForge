#[cfg(not(target_arch = "wasm32"))]
use nsh_core::prelude::blocking;
use reanim_codec::{Reanim, ReanimTrack, ReanimTransform, ReanimVersion};
use reanim_tool::model;

use crate::{
    animation_workspace::{Model, Selection, Tab, Workspace},
    file_io::Tone,
};

#[derive(Clone)]
pub(super) struct Document {
    pub animation: Reanim,
    pub version: ReanimVersion,
}

pub(super) type ReanimWorkspace = Workspace<Document>;
pub(super) type ReanimTab = Tab<Document>;

impl Model for Document {
    const TITLE: &'static str = "REANIM";
    const LOG: &'static str = "REANIM";
    const FORMAT: &'static str = "JSON";
    const ACCEPT: &'static str =
        ".reanim,.compiled,.json,.yaml,.yml,.toml,application/json,application/octet-stream";

    fn decode(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let (animation, version) = model::decode_document(name, bytes)?;
        Ok(Self { animation, version })
    }

    fn apply(&self, draft: &str) -> Result<Self, String> {
        serde_json::from_str(draft)
            .map(|animation| Self {
                animation,
                version: self.version,
            })
            .map_err(|error| error.to_string())
    }

    fn source(&self) -> Result<String, String> {
        model::format_json(&self.animation)
    }
    fn encode(&self) -> Result<Vec<u8>, String> {
        reanim_codec::encode(&self.animation, self.version).map_err(|error| error.to_string())
    }

    fn output_name(&self, source_name: &str, binary: bool) -> String {
        let kind = if binary { "compiled" } else { "json" };
        format!("{}.reanim.{kind}", model::document_stem(source_name))
    }

    fn clamp(&self, selected: Selection) -> Selection {
        let main = selected
            .main
            .min(self.animation.tracks.len().saturating_sub(1));
        let frame = self.animation.tracks.get(main).map_or(0, |track| {
            selected.frame.min(track.transforms.len().saturating_sub(1))
        });
        Selection { main, frame }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Numeric {
    X,
    Y,
    Kx,
    Ky,
    Sx,
    Sy,
    Frame,
    Alpha,
}
impl Numeric {
    pub fn get(self, frame: &ReanimTransform) -> Option<f32> {
        match self {
            Self::X => frame.x,
            Self::Y => frame.y,
            Self::Kx => frame.kx,
            Self::Ky => frame.ky,
            Self::Sx => frame.sx,
            Self::Sy => frame.sy,
            Self::Frame => frame.f,
            Self::Alpha => frame.a,
        }
    }

    fn write(self, frame: &mut ReanimTransform, next: Option<f32>) -> bool {
        put(
            match self {
                Self::X => &mut frame.x,
                Self::Y => &mut frame.y,
                Self::Kx => &mut frame.kx,
                Self::Ky => &mut frame.ky,
                Self::Sx => &mut frame.sx,
                Self::Sy => &mut frame.sy,
                Self::Frame => &mut frame.f,
                Self::Alpha => &mut frame.a,
            },
            next,
        )
    }
}

#[derive(Clone, Copy)]
pub(super) enum Text {
    Image,
    Resource,
    Image2,
    Resource2,
    Font,
    Label,
}
impl Text {
    pub fn get(self, frame: &ReanimTransform) -> Option<&str> {
        match self {
            Self::Image => frame.i.as_deref(),
            Self::Resource => frame.resource.as_deref(),
            Self::Image2 => frame.i2.as_deref(),
            Self::Resource2 => frame.resource2.as_deref(),
            Self::Font => frame.font.as_deref(),
            Self::Label => frame.text.as_deref(),
        }
    }

    fn write(self, frame: &mut ReanimTransform, next: Option<String>) -> bool {
        put(
            match self {
                Self::Image => &mut frame.i,
                Self::Resource => &mut frame.resource,
                Self::Image2 => &mut frame.i2,
                Self::Resource2 => &mut frame.resource2,
                Self::Font => &mut frame.font,
                Self::Label => &mut frame.text,
            },
            next,
        )
    }
}

pub(super) enum Change {
    Version(ReanimVersion),
    Fps(f32),
    Scale(Option<i8>),
    AddTrack,
    RemoveTrack,
    TrackName(String),
    AddFrame,
    RemoveFrame,
    Number(Numeric, Option<f32>),
    Content(Text, Option<String>),
}

impl Change {
    fn modify(self, doc: &mut Document, selection: &mut Selection) -> bool {
        let tracks = &mut doc.animation.tracks;
        let track = selection.main;
        let frame = selection.frame;
        match self {
            Self::Version(value) => put(&mut doc.version, value),
            Self::Fps(value) => put(&mut doc.animation.fps, value),
            Self::Scale(value) => put(&mut doc.animation.do_scale, value),
            Self::AddTrack => {
                *selection = Selection {
                    main: tracks.len(),
                    frame: 0,
                };
                tracks.push(ReanimTrack {
                    name: format!("Track {}", selection.main + 1),
                    transforms: vec![ReanimTransform::default()],
                });
                true
            }
            Self::RemoveTrack if track < tracks.len() => {
                tracks.remove(track);
                true
            }
            Self::RemoveTrack => false,
            Self::TrackName(name) => tracks
                .get_mut(track)
                .is_some_and(|track| put(&mut track.name, name)),
            Self::AddFrame => tracks.get_mut(track).is_some_and(|track| {
                selection.frame = track.transforms.len();
                track.transforms.push(ReanimTransform::default());
                true
            }),
            Self::RemoveFrame => tracks.get_mut(track).is_some_and(|track| {
                if frame >= track.transforms.len() {
                    return false;
                }
                track.transforms.remove(frame);
                true
            }),
            Self::Number(field, value) => tracks
                .get_mut(track)
                .and_then(|track| track.transforms.get_mut(frame))
                .is_some_and(|frame| field.write(frame, value)),
            Self::Content(field, value) => tracks
                .get_mut(track)
                .and_then(|track| track.transforms.get_mut(frame))
                .is_some_and(|frame| field.write(frame, value)),
        }
    }
}

fn put<T: PartialEq>(value: &mut T, next: T) -> bool {
    if *value == next {
        false
    } else {
        *value = next;
        true
    }
}

impl Workspace<Document> {
    pub fn blank(self) {
        self.new_document(
            "untitled.reanim.json",
            Document {
                animation: model::blank_animation(),
                version: ReanimVersion::PC,
            },
            "已新建 REANIM。",
        );
    }

    pub fn change(self, tab: ReanimTab, edit: Change) {
        let refresh = matches!(
            edit,
            Change::AddTrack | Change::RemoveTrack | Change::AddFrame | Change::RemoveFrame
        );
        let sync = !matches!(edit, Change::Version(_));
        let status = match &edit {
            Change::AddTrack => Some(("已添加轨道。".into(), Tone::Normal)),
            Change::RemoveTrack => Some(("已删除轨道。".into(), Tone::Warning)),
            Change::AddFrame => Some(("已添加变换帧。".into(), Tone::Normal)),
            Change::RemoveFrame => Some(("已删除变换帧。".into(), Tone::Warning)),
            Change::Version(value) => Some((
                format!("输出布局已改为 {}。", model::version_label(*value)),
                Tone::Normal,
            )),
            _ => None,
        };
        if self.edit(tab, refresh, sync, |doc, selection| {
            edit.modify(doc, selection)
        }) {
            self.io.status.set(status);
        }
    }

    pub fn set_fps(self, tab: ReanimTab, value: &str) {
        match value.trim().parse::<f32>() {
            Ok(value) if value.is_finite() && value > 0.0 => self.change(tab, Change::Fps(value)),
            _ => self.io.notice("帧率必须是大于 0 的有限数字。", Tone::Error),
        }
    }

    pub fn set_number(self, tab: ReanimTab, label: &'static str, field: Numeric, value: &str) {
        let value = value.trim();
        if value.is_empty() {
            self.change(tab, Change::Number(field, None));
        } else if let Ok(number) = value.parse::<f32>()
            && number.is_finite()
        {
            self.change(tab, Change::Number(field, Some(number)));
        } else {
            self.io
                .notice(format!("{label} 必须是有限数字。"), Tone::Error);
        }
    }

    pub fn import_xfl(self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.import_document(async {
            let Some(path) =
                crate::platform::files::choose_directory("导入 REANIM XFL 目录").await?
            else {
                return Ok(None);
            };
            blocking(move || {
                let name = path
                    .file_name()
                    .map(|name| format!("{}.xfl", name.to_string_lossy()))
                    .unwrap_or_else(|| "import.xfl".into());
                let animation = reanim_codec::decode_xfl(&path)
                    .map_err(|error| format!("无法导入 XFL：{error}"))?;
                Ok(Some((
                    name,
                    Document {
                        animation,
                        version: ReanimVersion::PC,
                    },
                )))
            })
            .await
            .map_err(|error| error.to_string())?
        });
        #[cfg(target_arch = "wasm32")]
        self.io
            .notice("Web 端暂不支持选择 XFL 目录；请使用桌面版。", Tone::Warning);
    }

    pub fn export_xfl(self, tab: ReanimTab) {
        #[cfg(not(target_arch = "wasm32"))]
        self.export_directory(tab, move |model, name| async move {
            let Some(parent) =
                crate::platform::files::choose_directory("选择 XFL 输出位置").await?
            else {
                return Ok(None);
            };
            blocking(move || {
                let directory = model::export_xfl_folder(
                    &parent,
                    &format!("{}-xfl", model::document_stem(&name)),
                    &model.animation,
                )?;
                Ok(Some(
                    directory
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ))
            })
            .await
            .map_err(|error| error.to_string())?
        });
        #[cfg(target_arch = "wasm32")]
        {
            let _ = tab;
            self.io.notice(
                "Web 端暂不支持导出 XFL 目录；请先导出 JSON 或 compiled。",
                Tone::Warning,
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
use nsh_core::prelude::blocking;
use reanim_codec::{Reanim, ReanimFormat, ReanimTrack, ReanimTransform, ReanimVersion};
use reanim_tool::model;

use crate::{
    file_io::Tone,
    i18n::{Message, message},
    workspaces::animation::workspace::{Model, Selection, Tab, Workspace},
};

#[derive(Clone)]
pub(crate) struct Document {
    pub animation: Reanim,
    pub version: ReanimVersion,
    original: ReanimFormat,
}

pub(crate) type ReanimWorkspace = Workspace<Document>;
pub(super) type ReanimTab = Tab<Document>;

impl From<model::DocumentError> for Message {
    fn from(error: model::DocumentError) -> Self {
        use model::DocumentError::*;
        match error {
            Decode(format, error) => {
                message!("common.parse-failed", format = format, error = error)
            }
            InvalidTomlEncoding(error) => message!("common.invalid-toml-encoding", error = error),
            EncodeJson(error) => message!("common.encode-error", format = "JSON", error = error),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl From<model::XflError> for Message {
    fn from(error: model::XflError) -> Self {
        use model::XflError::*;
        match error {
            InvalidDirectory => message!("animation.xfl-invalid-directory"),
            InvalidImage(id) => message!("animation.xfl-invalid-image", id = id),
            Create(error) => message!("animation.xfl-create", error = error),
            Export { path, detail } => message!(
                "animation.xfl-export",
                path = path.display(),
                error = detail
            ),
            NamesExhausted => message!("animation.xfl-no-name"),
        }
    }
}

impl Model for Document {
    const TITLE: &'static str = "REANIM";
    const LOG: &'static str = "REANIM";
    const FORMAT: &'static str = "JSON";
    const ACCEPT: &'static str = ".reanim,.compiled,.xml,.json,.yaml,.yml,.toml,application/xml,text/xml,application/json,application/octet-stream";

    fn decode(name: &str, bytes: &[u8]) -> Result<Self, Message> {
        let (animation, original) = model::decode_document(name, bytes)?;
        Ok(Self {
            animation,
            version: original.version(),
            original,
        })
    }

    fn apply(&self, draft: &str) -> Result<Self, Message> {
        serde_json::from_str(draft)
            .map(|animation| Self {
                animation,
                version: self.version,
                original: self.original.clone(),
            })
            .map_err(|error| Message::Detail(error.to_string()))
    }

    fn source(&self) -> Result<String, Message> {
        model::format_json(&self.animation).map_err(Message::from)
    }
    fn encode(&self) -> Result<Vec<u8>, String> {
        model::encode_document(&self.animation, &self.original, self.version)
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
                original: ReanimFormat::new(ReanimVersion::PC),
            },
            nsh_core::t!("animation.created"),
        );
    }

    pub(super) fn change(self, tab: ReanimTab, edit: Change) {
        let refresh = matches!(
            edit,
            Change::AddTrack | Change::RemoveTrack | Change::AddFrame | Change::RemoveFrame
        );
        let sync = !matches!(edit, Change::Version(_));
        let status = match &edit {
            Change::AddTrack => Some((nsh_core::t!("animation.track-added"), Tone::Normal)),
            Change::RemoveTrack => Some((nsh_core::t!("animation.track-removed"), Tone::Warning)),
            Change::AddFrame => Some((nsh_core::t!("animation.frame-added"), Tone::Normal)),
            Change::RemoveFrame => Some((nsh_core::t!("animation.frame-removed"), Tone::Warning)),
            Change::Version(value) => Some((
                nsh_core::t!("animation.changed", layout = model::version_label(*value)),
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
            _ => self
                .io
                .notice(nsh_core::t!("animation.fps-error"), Tone::Error),
        }
    }

    pub(super) fn set_number(
        self,
        tab: ReanimTab,
        label: &'static str,
        field: Numeric,
        value: &str,
    ) {
        let value = value.trim();
        if value.is_empty() {
            self.change(tab, Change::Number(field, None));
        } else if let Ok(number) = value.parse::<f32>()
            && number.is_finite()
        {
            self.change(tab, Change::Number(field, Some(number)));
        } else {
            self.io.notice(
                nsh_core::t!("animation.invalid-number", label = label),
                Tone::Error,
            );
        }
    }

    pub fn import_xfl(self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.import_document(async {
            let Some(path) =
                crate::platform::files::choose_directory(&nsh_core::t!("animation.import-dir"))
                    .await?
            else {
                return Ok(None);
            };
            blocking(move || {
                let name = path
                    .file_name()
                    .map(|name| format!("{}.xfl", name.to_string_lossy()))
                    .unwrap_or_else(|| "import.xfl".into());
                let animation =
                    reanim_codec::decode_xfl(&path).map_err(|error| error.to_string())?;
                Ok(Some((
                    name,
                    Document {
                        animation,
                        version: ReanimVersion::PC,
                        original: ReanimFormat::new(ReanimVersion::PC),
                    },
                )))
            })
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error: String| nsh_core::t!("animation.import-error", error = error))
        });
        #[cfg(target_arch = "wasm32")]
        self.io
            .notice(nsh_core::t!("animation.desktop-import"), Tone::Warning);
    }

    pub fn export_xml(self, tab: ReanimTab) {
        let file = tab
            .name
            .with(|name| format!("{}.reanim", model::document_stem(name)));
        self.export_file(tab, "XML", file, |doc| {
            reanim_codec::encode_xml(&doc.animation)
                .map(String::into_bytes)
                .map_err(|error| error.to_string())
        });
    }

    pub fn export_xfl(self, tab: ReanimTab) {
        #[cfg(not(target_arch = "wasm32"))]
        self.export_directory(tab, move |model, name| async move {
            let Some(parent) =
                crate::platform::files::choose_directory(&nsh_core::t!("animation.export-dir"))
                    .await?
            else {
                return Ok(None);
            };
            blocking(move || {
                let directory = model::export_xfl_folder(
                    &parent,
                    &format!("{}-xfl", model::document_stem(&name)),
                    &model.animation,
                )?;
                Ok::<_, Message>(Some(
                    directory
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ))
            })
            .await
            .map_err(|error| error.to_string())?
            .map_err(Message::resolve)
        });
        #[cfg(target_arch = "wasm32")]
        {
            let _ = tab;
            self.io
                .notice(nsh_core::t!("animation.desktop-export"), Tone::Warning);
        }
    }
}

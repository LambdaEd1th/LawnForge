//! Convert a completed job on the UI thread, using the current locale.
use crate::i18n::{Message, message};
use lawnforge_worker::TaskError;
use wem_tool::codec::{AudioWarning, Operation};

pub(super) fn task_error<E: Into<Message>>(error: TaskError<E>) -> String {
    match error {
        TaskError::Job(error) => error.into(),
        TaskError::Transport(detail) => message!("processing.transport", error = detail),
    }
    .resolve()
}

impl From<smf_tool::codec::WorkerError> for Message {
    fn from(error: smf_tool::codec::WorkerError) -> Self {
        use smf_tool::codec::WorkerError::*;
        match error {
            InvalidNamedSmf => message!("processing.smf-signature"),
            TagSidecar => message!("processing.smf-sidecar"),
            Codec(detail) => message!("processing.failed", format = "SMF", error = detail),
        }
    }
}

impl From<compiled_text_tool::codec::WorkerError> for Message {
    fn from(error: compiled_text_tool::codec::WorkerError) -> Self {
        use compiled_text_tool::codec::WorkerError::*;
        match error {
            EmptySeed => message!("processing.empty-seed"),
            InvalidCompressionLevel => message!("processing.invalid-level"),
            Codec(detail) => message!(
                "processing.failed",
                format = "Compiled Text",
                error = detail
            ),
        }
    }
}

impl From<rsb_patch_tool::codec::WorkerError> for Message {
    fn from(error: rsb_patch_tool::codec::WorkerError) -> Self {
        let rsb_patch_tool::codec::WorkerError::Patch(detail) = error;
        message!("processing.failed", format = "RSBP", error = detail)
    }
}

impl From<wem_tool::codec::WorkerError> for Message {
    fn from(error: wem_tool::codec::WorkerError) -> Self {
        use wem_tool::codec::WorkerError::*;
        match error {
            UnknownFormat => message!("processing.unknown-audio"),
            IncompatibleTarget => message!("processing.incompatible-target"),
            VorbisOnly => message!("processing.vorbis-only"),
            UnsupportedOgg => message!("processing.unsupported-ogg"),
            EmptyOgg => message!("processing.empty-ogg"),
            UnsupportedCodec(tag) => {
                message!("processing.unsupported-codec", tag = format!("0x{tag:04X}"))
            }
            Codec {
                operation,
                format,
                detail,
            } => match operation {
                Operation::Read => message!("common.parse-failed", format = format, error = detail),
                Operation::Encode => {
                    message!("common.encode-error", format = format, error = detail)
                }
                Operation::Decode => message!("processing.decode", format = format, error = detail),
                Operation::Extract => {
                    message!("processing.extract", format = format, error = detail)
                }
                Operation::Initialize => {
                    message!("processing.initialize", format = format, error = detail)
                }
            },
        }
    }
}

impl From<&AudioWarning> for Message {
    fn from(warning: &AudioWarning) -> Self {
        match warning {
            AudioWarning::Prefetch => message!("processing.audio-prefetch"),
            AudioWarning::PreviewOnly => message!("processing.audio-preview-only"),
            AudioWarning::AacMetadataUnavailable => message!("processing.aac-metadata"),
            AudioWarning::DirectAacPlayback(detail) => {
                message!("processing.aac-direct", error = detail)
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl From<lawnforge_archive::export::DirectoryError> for Message {
    fn from(error: lawnforge_archive::export::DirectoryError) -> Self {
        use lawnforge_archive::export::DirectoryError::*;
        match error {
            UnsafePath(path) => message!("archive.unsafe-path", path = path.display()),
            Symlink(path) => message!("archive.symlink", path = path.display()),
            Outside(path) => message!("archive.outside", path = path.display()),
            Conflict(path) => message!("archive.conflict", path = path.display()),
            Create(path, error) => {
                message!("archive.create-error", path = path.display(), error = error)
            }
            Access(path, error) => {
                message!("archive.access-error", path = path.display(), error = error)
            }
            Save(path, error) => message!("rsb.save-error", path = path.display(), error = error),
            Detail(detail) => Message::Detail(detail),
        }
    }
}

use std::sync::Arc;

use rton_editor_core::{
    BinaryEncoding, ByteDocument, ByteRead, ENCRYPTED_RTON_PREFIX, EncodeOptions,
    detect_rton_binary_encoding,
};

use crate::workspaces::rton::{hex_state::HexSnapshot, processing};

use super::{I18n, RtonTab, Surface};

pub(super) struct LoadedSurface {
    pub view: Surface,
    pub source_options: EncodeOptions,
    pub original_ciphertext: Option<Arc<[u8]>>,
    pub warning: Option<OpenWarning>,
}

pub(super) enum OpenWarning {
    Opaque,
    Transform(String),
}

impl OpenWarning {
    pub(super) fn message(self, i18n: I18n) -> String {
        let opaque = i18n.t("status-encrypted-offset-unavailable");
        match self {
            Self::Opaque => opaque,
            Self::Transform(error) => format!("{opaque}: {error}"),
        }
    }
}

impl LoadedSurface {
    pub(super) fn text(view: Surface) -> Self {
        Self {
            view,
            source_options: EncodeOptions::default(),
            original_ciphertext: None,
            warning: None,
        }
    }

    pub(super) async fn binary(bytes: Arc<[u8]>) -> Self {
        let encrypted = bytes.starts_with(ENCRYPTED_RTON_PREFIX);
        let mut original_ciphertext = None;
        let mut warning = None;
        let mut visible = bytes;
        if encrypted {
            match processing::open_encrypted(Arc::clone(&visible)).await {
                Ok(Some(clear)) => {
                    original_ciphertext = Some(visible);
                    visible = clear.into();
                }
                // Keep opaque sources editable and savable as exactly what
                // they are. A failed decode must not change their bytes.
                Ok(None) => warning = Some(OpenWarning::Opaque),
                Err(error) => warning = Some(OpenWarning::Transform(error)),
            }
        }
        let encoding = detect_rton_binary_encoding(&visible);
        Self {
            view: Surface::Bytes(visible),
            source_options: EncodeOptions {
                encoding,
                encrypted,
            },
            original_ciphertext,
            warning,
        }
    }
}

#[derive(Clone)]
pub(super) struct CipherOrigin {
    pub ciphertext: Arc<[u8]>,
    pub clear: ByteDocument,
}

pub(super) struct RetainedHex {
    surface: Surface,
    buffer: HexSnapshot,
    revision: u64,
    encoding: BinaryEncoding,
    carried_dirty: bool,
}

pub(super) enum SaveBytes {
    Shared(Arc<[u8]>),
    Owned(Vec<u8>),
}

impl AsRef<[u8]> for SaveBytes {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Shared(bytes) => bytes,
            Self::Owned(bytes) => bytes,
        }
    }
}

pub(super) fn view_encoding(bytes: &ByteDocument) -> BinaryEncoding {
    let header = bytes.range_to_vec(0, 8).unwrap_or_default();
    detect_rton_binary_encoding(&header)
}

impl RtonTab {
    pub(super) fn original_document(self) -> Option<ByteDocument> {
        self.retained_hex
            .with(|saved| saved.as_ref()?.buffer.current.clone())
    }

    pub(super) fn retain_hex_before_text(self) {
        let surface = self.surface.get_untracked();
        if let Surface::Bytes(_) = &surface
            && let Some(bytes) = self.hex.current.get_untracked()
        {
            self.retained_hex.replace(Some(RetainedHex {
                surface,
                buffer: self.hex.snapshot(),
                revision: self.revision.get_untracked(),
                encoding: view_encoding(&bytes),
                carried_dirty: self.dirty_at_switch.get_untracked(),
            }));
        }
    }

    pub(super) fn restore_hex(self, encoding: BinaryEncoding, was_dirty: bool) -> bool {
        let Some(saved) = self.retained_hex.replace(None).filter(|saved| {
            saved.revision == self.revision.get_untracked() && saved.encoding == encoding
        }) else {
            return false;
        };
        self.hex.restore(saved.buffer);
        if !was_dirty && let Some(bytes) = self.hex.current.get_untracked() {
            self.hex.mark_saved(bytes);
        }
        let carry_dirty = was_dirty && saved.carried_dirty;
        self.dirty_at_switch.set(carry_dirty);
        self.dirty.set(carry_dirty || self.hex.dirty());
        self.saved.set(None);
        self.surface.set(saved.surface);
        let (undo, redo) = self.hex.history_available();
        self.undo.set(undo);
        self.redo.set(redo);
        true
    }
}

pub(super) async fn hex_save_bytes(
    origin: Option<CipherOrigin>,
    bytes: ByteDocument,
) -> Result<SaveBytes, String> {
    match origin {
        Some(original) if original.clear == bytes => Ok(SaveBytes::Shared(original.ciphertext)),
        Some(_) => processing::wrap_hex(bytes).await.map(SaveBytes::Owned),
        None => Ok(SaveBytes::Owned(bytes.to_vec())),
    }
}

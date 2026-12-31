//! Read-only input shared by archive previews, exports and tool handoffs.
use super::ToolFile;
use std::sync::Arc;

#[derive(Clone)]
pub struct EntryFile {
    pub name: String,
    contents: Contents,
}

#[derive(Clone)]
enum Contents {
    Buffer(Arc<Vec<u8>>),
    View(Arc<dyn AsRef<[u8]> + Send + Sync>),
}

impl From<ToolFile> for EntryFile {
    fn from(file: ToolFile) -> Self {
        Self {
            name: file.name,
            contents: Contents::Buffer(file.bytes),
        }
    }
}

impl EntryFile {
    /// The view owns its backing storage, so closing the source tab is safe.
    pub fn view(name: String, source: impl AsRef<[u8]> + Send + Sync + 'static) -> Self {
        Self {
            name,
            contents: Contents::View(Arc::new(source)),
        }
    }

    pub fn leaf_name(&self) -> &str {
        super::leaf_name(&self.name)
    }

    pub fn bytes(&self) -> &[u8] {
        match &self.contents {
            Contents::Buffer(bytes) => bytes,
            Contents::View(source) => source.as_ref().as_ref(),
        }
    }

    /// Copy a subfile only when the destination needs an editable document.
    pub fn into_file(self) -> ToolFile {
        let bytes = match self.contents {
            Contents::Buffer(bytes) => bytes,
            Contents::View(source) => Arc::new(source.as_ref().as_ref().to_vec()),
        };
        ToolFile {
            name: self.name,
            bytes,
        }
    }
}

impl AsRef<[u8]> for EntryFile {
    fn as_ref(&self) -> &[u8] {
        self.bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_and_handoffs_share_standalone_bytes() {
        let file = ToolFile::new("sound.wem", vec![7, 8]);
        let view = EntryFile::from(file.clone());
        assert_eq!(file.bytes.as_ptr(), view.bytes().as_ptr());
        assert!(Arc::ptr_eq(&file.bytes, &view.into_file().bytes));
    }

    #[test]
    fn views_retain_storage_until_the_last_preview_closes() {
        let bytes = vec![10, 11, 12];
        let pointer = bytes.as_ptr();
        let view = EntryFile::view("index".into(), bytes);
        let retained = view.clone();
        drop(view);
        assert_eq!(retained.bytes().as_ptr(), pointer);
        let file = retained.clone().into_file();
        assert_eq!(file.name, "index");
        assert_eq!(file.bytes.as_slice(), retained.bytes());
        assert_ne!(file.bytes.as_ptr(), pointer);
    }
}

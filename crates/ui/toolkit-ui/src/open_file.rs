//! In-memory handoff between tools. No temporary files or native path access.
use crate::{ToolFile, ToolKind};
use dioxus::prelude::*;

impl ToolFile {
    pub fn into_file_data(self) -> dioxus_html::FileData {
        dioxus_html::FileData::new(dioxus_html::SerializedFileData {
            path: self.name.into(),
            size: self.bytes.len() as u64,
            last_modified: 0,
            content_type: None,
            contents: Some(self.bytes.as_ref().clone().into()),
        })
    }
}

#[derive(Clone)]
pub struct ToolOpenRequest {
    pub id: u64,
    pub kind: ToolKind,
    pub files: Vec<ToolFile>,
}

#[derive(Clone, Copy)]
pub struct ToolOpenBus(pub Signal<Option<ToolOpenRequest>>);

#[derive(Clone, Copy)]
pub struct ToolOpenHandler(pub EventHandler<(ToolKind, Vec<ToolFile>)>);

/// Each destination consumes its own request once, waiting while it is busy.
/// Standalone tools work without a shell context.
pub fn use_tool_open(
    kind: ToolKind,
    busy: Signal<bool>,
    mut open: impl FnMut(Vec<ToolFile>) + 'static,
) {
    let bus = use_hook(try_consume_context::<ToolOpenBus>);
    use_effect(move || {
        let Some(ToolOpenBus(mut requests)) = bus else {
            return;
        };
        if busy() {
            return;
        }
        let request = requests
            .read()
            .as_ref()
            .filter(|request| request.kind == kind)
            .cloned();
        if let Some(request) = request {
            requests.set(None);
            open(request.files);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn in_memory_handoff_does_not_require_a_native_file() {
        let file = ToolFile::new(
            "archive-only/folder/nonexistent.rton",
            b"RTON-data".to_vec(),
        )
        .into_file_data();
        assert_eq!(file.name(), "nonexistent.rton");
        assert_eq!(file.size(), 9);
        assert_eq!(
            pollster::block_on(file.read_bytes()).unwrap().as_ref(),
            b"RTON-data"
        );
        assert_eq!(pollster::block_on(file.read_string()).unwrap(), "RTON-data");
    }
}

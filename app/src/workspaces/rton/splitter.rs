//! The text inspector and Byte Info share one slot but keep separate widths.
use crate::ui::panels::{Frame, Panel, Splitter};
use nsh_core::prelude::*;

pub(super) const DOCK_MIN: f32 = 980.0;
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Pane {
    Inspector,
    Bytes,
}

#[derive(Clone, Copy)]
pub(super) struct Panels {
    pub files: Splitter,
    pub inspector: Splitter,
    pub bytes: Splitter,
    pub workspace: Memo<f32>,
}

impl Panels {
    pub fn new(area: Frame, left: Memo<bool>, right: Memo<Option<Pane>>) -> Self {
        let files = Panel::new("rton-editor/files-width", 280.0, 560.0);
        let inspector = Panel::new("rton-editor/inspector-width", 304.0, 620.0);
        let bytes = Panel::new("rton-editor/byte-info-width", 220.0, 620.0);
        let layout = area.layout(
            |_| 360.0,
            move |w| (w >= DOCK_MIN && left.get()).then(|| files.request(320.0)),
            move |w| match right.get()? {
                Pane::Inspector => {
                    (w >= DOCK_MIN).then(|| inspector.request((w * 0.255).clamp(320.0, 380.0)))
                }
                Pane::Bytes => Some(bytes.request(310.0)),
            },
        );
        let files = layout.left(files);
        Self {
            files,
            inspector: layout.right(inspector),
            bytes: layout.right(bytes),
            workspace: computed(move || area.width.get() - files.space()),
        }
    }
}

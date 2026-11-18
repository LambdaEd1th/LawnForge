use std::collections::VecDeque;

use nsh_core::{
    element::{SignalEquals, signal_with},
    prelude::*,
};
use toolkit_ui::{ToolFile, ToolKind};

#[derive(Clone)]
pub(crate) struct Request {
    pub kind: ToolKind,
    pub files: Vec<ToolFile>,
}

/// Retained at shell level, so the handoff survives unmounting the source page.
#[derive(Clone, Copy)]
pub(crate) struct OpenInTool(Signal<VecDeque<Request>>);

impl OpenInTool {
    pub const DESTINATIONS: &[ToolKind] = &[
        ToolKind::Particle,
        ToolKind::Reanim,
        ToolKind::Wem,
        ToolKind::Bnk,
        ToolKind::Newton,
        ToolKind::Pak,
        ToolKind::Dzip,
        ToolKind::Rton,
        #[cfg(any(target_os = "macos", target_arch = "wasm32"))]
        ToolKind::Pam,
        ToolKind::CompiledText,
    ];

    pub fn new() -> Self {
        Self(signal_with(VecDeque::new(), SignalEquals::Never))
    }

    pub fn destination(label: &str) -> Option<ToolKind> {
        Self::DESTINATIONS
            .iter()
            .copied()
            .find(|kind| kind.label() == label)
    }

    pub fn enqueue(self, kind: ToolKind, files: Vec<ToolFile>) {
        if !files.is_empty() && Self::DESTINATIONS.contains(&kind) {
            self.0
                .update(|requests| requests.push_back(Request { kind, files }));
        }
    }

    pub fn next(self) -> Option<ToolKind> {
        self.0
            .with(|requests| requests.front().map(|request| request.kind))
    }

    pub fn take(self) -> Option<Request> {
        let mut next = None;
        self.0.update(|requests| next = requests.pop_front());
        next
    }
}

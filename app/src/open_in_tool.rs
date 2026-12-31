pub(crate) use rsb_tool::archive::companions::{Companion, CompanionReader, CompanionSource};
use std::collections::VecDeque;

use lawnforge_handoff::{ToolFile, ToolKind};
use nsh_core::{
    element::{SignalEquals, signal_with},
    prelude::*,
};

#[derive(Clone)]
pub(crate) enum Request {
    Files {
        kind: ToolKind,
        files: Vec<ToolFile>,
    },
    Bank {
        file: ToolFile,
        source: CompanionSource,
    },
}

impl Request {
    pub(crate) fn kind(&self) -> ToolKind {
        match self {
            Self::Files { kind, .. } => *kind,
            Self::Bank { .. } => ToolKind::Bnk,
        }
    }
}

/// Retained at shell level, so the handoff survives unmounting the source page.
#[derive(Clone, Copy)]
pub(crate) struct OpenInTool(Signal<VecDeque<Request>>);

impl OpenInTool {
    pub fn new() -> Self {
        Self(signal_with(VecDeque::new(), SignalEquals::Never))
    }

    pub fn enqueue(self, kind: ToolKind, files: Vec<ToolFile>) {
        if kind.can_open_from_archive() && !files.is_empty() {
            self.0
                .update(|requests| requests.push_back(Request::Files { kind, files }));
        }
    }

    pub(crate) fn enqueue_bank(self, file: ToolFile, source: CompanionSource) {
        self.0
            .update(|requests| requests.push_back(Request::Bank { file, source }));
    }

    pub fn next(self) -> Option<ToolKind> {
        self.0.with(|requests| requests.front().map(Request::kind))
    }

    pub fn take(self) -> Option<Request> {
        let mut next = None;
        self.0.update(|requests| next = requests.pop_front());
        next
    }
}

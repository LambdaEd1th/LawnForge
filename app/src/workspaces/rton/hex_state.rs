use std::{ops::Range, sync::Arc};

use nsh_core::prelude::*;
use rton_editor_core::ByteDocument;

const HISTORY_LIMIT: usize = 64;

#[derive(Clone, Default, PartialEq)]
struct History {
    past: Vec<ByteDocument>,
    future: Vec<ByteDocument>,
}

pub(crate) struct HexSnapshot {
    pub(super) current: Option<ByteDocument>,
    saved: Option<ByteDocument>,
    history: History,
}

/// Per-tab binary state. Keeping it apart from the tab's surface type means
/// byte edits don't replace the mounted list or its keyboard focus.
#[derive(Clone, Copy)]
pub(crate) struct HexBuffer {
    pub(crate) current: Signal<Option<ByteDocument>>,
    pub(crate) jump_to: Signal<Option<usize>>,
    saved: Signal<Option<ByteDocument>>,
    history: Signal<History>,
}

impl HexBuffer {
    pub(crate) fn new(bytes: Option<&Arc<[u8]>>) -> Self {
        let document = bytes.cloned().map(ByteDocument::from_arc);
        Self {
            current: signal(document.clone()),
            jump_to: signal(None),
            saved: signal(document),
            history: signal(History::default()),
        }
    }

    pub(crate) fn reset(self, bytes: Option<&Arc<[u8]>>) {
        let document = bytes.cloned().map(ByteDocument::from_arc);
        self.saved.set(document.clone());
        self.current.set(document);
        self.jump_to.set(None);
        self.history.set(History::default());
    }

    pub(crate) fn snapshot(self) -> HexSnapshot {
        HexSnapshot {
            current: self.current.get_untracked(),
            saved: self.saved.get_untracked(),
            history: self.history.get_untracked(),
        }
    }

    pub(crate) fn restore(self, snapshot: HexSnapshot) {
        self.current.set(snapshot.current);
        self.saved.set(snapshot.saved);
        self.history.set(snapshot.history);
        self.jump_to.set(None);
    }

    pub(crate) fn dirty(self) -> bool {
        self.current
            .with_untracked(|now| self.saved.with_untracked(|saved| now != saved))
    }

    pub(crate) fn mark_saved(self, snapshot: ByteDocument) {
        self.saved.set(Some(snapshot));
    }

    pub(crate) fn splice(self, range: Range<usize>, bytes: Arc<[u8]>) -> bool {
        self.splice_batch(std::iter::once(range), bytes)
    }

    /// Ranges are in ascending order in the original document. Applying them
    /// in one walk keeps replacement memory and work proportional to the edit.
    pub(crate) fn splice_batch(
        self,
        ranges: impl IntoIterator<Item = Range<usize>>,
        bytes: Arc<[u8]>,
    ) -> bool {
        let Some(current) = self.current.get_untracked() else {
            return false;
        };
        let Some(after) = current.replace_ranges(ranges, bytes) else {
            return false;
        };
        self.history.update(|history| {
            push(&mut history.past, current);
            history.future.clear();
        });
        self.current.set(Some(after));
        true
    }

    pub(crate) fn history(self, redo: bool) -> bool {
        let Some(current) = self.current.get_untracked() else {
            return false;
        };
        let mut next = None;
        self.history.update(|history| {
            let (source, destination) = if redo {
                (&mut history.future, &mut history.past)
            } else {
                (&mut history.past, &mut history.future)
            };
            if let Some(document) = source.pop() {
                push(destination, current);
                next = Some(document);
            }
        });
        if let Some(document) = next {
            self.current.set(Some(document));
            true
        } else {
            false
        }
    }

    pub(crate) fn history_available(self) -> (bool, bool) {
        self.history
            .with_untracked(|history| (!history.past.is_empty(), !history.future.is_empty()))
    }
}

fn push(history: &mut Vec<ByteDocument>, document: ByteDocument) {
    if history.len() >= HISTORY_LIMIT {
        history.remove(0);
    }
    history.push(document);
}

//! A view of live workspace tabs. No document data or file paths are cached.
//! Tab IDs are local to each tool. Selection goes through the workspace so
//! undo history, the PAM stage and audio playback stay with their owner.
use nsh_core::prelude::{Owner, Signal, after_answer};
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct Document {
    pub id: u64,
    pub name: String,
    pub changed: bool,
    pub select: Rc<dyn Fn()>,
}

impl Document {
    pub(crate) fn new(id: u64, name: String, changed: bool, select: impl Fn() + 'static) -> Self {
        Self {
            id,
            name,
            changed,
            select: Rc::new(select),
        }
    }
}

/// The shell only subscribes to tab counts while an editor has focus.
/// The more expensive names and modification flags are read on demand.
pub(crate) trait Session {
    /// Read only for the destination of a pending file handoff.
    fn handoff_blocked(&self) -> bool;
    fn count(&self) -> usize;
    fn documents(&self) -> Vec<Document>;
}

/// Prefer the next tab in the current visual order, or the previous one
/// when the last tab closes. Removing a background tab keeps the active ID.
fn remove<T, K: PartialEq>(
    tabs: &mut Vec<T>,
    active: Option<K>,
    closing: K,
    key: impl Fn(&T) -> K,
) -> Option<K> {
    let Some(index) = tabs.iter().position(|tab| key(tab) == closing) else {
        return active;
    };
    tabs.remove(index);
    if active.as_ref() == Some(&closing) {
        tabs.get(index).or_else(|| tabs.last()).map(key)
    } else {
        active
    }
}

/// Called inside the workspace's batch. Disposal, playback, confirmation
/// and restoring a viewer are still owned by the individual workspace.
pub(crate) fn close_by<T: Clone + 'static, K: Copy + PartialEq + 'static>(
    tabs: Signal<Vec<T>>,
    active: Signal<Option<K>>,
    closing: K,
    key: impl Fn(&T) -> K,
) -> bool {
    let current = active.get_untracked();
    let mut next = current;
    tabs.update(|tabs| next = remove(tabs, current, closing, key));
    if current == next {
        return false;
    }
    active.set(next);
    true
}

pub(crate) fn close<T: Copy + PartialEq + 'static>(
    tabs: Signal<Vec<T>>,
    active: Signal<Option<T>>,
    closing: T,
) -> bool {
    close_by(tabs, active, closing, |tab| *tab)
}

/// Unmount the views before freeing their signals. NSH cancels after_answer
/// when its owner disappears. Schedule it under the document root itself so
/// closing a tab (or dismissing its confirmation) cannot cancel disposal.
pub(crate) fn dispose_tab(owner: Owner) {
    owner.run(move || after_answer(move || owner.dispose()));
}

/// Preserve the order of the tab strip after the active document.
pub(crate) fn ordered<T>(
    tabs: &[T],
    active: Option<u64>,
    describe: impl Fn(&T) -> Document,
) -> Vec<Document> {
    let mut items: Vec<_> = tabs.iter().map(describe).collect();
    if let Some(id) = active
        && let Some(index) = items.iter().position(|doc| doc.id == id)
    {
        items[..=index].rotate_right(1);
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_uses_visual_order_and_ignores_stale_requests() {
        let mut tabs = vec![7, 2, 9, 1];
        let mut close = |active, id| remove(&mut tabs, active, id, |tab| *tab);
        assert_eq!(close(Some(2), 7), Some(2));
        assert_eq!(close(Some(2), 7), Some(2));
        assert_eq!(close(Some(2), 2), Some(9));
        assert_eq!(close(Some(1), 1), Some(9));
        assert_eq!(close(Some(9), 9), None);
        assert!(tabs.is_empty());
    }

    #[test]
    fn active_document_leads_without_changing_its_neighbors() {
        let ids = |active| {
            ordered(&[9, 2, 7, 1], active, |&id| {
                Document::new(id, String::new(), false, || {})
            })
            .into_iter()
            .map(|d| d.id)
            .collect::<Vec<_>>()
        };
        assert_eq!(ids(Some(7)), [7, 9, 2, 1]);
        assert_eq!(ids(None), [9, 2, 7, 1]);
        assert_eq!(ids(Some(87)), [9, 2, 7, 1]);
    }
}

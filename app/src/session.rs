//! A view of live workspace tabs. No document data or file paths are cached.
//! Tab IDs are local to each tool. Selection goes through the workspace so
//! undo history, the PAM stage and audio playback stay with their owner.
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
    fn count(&self) -> usize;
    fn documents(&self) -> Vec<Document>;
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

//! Selection for an ordered archive view. Keys survive resorting and recycled rows.
use std::collections::BTreeSet;

pub trait SelectableRow {
    type Key: Ord + Clone;
    fn target(&self) -> &Self::Key;
}

impl<R: SelectableRow> SelectableRow for std::sync::Arc<R> {
    type Key = R::Key;
    fn target(&self) -> &Self::Key {
        self.as_ref().target()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection<K> {
    pub targets: BTreeSet<K>,
    pub focused: Option<K>,
    anchor: Option<K>,
}

impl<K> Default for Selection<K> {
    fn default() -> Self {
        Self {
            targets: BTreeSet::new(),
            focused: None,
            anchor: None,
        }
    }
}

impl<K: Ord + Clone> Selection<K> {
    pub fn one(target: K) -> Self {
        Self {
            targets: BTreeSet::from([target.clone()]),
            focused: Some(target.clone()),
            anchor: Some(target),
        }
    }

    pub fn only(&self) -> Option<&K> {
        self.targets.first().filter(|_| self.targets.len() == 1)
    }

    /// Remap the selection and range anchor when saving or restoring a view.
    pub fn map_keys<L: Ord + Clone>(&self, mut map: impl FnMut(&K) -> Option<L>) -> Selection<L> {
        let targets: BTreeSet<_> = self.targets.iter().filter_map(&mut map).collect();
        let focused = self
            .focused
            .as_ref()
            .and_then(&mut map)
            .filter(|key| targets.contains(key))
            .or_else(|| targets.first().cloned());
        Selection {
            anchor: self
                .anchor
                .as_ref()
                .and_then(map)
                .or_else(|| focused.clone()),
            focused,
            targets,
        }
    }

    pub fn select(
        &mut self,
        items: &[impl SelectableRow<Key = K>],
        index: usize,
        toggle: bool,
        range: bool,
    ) {
        let Some(item) = items.get(index) else { return };
        let key = item.target();
        self.focused = Some(key.clone());
        if range {
            let start = self
                .anchor
                .as_ref()
                .and_then(|anchor| items.iter().position(|item| item.target() == anchor))
                .unwrap_or(index);
            if !toggle {
                self.targets.clear();
            }
            self.targets.extend(
                items[start.min(index)..=start.max(index)]
                    .iter()
                    .map(|item| item.target().clone()),
            );
        } else {
            if toggle {
                if self.targets.remove(key) {
                    self.focused = self.targets.first().cloned();
                } else {
                    self.targets.insert(key.clone());
                }
            } else {
                self.targets = BTreeSet::from([key.clone()]);
            }
            self.anchor = Some(key.clone());
        }
    }

    pub fn all(items: &[impl SelectableRow<Key = K>]) -> Self {
        let first = items.first().map(|item| item.target().clone());
        Self {
            targets: items.iter().map(|item| item.target().clone()).collect(),
            focused: first.clone(),
            anchor: first,
        }
    }
}

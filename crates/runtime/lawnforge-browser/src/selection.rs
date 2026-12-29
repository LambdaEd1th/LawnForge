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
    last_press: Option<(K, u32)>,
}

impl<K> Default for Selection<K> {
    fn default() -> Self {
        Self {
            targets: BTreeSet::new(),
            focused: None,
            anchor: None,
            last_press: None,
        }
    }
}

impl<K: Ord + Clone> Selection<K> {
    pub fn one(target: K) -> Self {
        Self {
            targets: BTreeSet::from([target.clone()]),
            focused: Some(target.clone()),
            anchor: Some(target),
            last_press: None,
        }
    }

    pub fn only(&self) -> Option<&K> {
        self.targets.first().filter(|_| self.targets.len() == 1)
    }

    /// Remap the selection and range anchor when saving or restoring a view.
    /// Never pair pointer clicks across a navigation or an edit.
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
            last_press: None,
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
        self.clear_press();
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

    /// A backend's spatial click count can outlive the row at that position.
    /// Modifier clicks and checkbox presses never count towards a double-click.
    pub fn press(
        &mut self,
        items: &[impl SelectableRow<Key = K>],
        index: usize,
        clicks: u32,
        toggle: bool,
        range: bool,
    ) -> bool {
        let Some(item) = items.get(index) else {
            return false;
        };
        let plain = !toggle && !range;
        let activate = plain
            && clicks > 1
            && self
                .last_press
                .as_ref()
                .is_some_and(|(target, count)| target == item.target() && *count == clicks - 1);
        self.select(items, index, toggle, range);
        if plain && !activate {
            self.last_press = Some((item.target().clone(), clicks));
        }
        activate
    }

    pub fn clear_press(&mut self) {
        self.last_press = None;
    }

    pub fn all(items: &[impl SelectableRow<Key = K>]) -> Self {
        let first = items.first().map(|item| item.target().clone());
        Self {
            targets: items.iter().map(|item| item.target().clone()).collect(),
            focused: first.clone(),
            anchor: first,
            last_press: None,
        }
    }
}

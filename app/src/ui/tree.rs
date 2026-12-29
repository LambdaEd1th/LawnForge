//! NSH Tree virtualizes row views, but eagerly flattens its supplied items.
//! Bound that model; larger or exceptionally deep archives can still
//! use their existing, virtualized directory navigation.

use std::collections::HashSet;

use nsh_base::TreeItem;

pub(crate) const NODE_LIMIT: usize = 8_192;
pub(crate) const FOCUS_CLASS: &str = "focus-visible:outline-2 focus-visible:-outline-offset-2";
const DEPTH_LIMIT: usize = 64;
const LABEL_BUDGET: usize = 4 * 1024 * 1024;

pub(crate) fn bounded_items<'a, Name: AsRef<str>, Children>(
    root: &'a str,
    node_count: usize,
    describe: impl Fn(&'a str) -> Option<(Name, Children)>,
) -> Option<Vec<TreeItem>>
where
    Children: IntoIterator<Item = &'a str>,
{
    if node_count > NODE_LIMIT {
        return None;
    }

    fn visit<'a, Name: AsRef<str>, Children: IntoIterator<Item = &'a str>>(
        id: &'a str,
        depth: usize,
        seen: &mut HashSet<&'a str>,
        bytes_left: &mut usize,
        describe: &impl Fn(&'a str) -> Option<(Name, Children)>,
    ) -> Option<TreeItem> {
        if depth > DEPTH_LIMIT || seen.len() == NODE_LIMIT || !seen.insert(id) {
            return None;
        }
        let (label, descendants) = describe(id)?;
        let label = label.as_ref();
        *bytes_left = bytes_left.checked_sub(id.len().saturating_add(label.len()))?;
        let mut item = TreeItem::new(id.to_owned(), label.to_owned());
        for child in descendants {
            item.children
                .push(visit(child, depth + 1, seen, bytes_left, describe)?);
        }
        Some(item)
    }

    let mut seen = HashSet::with_capacity(node_count);
    let mut bytes_left = LABEL_BUDGET;
    let item = visit(root, 0, &mut seen, &mut bytes_left, &describe)?;
    // Never substitute a partially disconnected hierarchy for the old list.
    (seen.len() == node_count).then_some(vec![item])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_ordered_hierarchy_and_rejects_unsafe_models() {
        let describe = |id| match id {
            "" => Some(("Root", vec!["a", "b"])),
            "a" => Some(("A", vec!["child"])),
            "b" => Some(("B", vec![])),
            "child" => Some(("Child", vec![])),
            _ => None,
        };
        let items = bounded_items("", 4, describe).unwrap();
        assert_eq!(items[0].label.as_ref(), "Root");
        assert_eq!(items[0].children[0].children[0].id.as_ref(), "child");
        assert_eq!(items[0].children[1].id.as_ref(), "b");
        assert!(bounded_items("", 5, describe).is_none());
        assert!(bounded_items("", NODE_LIMIT + 1, describe).is_none());
        assert!(bounded_items("", 1, |_| Some(("Root", [""]))).is_none());

        let ids: Vec<_> = (0..=DEPTH_LIMIT + 1).map(|i| i.to_string()).collect();
        assert!(
            bounded_items(&ids[0], ids.len(), |id| {
                let i: usize = id.parse().ok()?;
                Some((id, ids.get(i + 1).map(String::as_str)))
            })
            .is_none()
        );
    }
}

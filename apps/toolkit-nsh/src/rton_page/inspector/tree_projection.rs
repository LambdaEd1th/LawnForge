use std::collections::HashMap;

use nsh_base::TreeItem;
use nsh_core::prelude::SharedString;
use rton_editor_core::ValueRow;

/// Adapts the Worker-bounded preorder rows to NSH's nested Tree data. Canonical
/// RTON paths, not the displayed names, distinguish duplicate object keys.
#[derive(Default, PartialEq)]
pub(super) struct Projection {
    pub items: Vec<TreeItem>,
    pub expanded: Vec<SharedString>,
    pub rows: HashMap<SharedString, ValueRow>,
}

impl Projection {
    pub fn from_rows(rows: &[ValueRow]) -> Self {
        let mut projection = Self::default();
        let mut ancestors = Vec::new();
        for row in rows {
            while ancestors.len() > row.depth {
                projection.finish(&mut ancestors);
            }
            let label = if row.path == "$" {
                SharedString::from("$")
            } else {
                SharedString::from(row.label.clone())
            };
            let id = SharedString::from(row.path.clone());
            projection.rows.insert(id.clone(), row.clone());
            ancestors.push((TreeItem::new(id, label), row.child_count > 0));
        }
        while !ancestors.is_empty() {
            projection.finish(&mut ancestors);
        }
        projection
    }

    fn finish(&mut self, ancestors: &mut Vec<(TreeItem, bool)>) {
        let Some((mut item, container)) = ancestors.pop() else {
            return;
        };
        if !item.children.is_empty() {
            // Open only branches with actual children in this exact Worker
            // revision, never ones with a request still pending or truncated.
            self.expanded.push(item.id.clone());
        } else if container {
            // Tree 0.6 identifies folders by the presence of children. These
            // synthetic IDs cannot collide with a canonical `$…` value path,
            // and never render because they can only belong to a closed item.
            item.children
                .push(TreeItem::new(format!("unprojected:{}", item.id), "").disabled(true));
        }
        if let Some((parent, _)) = ancestors.last_mut() {
            parent.children.push(item);
        } else {
            self.items.push(item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(path: &str, label: &str, depth: usize, child_count: usize) -> ValueRow {
        ValueRow {
            path: path.to_owned(),
            label: label.to_owned(),
            depth,
            child_count,
            kind: "object".into(),
            preview: String::new(),
        }
    }

    #[test]
    fn projected_children_preserve_order_and_duplicate_value_paths() {
        let tree = Projection::from_rows(&[
            row("$", "root", 0, 2),
            row("$.dup#0", "dup", 1, 1),
            row("$.dup#0.leaf#0", "leaf", 2, 0),
            row("$.dup#1", "dup", 1, 1),
        ]);
        let root = &tree.items[0];
        assert_eq!(root.label.as_str(), "$");
        let [first, second] = root.children.as_slice() else {
            panic!("both siblings must remain visible");
        };
        assert_eq!(first.label, second.label);
        assert_ne!(first.id, second.id);
        assert_eq!(first.children[0].id.as_str(), "$.dup#0.leaf#0");
        assert_eq!(tree.rows.len(), 4);
        assert!(tree.expanded.contains(&root.id));
        assert!(tree.expanded.contains(&first.id));
        assert!(!tree.expanded.contains(&second.id));
        let hidden = &second.children[0];
        assert!(hidden.disabled);
        assert!(!tree.rows.contains_key(&hidden.id));
    }

    #[test]
    fn truncated_projection_keeps_an_unseen_branch_closed() {
        let tree = Projection::from_rows(&[row("$", "root", 0, 256)]);
        assert!(tree.expanded.is_empty());
        assert_eq!(tree.rows.len(), 1);
        assert!(tree.items[0].children[0].disabled);
    }
}

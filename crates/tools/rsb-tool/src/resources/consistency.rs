//! Compare the two physical representations before a complementary merge
//! can hide a missing row or a slot reassignment. External imports are excluded.
use super::{is_manifest_path, normalize_path};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

type Slots = HashSet<(Arc<str>, Box<str>, Option<u32>)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ManifestPairs(BTreeMap<String, (bool, Slots)>);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestDifference {
    pub stem: String,
    pub rton_only: usize,
    pub newton_only: usize,
    pub changed_slots: usize,
    pub example: String,
}

pub(crate) fn pair_key(name: &str) -> Option<(String, bool)> {
    if !is_manifest_path(name) {
        return None;
    }
    let path = normalize_path(name);
    let (stem, extension) = path.rsplit_once('.')?;
    match extension {
        "RTON" | "NEWTON" => Some((stem.into(), extension == "NEWTON")),
        _ => None,
    }
}

impl ManifestPairs {
    pub(super) fn new(name: &str) -> Self {
        let mut data = Self::default();
        if let Some((stem, newton)) = pair_key(name) {
            data.0.insert(stem, (newton, Slots::new()));
        }
        data
    }

    pub(super) fn insert(&mut self, group: &Arc<str>, id: &str, slot: Option<u32>) {
        if let Some((_, rows)) = self.0.values_mut().next() {
            rows.insert((group.clone(), id.into(), slot));
        }
    }

    pub(crate) fn merge(&mut self, next: Self) -> Vec<ManifestDifference> {
        let mut differences = Vec::new();
        for (stem, (newton, rows)) in next.0 {
            if let Some((prior, other)) = self.0.remove(&stem)
                && prior != newton
            {
                let (rton, newton) = if newton { (other, rows) } else { (rows, other) };
                if let Some(delta) = compare(stem, &rton, &newton) {
                    differences.push(delta);
                }
            } else {
                self.0.insert(stem, (newton, rows));
            }
        }
        differences
    }
}

fn compare(stem: String, rton: &Slots, newton: &Slots) -> Option<ManifestDifference> {
    let mut only = [0, 0];
    let mut changed = BTreeSet::new();
    let mut example = None;
    for (side, (left, right)) in [(rton, newton), (newton, rton)].into_iter().enumerate() {
        let missing = left
            .difference(right)
            .map(|(group, id, _)| (group.as_ref(), id.as_ref()))
            .collect::<BTreeSet<_>>();
        if missing.is_empty() {
            continue;
        }
        let present = right
            .iter()
            .map(|(group, id, _)| (group.as_ref(), id.as_ref()))
            .collect::<HashSet<_>>();
        for key in missing {
            example.get_or_insert(key);
            if present.contains(&key) {
                changed.insert(key);
            } else {
                only[side] += 1;
            }
        }
    }
    let (group, id) = example?;
    Some(ManifestDifference {
        stem,
        rton_only: only[0],
        newton_only: only[1],
        changed_slots: changed.len(),
        example: format!("{group}/{id}"),
    })
}

impl ManifestDifference {
    pub(super) fn description(&self) -> String {
        format!(
            "{} 清单不一致，RTON 独有 {} 项，NEWTON 独有 {} 项，槽位不同 {} 项（如 {}）。已保留两份清单。",
            self.stem, self.rton_only, self.newton_only, self.changed_slots, self.example
        )
    }
}

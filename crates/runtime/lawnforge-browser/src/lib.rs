//! Shared browser behavior. Each format supplies its own row keys, columns
//! and comparison rules, independent of the application and platform UI.
mod selection;
pub use selection::{SelectableRow, Selection};
use std::cmp::Ordering;

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else if value >= 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrowserSortKey {
    #[default]
    Name,
    Type,
    Size,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BrowserSortDirection {
    #[default]
    Ascending,
    Descending,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BrowserSort {
    pub key: BrowserSortKey,
    pub direction: BrowserSortDirection,
}

impl BrowserSort {
    pub fn toggled(self, key: BrowserSortKey) -> Self {
        if self.key == key {
            Self {
                key,
                direction: match self.direction {
                    BrowserSortDirection::Ascending => BrowserSortDirection::Descending,
                    BrowserSortDirection::Descending => BrowserSortDirection::Ascending,
                },
            }
        } else {
            Self {
                key,
                direction: BrowserSortDirection::Ascending,
            }
        }
    }

    pub fn aria_value(self, key: BrowserSortKey) -> &'static str {
        if self.key != key {
            return "none";
        }
        match self.direction {
            BrowserSortDirection::Ascending => "ascending",
            BrowserSortDirection::Descending => "descending",
        }
    }

    pub fn indicator(self, key: BrowserSortKey) -> &'static str {
        if self.key != key {
            return "↕";
        }
        match self.direction {
            BrowserSortDirection::Ascending => "↑",
            BrowserSortDirection::Descending => "↓",
        }
    }

    pub fn apply(self, ordering: Ordering) -> Ordering {
        match self.direction {
            BrowserSortDirection::Ascending => ordering,
            BrowserSortDirection::Descending => ordering.reverse(),
        }
    }
}

/// Case-insensitive ASCII order, then original spelling. No per-comparison
/// String allocations. Formats that use Unicode case folding keep their own comparator.
pub fn compare_text(left: &str, right: &str) -> Ordering {
    left.bytes()
        .map(|byte| byte.to_ascii_lowercase())
        .cmp(right.bytes().map(|byte| byte.to_ascii_lowercase()))
        .then_with(|| left.cmp(right))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_is_local_to_the_active_column() {
        let size = BrowserSort::default().toggled(BrowserSortKey::Size);
        assert_eq!(size.aria_value(BrowserSortKey::Name), "none");
        let descending = size.toggled(BrowserSortKey::Size);
        assert_eq!(descending.indicator(BrowserSortKey::Size), "↓");
        assert_eq!(descending.apply(Ordering::Less), Ordering::Greater);
        assert_eq!(
            descending.toggled(BrowserSortKey::Name),
            BrowserSort::default()
        );
    }

    #[test]
    fn ascii_order_preserves_spelling_and_unicode() {
        for a in ["A", "a", "Z", "ß", "É", "é", "中", "a1"] {
            for b in ["a", "B", "Z", "é", "a1"] {
                let expected = a
                    .to_ascii_lowercase()
                    .cmp(&b.to_ascii_lowercase())
                    .then(a.cmp(b));
                assert_eq!(compare_text(a, b), expected);
            }
        }
    }
}

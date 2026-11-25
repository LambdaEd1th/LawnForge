use regex::{Regex, RegexBuilder};

/// A resource list query affects browsing, not which layers are rendered.
/// A malformed query is reported but leaves the full list available.
#[derive(Clone, Debug)]
pub enum ResourceFilter {
    All,
    Pattern(Regex),
    Invalid,
}

impl ResourceFilter {
    pub fn invalid(&self) -> bool {
        matches!(self, Self::Invalid)
    }

    pub fn matches(&self, name: &str) -> bool {
        match self {
            Self::Pattern(pattern) => pattern.is_match(name),
            Self::All | Self::Invalid => true,
        }
    }
}

pub fn filter_regex(query: &str) -> ResourceFilter {
    let query = query.trim();
    if query.is_empty() {
        return ResourceFilter::All;
    }
    RegexBuilder::new(query)
        .case_insensitive(true)
        .build()
        .map_or(ResourceFilter::Invalid, ResourceFilter::Pattern)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_filter_is_case_insensitive_and_invalid_is_non_destructive() {
        let valid = filter_regex("  ^leaf\\|Image_   ");
        assert!(!valid.invalid());
        assert!(valid.matches("LEAF|image_green"));
        assert!(!valid.matches("stem|image_blue"));
        let invalid = filter_regex("[");
        assert!(invalid.invalid());
        assert!(invalid.matches("stem|image_blue"));
        assert!(filter_regex("  ").matches("MainSprite"));
    }
}

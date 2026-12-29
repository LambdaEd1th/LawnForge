use lawnforge_handoff::ToolKind;

use crate::tool_registry::{Family, TOOLS, ToolDescriptor};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AppRoute {
    #[default]
    Home,
    Libraries,
    About,
    Tool(ToolKind),
}

impl AppRoute {
    pub(crate) fn kind(self) -> Option<ToolKind> {
        match self {
            Self::Tool(kind) => Some(kind),
            Self::Home | Self::Libraries | Self::About => None,
        }
    }

    pub(crate) fn tool(self) -> Option<ToolDescriptor> {
        self.kind().map(ToolDescriptor::for_kind)
    }

    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Libraries => "libraries",
            Self::About => "about",
            Self::Tool(kind) => ToolDescriptor::for_kind(kind).slug,
        }
    }

    pub(crate) fn group(self) -> Option<NavGroup> {
        match self {
            Self::Home => None,
            Self::Libraries | Self::About => Some(NavGroup::Developer),
            Self::Tool(kind) => Some(NavGroup::Tools(ToolDescriptor::for_kind(kind).family)),
        }
    }
}

/// The sidebar, its keyboard order and the app bar share one directory.
/// Home is a destination of its own, outside the groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavGroup {
    Tools(Family),
    Developer,
}

impl NavGroup {
    pub(crate) fn all() -> impl Iterator<Item = Self> {
        Family::ALL
            .into_iter()
            .map(Self::Tools)
            .chain([Self::Developer])
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Tools(family) => family.key(),
            Self::Developer => "nav-developer",
        }
    }

    pub(crate) fn routes(self) -> impl Iterator<Item = AppRoute> {
        TOOLS
            .iter()
            .filter(move |tool| self == Self::Tools(tool.family))
            .map(|tool| tool.route())
            .chain(
                [AppRoute::Libraries, AppRoute::About]
                    .into_iter()
                    .filter(move |_| self == Self::Developer),
            )
    }
}

impl ToolDescriptor {
    pub(crate) fn route(self) -> AppRoute {
        AppRoute::Tool(self.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_routes_resolve_the_registered_descriptor() {
        for kind in ToolKind::ALL {
            let route = AppRoute::Tool(kind);
            let tool = ToolDescriptor::for_kind(kind);
            assert_eq!(route.tool(), Some(tool));
            assert_eq!(tool.route(), route);
            assert_eq!(route.slug(), tool.slug);
            assert_eq!(route.group(), Some(NavGroup::Tools(tool.family)));
        }
        for route in [AppRoute::Home, AppRoute::Libraries, AppRoute::About] {
            assert_eq!(route.tool(), None);
        }
    }

    #[test]
    fn every_destination_has_one_path_in_the_directory() {
        assert_eq!(AppRoute::Home.group(), None);
        let mut slugs = vec![AppRoute::Home.slug()];
        for group in NavGroup::all() {
            assert!(group.routes().next().is_some());
            for route in group.routes() {
                assert_eq!(route.group(), Some(group));
                assert!(!slugs.contains(&route.slug()));
                slugs.push(route.slug());
            }
        }
        assert_eq!(slugs.len(), TOOLS.len() + 3);
        assert!(slugs.contains(&"libraries") && slugs.contains(&"about"));
        assert!(TOOLS.iter().all(|tool| slugs.contains(&tool.slug)));
    }
}

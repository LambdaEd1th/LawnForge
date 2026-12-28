use lawnforge_handoff::ToolKind;

use crate::tool_registry::{Family, TOOLS, ToolDescriptor};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AppRoute {
    #[default]
    Home,
    Libraries,
    About,
    Rsb,
    RsbPatch,
    Pak,
    Dzip,
    Smf,
    CompiledText,
    CryptData,
    Rton,
    Pam,
    Particle,
    Reanim,
    Wem,
    Bnk,
    Newton,
}

impl AppRoute {
    pub(crate) fn tool(self) -> Option<ToolDescriptor> {
        TOOLS.iter().find(|tool| tool.route == self).copied()
    }

    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Libraries => "libraries",
            Self::About => "about",
            _ => self.tool().expect("registered tool").slug,
        }
    }

    pub(crate) fn group(self) -> Option<NavGroup> {
        match self {
            Self::Home => None,
            Self::Libraries | Self::About => Some(NavGroup::Developer),
            _ => self.tool().map(|tool| NavGroup::Tools(tool.family)),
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
            .map(|tool| tool.route)
            .chain(
                [AppRoute::Libraries, AppRoute::About]
                    .into_iter()
                    .filter(move |_| self == Self::Developer),
            )
    }
}

impl From<ToolKind> for AppRoute {
    fn from(kind: ToolKind) -> Self {
        match kind {
            ToolKind::Rsb => Self::Rsb,
            ToolKind::RsbPatch => Self::RsbPatch,
            ToolKind::Smf => Self::Smf,
            ToolKind::CryptData => Self::CryptData,
            ToolKind::Wem => Self::Wem,
            ToolKind::Bnk => Self::Bnk,
            ToolKind::Newton => Self::Newton,
            ToolKind::Particle => Self::Particle,
            ToolKind::Reanim => Self::Reanim,
            ToolKind::Pak => Self::Pak,
            ToolKind::Dzip => Self::Dzip,
            ToolKind::Rton => Self::Rton,
            ToolKind::Pam => Self::Pam,
            ToolKind::CompiledText => Self::CompiledText,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

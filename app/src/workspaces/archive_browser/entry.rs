//! Shared file actions. Building the menu never decompresses an entry.
use lawnforge_handoff::{AudioFormat, EntryAction, ToolKind};
use nsh_base::ContextMenuElement;
use nsh_core::element::ParentElement;

use crate::{
    tool_registry::ToolDescriptor,
    ui::{Palette, file_menu, icons, studio},
};

pub(in crate::workspaces) fn command(action: EntryAction) -> Option<(String, &'static str)> {
    match action {
        EntryAction::Image | EntryAction::Unknown => {
            Some((nsh_core::t!("desk-preview"), studio::PREVIEW))
        }
        EntryAction::Text => Some((
            nsh_core::t!("archive.text-preview"),
            icons::tool(ToolKind::CompiledText),
        )),
        EntryAction::Hex => Some((nsh_core::t!("archive.hex-preview"), studio::GRID)),
        EntryAction::Audio(_) => Some((
            nsh_core::t!("archive.audio-preview"),
            icons::tool(ToolKind::Wem),
        )),
        EntryAction::Tool(kind) => Some((
            nsh_core::t!(
                "common.open-in",
                tool = ToolDescriptor::for_kind(kind).label
            ),
            icons::tool(kind),
        )),
        EntryAction::Archive => None,
    }
}

/// Overrides affect only how an entry is viewed. Both its name and its
/// extracted header still participate in nested-archive detection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::workspaces) enum Open {
    Auto,
    Text,
    Hex,
    Listen,
}

impl Open {
    pub(in crate::workspaces) fn apply(self, hint: EntryAction) -> EntryAction {
        match (self, hint) {
            (_, EntryAction::Archive) | (Self::Auto, _) => hint,
            (Self::Text, _) => EntryAction::Text,
            (Self::Hex, _) => EntryAction::Hex,
            (Self::Listen, _) => EntryAction::Audio(AudioFormat::Wem),
        }
    }
}

pub(in crate::workspaces) fn menu(
    mut menu: ContextMenuElement,
    p: Palette,
    hint: EntryAction,
    disabled: impl Fn() -> bool + Copy + 'static,
    open: impl Fn(Open) + Clone + 'static,
) -> ContextMenuElement {
    if hint == EntryAction::Archive {
        return menu;
    }
    let item = |mode: Open| {
        let open = open.clone();
        command(mode.apply(hint)).map(|(title, glyph)| {
            file_menu::item(p, title, glyph, move || open(mode)).disabled(disabled)
        })
    };
    if matches!(
        hint,
        EntryAction::Image | EntryAction::Audio(_) | EntryAction::Tool(_)
    ) {
        menu = menu.child(item(Open::Auto));
    }
    if hint == EntryAction::Tool(ToolKind::Wem) {
        menu = menu.child(item(Open::Listen));
    }
    menu.child(item(Open::Text)).child(item(Open::Hex))
}

/// Keep ordinary XML in the viewer. The particle editor handles only its
/// own schemas, which cannot be inferred from a generic .xml suffix.
pub(in crate::workspaces) fn resolve(hint: EntryAction, path: &str, bytes: &[u8]) -> EntryAction {
    let action = hint.resolve(bytes);
    if action == EntryAction::Unknown
        && path
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("xml"))
        && let Ok(text) = std::str::from_utf8(bytes)
        && particle_tool::model::is_particle_xml(path, text)
    {
        return EntryAction::Tool(ToolKind::Particle);
    }
    action
}

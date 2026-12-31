//! One exhaustive mapping for native file picks, archive handoffs, busy
//! checks and the live document switcher. No workspace is initialized here.
use lawnforge_handoff::{ToolFile, ToolKind};
use nsh_core::prelude::*;

use super::Shell;
use crate::navigation::AppRoute;
use crate::{i18n::RtonI18n, platform::files::SelectedFile, session::Session};

pub(super) struct Binding {
    pub session: fn(&Shell) -> &dyn Session,
    pub selected: fn(Shell, Vec<SelectedFile>),
    extracted: fn(Shell, Vec<ToolFile>),
}

pub(super) fn binding(kind: ToolKind) -> Binding {
    // Keep the busy check lazy. Reading it while enumerating sessions
    // would subscribe the tab strip to every IO operation.
    macro_rules! bind {
        ($field:ident, $open:ident) => {
            Binding {
                session: |shell| &shell.$field,
                selected: |shell, files| shell.$field.$open(files),
                extracted: |shell, files| shell.$field.open_extracted(files),
            }
        };
    }
    match kind {
        ToolKind::Rsb => bind!(rsb, open),
        ToolKind::RsbPatch => bind!(rsb_patch, open),
        ToolKind::Dzip => bind!(dzip, drop_files),
        ToolKind::Pak => bind!(pak, drop_files),
        ToolKind::Smf => bind!(smf, load),
        ToolKind::CryptData => bind!(crypt, open_selected),
        ToolKind::Wem => bind!(wem, drop_files),
        ToolKind::CompiledText => bind!(compiled, load),
        ToolKind::Pam => bind!(pam, open_selected),
        ToolKind::Bnk => bind!(bnk, drop_files),
        ToolKind::Newton => bind!(newton, drop_files),
        ToolKind::Particle => bind!(particle, drop_files),
        ToolKind::Reanim => bind!(reanim, drop_files),
        ToolKind::Rton => Binding {
            session: |s| &s.rton,
            selected: |s, files| {
                s.rton
                    .open_selected(files, RtonI18n::new(s.locale.get_untracked()))
            },
            extracted: |s, files| {
                s.rton
                    .open_extracted(files, RtonI18n::new(s.locale.get_untracked()))
            },
        },
    }
}

impl Shell {
    pub(super) fn destination_busy(self, kind: ToolKind) -> bool {
        (binding(kind).session)(&self).handoff_blocked()
    }

    pub(super) fn open_extracted(self, request: crate::open_in_tool::Request) {
        use crate::open_in_tool::Request;
        batch(|| {
            self.open(AppRoute::Tool(request.kind()));
            match request {
                Request::Files { kind, files } => (binding(kind).extracted)(self, files),
                Request::Bank { file, source } => self.bnk.open_linked(file, source),
            }
        });
    }
}

//! Global file actions and the in-memory document switcher.
use lawnforge_handoff::ToolKind;
use nsh_core::prelude::*;
use rton_editor_core::TextFormat;

use super::{Shell, dispatch::binding};
use crate::{
    file_io::FileIo,
    i18n::RtonI18n,
    navigation::AppRoute,
    platform::files::SelectedFile,
    session::{Document, Session},
    tool_registry::{TOOLS, ToolDescriptor},
};

mod intake;
mod panel;
pub(crate) use panel::document_button;
pub(super) use panel::overlay;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sheet {
    New,
    Documents,
    OpenWith,
}

#[derive(Clone, Copy)]
pub(crate) struct Desk {
    pub io: FileIo,
    pub sheet: Signal<Option<Sheet>>,
    selection: Stored<Vec<SelectedFile>>,
}

impl Desk {
    pub(super) fn new() -> Self {
        Self {
            io: FileIo::new(),
            sheet: signal(None),
            selection: stored(Vec::new()),
        }
    }
    fn dismiss(self) {
        self.sheet.set(None);
        self.selection.replace(Vec::new());
    }
}

#[derive(Clone, Copy)]
struct Template {
    slug: &'static str,
    kind: ToolKind,
    format: &'static str,
    create: fn(Shell),
}

impl Template {
    const fn new(
        slug: &'static str,
        kind: ToolKind,
        format: &'static str,
        create: fn(Shell),
    ) -> Self {
        Self {
            slug,
            kind,
            format,
            create,
        }
    }
}

const TEMPLATES: [Template; 11] = [
    Template::new("json", ToolKind::Rton, "JSON", |s| {
        s.start_text(TextFormat::Json)
    }),
    Template::new("yaml", ToolKind::Rton, "YAML", |s| {
        s.start_text(TextFormat::Yaml)
    }),
    Template::new("toml", ToolKind::Rton, "TOML", |s| {
        s.start_text(TextFormat::Toml)
    }),
    Template::new("text", ToolKind::CompiledText, "Compiled Text", |s| {
        s.compiled.blank()
    }),
    Template::new("newton", ToolKind::Newton, "NEWTON", |s| s.newton.blank()),
    Template::new("dzip", ToolKind::Dzip, "DZip", |s| s.dzip.blank()),
    Template::new("patch", ToolKind::RsbPatch, "RSB Patch", |s| {
        s.rsb_patch.start_create()
    }),
    Template::new("pam", ToolKind::Pam, "PAM", |s| s.pam.new_document()),
    Template::new("particle", ToolKind::Particle, "Particle", |s| {
        s.particle.blank(false)
    }),
    Template::new("trail", ToolKind::Particle, "Trail", |s| {
        s.particle.blank(true)
    }),
    Template::new("reanim", ToolKind::Reanim, "REANIM", |s| s.reanim.blank()),
];

impl Shell {
    pub(crate) fn show_sheet(self, page: Sheet) {
        if !self.ready() {
            return;
        }
        if window().width.0 <= 1200.0 {
            self.sidebar.set(false);
        }
        self.desk.sheet.set(Some(page));
    }

    pub(crate) fn browse(self) {
        if self.ready() {
            self.desk.io.status.set(None);
            self.desk.io.pick("", move |files| self.receive(files));
        }
    }

    pub(crate) fn receive(self, files: Vec<SelectedFile>) {
        if files.is_empty() || !self.ready() {
            return;
        }
        self.desk.io.status.set(None);
        let names = files.iter().map(intake::name).collect::<Vec<_>>();
        if let Some(kind) = intake::destination(names.iter().map(String::as_str))
            && !self.destination_busy(kind)
        {
            self.open_selection(kind, files);
        } else {
            self.desk.selection.replace(files);
            self.show_sheet(Sheet::OpenWith);
        }
    }

    fn open_selection(self, kind: ToolKind, files: Vec<SelectedFile>) {
        if self.destination_busy(kind) || files.is_empty() {
            return;
        }
        batch(|| {
            self.desk.dismiss();
            self.open(AppRoute::Tool(kind));
            (binding(kind).selected)(self, files);
        });
    }

    fn start_text(self, format: TextFormat) {
        self.rton
            .new_document(format, RtonI18n::new(self.locale.get_untracked()));
    }

    fn session(&self, route: AppRoute) -> Option<&dyn Session> {
        Some((binding(route.kind()?).session)(self))
    }

    pub(crate) fn tab_count(self, route: AppRoute) -> usize {
        self.session(route).map_or(0, Session::count)
    }

    pub(crate) fn document_count(self) -> usize {
        TOOLS.iter().map(|t| self.tab_count(t.route())).sum()
    }

    pub(crate) fn documents(self) -> impl Iterator<Item = (ToolDescriptor, Document)> {
        let mut tools = TOOLS;
        self.dashboard.recent.with(|recent| {
            tools.sort_by_key(|tool| recent.iter().position(|t| t == tool).unwrap_or(usize::MAX));
        });
        tools.into_iter().flat_map(move |tool| {
            let docs = self
                .session(tool.route())
                .map_or_else(Vec::new, Session::documents);
            docs.into_iter().map(move |doc| (tool, doc))
        })
    }
}

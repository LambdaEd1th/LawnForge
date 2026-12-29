use std::collections::BTreeSet;

use dzip::Compression;
use dzip_tool::processing;
use lawnforge_browser::BrowserSort;
use lawnforge_handoff::{ToolFile, ToolKind};
use nsh_core::{
    element::{SignalEquals, create_root, signal_with},
    prelude::*,
};
use pak_archive::{EncodeOptions, PakEntryKind};
use pak_tool::model::normalized_pak_name;

use crate::{
    app_logs::push_application_log,
    file_io::{FileIo, Tone},
    open_in_tool::OpenInTool,
    platform::files::{Input, SelectedFile},
};

use super::{
    io::{self, Files},
    model::{
        Data, Document, DzipOptions, Kind, Scope, Selection, Target, contains_path, leaf,
        normalized, parent,
    },
};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Tab {
    pub id: u64,
    owner: Owner,
    pub doc: Signal<Document>,
    pub directory: Signal<String>,
    pub collapsed: Signal<BTreeSet<String>>,
    pub query: Signal<String>,
    pub selection: Signal<Selection>,
    pub sort: Signal<BrowserSort>,
    pub limit: Signal<usize>,
    pub scope: Signal<Scope>,
    pub tiles: Signal<bool>,
    pub pane: Signal<crate::ui::sections::Pane>,
    pub settings: super::forms::Settings,
}

impl Tab {
    pub fn navigate(self, kind: Kind, directory: String) {
        batch(|| {
            // Reveal the path on navigation, without reopening a branch the
            // user explicitly collapsed while browsing its descendants.
            if !directory.is_empty() && self.collapsed.with_untracked(|set| !set.is_empty()) {
                self.collapsed.update(|closed| {
                    let mut path = directory.as_str();
                    while !path.is_empty() {
                        path = parent(path);
                        closed.remove(path);
                    }
                });
            }
            self.directory.set(directory);
            self.scope.set(Scope::Directory);
            self.pane.set(crate::ui::sections::Pane::Content);
            self.query.set(String::new());
            self.selection.set(Selection::default());
            self.limit.set(kind.page_size());
        });
    }

    pub fn set_scope(self, kind: Kind, scope: Scope) {
        batch(|| {
            self.scope.set(scope);
            self.selection.set(Selection::default());
            self.limit.set(kind.page_size());
            self.pane.set(crate::ui::sections::Pane::Content);
        });
    }

    pub fn up(self, kind: Kind) {
        self.navigate(
            kind,
            self.directory
                .with_untracked(|path| parent(path).to_owned()),
        );
    }
}

#[derive(Clone, PartialEq)]
pub(super) enum Dialog {
    Folder(Tab),
    Rename(Tab, Target, String),
    Delete(Tab, Selection, String),
    Properties(Tab),
    Close(Tab),
}

#[derive(Clone, Copy)]
pub(crate) struct Workspace {
    pub(super) kind: Kind,
    pub(super) io: FileIo,
    pub(super) processing: Signal<bool>,
    pub(super) tabs: Signal<Vec<Tab>>,
    pub(super) active: Signal<Option<Tab>>,
    pub(super) dialog: Signal<Option<Dialog>>,
    pub(super) dialog_error: Signal<Option<String>>,
    pub(super) tree: Signal<bool>,
    pub(super) inspector: Signal<bool>,
    owner: Owner,
    next_id: Signal<u64>,
    handoff: OpenInTool,
}

impl crate::session::Session for Workspace {
    fn handoff_blocked(&self) -> bool {
        self.io.busy.get() || self.dialog.with(Option::is_some)
    }

    fn count(&self) -> usize {
        self.tabs.with(Vec::len)
    }
    fn documents(&self) -> Vec<crate::session::Document> {
        let workspace = *self;
        self.tabs.with(|tabs| {
            crate::session::ordered(tabs, self.active.get().map(|tab| tab.id), move |tab| {
                let tab = *tab;
                crate::session::Document::new(
                    tab.id,
                    tab.doc.with(|doc| doc.name.clone()),
                    tab.doc.with(|doc| doc.dirty),
                    move || workspace.activate(tab),
                )
            })
        })
    }
}

impl Workspace {
    pub(crate) fn new(kind: Kind, handoff: OpenInTool) -> Self {
        let tabs = signal(Vec::<Tab>::new());
        cleanup(move || {
            for tab in tabs.get_untracked() {
                tab.owner.dispose();
            }
        });
        Self {
            kind,
            handoff,
            io: FileIo::new(),
            processing: signal(false),
            tabs,
            active: signal(None),
            dialog: signal(None),
            dialog_error: signal(None),
            tree: signal(true),
            inspector: signal(true),
            owner: Owner::current(),
            next_id: signal(1),
        }
    }

    fn append(self, document: Document) {
        let id = self.next_id.get_untracked();
        self.next_id.set(id.wrapping_add(1).max(1));
        let (_, tab) = self.owner.run(|| {
            create_root(|| Tab {
                id,
                owner: Owner::current(),
                doc: signal_with(document, SignalEquals::Never),
                directory: signal(String::new()),
                collapsed: signal(BTreeSet::new()),
                query: signal(String::new()),
                selection: signal(Selection::default()),
                sort: signal(BrowserSort::default()),
                limit: signal(self.kind.page_size()),
                scope: signal(Scope::Directory),
                tiles: signal(false),
                pane: signal(crate::ui::sections::Pane::Content),
                settings: super::forms::Settings::new(self.kind),
            })
        });
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.active.set(Some(tab));
        });
    }

    pub(crate) fn choose(self) {
        self.io
            .pick(self.kind.accept(), move |files| self.drop_files(files));
    }

    pub(crate) fn drop_files(self, files: Vec<SelectedFile>) {
        self.open(files.into_iter().map(Input::Selected).collect());
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        self.open(files.into_iter().map(Input::Extracted).collect());
    }

    fn open(self, files: Vec<Input>) {
        if files.is_empty()
            || self.dialog.get_untracked().is_some()
            || !self.begin(
                "Open",
                nsh_core::t!("archive.opening", name = self.kind.label()),
            )
        {
            return;
        }
        self.io.task(async move {
            let mut opened = 0;
            let mut opened_notice = None;
            let mut errors = Vec::new();
            match self.kind {
                Kind::Pak => {
                    for file in files {
                        match io::open_pak(file).await {
                            Ok(doc) => {
                                if let Data::Pak(archive) = &doc.data {
                                    opened_notice = Some(nsh_core::t!(
                                        "archive-opened-pak",
                                        name = doc.name,
                                        count = archive.len()
                                    ));
                                }
                                self.append(doc);
                                opened += 1;
                            }
                            Err(err) => errors.push(err),
                        }
                    }
                }
                Kind::Dzip => match io::open_dzip(files).await {
                    Ok(doc) => {
                        if let Data::Dzip(draft) = &doc.data {
                            opened_notice = Some(nsh_core::t!(
                                "archive-opened-dzip",
                                name = doc.name,
                                count = draft.entries.len(),
                                volumes = draft.options.volumes
                            ));
                        }
                        self.append(doc);
                        opened += 1;
                    }
                    Err(err) => errors.push(err),
                },
            }
            batch(|| {
                self.end_processing();
                let status = if errors.is_empty() {
                    let message = if opened == 1 { opened_notice } else { None };
                    (
                        message.unwrap_or_else(|| nsh_core::t!("archive.opened", opened = opened)),
                        Tone::Normal,
                    )
                } else if opened == 0 {
                    (errors.join("；"), Tone::Error)
                } else {
                    (
                        nsh_core::t!(
                            "archive.opened-partial",
                            opened = opened,
                            errors = errors.join("；")
                        ),
                        Tone::Warning,
                    )
                };
                let outcome = match status.1 {
                    Tone::Normal => "succeeded",
                    Tone::Warning => "partially succeeded",
                    Tone::Error => "failed",
                };
                self.log_action("Open", outcome, status.1);
                self.io.notice(status.0, status.1);
            });
        });
    }

    pub(crate) fn blank(self) {
        if self.kind == Kind::Dzip && !self.io.busy.get_untracked() {
            self.append(Document::blank_dzip());
            self.log_action("Create", "succeeded", Tone::Normal);
            self.io
                .notice(nsh_core::t!("archive.created"), Tone::Normal);
        }
    }

    pub(super) fn activate(self, tab: Tab) {
        self.active.set(Some(tab));
        if !self.io.busy.get_untracked() {
            self.io.status.set(None);
        }
    }

    pub(super) fn close_request(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        if tab.doc.with_untracked(|doc| doc.dirty) {
            self.show(Dialog::Close(tab));
        } else {
            self.close(tab);
        }
    }

    pub(super) fn close(self, tab: Tab) {
        batch(|| {
            crate::session::close(self.tabs, self.active, tab);
            self.cancel_dialog();
            self.io.status.set(None);
        });
        crate::session::dispose_tab(tab.owner);
    }

    pub(super) fn import(self, tab: Tab) {
        let dir = tab.directory.get_untracked();
        self.io.pick("", move |files| {
            if !self.begin("Import", nsh_core::t!("archive.adding")) {
                return;
            }
            let dir = dir.clone();
            self.io.task(async move {
                let result = async {
                    let mut cooked = Vec::with_capacity(files.len());
                    for file in files {
                        cooked.push(Input::Selected(file).bytes().await?.into());
                    }
                    let count = cooked.len();
                    self.edit(tab, move |doc| doc.add(&dir, cooked))?;
                    Ok(Some(nsh_core::t!("archive.added", count = count)))
                }
                .await;
                self.finish("Import", result, Tone::Warning);
            });
        });
    }

    pub(super) fn replace(self, tab: Tab, id: u64) {
        self.io.pick_one("", move |file| {
            if !self.begin("Replace", nsh_core::t!("archive.replacing")) {
                return;
            }
            self.io.task(async move {
                let result = async {
                    let file = Input::Selected(file).bytes().await?;
                    self.edit(tab, |doc| doc.replace(id, file.bytes))?;
                    Ok(Some(nsh_core::t!("archive.replaced", name = file.name)))
                }
                .await;
                self.finish("Replace", result, Tone::Warning);
            });
        });
    }

    fn edit<T>(
        self,
        tab: Tab,
        edit: impl FnOnce(&mut Document) -> Result<T, crate::i18n::Message>,
    ) -> Result<T, String> {
        let mut candidate = tab.doc.get_untracked();
        let result = edit(&mut candidate).map_err(crate::i18n::Message::resolve)?;
        // Publish only validated edits. In particular, a failed rename or a
        // lossy PAK conversion leaves the old entries and dirty state intact.
        tab.doc.set(candidate);
        Ok(result)
    }

    pub(super) fn save(self, tab: Tab) {
        let doc = tab.doc.get_untracked();
        if !doc.can_save()
            || !self.begin(
                "Save",
                nsh_core::t!("archive.rebuilding", name = self.kind.label()),
            )
        {
            return;
        }
        self.io.task(async move {
            let result = async {
                match doc.data {
                    Data::Pak(archive) => {
                        let name = normalized_pak_name(&doc.name);
                        if io::save_pak(&name, archive).await? {
                            tab.doc.update(|doc| doc.dirty = false);
                            Ok(Some(nsh_core::t!("archive.saved", name = name)))
                        } else {
                            Ok(None)
                        }
                    }
                    Data::Dzip(draft) => {
                        let options = draft.options;
                        let built =
                            processing::build_archive(draft.build_request(doc.name)).await?;
                        let count = built.volumes.len();
                        // Own the new backend session even while the Save
                        // dialog is pending. Cancel/failure then releases it.
                        let rebuilt = Document::dzip(built.summary, Some(options));
                        let saved = io::save_volumes(built.volumes).await;
                        if matches!(saved, Ok(Some(_))) {
                            batch(|| {
                                tab.selection.set(Selection::default());
                                tab.doc.set(rebuilt);
                            });
                        }
                        saved.map(|name| {
                            name.map(|name| {
                                nsh_core::t!("archive.saved-volumes", count = count, name = name)
                            })
                        })
                    }
                }
            }
            .await;
            self.finish(
                "Save",
                result.map_err(|err: String| nsh_core::t!("archive.save-failed", err = err)),
                Tone::Normal,
            );
        });
    }

    pub(super) fn extract(self, tab: Tab) {
        if !self.begin("Extract", nsh_core::t!("archive.extracting")) {
            return;
        }
        let doc = tab.doc.get_untracked();
        // Resolve before starting the task. A later click must not retarget a pending export.
        let indices = tab.selection.with_untracked(|selection| {
            if selection.targets.is_empty() {
                (0..doc.catalog.entries.len()).collect()
            } else {
                doc.catalog.selected_indices(selection)
            }
        });
        self.io.task(async move {
            let result: Result<Option<String>, String> = async {
                let files = match doc.data {
                    Data::Pak(archive) => Files::Pak(archive, indices),
                    Data::Dzip(draft) => {
                        let request = draft.materialize(&indices);
                        Files::Dzip(processing::materialize_entries(request).await?)
                    }
                };
                if files.is_empty() {
                    return Err(nsh_core::t!("archive.nothing-to-extract"));
                }
                io::extract(&doc.name, files).await
            }
            .await;
            self.finish(
                "Extract",
                result.map_err(|error| nsh_core::t!("archive.extract-failed", error = error)),
                Tone::Normal,
            );
        });
    }

    pub(super) fn validate(self, tab: Tab) {
        let doc = tab.doc.get_untracked();
        let result = if doc.catalog.entries.is_empty() && self.kind == Kind::Dzip {
            (nsh_core::t!("archive.empty-archive"), Tone::Warning)
        } else {
            match doc.validate() {
                Ok(key) => (format!("{} {}", doc.name, nsh_core::t!(key)), Tone::Normal),
                Err(error) => (
                    nsh_core::t!("archive.validation-failed", error = error.resolve()),
                    Tone::Error,
                ),
            }
        };
        let outcome = match result.1 {
            Tone::Normal => "succeeded",
            Tone::Warning => "empty archive",
            Tone::Error => "failed",
        };
        self.log_action("Validate", outcome, result.1);
        self.io.notice(result.0, result.1);
    }

    pub(super) fn destination(path: &str) -> Option<ToolKind> {
        ToolKind::from_path(path).filter(|kind| {
            matches!(
                kind,
                ToolKind::Rton
                    | ToolKind::Wem
                    | ToolKind::Newton
                    | ToolKind::Particle
                    | ToolKind::Reanim
            ) && OpenInTool::DESTINATIONS.contains(kind)
        })
    }

    pub(super) fn open_target(self, tab: Tab, target: Target) {
        match target {
            Target::Directory(path) => tab.navigate(self.kind, path),
            Target::Entry(id) => {
                let doc = tab.doc.get_untracked();
                let Data::Pak(archive) = doc.data else {
                    return;
                };
                let Some(entry) = archive.entry_at(id as usize) else {
                    return;
                };
                let path = normalized(&entry.path().to_string_lossy());
                if entry.kind() == PakEntryKind::Directory {
                    tab.navigate(self.kind, path);
                    return;
                }
                let destination = Self::destination(&path);
                if let Some(kind) = destination {
                    self.handoff.enqueue(
                        kind,
                        vec![ToolFile::new(leaf(&path), entry.data().to_vec())],
                    );
                    self.log_action("Open in tool", "queued", Tone::Normal);
                    self.io.notice(
                        nsh_core::t!("archive.sent", tool = kind.label()),
                        Tone::Normal,
                    );
                } else {
                    self.log_action("Open in tool", "unavailable", Tone::Normal);
                    self.io
                        .notice(nsh_core::t!("archive.no-preview"), Tone::Normal);
                }
            }
        }
    }

    pub(super) fn show(self, dialog: Dialog) {
        if !self.io.busy.get_untracked() {
            batch(|| {
                self.dialog_error.set(None);
                self.dialog.set(Some(dialog));
            });
        }
    }

    pub(super) fn ask_rename(self, tab: Tab, target: Target) {
        if let Some(path) = tab.doc.with_untracked(|doc| doc.catalog.path(&target)) {
            self.show(Dialog::Rename(tab, target, leaf(&path).into()));
        }
    }

    pub(super) fn ask_delete(self, tab: Tab) {
        let selection = tab.selection.get_untracked();
        if selection.targets.is_empty() {
            return;
        }
        let prompt = tab.doc.with_untracked(|doc| {
            if let Some(target) = selection.only() {
                let path = doc.catalog.path(target)?;
                Some(match self.kind {
                    Kind::Pak => nsh_core::t!("archive-delete-pak", path = path),
                    Kind::Dzip => nsh_core::t!("archive-delete-dzip", path = path),
                })
            } else {
                Some(nsh_core::t!(
                    "archive-delete-confirm",
                    selected = selection.targets.len(),
                    count = doc.catalog.selected_indices(&selection).len()
                ))
            }
        });
        if let Some(prompt) = prompt {
            self.show(Dialog::Delete(tab, selection, prompt));
        }
    }

    pub(super) fn cancel_dialog(self) {
        batch(|| {
            if let Some(Dialog::Properties(tab)) = self.dialog.get_untracked() {
                tab.settings.reset();
            }
            self.dialog.set(None);
            self.dialog_error.set(None);
        });
    }

    pub(super) fn folder(self, tab: Tab, name: String) {
        let dir = tab.directory.get_untracked();
        self.apply_dialog(
            "New folder",
            self.edit(tab, |doc| doc.add_folder(&dir, &name)),
            nsh_core::t!("archive.folder-created"),
        );
    }

    pub(super) fn rename(self, tab: Tab, target: &Target, name: String) {
        batch(|| {
            let result = self
                .edit(tab, |doc| doc.rename(target, &name))
                .map(|renamed| {
                    // Keep Extract scoped to the renamed item. If it no longer matches
                    // the search, reveal it in its own directory instead of hiding it.
                    let query = tab.query.with_untracked(|q| q.trim().to_ascii_lowercase());
                    let moved = matches!(target, Target::Directory(path)
                    if tab.directory.with_untracked(|dir| contains_path(path, dir)));
                    if (moved || !query.is_empty())
                        && let Some(path) = tab.doc.with_untracked(|doc| doc.catalog.path(&renamed))
                        && (moved || !path.to_ascii_lowercase().contains(&query))
                    {
                        tab.navigate(self.kind, parent(&path).into());
                    }
                    tab.selection.set(Selection::one(renamed));
                });
            self.apply_dialog("Rename", result, nsh_core::t!("archive.renamed"));
        });
    }

    pub(super) fn delete(self, tab: Tab, selection: &Selection) {
        batch(|| {
            let result = self.edit(tab, |doc| doc.delete(selection));
            if result.is_ok() {
                tab.selection.set(Selection::default());
                // Deleting the last entry of an implicit folder removes that folder too.
                let mut dir = tab.directory.get_untracked();
                tab.doc.with_untracked(|doc| {
                    while !dir.is_empty() && !doc.catalog.directories.contains(&dir) {
                        dir = parent(&dir).to_owned();
                    }
                });
                tab.directory.set(dir);
            }
            self.apply_dialog("Delete", result, nsh_core::t!("archive.deleted"));
        });
    }

    fn apply_settings(self, tab: Tab, result: Result<(), String>, message: String) {
        if !tab.settings.shown.get_untracked() {
            self.apply_dialog("Archive options", result, message);
            return;
        }
        batch(|| match result {
            Ok(()) => {
                tab.settings.reset();
                self.log_action("Archive options", "succeeded", Tone::Warning);
                self.io.notice(message, Tone::Warning);
            }
            Err(error) => {
                self.log_action("Archive options", "failed", Tone::Error);
                tab.settings.error.set(Some(error));
            }
        });
    }

    pub(super) fn pak_properties(self, tab: Tab, options: EncodeOptions) {
        self.apply_settings(
            tab,
            self.edit(tab, |doc| doc.pak_options(options)),
            nsh_core::t!("archive.pak-updated"),
        );
    }

    pub(super) fn dzip_properties(
        self,
        tab: Tab,
        name: String,
        options: Result<DzipOptions, String>,
    ) {
        self.apply_settings(
            tab,
            options.and_then(|options| self.edit(tab, |doc| doc.dzip_options(&name, options))),
            nsh_core::t!("archive.settings-updated"),
        );
        if let Scope::Volume(volume) = tab.scope.get_untracked()
            && tab.doc.with_untracked(
                |doc| matches!(&doc.data,Data::Dzip(d) if usize::from(volume) >= d.options.volumes),
            )
        {
            tab.set_scope(self.kind, Scope::Directory);
        }
    }

    pub(super) fn dzip_entry(
        self,
        tab: Tab,
        id: u64,
        compression: Option<Compression>,
        volume: Option<u16>,
    ) {
        if !self.io.busy.get_untracked() {
            match self.edit(tab, |doc| doc.dzip_entry(id, compression, volume)) {
                Ok(()) => {
                    if let (Scope::Volume(active), Some(volume)) =
                        (tab.scope.get_untracked(), volume)
                        && active != volume
                    {
                        tab.scope.set(Scope::Volume(volume));
                    }
                    self.log_action("Entry options", "succeeded", Tone::Warning);
                    self.io
                        .notice(nsh_core::t!("archive.file-updated"), Tone::Warning);
                }
                Err(err) => {
                    self.log_action("Entry options", "failed", Tone::Error);
                    self.io.notice(err, Tone::Error);
                }
            }
        }
    }

    fn begin(self, action: &'static str, message: impl Into<String>) -> bool {
        batch(|| {
            if !self.io.begin(message) {
                return false;
            }
            // FileIo also marks the system picker busy. It is not processing
            // an archive yet and should not paint the processing indicator.
            self.processing.set(true);
            self.log_action(action, "started", Tone::Normal);
            true
        })
    }

    fn end_processing(self) {
        self.processing.set(false);
        self.io.busy.set(false);
    }

    // Keep exportable log text separate from UI notices, which can contain
    // local paths, archive entry names and detailed filesystem/codec errors.
    fn log_action(self, action: &'static str, outcome: &'static str, tone: Tone) {
        let level = match tone {
            Tone::Normal => "INFO",
            Tone::Warning => "WARN",
            Tone::Error => "ERROR",
        };
        push_application_log(
            self.kind.label(),
            level,
            "ARCHIVE",
            format!("{action}: {outcome}"),
        );
    }

    fn apply_dialog(self, action: &'static str, result: Result<(), String>, message: String) {
        batch(|| match result {
            Ok(()) => {
                self.cancel_dialog();
                self.log_action(action, "succeeded", Tone::Warning);
                self.io.notice(message, Tone::Warning);
            }
            Err(err) => {
                self.log_action(action, "failed", Tone::Error);
                self.dialog_error.set(Some(err));
            }
        });
    }

    fn finish(self, action: &'static str, result: Result<Option<String>, String>, tone: Tone) {
        batch(|| {
            self.end_processing();
            match result {
                Ok(Some(message)) => {
                    self.log_action(action, "succeeded", tone);
                    self.io.notice(message, tone);
                }
                Ok(None) => self.io.status.set(None),
                Err(error) => {
                    self.log_action(action, "failed", Tone::Error);
                    self.io.notice(error, Tone::Error);
                }
            }
        });
    }
}

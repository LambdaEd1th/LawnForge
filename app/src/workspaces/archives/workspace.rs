use dzip::Compression;
use dzip_tool::processing;
use lawnforge_handoff::{ToolFile, ToolKind};
use nsh_core::{
    element::{SignalEquals, create_root, signal_with},
    prelude::*,
};
use pak_archive::{EncodeOptions, PakEntryKind};
use pak_tool::model::normalized_pak_name;
use rsb_tool::view_model::BrowserSort;

use crate::{
    app_logs::push_application_log,
    file_io::{FileIo, Tone},
    open_in_tool::OpenInTool,
    platform::files::{Input, SelectedFile},
    tool_drawer::ToolDrawer,
};

use super::{
    io::{self, Files},
    model::{
        Data, Document, DzipOptions, Kind, Target, contains_path, leaf, normalized, pak_indices,
        parent,
    },
};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Tab {
    pub id: u64,
    owner: Owner,
    pub doc: Signal<Document>,
    pub directory: Signal<String>,
    pub query: Signal<String>,
    pub selection: Signal<Option<Target>>,
    pub sort: Signal<BrowserSort>,
    pub limit: Signal<usize>,
}

impl Tab {
    pub fn navigate(self, kind: Kind, directory: String) {
        batch(|| {
            self.directory.set(directory);
            self.query.set(String::new());
            self.selection.set(None);
            self.limit.set(kind.page_size());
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
    Delete(Tab, Target, String),
    Properties(Tab),
    Close(Tab),
}

#[derive(Clone, Copy)]
pub(crate) struct Workspace {
    pub(super) kind: Kind,
    pub(super) io: FileIo,
    pub(super) processing: Signal<bool>,
    pub(super) drawer: ToolDrawer,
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
            drawer: ToolDrawer::new(),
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

    pub(crate) fn handoff_blocked(self) -> bool {
        self.io.busy.get() || self.dialog.with(Option::is_some)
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
                query: signal(String::new()),
                selection: signal(None),
                sort: signal(BrowserSort::default()),
                limit: signal(self.kind.page_size()),
            })
        });
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.active.set(Some(tab));
        });
    }

    pub(super) fn choose(self) {
        self.io
            .pick(self.kind.accept(), move |files| self.drop_files(files));
    }

    pub(super) fn drop_files(self, files: Vec<SelectedFile>) {
        self.open(files.into_iter().map(Input::Selected).collect());
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        self.open(files.into_iter().map(Input::Extracted).collect());
    }

    fn open(self, files: Vec<Input>) {
        if files.is_empty()
            || self.dialog.get_untracked().is_some()
            || !self.begin("Open", format!("正在读取并索引 {}…", self.kind.label()))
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
                                    opened_notice = Some(format!(
                                        "已打开 {} · {} 个条目",
                                        doc.name,
                                        archive.len()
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
                            opened_notice = Some(format!(
                                "已打开 {} · {} 个文件 · {} 个分卷",
                                doc.name,
                                draft.entries.len(),
                                draft.options.volumes,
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
                        message.unwrap_or_else(|| format!("已打开 {opened} 个归档。")),
                        Tone::Normal,
                    )
                } else if opened == 0 {
                    (errors.join("；"), Tone::Error)
                } else {
                    (
                        format!("已打开 {opened} 个归档。{}", errors.join("；")),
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

    pub(super) fn blank(self) {
        if self.kind == Kind::Dzip && !self.io.busy.get_untracked() {
            self.append(Document::blank_dzip());
            self.log_action("Create", "succeeded", Tone::Normal);
            self.io.notice("已新建 DZip 归档。", Tone::Normal);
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
            let mut next = None;
            self.tabs.update(|tabs| {
                if let Some(index) = tabs.iter().position(|other| *other == tab) {
                    tabs.remove(index);
                    next = tabs.get(index).or_else(|| tabs.last()).copied();
                }
            });
            if self.active.get_untracked() == Some(tab) {
                self.active.set(next);
            }
            self.cancel_dialog();
            self.io.status.set(None);
        });
        after_answer(move || tab.owner.dispose());
    }

    pub(super) fn import(self, tab: Tab) {
        let dir = tab.directory.get_untracked();
        self.io.pick("", move |files| {
            if !self.begin("Import", "正在添加文件…") {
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
                    Ok(Some(format!("已添加或替换 {count} 个文件 · 尚未保存")))
                }
                .await;
                self.finish("Import", result, Tone::Warning);
            });
        });
    }

    pub(super) fn replace(self, tab: Tab, id: u64) {
        self.io.pick_one("", move |file| {
            if !self.begin("Replace", "正在替换文件…") {
                return;
            }
            self.io.task(async move {
                let result = async {
                    let file = Input::Selected(file).bytes().await?;
                    self.edit(tab, |doc| doc.replace(id, file.bytes))?;
                    Ok(Some(format!("已使用 {} 替换条目 · 尚未保存", file.name)))
                }
                .await;
                self.finish("Replace", result, Tone::Warning);
            });
        });
    }

    fn edit(
        self,
        tab: Tab,
        edit: impl FnOnce(&mut Document) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut candidate = tab.doc.get_untracked();
        edit(&mut candidate)?;
        // Publish only validated edits. In particular, a failed rename or a
        // lossy PAK conversion leaves the old entries and dirty state intact.
        tab.doc.set(candidate);
        Ok(())
    }

    pub(super) fn save(self, tab: Tab) {
        let doc = tab.doc.get_untracked();
        if !doc.can_save() || !self.begin("Save", format!("正在校验并重建 {}…", self.kind.label()))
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
                            Ok(Some(format!("{name} 已保存")))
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
                                tab.selection.set(None);
                                tab.doc.set(rebuilt);
                            });
                        }
                        saved.map(|name| name.map(|name| format!("已保存 {count} 个分卷 · {name}")))
                    }
                }
            }
            .await;
            self.finish(
                "Save",
                result.map_err(|err: String| format!("保存失败：{err}")),
                Tone::Normal,
            );
        });
    }

    pub(super) fn extract(self, tab: Tab, target: Option<Target>) {
        if !self.begin("Extract", "正在提取归档内容…") {
            return;
        }
        let doc = tab.doc.get_untracked();
        self.io.task(async move {
            let result: Result<Option<String>, String> = async {
                let files = match doc.data {
                    Data::Pak(archive) => {
                        let indices = pak_indices(&archive, target.as_ref());
                        Files::Pak(archive, indices)
                    }
                    Data::Dzip(draft) => {
                        let request = draft.materialize(target.as_ref());
                        Files::Dzip(processing::materialize_entries(request).await?)
                    }
                };
                if files.is_empty() {
                    return Err("没有可提取的文件".into());
                }
                io::extract(&doc.name, files).await
            }
            .await;
            self.finish(
                "Extract",
                result.map_err(|error| format!("提取失败：{error}")),
                Tone::Normal,
            );
        });
    }

    pub(super) fn validate(self, tab: Tab) {
        let doc = tab.doc.get_untracked();
        let result = if doc.catalog.entries.is_empty() && self.kind == Kind::Dzip {
            ("归档为空，请先添加文件".into(), Tone::Warning)
        } else {
            match doc.validate() {
                Ok(message) => (format!("{} {message}", doc.name), Tone::Normal),
                Err(error) => (format!("校验失败：{error}"), Tone::Error),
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
                let destination = ToolKind::from_path(&path).filter(|kind| {
                    matches!(
                        kind,
                        ToolKind::Rton
                            | ToolKind::Wem
                            | ToolKind::Newton
                            | ToolKind::Particle
                            | ToolKind::Reanim
                    ) && OpenInTool::DESTINATIONS.contains(kind)
                });
                if let Some(kind) = destination {
                    self.handoff.enqueue(
                        kind,
                        vec![ToolFile::new(leaf(&path), entry.data().to_vec())],
                    );
                    self.log_action("Open in tool", "queued", Tone::Normal);
                    self.io
                        .notice(format!("已发送到 {} 工作区", kind.label()), Tone::Normal);
                } else {
                    self.log_action("Open in tool", "unavailable", Tone::Normal);
                    self.io
                        .notice("该文件没有内置预览，可使用提取或替换", Tone::Normal);
                }
            }
        }
    }

    pub(super) fn show(self, dialog: Dialog) {
        if !self.io.busy.get_untracked() {
            batch(|| {
                self.drawer.open.set(false);
                self.dialog_error.set(None);
                self.dialog.set(Some(dialog));
            });
        }
    }

    pub(super) fn ask_edit(self, tab: Tab, target: Target, delete: bool) {
        if let Some(path) = tab.doc.with_untracked(|doc| doc.catalog.path(&target)) {
            let name = if delete { path } else { leaf(&path).into() };
            self.show(if delete {
                Dialog::Delete(tab, target, name)
            } else {
                Dialog::Rename(tab, target, name)
            });
        }
    }

    pub(super) fn cancel_dialog(self) {
        batch(|| {
            self.dialog.set(None);
            self.dialog_error.set(None);
        });
    }

    pub(super) fn folder(self, tab: Tab, name: String) {
        let dir = tab.directory.get_untracked();
        self.apply_dialog(
            "New folder",
            self.edit(tab, |doc| doc.add_folder(&dir, &name)),
            "文件夹已创建 · 尚未保存",
        );
    }

    pub(super) fn rename(self, tab: Tab, target: &Target, name: String) {
        let result = self.edit(tab, |doc| doc.rename(target, &name));
        // Renaming one PAK entry keeps its index; preserve its inspector and
        // don't let the next Extract silently fall back to the entire archive.
        if result.is_ok() && !matches!((self.kind, target), (Kind::Pak, Target::Entry(_))) {
            self.adjust_dir(tab, target);
        }
        self.apply_dialog("Rename", result, "名称已更新 · 尚未保存");
    }

    pub(super) fn delete(self, tab: Tab, target: &Target) {
        let result = self.edit(tab, |doc| doc.delete(target));
        if result.is_ok() {
            self.adjust_dir(tab, target);
        }
        self.apply_dialog("Delete", result, "项目已删除 · 尚未保存");
    }

    fn adjust_dir(self, tab: Tab, target: &Target) {
        tab.selection.set(None);
        if let Target::Directory(path) = target
            && tab.directory.with_untracked(|dir| contains_path(path, dir))
        {
            tab.navigate(self.kind, parent(path).into());
        }
    }

    pub(super) fn pak_properties(self, tab: Tab, options: EncodeOptions) {
        self.apply_dialog(
            "Archive options",
            self.edit(tab, |doc| doc.pak_options(options)),
            "归档输出属性已更新 · 尚未保存",
        );
    }

    pub(super) fn dzip_properties(
        self,
        tab: Tab,
        name: String,
        options: Result<DzipOptions, String>,
    ) {
        self.apply_dialog(
            "Archive options",
            options.and_then(|options| self.edit(tab, |doc| doc.dzip_options(&name, options))),
            "归档设置已更新 · 尚未保存",
        );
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
                    self.log_action("Entry options", "succeeded", Tone::Warning);
                    self.io.notice("文件设置已更新 · 尚未保存", Tone::Warning);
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

    fn apply_dialog(self, action: &'static str, result: Result<(), String>, message: &'static str) {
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

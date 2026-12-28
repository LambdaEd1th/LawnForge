//! State and file I/O shared by the XML and JSON animation workspaces.
use std::sync::Arc;

use lawnforge_handoff::ToolFile;
use nsh_base::{Editor, EditorApi};
use nsh_core::{
    element::{SignalEquals, Stored, create_root, signal_with, stored},
    prelude::*,
};

use crate::{
    app_logs::push_application_log,
    file_io::{FileIo, Tone},
    platform::files::{Input, SelectedFile, save_file},
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Selection {
    pub main: usize,
    pub frame: usize,
}

pub(super) trait Model: Clone + Send + Sync + 'static {
    const TITLE: &'static str;
    const LOG: &'static str;
    const FORMAT: &'static str;
    const ACCEPT: &'static str;

    fn decode(name: &str, bytes: &[u8]) -> Result<Self, String>;
    fn apply(&self, draft: &str) -> Result<Self, String>;
    fn source(&self) -> Result<String, String>;
    fn encode(&self) -> Result<Vec<u8>, String>;
    fn output_name(&self, source_name: &str, binary: bool) -> String;
    fn clamp(&self, selected: Selection) -> Selection;
}

pub(super) struct Tab<D: Model> {
    pub id: u64,
    pub name: Stored<Arc<str>>,
    pub source_size: usize,
    pub doc: Signal<Arc<D>>,
    pub selection: Signal<Selection>,
    // The selection or model was replaced. Structured text boxes observe this
    // and the selection, rather than remounting on every keystroke.
    pub form_epoch: Signal<u64>,
    pub editor: ComponentRef<Editor>,
    pub draft: Signal<SharedString>,
    applied: Signal<SharedString>,
    dirty: Signal<bool>,
    owner: Owner,
}

impl<D: Model> Copy for Tab<D> {}
impl<D: Model> Clone for Tab<D> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<D: Model> PartialEq for Tab<D> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<D: Model> Tab<D> {
    pub fn draft_changed(self) -> bool {
        self.draft
            .with(|value| self.applied.with(|applied| value != applied))
    }

    fn draft_changed_now(self) -> bool {
        self.draft
            .with_untracked(|value| self.applied.with_untracked(|applied| value != applied))
    }

    pub fn unsaved(self) -> bool {
        self.dirty.get() || self.draft_changed()
    }

    fn unsaved_now(self) -> bool {
        self.dirty.get_untracked() || self.draft_changed_now()
    }

    // Source editing stays in NSH's own buffer. A structured change or an explicit
    // apply uses its undoable replacement API, instead of re-creating the editor.
    fn display_source(self, source: SharedString) {
        self.draft.set(source.clone());
        if let Some(api) = self.editor.api::<EditorApi>()
            && api.value() != source.as_ref()
        {
            api.set_value(source.to_string());
        }
    }

    fn commit(
        self,
        document: D,
        source: Option<SharedString>,
        selection: Selection,
        refresh: bool,
    ) {
        batch(|| {
            self.selection.set(document.clamp(selection));
            self.doc.set(Arc::new(document));
            self.dirty.set(true);
            if refresh {
                self.form_epoch
                    .update(|epoch| *epoch = epoch.wrapping_add(1));
            }
            if let Some(source) = source {
                self.applied.set(source.clone());
                self.display_source(source);
            }
        });
    }
}

pub(super) struct Workspace<D: Model> {
    pub io: FileIo,
    pub tabs: Signal<Vec<Tab<D>>>,
    pub active: Signal<Option<Tab<D>>>,
    pub discard: Signal<Option<Tab<D>>>,
    next: Signal<u64>,
    owner: Owner,
}

impl<D: Model> Copy for Workspace<D> {}
impl<D: Model> Clone for Workspace<D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: Model> crate::session::Session for Workspace<D> {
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
                    tab.name.with(|name| name.to_string()),
                    tab.unsaved(),
                    move || workspace.activate(tab),
                )
            })
        })
    }
}

impl<D: Model> Workspace<D> {
    pub fn new() -> Self {
        let tabs = signal(Vec::<Tab<D>>::new());
        cleanup(move || {
            for tab in tabs.get_untracked() {
                tab.owner.dispose();
            }
        });
        Self {
            io: FileIo::new(),
            tabs,
            active: signal(None),
            discard: signal(None),
            next: signal(1),
            owner: Owner::current(),
        }
    }

    fn install(self, name: String, size: usize, doc: D, source: String, dirty: bool) {
        let id = self.next.get_untracked();
        self.next.set(id.wrapping_add(1).max(1));
        let applied = SharedString::from(source);
        let (_, tab) = self.owner.run(|| {
            create_root(move || Tab {
                id,
                name: stored(Arc::from(name)),
                source_size: size,
                doc: signal_with(Arc::new(doc), SignalEquals::Never),
                selection: signal(Selection::default()),
                form_epoch: signal(0),
                editor: component_ref(),
                draft: signal(applied.clone()),
                applied: signal(applied),
                dirty: signal(dirty),
                owner: Owner::current(),
            })
        });
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.active.set(Some(tab));
        });
    }

    pub fn new_document(self, name: &'static str, doc: D, message: &'static str) {
        if self.io.busy.get_untracked() || self.discard.get_untracked().is_some() {
            return;
        }
        match doc.source() {
            Ok(source) => {
                self.install(name.to_owned(), 0, doc, source, true);
                self.io.notice(message, Tone::Normal);
            }
            Err(error) => self.io.notice(error, Tone::Error),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn import_document(
        self,
        imported: impl Future<Output = Result<Option<(String, D)>, String>> + 'static,
    ) {
        if self.discard.get_untracked().is_some() || !self.io.begin("正在导入 XFL…") {
            return;
        }
        self.io.task(async move {
            let result = async {
                let Some((name, doc)) = imported.await? else {
                    return Ok(None);
                };
                let (doc, source) = blocking(move || {
                    let source = doc.source()?;
                    Ok::<_, String>((doc, source))
                })
                .await
                .map_err(|error| error.to_string())??;
                self.install(name.clone(), 0, doc, source, true);
                Self::log(Tone::Normal, "IMPORT", &name);
                Ok(Some("XFL 已导入。".into()))
            }
            .await;
            self.finish(result);
        });
    }

    pub fn choose(self) {
        self.io.pick(D::ACCEPT, move |files| self.drop_files(files));
    }

    pub fn drop_files(self, files: Vec<SelectedFile>) {
        self.open(files.into_iter().map(Input::Selected).collect());
    }

    pub fn open_extracted(self, files: Vec<ToolFile>) {
        self.open(files.into_iter().map(Input::Extracted).collect());
    }

    fn open(self, files: Vec<Input>) {
        if files.is_empty()
            || self.discard.get_untracked().is_some()
            || !self
                .io
                .begin(format!("正在读取并解析 {} 个文件…", files.len()))
        {
            return;
        }
        self.io.task(async move {
            let mut count = 0;
            let mut failed = Vec::new();
            for input in files {
                let result = async {
                    let file = input.bytes().await?;
                    let size = file.bytes.len();
                    let name = file.name;
                    let task_name = name.clone();
                    let parse = move || {
                        let doc = D::decode(&task_name, &file.bytes)?;
                        let text = doc.source()?;
                        Ok::<_, String>((doc, text))
                    };
                    #[cfg(not(target_arch = "wasm32"))]
                    let parsed = blocking(parse).await.map_err(|error| error.to_string())?;
                    #[cfg(target_arch = "wasm32")]
                    let parsed = parse();
                    let (doc, source) = parsed.map_err(|error| format!("{name}：{error}"))?;
                    Self::log(Tone::Normal, "OPEN", &name);
                    self.install(name, size, doc, source, false);
                    Ok::<_, String>(())
                }
                .await;
                match result {
                    Ok(()) => count += 1,
                    Err(error) => {
                        Self::log(Tone::Error, "OPEN", &error);
                        failed.push(error);
                    }
                }
            }
            batch(|| {
                self.io.busy.set(false);
                if failed.is_empty() {
                    self.io
                        .notice(format!("已打开 {count} 个文件。"), Tone::Normal);
                } else if count == 0 {
                    self.io.notice(failed.join("；"), Tone::Error);
                } else {
                    self.io.notice(
                        format!(
                            "已打开 {count} 个文件；{} 个失败。{}",
                            failed.len(),
                            failed.join("；")
                        ),
                        Tone::Warning,
                    );
                }
            });
        });
    }

    pub fn activate(self, tab: Tab<D>) {
        self.active.set(Some(tab));
        if !self.io.busy.get_untracked() {
            self.io.status.set(None);
        }
    }

    pub fn request_close(self, tab: Tab<D>) {
        if self.io.busy.get_untracked() {
            return;
        }
        if tab.unsaved_now() {
            self.discard.set(Some(tab));
        } else {
            self.close(tab);
        }
    }

    pub fn close(self, tab: Tab<D>) {
        batch(|| {
            let mut next = None;
            self.tabs.update(|tabs| {
                if let Some(index) = tabs.iter().position(|item| *item == tab) {
                    tabs.remove(index);
                    next = tabs.get(index).or_else(|| tabs.last()).copied();
                }
            });
            if self.active.get_untracked() == Some(tab) {
                self.active.set(next);
            }
            self.discard.set(None);
            self.io.status.set(None);
        });
        after_answer(move || tab.owner.dispose());
    }

    pub fn blocked(self, tab: Tab<D>) -> bool {
        self.io.busy.get() || tab.draft_changed()
    }

    pub fn apply(self, tab: Tab<D>) {
        if self.io.busy.get_untracked() || !tab.draft_changed_now() {
            return;
        }
        let source = tab.draft.get_untracked();
        let previous = tab.doc.get_untracked();
        let result = previous.apply(source.as_ref()).and_then(|doc| {
            let normalized = SharedString::from(doc.source()?);
            Ok((doc, normalized))
        });
        match result {
            Ok((doc, source)) => {
                tab.commit(doc, Some(source), tab.selection.get_untracked(), true);
                let message = format!("{} 已通过校验并应用。", D::FORMAT);
                self.io.notice(&message, Tone::Normal);
                Self::log(Tone::Normal, "APPLY", &message);
            }
            Err(error) => {
                let message = format!("{} 无法解析：{error}", D::FORMAT);
                self.io.notice(&message, Tone::Error);
                Self::log(Tone::Error, "APPLY", &message);
            }
        }
    }

    pub fn revert(self, tab: Tab<D>) {
        if !self.io.busy.get_untracked() {
            tab.display_source(tab.applied.get_untracked());
            self.io.status.set(None);
        }
    }

    pub fn edit(
        self,
        tab: Tab<D>,
        refresh: bool,
        sync_source: bool,
        change: impl FnOnce(&mut D, &mut Selection) -> bool,
    ) -> bool {
        if self.io.busy.get_untracked() || tab.draft_changed_now() {
            return false;
        }
        let mut model = (*tab.doc.get_untracked()).clone();
        let mut selected = tab.selection.get_untracked();
        if !change(&mut model, &mut selected) {
            return false;
        }
        let source = if sync_source {
            match model.source() {
                Ok(source) => Some(SharedString::from(source)),
                Err(error) => {
                    self.io.notice(error, Tone::Error);
                    return false;
                }
            }
        } else {
            None
        };
        tab.commit(model, source, selected, refresh);
        true
    }

    pub fn export(self, tab: Tab<D>, compiled: bool) {
        if !self.can_export(tab)
            || !self.io.begin(if compiled {
                "正在编码 compiled…"
            } else {
                "正在保存源文件…"
            })
        {
            return;
        }
        let model = tab.doc.get_untracked();
        let kind = if compiled { "compiled" } else { D::FORMAT };
        let file = tab.name.with(|name| model.output_name(name, compiled));
        let source = tab.applied.get_untracked();
        let filter = format!("{} {kind}", D::TITLE);
        let extensions: &[&str] = if compiled {
            &["compiled"]
        } else if D::FORMAT == "XML" {
            &["xml"]
        } else {
            &["json"]
        };
        self.io.task(async move {
            let result = async {
                let encode = move || {
                    if compiled {
                        model
                            .encode()
                            .map_err(|error| format!("无法编码 compiled：{error}"))
                    } else {
                        Ok(source.as_bytes().to_vec())
                    }
                };
                #[cfg(not(target_arch = "wasm32"))]
                let bytes = blocking(encode)
                    .await
                    .map_err(|error| error.to_string())??;
                #[cfg(target_arch = "wasm32")]
                let bytes = encode()?;
                let saved = save_file(&file, &filter, extensions, bytes.into()).await?;
                Ok(saved.then(|| {
                    tab.dirty.set(false);
                    Self::log(Tone::Normal, "EXPORT", &file);
                    format!("已导出 {file}。")
                }))
            }
            .await;
            self.finish(result);
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_directory<F>(self, tab: Tab<D>, save: impl FnOnce(Arc<D>, String) -> F + 'static)
    where
        F: Future<Output = Result<Option<String>, String>> + 'static,
    {
        if !self.can_export(tab) || !self.io.begin("正在导出 XFL…") {
            return;
        }
        let model = tab.doc.get_untracked();
        let name = tab.name.with(|name| name.to_string());
        self.io.task(async move {
            let result = save(model, name).await.map(|done| {
                done.map(|directory| {
                    tab.dirty.set(false);
                    Self::log(Tone::Normal, "EXPORT", &directory);
                    format!("已导出 XFL 目录 {directory}。")
                })
            });
            self.finish(result);
        });
    }

    fn can_export(self, tab: Tab<D>) -> bool {
        if self.discard.get_untracked().is_some() || self.io.busy.get_untracked() {
            return false;
        }
        if tab.draft_changed_now() {
            self.io
                .notice(format!("请先应用 {} 更改。", D::FORMAT), Tone::Warning);
            return false;
        }
        true
    }

    fn finish(self, result: Result<Option<String>, String>) {
        batch(|| {
            self.io.busy.set(false);
            match result {
                Ok(Some(message)) => self.io.notice(message, Tone::Normal),
                Ok(None) => self.io.status.set(None),
                Err(error) => {
                    Self::log(Tone::Error, "IO", &error);
                    self.io.notice(error, Tone::Error);
                }
            }
        });
    }

    fn log(tone: Tone, event: &'static str, message: &str) {
        let level = match tone {
            Tone::Normal => "INFO",
            Tone::Warning => "WARN",
            Tone::Error => "ERROR",
        };
        push_application_log(D::LOG, level, event, message);
    }
}

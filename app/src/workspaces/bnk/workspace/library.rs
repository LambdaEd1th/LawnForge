//! A group owns the companion handles for one RSB snapshot, or the files
//! explicitly linked to a set of standalone banks. Opening a bank replaces
//! its on-disk index with the editable tab's live references.
use super::*;
use crate::open_in_tool::{Companion, CompanionReader, CompanionSource};
use nsh_core::element::{SignalEquals, signal_with};
use std::{collections::HashMap, rc::Rc};
use wwise_bnk::media::{BankLinks, MediaCatalog, external_media_id};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in super::super) enum Origin {
    Tab(u64),
    File(usize),
}

#[derive(Clone)]
enum Handle {
    Selected(SelectedFile),
    Archive(Companion),
}

#[derive(Clone)]
struct Asset {
    name: String,
    handle: Handle,
    links: Option<Arc<BankLinks>>,
}

impl Asset {
    fn is_bank(&self) -> bool {
        is_bank(&self.name)
    }
}

fn is_bank(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("bnk"))
}

#[derive(Default, Clone)]
pub(in super::super) struct Library {
    revision: u64,
    source: Option<CompanionSource>,
    files: Vec<Asset>,
}

impl Library {
    pub(super) fn len(&self) -> usize {
        self.files.len()
    }
    fn matches(&self, origin: Option<&CompanionSource>) -> bool {
        match (&self.source, origin) {
            (None, None) => true,
            (Some(source), Some(other)) => source.same_files(other),
            _ => false,
        }
    }

    pub(in super::super) fn name(&self, index: usize) -> &str {
        self.files.get(index).map_or("", |a| a.name.as_str())
    }

    fn locate(&self, entry: &Companion) -> Option<usize> {
        self.files.iter().position(
            |asset| matches!(&asset.handle, Handle::Archive(other) if other.same_file(entry)),
        )
    }

    async fn archive(source: CompanionSource) -> Result<Self, String> {
        let files = audio_locations(source.clone())
            .await?
            .into_iter()
            .map(|entry| Asset {
                name: entry.name(),
                handle: Handle::Archive(entry),
                links: None,
            })
            .collect();
        Ok(Self {
            source: Some(source),
            files,
            ..Self::default()
        })
    }

    // Indexing a bank does not change any WEM handles. Only a new selection
    // invalidates the active stream, even if a background scan just completed.
    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    fn add_selection(&mut self, files: Vec<(String, SelectedFile)>) {
        let mut paths = self
            .files
            .iter()
            .enumerate()
            .filter(|(_, a)| matches!(a.handle, Handle::Selected(_)))
            .map(|(i, a)| (a.name.clone(), i))
            .collect::<HashMap<_, _>>();
        for (name, file) in files {
            if !is_bank(&name) && external_media_id(&name).is_none() {
                continue;
            }
            // Browser file pickers can report identical basenames for different
            // files. Keep all such candidates. Only refresh a known path once.
            let existing = name
                .contains(['/', '\\'])
                .then(|| paths.remove(&name))
                .flatten();
            let asset = Asset {
                name,
                handle: Handle::Selected(file),
                links: None,
            };
            if let Some(i) = existing {
                self.files[i] = asset;
            } else {
                self.files.push(asset);
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }

    pub(in super::super) async fn read(&self, index: usize) -> Result<Vec<u8>, String> {
        self.load(index, &mut None).await
    }

    async fn load(
        &self,
        index: usize,
        reader: &mut Option<CompanionReader>,
    ) -> Result<Vec<u8>, String> {
        let asset = self
            .files
            .get(index)
            .ok_or_else(|| nsh_core::t!("bnk.gone"))?;
        match &asset.handle {
            Handle::Selected(file) => Ok(Input::Selected(file.clone()).bytes().await?.bytes),
            Handle::Archive(entry) => {
                let source = self
                    .source
                    .as_ref()
                    .ok_or_else(|| nsh_core::t!("bnk.gone"))?;
                reader
                    .get_or_insert_with(|| source.reader())
                    .read(entry)
                    .await
            }
        }
    }
}

async fn audio_locations(source: CompanionSource) -> Result<Vec<Companion>, String> {
    let job = async move {
        source
            .entries(|path| is_bank(path) || external_media_id(path).is_some())
            .await
    };
    #[cfg(target_arch = "wasm32")]
    {
        Ok(job.await)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        blocking(move || pollster::block_on(job))
            .await
            .map_err(|e| e.to_string())
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(in super::super) struct Group {
    pub id: u64,
    pub owner: Owner,
    pub files: Signal<Rc<Library>>,
    pub catalog: Memo<Arc<MediaCatalog<Origin>>>,
    pub scanning: Signal<bool>,
    pub skipped: Signal<usize>,
}

impl Group {
    fn build(state: Workspace, library: Library) -> Self {
        let id = state.next_id.get_untracked();
        state.next_id.set(id.wrapping_add(1).max(1));
        state
            .owner
            .run(|| {
                create_root(move || {
                    let files = signal_with(Rc::new(library), SignalEquals::Never);
                    let catalog = computed(move || {
                        let files = files.get();
                        let mut catalog = MediaCatalog::default();
                        let mut live = std::collections::BTreeSet::new();
                        for tab in state
                            .tabs
                            .get()
                            .into_iter()
                            .filter(|tab| tab.group.id == id)
                        {
                            if let Some(index) = tab.asset.get() {
                                live.insert(index);
                            }
                            let doc = tab.doc.get();
                            catalog.add_bank(Origin::Tab(tab.id), &doc.links);
                        }
                        for (index, asset) in files.files.iter().enumerate() {
                            if live.contains(&index) {
                                continue;
                            }
                            if let Some(links) = &asset.links {
                                catalog.add_bank(Origin::File(index), links);
                            } else {
                                catalog.add_external(Origin::File(index), &asset.name);
                            }
                        }
                        Arc::new(catalog)
                    });
                    Self {
                        id,
                        owner: Owner::current(),
                        files,
                        catalog,
                        scanning: signal(false),
                        skipped: signal(0),
                    }
                })
            })
            .1
    }

    pub(super) async fn obtain(
        state: Workspace,
        origin: Option<CompanionSource>,
    ) -> Result<(Self, Option<usize>), String> {
        let existing = state.tabs.with_untracked(|tabs| {
            tabs.iter().map(|tab| tab.group).find(|g| {
                g.files
                    .with_untracked(|files| files.matches(origin.as_ref()))
            })
        });
        let active = origin.as_ref().map(|source| source.selected().clone());
        let group = if let Some(group) = existing {
            group
        } else {
            let files = match origin {
                Some(source) => Library::archive(source).await?,
                None => Library::default(),
            };
            Self::build(state, files)
        };
        let index = active.and_then(|loc| group.files.with_untracked(|files| files.locate(&loc)));
        Ok((group, index))
    }

    pub(super) fn contains_tabs(self, state: Workspace) -> bool {
        state
            .tabs
            .with_untracked(|tabs| tabs.iter().any(|t| t.group.id == self.id))
    }

    pub(in super::super) fn bank_name(self, state: Workspace, key: Origin) -> String {
        match key {
            Origin::File(index) => self.files.with(|files| files.name(index).to_owned()),
            Origin::Tab(id) => state.tabs.with(|tabs| {
                tabs.iter()
                    .find(|t| t.id == id)
                    .map(|t| t.doc.with(|d| d.name.clone()))
                    .unwrap_or_default()
            }),
        }
    }

    pub(super) fn link(self, state: Workspace, files: Vec<(String, SelectedFile)>) {
        let mut updated = self.files.get_untracked();
        Rc::make_mut(&mut updated).add_selection(files);
        self.files.set(updated);
        self.scan(state);
    }

    /// Keep one decompressed packet while scanning adjacent banks. Publish
    /// only compact indexes, and abandon an obsolete scan after relinking.
    pub(super) fn scan(self, state: Workspace) {
        let source = self.files.get_untracked();
        if !source
            .files
            .iter()
            .any(|a| a.is_bank() && a.links.is_none())
        {
            self.scanning.set(false);
            return;
        }
        self.scanning.set(true);
        self.owner.run(move || {
            drop(spawn(async move {
                let mut updated = (*source).clone();
                let mut reader = None;
                let mut skipped = 0;
                for (index, file) in updated.files.iter_mut().enumerate() {
                    if !file.is_bank() || file.links.is_some() {
                        continue;
                    }
                    if !self.owner.is_live() || !Rc::ptr_eq(&source, &self.files.get_untracked()) {
                        return;
                    }
                    let tabs = state
                        .tabs
                        .get_untracked()
                        .into_iter()
                        .filter(|t| t.group.id == self.id)
                        .collect::<Vec<_>>();
                    if let Some(open) = tabs.iter().find(|t| t.asset.get_untracked() == Some(index))
                    {
                        file.links = Some(open.original.get_untracked());
                        continue;
                    }
                    let Ok(bytes) = source.load(index, &mut reader).await else {
                        skipped += 1;
                        continue;
                    };
                    if !self.owner.is_live() || !Rc::ptr_eq(&source, &self.files.get_untracked()) {
                        return;
                    }
                    if let Some(tab) = tabs.iter().find(|t| {
                        t.owner.is_live()
                            && t.asset.get_untracked().is_none()
                            && t.doc.with_untracked(|d| {
                                d.name.eq_ignore_ascii_case(leaf(&file.name))
                                    && d.source_bytes.as_ref() == bytes.as_slice()
                            })
                    }) {
                        tab.asset.set(Some(index));
                        file.links = Some(tab.original.get_untracked());
                        continue;
                    }
                    match processing::index_bank(bytes).await {
                        Ok(links) => file.links = Some(Arc::new(links)),
                        Err(_) => skipped += 1,
                    }
                }
                if self.owner.is_live() && Rc::ptr_eq(&source, &self.files.get_untracked()) {
                    batch(|| {
                        self.files.set(Rc::new(updated));
                        self.skipped.set(skipped);
                        self.scanning.set(false);
                    });
                }
            }))
        });
    }
}

pub(super) fn leaf(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn named(file: SelectedFile) -> (String, SelectedFile) {
    (file.to_string_lossy().into_owned(), file)
}
#[cfg(target_arch = "wasm32")]
pub(super) fn named(file: SelectedFile) -> (String, SelectedFile) {
    crate::platform::files::web::named_file(file)
}

#[cfg(target_arch = "wasm32")]
fn pick_folder() -> impl Future<Output = Result<Vec<(String, SelectedFile)>, String>> {
    let selection = crate::platform::files::web::pick_selection("", true, true);
    async move { Ok(selection?.await.into_iter().map(named).collect()) }
}

#[cfg(not(target_arch = "wasm32"))]
async fn pick_folder() -> Result<Vec<(String, SelectedFile)>, String> {
    let Some(root) =
        crate::platform::files::choose_directory(&nsh_core::t!("bnk.link-folder")).await?
    else {
        return Ok(Vec::new());
    };
    blocking(move || {
        let mut result = Vec::new();
        let mut todo = vec![root];
        while let Some(dir) = todo.pop() {
            for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let kind = entry.file_type().map_err(|e| e.to_string())?;
                if kind.is_dir() {
                    todo.push(entry.path())
                } else if kind.is_file() {
                    let name = entry.file_name();
                    let s = name.to_string_lossy();
                    if is_bank(&s) || external_media_id(&s).is_some() {
                        result.push(named(entry.path()))
                    }
                }
            }
        }
        result.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

impl Workspace {
    pub(in super::super) fn link_folder(self, tab: Tab) {
        if !self.io.begin(nsh_core::t!("bnk.linking")) {
            return;
        }
        let job = pick_folder();
        self.io.task(async move {
            let result = job.await;
            self.io.busy.set(false);
            match result {
                Ok(files) if !files.is_empty() => {
                    tab.group.link(self, files);
                    self.io.notice(
                        nsh_core::t!(
                            "bnk.linked",
                            count = tab.group.files.with_untracked(|f| f.files.len())
                        ),
                        Tone::Normal,
                    );
                }
                Ok(_) => self.io.status.set(None),
                Err(error) => self.report("LINK", Err(error)),
            }
        });
    }
}

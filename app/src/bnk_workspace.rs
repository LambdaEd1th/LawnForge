use std::{collections::BTreeMap, sync::Arc};

use bnk_archive::{BankChunk, EmbeddedMediaLocation, HierarchyObject, SoundBank};
use bnk_tool::{model::*, processing};
use lawnforge_handoff::{ToolFile, ToolKind};
use nsh_core::{element::create_root, prelude::*};

use crate::{
    app_logs::push_application_log,
    file_io::{FileIo, Tone},
    open_in_tool::OpenInTool,
    platform::files::{Input, SelectedFile, save_file},
};

const ACCEPT: &str = ".bnk,application/octet-stream";
const MEDIA_ACCEPT: &str = ".wem,application/octet-stream";
type HircDrafts = BTreeMap<(usize, usize), Arc<str>>;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Tab {
    pub id: u64,
    owner: Owner,
    pub doc: Signal<Arc<BankDocument>>,
    pub dirty: Signal<bool>,
    pub section: Signal<BrowserSection>,
    pub selection: Signal<BankSelection>,
    pub query: Signal<String>,
    pub sort: Signal<BrowserSort>,
    pub page: Signal<usize>,
    pub bank_id: Signal<String>,
    pub language: Signal<String>,
    pub hirc_drafts: Signal<HircDrafts>,
}

impl Tab {
    pub fn select_section(self, section: BrowserSection) {
        let doc = self.doc.get_untracked();
        let first = match section {
            BrowserSection::Overview => None,
            BrowserSection::Chunks => doc
                .chunks
                .first()
                .map(|chunk| BankSelection::Chunk(chunk.index)),
            BrowserSection::Hierarchy => {
                doc.hierarchy.first().map(|item| BankSelection::Hierarchy {
                    chunk_index: item.chunk_index,
                    object_index: item.object_index,
                })
            }
            BrowserSection::Media => doc.media.first().map(|item| BankSelection::Media {
                index_chunk: item.index_chunk,
                entry_index: item.entry_index,
            }),
        };
        batch(|| {
            self.section.set(section);
            self.selection.set(first.unwrap_or(BankSelection::Overview));
            self.query.set(String::new());
            self.page.set(0);
        });
    }

    fn has_changes(self) -> bool {
        let doc = self.doc.get_untracked();
        self.dirty.get_untracked()
            || self.hirc_drafts.with_untracked(|drafts| !drafts.is_empty())
            || self
                .bank_id
                .with_untracked(|draft| *draft != doc.bank.header.id.to_string())
            || self
                .language
                .with_untracked(|draft| *draft != doc.bank.header.language.to_string())
    }
}

#[derive(Clone, Copy)]
pub(super) struct Workspace {
    pub io: FileIo,
    pub tabs: Signal<Vec<Tab>>,
    pub active: Signal<Option<Tab>>,
    pub show_details: Signal<bool>,
    pub discard: Signal<Option<Tab>>,
    owner: Owner,
    next_id: Signal<u64>,
    handoff: OpenInTool,
}

impl crate::session::Session for Workspace {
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
                    tab.dirty.get(),
                    move || workspace.activate(tab),
                )
            })
        })
    }
}

impl Workspace {
    pub fn new(handoff: OpenInTool) -> Self {
        let tabs = signal(Vec::<Tab>::new());
        cleanup(move || {
            for tab in tabs.get_untracked() {
                tab.owner.dispose();
            }
        });
        Self {
            io: FileIo::new(),
            tabs,
            active: signal(None),
            show_details: signal(true),
            discard: signal(None),
            owner: Owner::current(),
            next_id: signal(1),
            handoff,
        }
    }

    pub fn choose(self) {
        self.io.pick(ACCEPT, move |files| self.drop_files(files));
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
            || !self.io.begin("正在解析 BNK…")
        {
            return;
        }
        self.io.task(async move {
            let mut errors = Vec::new();
            let mut opened = 0;
            let mut last = None;
            for input in files {
                let result = async {
                    let file = input.bytes().await?;
                    let bytes: Arc<[u8]> = file.bytes.into();
                    let decoded = processing::decode_bank(bytes.clone())
                        .await
                        .map_err(|error| format!("无法打开 {}：{error}", file.name))?;
                    let mode = if decoded.permissive {
                        ParseMode::LosslessFallback
                    } else {
                        ParseMode::Strict
                    };
                    let doc = BankDocument::new(
                        file.name,
                        bytes,
                        decoded.bank,
                        mode,
                        decoded.strict_error,
                    );
                    let extra = if decoded.permissive {
                        "，已回退到保留模式"
                    } else {
                        ""
                    };
                    let tone = if decoded.permissive {
                        Tone::Warning
                    } else {
                        Tone::Normal
                    };
                    let message = format!(
                        "已打开 {}{extra}：{} 个块、{} 个 HIRC、{} 个 WEM。",
                        doc.name,
                        doc.chunks.len(),
                        doc.hierarchy.len(),
                        doc.media.len()
                    );
                    log(tone, "OPEN", &message);
                    self.append(doc);
                    Ok::<_, String>((message, tone))
                }
                .await;
                match result {
                    Ok(status) => {
                        opened += 1;
                        last = Some(status);
                    }
                    Err(error) => {
                        log(Tone::Error, "OPEN", &error);
                        errors.push(error);
                    }
                }
            }
            batch(|| {
                self.io.busy.set(false);
                if errors.is_empty() {
                    self.io.status.set(last);
                } else if opened == 0 {
                    self.io.notice(errors.join("；"), Tone::Error);
                } else {
                    self.io.notice(
                        format!("已打开 {opened} 个 BNK。{}", errors.join("；")),
                        Tone::Warning,
                    );
                }
            });
        });
    }

    fn append(self, doc: BankDocument) {
        let id = self.next_id.get_untracked();
        self.next_id.set(id.wrapping_add(1).max(1));
        let bank_id = doc.bank.header.id.to_string();
        let language = doc.bank.header.language.to_string();
        let (_, tab) = self.owner.run(|| {
            create_root(move || Tab {
                id,
                owner: Owner::current(),
                doc: signal(Arc::new(doc)),
                dirty: signal(false),
                section: signal(BrowserSection::Overview),
                selection: signal(BankSelection::Overview),
                query: signal(String::new()),
                sort: signal(BrowserSort::default()),
                page: signal(0),
                bank_id: signal(bank_id),
                language: signal(language),
                hirc_drafts: signal(BTreeMap::new()),
            })
        });
        batch(|| {
            self.tabs.update(|tabs| tabs.push(tab));
            self.active.set(Some(tab));
        });
    }

    pub fn activate(self, tab: Tab) {
        batch(|| {
            self.active.set(Some(tab));
            if !self.io.busy.get_untracked() {
                self.io.status.set(None);
            }
        });
    }

    pub fn close_request(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        if tab.has_changes() {
            self.discard.set(Some(tab));
        } else {
            self.close(tab);
        }
    }

    pub fn close(self, tab: Tab) {
        batch(|| {
            let mut next = None;
            self.tabs.update(|tabs| {
                if let Some(index) = tabs.iter().position(|candidate| *candidate == tab) {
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

    fn edit(
        self,
        tab: Tab,
        change: impl FnOnce(&mut SoundBank) -> Result<String, String>,
    ) -> Result<String, String> {
        let doc = tab.doc.get_untracked();
        let mut bank = (*doc.bank).clone();
        let message = change(&mut bank)?;
        bank.validate()
            .map_err(|error| user_facing_validation_error(&error.to_string()))?;
        batch(|| {
            tab.doc.set(Arc::new(doc.with_bank(bank)));
            tab.dirty.set(true);
        });
        Ok(message)
    }

    pub fn edit_header(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        let parse = |field: &str, value: String| {
            value
                .trim()
                .parse::<u32>()
                .map_err(|error| format!("{field} 必须是 0–{} 的整数：{error}", u32::MAX))
        };
        let result = self.edit(tab, |bank| {
            bank.header.id = parse("Bank ID", tab.bank_id.get_untracked())?;
            bank.header.language = parse("Language ID", tab.language.get_untracked())?;
            Ok("BKHD 更改已应用，当前 BNK 尚未保存。".into())
        });
        if result.is_ok() {
            let doc = tab.doc.get_untracked();
            batch(|| {
                tab.bank_id.set(doc.bank.header.id.to_string());
                tab.language.set(doc.bank.header.language.to_string());
            });
        }
        self.report(
            "EDIT_HEADER",
            result.map_err(|error| format!("无法应用 BKHD 更改：{error}")),
        );
    }

    pub fn edit_hierarchy(self, tab: Tab, chunk: usize, index: usize, text: &str) -> bool {
        if self.io.busy.get_untracked() {
            return false;
        }
        let result = (|| {
            let object: HierarchyObject = serde_json::from_str(text)
                .map_err(|error| format!("HIRC JSON 无法解析：{error}"))?;
            self.edit(tab, |bank| {
                let Some(BankChunk::Hierarchy(objects)) = bank.chunks.get_mut(chunk) else {
                    return Err("所选 HIRC 块已经不存在。".into());
                };
                let slot = objects.get_mut(index).ok_or("所选 HIRC 对象已经不存在。")?;
                let id = object.id;
                *slot = object;
                Ok(format!("HIRC 对象 #{id} 已更新，当前 BNK 尚未保存。"))
            })
            .map_err(|error| format!("HIRC 对象未通过写入校验：{error}"))
        })();
        let applied = result.is_ok();
        if applied {
            tab.hirc_drafts.update(|drafts| {
                drafts.remove(&(chunk, index));
            });
        }
        self.report("EDIT_HIRC", result);
        applied
    }

    pub fn replace_media(self, tab: Tab, media: MediaSummary) {
        self.io.pick_one(MEDIA_ACCEPT, move |file| {
            if !self.io.begin("正在读取替换媒体…") {
                return;
            }
            let media = media.clone();
            self.io.task(async move {
                let result = async {
                    let file = Input::Selected(file).bytes().await?;
                    if !looks_like_wem(&file.bytes) {
                        return Err("所选文件不是 RIFF/RIFX WEM 音频".into());
                    }
                    let data_chunk = media.data_chunk.ok_or("所选 DIDX 后没有相邻 DATA 块")?;
                    self.edit(tab, |bank| {
                        bank.replace_embedded_media(
                            EmbeddedMediaLocation {
                                index_chunk: media.index_chunk,
                                data_chunk,
                                entry_index: media.entry_index,
                            },
                            file.bytes,
                            16,
                        )
                        .map_err(|error| error.to_string())?;
                        Ok(format!(
                            "{}.wem 已替换为 {}，当前 BNK 尚未保存。",
                            media.id, file.name
                        ))
                    })
                }
                .await;
                self.io.busy.set(false);
                self.report(
                    "REPLACE_WEM",
                    result.map_err(|error| format!("无法替换 WEM：{error}")),
                );
            });
        });
    }

    pub fn export_media(self, tab: Tab, media: MediaSummary) {
        if !self.io.begin("正在提取 WEM…") {
            return;
        }
        self.io.task(async move {
            let doc = tab.doc.get_untracked();
            let name = format!("{}.wem", media.id);
            let result = async {
                let bytes = selected_media(&doc, &media)?;
                save_file(&name, "Wwise WEM", &["wem"], Arc::from(bytes)).await
            }
            .await;
            self.saved("EXTRACT_WEM", result, format!("已提取 {name}。"));
        });
    }

    pub fn open_media(self, tab: Tab, media: MediaSummary) {
        let doc = tab.doc.get_untracked();
        let name = format!("{}.wem", media.id);
        match selected_media(&doc, &media) {
            Ok(bytes) => {
                self.handoff
                    .enqueue(ToolKind::Wem, vec![ToolFile::new(&name, bytes.to_vec())]);
                log(
                    Tone::Normal,
                    "OPEN_WEM",
                    &format!("Opened embedded media {name} in WEM Audio"),
                );
            }
            Err(error) => self.report("OPEN_WEM", Err(error)),
        }
    }

    pub fn validate(self, tab: Tab) {
        let doc = tab.doc.get_untracked();
        match doc.bank.validate() {
            Err(error) => self.report(
                "VALIDATE",
                Err(format!(
                    "BNK 校验失败：{}",
                    user_facing_validation_error(&error.to_string())
                )),
            ),
            Ok(()) => match doc.bank.validate_twinning_compatibility() {
                Ok(()) => self.report(
                    "VALIDATE",
                    Ok("BNK 已通过基础校验与严格兼容性校验。".into()),
                ),
                Err(error) => {
                    let message = format!(
                        "基础校验通过，但未满足严格块顺序：{}",
                        user_facing_validation_error(&error.to_string())
                    );
                    log(Tone::Warning, "VALIDATE", &message);
                    self.io.notice(message, Tone::Warning);
                }
            },
        }
    }

    pub fn save(self, tab: Tab) {
        if !self.io.begin("正在重建 BNK…") {
            return;
        }
        self.io.task(async move {
            let doc = tab.doc.get_untracked();
            let name = normalized_bnk_name(&doc.name);
            let result = async {
                let bytes: Arc<[u8]> = processing::encode_bank(doc.bank.clone()).await?.into();
                let saved = save_file(&name, "Wwise SoundBank", &["bnk"], bytes.clone()).await?;
                if saved {
                    batch(|| {
                        tab.doc.set(Arc::new(doc.with_saved_bytes(bytes)));
                        tab.dirty.set(false);
                    });
                }
                Ok(saved)
            }
            .await;
            self.saved(
                "REBUILD",
                result.map_err(|error: String| format!("无法重建 BNK；当前更改未保存：{error}")),
                format!("已重建并保存 {name}。"),
            );
        });
    }

    fn report(self, action: &'static str, result: Result<String, String>) {
        let (message, tone) = match result {
            Ok(message) => (message, Tone::Normal),
            Err(message) => (message, Tone::Error),
        };
        log(tone, action, &message);
        self.io.notice(message, tone);
    }

    fn saved(self, action: &'static str, result: Result<bool, String>, message: String) {
        batch(|| {
            self.io.busy.set(false);
            match result {
                Ok(true) => self.report(action, Ok(message)),
                Ok(false) => self.io.status.set(None),
                Err(error) => self.report(action, Err(error)),
            }
        });
    }
}

fn log(tone: Tone, action: &'static str, message: &str) {
    let level = match tone {
        Tone::Normal => "INFO",
        Tone::Warning => "WARN",
        Tone::Error => "ERROR",
    };
    push_application_log("BNK", level, action, message);
}

fn selected_media<'a>(doc: &'a BankDocument, media: &MediaSummary) -> Result<&'a [u8], String> {
    let bytes = media_bytes(doc, media)?;
    if bytes.is_empty() {
        return Err("保留媒体条目没有可打开的数据。".into());
    }
    Ok(bytes)
}

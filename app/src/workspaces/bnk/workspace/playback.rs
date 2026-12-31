//! Only the selected stream is retained. The inspector and an immediate
//! double-click share one asynchronous read and verification.
use super::*;
use bnk_tool::media::{MatchError, resolve_external};
use futures_util::{
    FutureExt,
    future::{LocalBoxFuture, Shared},
};
use std::rc::Rc;

#[derive(Clone)]
pub(in super::super) struct FullWem {
    pub path: String,
    pub info: WemInfo,
    file: ToolFile,
}

type Resolved = Result<Rc<FullWem>, MatchError>;
type Job = Shared<LocalBoxFuture<'static, Resolved>>;

#[derive(Clone)]
struct Lookup {
    tab: u64,
    key: MediaKey,
    links: Arc<BankLinks>,
    revision: u64,
    job: Job,
}

impl PartialEq for Lookup {
    fn eq(&self, other: &Self) -> bool {
        self.tab == other.tab
            && self.key == other.key
            && self.revision == other.revision
            && Arc::ptr_eq(&self.links, &other.links)
    }
}

impl Lookup {
    fn current(&self, tab: Tab, media: &MediaSummary) -> bool {
        self.tab == tab.id
            && self.key == media.key
            && Arc::ptr_eq(&self.links, &tab.doc.get_untracked().links)
            && self.revision == tab.group.files.with_untracked(|f| f.revision())
    }

    fn new(tab: Tab, media: MediaSummary) -> Self {
        let files = tab.group.files.get();
        let current = tab.doc.get();
        // Retain DATA only while comparing an embedded prefix. Completed
        // lookups use the lightweight link snapshot to detect media edits.
        let prefix_bank = (!media.streamed()).then(|| current.bank.clone());
        let links = current.links.clone();
        let key = media.key;
        let ids = tab
            .group
            .catalog
            .with_untracked(|catalog| catalog.external(media.id).to_vec());
        let revision = files.revision();
        let source = files;
        let stream_links = links.clone();
        let job = async move {
            let prefix = prefix_bank
                .as_deref()
                .map(|bank| media.embedded(bank).ok_or(MatchError::Mismatch))
                .transpose()?;
            let (origin, bytes, info) = resolve_external(&ids, prefix, |origin| {
                let source = &source;
                async move {
                    let Origin::File(index) = origin else {
                        return Err(String::new());
                    };
                    source.read(index).await
                }
            })
            .await?;
            if media.streamed()
                && !bnk_tool::media::stream_codec_matches(
                    &stream_links,
                    media.id,
                    info.header.codec,
                )
            {
                return Err(MatchError::Mismatch);
            }
            let Origin::File(index) = origin else {
                return Err(MatchError::Missing);
            };
            Ok(Rc::new(FullWem {
                path: source.name(index).to_owned(),
                info,
                file: ToolFile::new(format!("{}.wem", media.id), bytes),
            }))
        }
        .boxed_local()
        .shared();
        Self {
            tab: tab.id,
            key,
            revision,
            links,
            job,
        }
    }
}

pub(in super::super) fn reason(error: MatchError) -> String {
    nsh_core::t!(match error {
        MatchError::Missing => "bnk.no-stream",
        MatchError::Mismatch => "bnk.mismatch",
        MatchError::Ambiguous => "bnk.ambiguous",
        MatchError::Unreadable => "bnk.unreadable",
    })
}

/// NSH cancels the previous resource load on selection changes. The result
/// lives in the shared future, so leaving a bank also releases its stream.
#[derive(Clone, Copy)]
pub(super) struct Streams {
    selected: Memo<Option<Lookup>>,
    request: nsh_core::element::Resource<(), MatchError>,
}

impl Streams {
    pub(super) fn new(active: Signal<Option<Tab>>) -> Self {
        let selected = computed(move || {
            let tab = active.get()?;
            let media = tab
                .media(tab.selection.get())
                .filter(MediaSummary::needs_external)?;
            Some(Lookup::new(tab, media))
        });
        let request = nsh_core::element::resource(
            move || selected.with(|item| item.as_ref().map(|lookup| lookup.job.clone())),
            |job, _| async move { job.await.map(drop) },
        );
        Self { selected, request }
    }
}

impl Workspace {
    pub(in super::super) fn stream_status(
        self,
        tab: Tab,
        media: &MediaSummary,
    ) -> Option<Resolved> {
        if self.streams.request.loading() {
            return None;
        }
        self.streams.selected.with(|lookup| {
            lookup
                .as_ref()
                .filter(|r| r.current(tab, media))?
                .job
                .peek()
                .cloned()
        })
    }

    fn stream_job(self, tab: Tab, media: &MediaSummary) -> Job {
        self.streams
            .selected
            .with_untracked(|lookup| {
                lookup
                    .as_ref()
                    .filter(|r| r.current(tab, media))
                    .map(|r| r.job.clone())
            })
            .unwrap_or_else(|| Lookup::new(tab, media.clone()).job)
    }

    pub(in super::super) fn export_media(self, tab: Tab, media: MediaSummary, full: bool) {
        if !self.io.begin(nsh_core::t!("bnk.extracting")) {
            return;
        }
        self.io.task(async move {
            let name = if media.prefetch && !full {
                format!("{}.prefetch.wem", media.id)
            } else {
                media.title.clone()
            };
            let result = async {
                let data = if full || media.streamed() {
                    self.stream_job(tab, &media)
                        .await
                        .map_err(reason)?
                        .file
                        .bytes
                        .clone()
                } else {
                    let doc = tab.doc.get_untracked();
                    let bytes = media
                        .embedded(&doc.bank)
                        .filter(|b| !b.is_empty())
                        .ok_or_else(|| nsh_core::t!("bnk.no-bytes"))?;
                    Arc::new(bytes.to_vec())
                };
                save_file(
                    &name,
                    &media.extension.to_ascii_uppercase(),
                    &[media.extension],
                    Arc::unwrap_or_clone(data),
                )
                .await
            }
            .await;
            self.saved(
                "EXTRACT_WEM",
                result,
                nsh_core::t!("common.extracted", name = name),
            );
        });
    }

    pub(in super::super) fn open_media(self, tab: Tab, media: MediaSummary) {
        self.open_media_as(tab, media, entry::Open::Auto);
    }

    pub(in super::super) fn open_media_as(self, tab: Tab, media: MediaSummary, mode: entry::Open) {
        if self.io.busy.get_untracked()
            || self.viewer.is_open()
            || self.discard.get_untracked().is_some()
        {
            return;
        }
        // Explicit text and hex views of a DIDX occurrence always show its actual bytes.
        if media.streamed()
            || media.prefetch && matches!(mode, entry::Open::Listen | entry::Open::Auto)
        {
            if !self.io.begin(nsh_core::t!("bnk.matching")) {
                return;
            }
            let job = self.stream_job(tab, &media);
            self.io.task(async move {
                let result = job.await;
                self.io.busy.set(false);
                self.io.status.set(None);
                match result {
                    Ok(full) => self.show_file(media.action, mode, full.file.clone()),
                    Err(error) if media.prefetch => {
                        self.io.notice(reason(error), Tone::Warning);
                        self.open_raw(tab, media, mode);
                    }
                    Err(error) => self.report("OPEN_MEDIA", Err(reason(error))),
                }
            });
        } else {
            self.open_raw(tab, media, mode)
        }
    }

    fn open_raw(self, tab: Tab, media: MediaSummary, mode: entry::Open) {
        let doc = tab.doc.get_untracked();
        let Some(bytes) = media.embedded(&doc.bank).filter(|b| !b.is_empty()) else {
            self.report("OPEN_MEDIA", Err(nsh_core::t!("bnk.no-bytes")));
            return;
        };
        let name = if media.prefetch {
            format!("{}.prefetch.wem", media.id)
        } else {
            media.title
        };
        self.show_file(media.action, mode, ToolFile::new(name, bytes.to_vec()));
    }

    fn show_file(self, hint: EntryAction, mode: entry::Open, file: ToolFile) {
        let action = mode.apply(hint).resolve(&file.bytes);
        match action {
            EntryAction::Archive => self.io.notice(nsh_core::t!("archive.nested"), Tone::Normal),
            EntryAction::Tool(kind) => {
                self.handoff.enqueue(kind, vec![file]);
                log(Tone::Normal, "OPEN_MEDIA", "Sent media to another tool");
            }
            _ => {
                let target = (hint == EntryAction::Tool(ToolKind::Wem))
                    .then_some((ToolKind::Wem, self.handoff));
                self.viewer.open_with_target(action, file, target);
            }
        }
    }
}

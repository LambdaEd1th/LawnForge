use super::*;
use wwise_bnk::media::{MediaEntry, SourceReference};

#[derive(Clone, Copy)]
pub(in super::super) enum Target {
    Media(MediaEntry),
    Object(SourceReference),
    Stream(u32),
}

impl Target {
    fn selection(self, doc: &BankDocument) -> Option<(BrowserSection, BankSelection, String)> {
        match self {
            Self::Media(entry) => {
                let payload = doc.bank.media_at(entry.location).ok()?;
                if payload.id != entry.entry.id || payload.data.len() != entry.entry.size as usize {
                    return None;
                }
                Some((
                    BrowserSection::Media,
                    BankSelection::Media(entry.location.into()),
                    format!("#{}", payload.id),
                ))
            }
            Self::Object(reference) => {
                if !doc.links.for_object(reference.object).contains(&reference) {
                    return None;
                }
                Some((
                    BrowserSection::Hierarchy,
                    BankSelection::Hierarchy {
                        chunk_index: reference.object.chunk_index,
                        object_index: reference.object.object_index,
                    },
                    format!("#{}", reference.object_id),
                ))
            }
            Self::Stream(id) => Some((
                BrowserSection::Media,
                BankSelection::Media(MediaKey::Stream(id)),
                format!("#{id}"),
            )),
        }
    }
}

impl Workspace {
    fn reveal(self, tab: Tab, target: Target) {
        let Some((section, selection, query)) = target.selection(&tab.doc.get_untracked()) else {
            self.report("LINK", Err(nsh_core::t!("bnk.gone")));
            return;
        };
        batch(|| {
            self.activate(tab);
            self.show_details.set(true);
            tab.section.set(section);
            tab.selection.set(selection);
            tab.query.set(query);
            tab.clicks.set(Clicks::default());
            tab.page.set(0);
        });
    }

    pub(in super::super) fn navigate(self, from: Tab, bank: Origin, target: Target) {
        if self.io.busy.get_untracked() {
            return;
        }
        let group = from.group;
        let index = match bank {
            Origin::Tab(id) => {
                if let Some(tab) = self.tabs.with_untracked(|tabs| {
                    tabs.iter()
                        .copied()
                        .find(|t| t.id == id && t.group.id == group.id)
                }) {
                    self.reveal(tab, target);
                }
                return;
            }
            Origin::File(index) => index,
        };
        if let Some(tab) = self.by_asset(group, index) {
            return self.reveal(tab, target);
        }
        if !self.io.begin(nsh_core::t!("bnk.reading")) {
            return;
        }
        let files = group.files.get_untracked();
        self.io.task(async move {
            let result = async {
                let name = library::leaf(files.name(index)).to_owned();
                let doc = decode_document(name, files.read(index).await?).await?;
                target
                    .selection(&doc)
                    .ok_or_else(|| nsh_core::t!("bnk.gone"))?;
                Ok::<_, String>(doc)
            }
            .await;
            self.io.busy.set(false);
            match result {
                Ok(doc) => {
                    let tab = self.append(doc, group, Some(index));
                    self.reveal(tab, target);
                }
                Err(e) => self.report("LINK", Err(e)),
            }
        });
    }
}

use std::{sync::Arc, time::Duration};

use nsh_base::{EditorApi, EditorPosition, EditorSelection};
use nsh_core::prelude::*;
use rton_editor_core::{
    INSPECTOR_QUERY_LIMIT, INSPECTOR_SOURCE_LIMIT, ValueSearchResult, WorkerDocumentSource,
    WorkerInspectRequest, WorkerInspectResponse,
};

use super::{I18n, Index, RtonTab, RtonWorkspace, Surface, rton_processing};

#[derive(Clone, PartialEq)]
pub(crate) enum InspectorSearch {
    Idle,
    Searching,
    Results(Arc<ValueSearchResult>),
    Error(String),
}

#[derive(Clone, Copy)]
pub(crate) struct InspectorState {
    pub query: Signal<String>,
    pub result: Signal<InspectorSearch>,
    pub jump_error: Signal<Option<String>>,
    generation: Signal<u64>,
    search: Stored<Option<Spawned<()>>>,
    jump: Stored<Option<Spawned<()>>>,
}

impl InspectorState {
    pub(super) fn new() -> Self {
        Self {
            query: signal(String::new()),
            result: signal(InspectorSearch::Idle),
            jump_error: signal(None),
            generation: signal(0),
            search: stored(None),
            jump: stored(None),
        }
    }

    pub(super) fn invalidate(self) {
        batch(|| {
            // Close the old stateless browser worker, not just its result.
            for task in [self.search.replace(None), self.jump.replace(None)]
                .into_iter()
                .flatten()
            {
                task.cancel();
            }
            self.generation
                .update(|generation| *generation = generation.wrapping_add(1));
            self.result.set(InspectorSearch::Idle);
            self.jump_error.set(None);
        });
    }
}

impl RtonTab {
    fn inspector_source(self) -> Result<WorkerDocumentSource, String> {
        // Avoid materializing a large piece table on the UI thread only
        // to reject it at the worker boundary.
        if self.hex.current.with_untracked(|bytes| {
            bytes
                .as_ref()
                .is_some_and(|bytes| bytes.len() > INSPECTOR_SOURCE_LIMIT)
        }) {
            return Err("Inspector search supports sources up to 32 MiB".into());
        }
        self.source()
    }

    pub(crate) fn search_inspector(self, query: String) {
        let query = query
            .chars()
            .take(INSPECTOR_QUERY_LIMIT)
            .collect::<String>();
        let inspector = self.inspector;
        batch(|| {
            inspector.invalidate();
            inspector.query.set(query.clone());
            if query.trim().is_empty() || self.index.with_untracked(Option::is_none) {
                return;
            }
            inspector.result.set(InspectorSearch::Searching);
            let generation = inspector.generation.get_untracked();
            let task = self.owner.run(|| {
                spawn(async move {
                    timer(Duration::from_millis(180)).await;
                    if !self.owner.is_live() || inspector.generation.get_untracked() != generation {
                        return;
                    }
                    let result = match self.inspector_source() {
                        Ok(source) => {
                            rton_processing::inspect(WorkerInspectRequest::Search { source, query })
                                .await
                        }
                        Err(error) => Err(error),
                    };
                    if self.owner.is_live() && inspector.generation.get_untracked() == generation {
                        inspector.result.set(match result {
                            Ok(WorkerInspectResponse::Search(result)) => {
                                InspectorSearch::Results(Arc::new(result))
                            }
                            Ok(_) => {
                                InspectorSearch::Error("Unexpected RTON inspector response".into())
                            }
                            Err(error) => InspectorSearch::Error(error),
                        });
                    }
                })
            });
            inspector.search.replace(Some(task));
        });
    }

    pub(super) fn install_index(self, index: Index) {
        batch(|| {
            self.index.set(Some(Arc::new(index)));
            self.search_inspector(self.inspector.query.get_untracked());
        });
    }
}

impl RtonWorkspace {
    pub(crate) fn jump_from_inspector(self, tab: RtonTab, path: String, i18n: I18n) {
        if self.active.get_untracked() != Some(tab)
            || !self.index_open.get_untracked()
            || tab.index.with_untracked(Option::is_none)
        {
            return;
        }
        let Some(format) = tab.surface.with_untracked(Surface::mode).text_format() else {
            return;
        };
        let Some(editor) = tab.editor.api::<EditorApi>() else {
            return;
        };
        let inspector = tab.inspector;
        inspector.jump_error.set(None);
        if let Some(task) = inspector.jump.replace(None) {
            task.cancel();
        }
        let generation = inspector.generation.get_untracked();
        let text = editor.value();
        let task = tab.owner.run(|| {
            spawn(async move {
                let result = rton_processing::inspect(WorkerInspectRequest::LocateText {
                    text,
                    format,
                    path,
                })
                .await;
                if !tab.owner.is_live()
                    || inspector.generation.get_untracked() != generation
                    || self.active.get_untracked() != Some(tab)
                    || !self.index_open.get_untracked()
                {
                    return;
                }
                let position = match result {
                    Ok(WorkerInspectResponse::LocateText(Some(position))) => position,
                    Ok(_) => {
                        inspector
                            .jump_error
                            .set(Some(i18n.t("status-text-line-not-found")));
                        return;
                    }
                    Err(error) => {
                        inspector.jump_error.set(Some(error));
                        return;
                    }
                };
                let Ok(line) = u32::try_from(position.line.saturating_sub(1)) else {
                    return;
                };
                let Ok(column) = u32::try_from(position.utf16_column) else {
                    return;
                };
                self.index_open.set(false);
                self.notice(
                    i18n.t_args("status-jumped-line", &[("line", position.line.to_string())]),
                    false,
                );
                after_answer(move || {
                    if tab.owner.is_live()
                        && inspector.generation.get_untracked() == generation
                        && self.active.get_untracked() == Some(tab)
                        && !self.index_open.get_untracked()
                        && let Some(editor) = tab.editor.api::<EditorApi>()
                    {
                        editor.set_selections(vec![EditorSelection::caret(EditorPosition::new(
                            line, column,
                        ))]);
                        editor.focus();
                    }
                });
            })
        });
        inspector.jump.replace(Some(task));
    }
}

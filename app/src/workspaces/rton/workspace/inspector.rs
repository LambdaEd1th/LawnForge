use std::{collections::HashSet, sync::Arc, time::Duration};

use nsh_base::{EditorApi, EditorPosition, EditorSelection};
use nsh_core::prelude::*;
use rton_editor_core::{
    INSPECTOR_EXPANDED_PATH_LIMIT, INSPECTOR_PATH_LIMIT, INSPECTOR_QUERY_LIMIT,
    INSPECTOR_SOURCE_LIMIT, ValueSearchResult, WorkerDocumentSource, WorkerInspectRequest,
    WorkerInspectResponse,
};

use super::{
    I18n, Index, RtonTab, RtonWorkspace, inspector_properties::InspectorOutput, processing,
};

#[derive(Clone, PartialEq)]
pub(crate) enum InspectorSearch {
    Idle,
    Searching,
    Results(Arc<ValueSearchResult>),
    Error(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum InspectorSection {
    Structure,
    Properties,
}

#[derive(Clone, Copy)]
pub(crate) struct InspectorState {
    pub section: Signal<InspectorSection>,
    pub query: Signal<String>,
    pub result: Signal<InspectorSearch>,
    pub jump_error: Signal<Option<String>>,
    pub expanded: Signal<HashSet<String>>,
    pub selected_path: Signal<String>,
    pub tree_pending: Signal<bool>,
    pub tree_error: Signal<Option<String>>,
    pub(super) output: InspectorOutput,
    applied: Stored<HashSet<String>>,
    tree_generation: Signal<u64>,
    tree: Stored<Option<Spawned<()>>>,
    generation: Signal<u64>,
    search: Stored<Option<Spawned<()>>>,
    jump: Stored<Option<Spawned<()>>>,
}

impl InspectorState {
    pub(super) fn new() -> Self {
        Self {
            section: signal(InspectorSection::Structure),
            query: signal(String::new()),
            result: signal(InspectorSearch::Idle),
            jump_error: signal(None),
            expanded: signal(root_expansion()),
            selected_path: signal("$".into()),
            tree_pending: signal(false),
            tree_error: signal(None),
            output: InspectorOutput::new(),
            applied: stored(root_expansion()),
            tree_generation: signal(0),
            tree: stored(None),
            generation: signal(0),
            search: stored(None),
            jump: stored(None),
        }
    }

    pub(super) fn invalidate(self) {
        batch(|| {
            self.invalidate_search();
            self.reset_tree();
            self.output.clear();
        });
    }

    fn reset_tree(self) {
        if let Some(task) = self.tree.replace(None) {
            task.cancel();
        }
        self.tree_generation
            .update(|value| *value = value.wrapping_add(1));
        self.applied.replace(root_expansion());
        self.expanded.set(root_expansion());
        self.selected_path.set("$".into());
        self.tree_pending.set(false);
        self.tree_error.set(None);
    }

    fn invalidate_search(self) {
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

fn root_expansion() -> HashSet<String> {
    HashSet::from(["$".into()])
}

impl RtonTab {
    pub(super) fn inspector_source(self) -> Result<WorkerDocumentSource, String> {
        // Check length before making an owned snapshot of the rope or piece table.
        if self.text_byte_count.get_untracked() > INSPECTOR_SOURCE_LIMIT
            || self.hex.current.with_untracked(|bytes| {
                bytes
                    .as_ref()
                    .is_some_and(|bytes| bytes.len() > INSPECTOR_SOURCE_LIMIT)
            })
        {
            return Err("Inspector supports sources up to 32 MiB".into());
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
            inspector.invalidate_search();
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
                            processing::inspect(WorkerInspectRequest::Search { source, query })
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
            self.inspector.reset_tree();
            self.index.set(Some(Arc::new(index)));
            self.search_inspector(self.inspector.query.get_untracked());
        });
    }

    pub(crate) fn toggle_inspector_path(self, path: String) {
        let inspector = self.inspector;
        if path.len() > INSPECTOR_PATH_LIMIT
            || !self.index.with_untracked(|index| {
                index.as_ref().is_some_and(|index| {
                    index
                        .rows
                        .rows
                        .iter()
                        .any(|row| row.path == path && row.child_count != 0)
                })
            })
        {
            return;
        }
        let mut expanded = inspector.expanded.get_untracked();
        if !expanded.remove(&path) {
            if expanded.len() >= INSPECTOR_EXPANDED_PATH_LIMIT {
                inspector
                    .tree_error
                    .set(Some("Too many expanded RTON paths".into()));
                return;
            }
            expanded.insert(path);
        }
        batch(|| {
            inspector.expanded.set(expanded);
            inspector.tree_error.set(None);
            if inspector.tree.with(|task| task.is_some()) {
                return;
            }
            inspector.tree_pending.set(true);
            let generation = inspector.tree_generation.get_untracked();
            let task = self
                .owner
                .run(|| spawn(self.project_inspector_tree(generation)));
            inspector.tree.replace(Some(task));
        });
    }

    async fn project_inspector_tree(self, generation: u64) {
        let inspector = self.inspector;
        let is_current =
            || self.owner.is_live() && inspector.tree_generation.get_untracked() == generation;

        // One background job per tab. Fold quick toggles into the latest
        // expansion set rather than copying the source and parsing for each click.
        timer(Duration::from_millis(45)).await;
        while is_current() {
            let expanded = inspector.expanded.get_untracked();
            if inspector.applied.with(|applied| *applied == expanded) {
                break;
            }
            let stats = self
                .index
                .with_untracked(|index| index.as_ref().map(|index| index.stats.clone()));
            let Some(stats) = stats else {
                break;
            };
            let result = match self.inspector_source() {
                Ok(source) => {
                    processing::inspect(WorkerInspectRequest::Tree {
                        source,
                        expanded_paths: expanded.iter().cloned().collect(),
                    })
                    .await
                }
                Err(error) => Err(error),
            };
            if !is_current() {
                return;
            }
            if inspector
                .expanded
                .with_untracked(|latest| *latest != expanded)
            {
                continue;
            }
            batch(|| match result {
                Ok(WorkerInspectResponse::Tree(rows)) => {
                    inspector.applied.replace(expanded);
                    self.index.set(Some(Arc::new(Index { stats, rows })));
                }
                error => {
                    inspector
                        .expanded
                        .set(inspector.applied.with(|applied| applied.clone()));
                    inspector.tree_error.set(Some(
                        error
                            .err()
                            .unwrap_or_else(|| "Unexpected RTON inspector response".into()),
                    ));
                }
            });
            break;
        }
        if is_current() {
            inspector.tree.replace(None);
            inspector.tree_pending.set(false);
        }
    }
}

impl RtonWorkspace {
    pub(crate) fn jump_from_inspector(
        self,
        tab: RtonTab,
        path: String,
        i18n: I18n,
        panel_owner: Owner,
        docked: bool,
    ) {
        if !panel_owner.is_live()
            || self.active.get_untracked() != Some(tab)
            || (!docked && !self.inspector_sheet_open.get_untracked())
            || tab.index.with_untracked(Option::is_none)
        {
            return;
        }
        let inspector = tab.inspector;
        inspector.selected_path.set(path.clone());
        inspector.jump_error.set(None);
        if let Some(task) = inspector.jump.replace(None) {
            task.cancel();
        }
        let generation = inspector.generation.get_untracked();
        // A jump belongs to this visit to the panel, not the next time it
        // opens. Disposing the panel also cancels its in-flight Worker.
        let task = panel_owner.run(|| {
            spawn(async move {
                let is_current = || {
                    panel_owner.is_live()
                        && tab.owner.is_live()
                        && (docked || self.inspector_sheet_open.get_untracked())
                        && inspector.generation.get_untracked() == generation
                        && self.active.get_untracked() == Some(tab)
                };
                if !is_current() {
                    return;
                }
                let (request, not_found) = match tab.inspector_source() {
                    Ok(
                        WorkerDocumentSource::Text { text, format }
                        | WorkerDocumentSource::EditedText { text, format, .. },
                    ) => (
                        WorkerInspectRequest::LocateText { text, format, path },
                        "status-text-line-not-found",
                    ),
                    Ok(WorkerDocumentSource::RtonBytes(bytes)) => (
                        WorkerInspectRequest::LocateBytes { bytes, path },
                        "status-offset-not-found",
                    ),
                    Err(error) => {
                        inspector.jump.replace(None);
                        inspector.jump_error.set(Some(error));
                        return;
                    }
                };
                let result = processing::inspect(request).await;
                if !is_current() {
                    return;
                }
                inspector.jump.replace(None);
                // Keep focus in a sheet and resume editing after a docked jump.
                match result {
                    Ok(WorkerInspectResponse::LocateText(Some(position))) => {
                        let Ok(line) = u32::try_from(position.line.saturating_sub(1)) else {
                            return;
                        };
                        let Ok(column) = u32::try_from(position.utf16_column) else {
                            return;
                        };
                        if let Some(editor) = tab.editor.api::<EditorApi>() {
                            editor.set_selections(vec![EditorSelection::caret(
                                EditorPosition::new(line, column),
                            )]);
                            if docked {
                                editor.focus();
                            }
                        }
                        self.notice(
                            i18n.t_args(
                                "status-jumped-line",
                                &[("line", position.line.to_string())],
                            ),
                            false,
                        );
                    }
                    Ok(WorkerInspectResponse::LocateBytes(Some(offset))) => {
                        tab.hex.jump_to.set(Some(offset));
                        self.notice(
                            i18n.t_args(
                                "status-jumped-offset",
                                &[("offset", format!("{offset:X}"))],
                            ),
                            false,
                        );
                    }
                    Ok(_) => inspector.jump_error.set(Some(i18n.t(not_found))),
                    Err(error) => {
                        inspector.jump_error.set(Some(error));
                    }
                }
            })
        });
        inspector.jump.replace(Some(task));
    }
}

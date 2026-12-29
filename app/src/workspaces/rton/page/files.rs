//! The RTON file list shows staged files and open tabs in the same tree.
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    rc::Rc,
};

use nsh_base::{CheckboxElement, SelectValue, Tree, TreeApi, TreeEntry, TreeItem, tree};
use nsh_core::{Checked, element::ImageSrc, keymap::Keystroke, overlay::Placement, prelude::*};
use rton_editor_core::BatchExportMode;

use super::{CLOSE, I18n, Palette, button, card, control, icon, label, sheet_header_card, studio};
use crate::ui::{
    expressive::{self, Edge},
    form, output,
    panels::Splitter,
    workspace,
};
use crate::workspaces::rton::{
    MONO_FONT_FAMILY,
    workspace::{FileListItem, FileListKey, RtonWorkspace},
};

mod projection;
use projection::{
    Row, compact_height, file_row_key, in_folder, matches_query, tree_items, tree_rows,
};
mod rows;
use rows::row_view;
mod toolbar;
use toolbar::{batch_status, exports, search, selection_actions, selection_summary, toolbar};

const ROW_HEIGHT: f32 = 54.0;
const COMPACT_CHROME_HEIGHT: f32 = 232.5;
const EMPTY_HEIGHT: f32 = 44.0;
const SHEET_HEIGHT_CAP: f32 = 640.0;
const MAX_TREE_FOLDER_DEPTH: usize = 64;
const SEARCH: &str = "M21 21l-4.3-4.3M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0Z";
const SELECT_ALL: &str = "m3 12 3 3 6-6m-1 6 2 2 8-9";
const SELECT_NONE: &str = "M5 5h14v14H5z";

#[derive(Clone, Copy)]
pub(super) struct Panel {
    query: Signal<String>,
    collapsed: Signal<HashSet<String>>,
    cursor: Signal<Option<SharedString>>,
}

impl Panel {
    pub(super) fn new() -> Self {
        Self {
            query: signal(String::new()),
            collapsed: signal(HashSet::new()),
            cursor: signal(None),
        }
    }

    fn toggle_folder(self, path: &str) {
        let expanded = self
            .collapsed
            .with_untracked(|collapsed| collapsed.contains(path));
        self.set_folder_expanded(path, expanded);
    }

    fn set_folder_expanded(self, path: &str, expanded: bool) {
        self.collapsed.update(|collapsed| {
            if expanded {
                collapsed.remove(path);
            } else {
                collapsed.insert(path.to_owned());
            }
        });
    }
}

#[derive(Clone, Copy)]
struct List {
    state: RtonWorkspace,
    panel: Panel,
    items: Memo<Vec<FileListItem>>,
    filtered: Memo<Vec<FileListItem>>,
}

impl List {
    fn folder_keys(self, folder: &str, matching_only: bool) -> Vec<FileListKey> {
        let source = if matching_only {
            self.filtered
        } else {
            self.items
        };
        source.with_untracked(|items| {
            items
                .iter()
                .filter(|item| in_folder(&item.path, folder))
                .map(|item| item.key)
                .collect()
        })
    }

    fn select_visible(self, selected: bool) {
        let keys = self
            .filtered
            .with_untracked(|items| items.iter().map(|item| item.key).collect());
        self.state.select_files(keys, selected);
    }
}

// Keep projections outside the appearance and geometry bindings. A resize
// must not recycle the Tree, replace its viewport or interrupt a search.
#[derive(Clone, Copy)]
struct FileTree {
    list: List,
    rows: Memo<Rc<Vec<Row>>>,
    projected_rows: Memo<Rc<Vec<Row>>>,
    has_rows: Memo<bool>,
    nodes: Memo<Vec<TreeItem>>,
    by_id: Memo<HashMap<SharedString, Row>>,
}

impl FileTree {
    fn new(state: RtonWorkspace, panel: Panel, locale: Signal<&'static str>) -> Self {
        let items = computed(move || state.file_list(I18n::new(locale.get())));
        let needle = computed(move || panel.query.with(|text| text.trim().to_lowercase()));
        let filtered = computed(move || {
            needle.with(|needle| {
                items.with(|items| {
                    items
                        .iter()
                        .filter(|item| matches_query(item, needle))
                        .cloned()
                        .collect::<Vec<_>>()
                })
            })
        });
        let rows = computed(move || {
            filtered.with(|items| {
                state
                    .file_selection
                    .with(|selected| Rc::new(tree_rows(items, selected, &HashSet::new())))
            })
        });
        let has_rows = computed(move || rows.with(|rows| !rows.is_empty()));
        let projected_rows = {
            let last = RefCell::new(Rc::new(Vec::new()));
            computed(move || {
                // In NSH 0.7, changing an existing Tree from a nonempty
                // projection to zero rows can retire an expanded row's owner
                // before the Tree finishes reading its memo. Retain its last
                // projection only while the Tree is invisible and unfocusable.
                rows.with(|rows| {
                    if !rows.is_empty() {
                        last.replace(rows.clone());
                    }
                    last.borrow().clone()
                })
            })
        };
        let nodes = computed(move || projected_rows.with(|rows| tree_items(rows)));
        let by_id = computed(move || {
            projected_rows.with(|rows| {
                rows.iter()
                    .map(|row| (row.key(), row.clone()))
                    .collect::<HashMap<_, _>>()
            })
        });
        let list = List {
            state,
            panel,
            items,
            filtered,
        };

        Self {
            list,
            rows,
            projected_rows,
            has_rows,
            nodes,
            by_id,
        }
    }

    // Let the viewport settle after opening a sheet or adding the first
    // document's controls. Reveal the active file without taking focus,
    // expanding collapsed folders or overriding the filter.
    fn follow_active(self, tree: ComponentRef<Tree>) {
        let list = self.list;
        effect(move || {
            let Some(tab) = list.state.active.get() else {
                return;
            };
            drop(spawn(async move {
                // NSH estimates the extent of offscreen rows. Once it mounts
                // the target, use the measured row height to finish scrolling.
                for pass in 0..2 {
                    next_frame().await;
                    if list.state.active.get_untracked() != Some(tab) {
                        return;
                    }
                    let id = list.filtered.with_untracked(|items| {
                        let file = items.iter().find(|item| item.active)?;
                        let hidden = list.panel.collapsed.with_untracked(|closed| {
                            closed.iter().any(|folder| in_folder(&file.path, folder))
                        });
                        (!hidden).then(|| file_row_key(file.key))
                    });
                    let (Some(id), Some(api)) = (id, tree.api::<TreeApi>()) else {
                        return;
                    };
                    if pass == 0 {
                        list.panel.cursor.set(Some(id.clone()));
                    } else if list.panel.cursor.get_untracked().as_ref() != Some(&id) {
                        return;
                    }
                    api.reveal_item(id.to_string());
                }
            }));
        });
    }

    fn rail(self, palette: Palette, i18n: I18n) -> View {
        let Self {
            list,
            projected_rows,
            has_rows,
            nodes,
            by_id,
            ..
        } = self;
        let List { state, panel, .. } = list;
        let tree_ref = component_ref::<Tree>();
        self.follow_active(tree_ref);
        view()
            .rounded(px(16.0))
            .test_id("rton-files-rail")
            .min_w(px(0.0))
            .bg(rgb(palette.control))
            .relative()
            .flex_1()
            .min_h(px(0.0))
            .overflow_hidden()
            .child(when(
                move || !has_rows.get(),
                move || {
                    card(palette, 4.0)
                        .test_id("rton-files-empty")
                        // Showing a message must not resize the
                        // scroller while it drops its old rows.
                        .absolute()
                        .left(px(9.0))
                        .right(px(9.0))
                        .top(px(9.0))
                        .pointer_events(PointerEvents::None)
                        .h(px(EMPTY_HEIGHT))
                        .justify_center()
                        .px(px(12.0))
                        .bg(rgb(palette.control))
                        .child(dynamic(move || {
                            label(
                                if list.panel.query.with(|query| query.trim().is_empty()) {
                                    i18n.t("common-no-file")
                                } else {
                                    i18n.t("file-list-no-matches")
                                },
                                12.0,
                                400,
                                palette.muted,
                            )
                            .line_height(px(18.0))
                        }))
                },
            ))
            .child(
                tree()
                    .test_id("rton-files")
                    .component_ref(&tree_ref)
                    // Also exclude the retained rows from the
                    // Web modal's explicit Tab-stop cycle.
                    .disabled(move || !has_rows.get())
                    .style_when(move || !has_rows.get(), |style| style.invisible())
                    .accessibility_label(SharedString::from(i18n.t("file-list-loaded-files")))
                    .items(move || nodes.get())
                    .expanded(move || {
                        Some(projected_rows.with(|rows| {
                            panel.collapsed.with(|collapsed| {
                                rows.iter()
                                    .filter_map(|row| match row {
                                        Row::Folder { path, .. } if !collapsed.contains(path) => {
                                            Some(row.key())
                                        }
                                        _ => None,
                                    })
                                    .collect::<Vec<_>>()
                            })
                        }))
                    })
                    .selected(move || {
                        SelectValue::Controlled(
                            panel
                                .cursor
                                .get()
                                .filter(|id| by_id.with(|rows| rows.contains_key(id)))
                                .or_else(|| {
                                    projected_rows.with(|rows| {
                                        rows.iter().find_map(|row| match row {
                                            Row::File { item, .. } if item.active => {
                                                Some(row.key())
                                            }
                                            _ => None,
                                        })
                                    })
                                }),
                        )
                    })
                    .on_selected_change(move |id: &SharedString| panel.cursor.set(Some(id.clone())))
                    .on_expand(move |id: &SharedString| {
                        if let Some(path) = id.as_str().strip_prefix("folder:") {
                            panel.set_folder_expanded(path, true);
                        }
                    })
                    .on_collapse(move |id: &SharedString| {
                        if let Some(path) = id.as_str().strip_prefix("folder:") {
                            panel.set_folder_expanded(path, false);
                        }
                    })
                    .on_action(move |id: &SharedString| {
                        if !has_rows.get_untracked() {
                            return;
                        }
                        let key = by_id.with_untracked(|rows| match rows.get(id) {
                            Some(Row::File { item, .. }) => Some(item.key),
                            _ => None,
                        });
                        if let Some(key) = key {
                            state.open_list_item(key, i18n);
                        }
                    })
                    .render_item(move |entry: &TreeEntry| {
                        let key = entry.id.clone();
                        let row = computed(move || by_id.with(|rows| rows.get(&key).cloned()));
                        dynamic(move || {
                            row.get()
                                .map_or_else(view, |row| row_view(list, row, palette, i18n))
                        })
                    })
                    .list_style(|style| style.p(px(9.0)))
                    .flex_1()
                    .min_h(px(0.0)),
            )
    }
}

pub(super) fn dock(
    state: RtonWorkspace,
    panel: Panel,
    locale: Signal<&'static str>,
    open: Signal<bool>,
    splitter: Splitter,
) -> impl IntoElement {
    let tree = FileTree::new(state, panel, locale);
    let list = tree.list;
    dynamic(move || {
        let p = Palette::current();
        let i18n = I18n::new(locale.get());
        let title = i18n.t("file-list-title");
        studio::surface(p)
            .test_id("rton-file-dock")
            .role(AccessibilityRole::Group)
            .label(title.clone())
            .w(move || px(splitter.width()))
            .flex_shrink_0()
            .p(px(14.0))
            .gap(px(12.0))
            .style_when(|| window().height.0 < 680.0, |s| s.p(px(10.0)).gap(px(6.0)))
            .child(
                view()
                    .test_id("rton-files-header")
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(40.0))
                    .flex_shrink_0()
                    .child(studio::heading(p, workspace::FOLDER, title))
                    .child(
                        studio::icon_action(p, i18n.t("file-list-close"), CLOSE, move || {
                            open.set(false)
                        })
                        .test_id("rton-files-close"),
                    ),
            )
            .child(search(list, p, i18n, open, 42.0))
            .child(tree.rail(p, i18n))
            .child(batch_status(state, p, i18n))
            .child(
                view()
                    .gap(px(8.0))
                    .flex_shrink_0()
                    .child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(selection_summary(list, p, i18n)),
                            )
                            .child(selection_actions(list, p, i18n, true, element_ref())),
                    )
                    .child(
                        view()
                            .p(px(4.0))
                            .bg(rgb(p.control))
                            .rounded(px(22.0))
                            .child(exports(state, p, i18n)),
                    ),
            )
    })
}

pub(super) fn sheet(
    state: RtonWorkspace,
    panel: Panel,
    width: Memo<f32>,
    locale: Signal<&'static str>,
) -> impl IntoElement {
    #[cfg(target_arch = "wasm32")]
    crate::ui::dialog::web_focus::scoped_tabs("[data-testid='rton-file-sheet']");
    let motion = crate::sheet_motion::SheetMotion::open(if width.get_untracked() <= 720.0 {
        crate::sheet_motion::Edge::Bottom
    } else {
        crate::sheet_motion::Edge::Left
    });
    let tree = FileTree::new(state, panel, locale);
    let list = tree.list;
    let rows = tree.rows;
    let filtered = list.filtered;
    let desired_height = computed(move || {
        let natural = rows.with(|rows| panel.collapsed.with(|closed| compact_height(rows, closed)));
        let feedback = if state.batch_progress.with(Option::is_some) {
            61.0
        } else if state.file_list_feedback().is_some() {
            25.0
        } else {
            0.0
        };
        (natural + feedback).min(SHEET_HEIGHT_CAP)
    });
    let sheet_height = signal(desired_height.get_untracked());
    effect(move || {
        let height = desired_height.get();
        if sheet_height.get_untracked() != height {
            // Commit the Tree's new keyed rows before resizing its viewport,
            // keeping viewport measurement separate from recycling rows.
            after_answer(move || sheet_height.set(desired_height.get_untracked()));
        }
    });
    dynamic(move || {
        let palette = Palette::current();
        let i18n = I18n::new(locale.get());
        let width = width.get();
        let viewport = untracked(window);
        let compact = width <= 720.0;
        let [left, top] = crate::shell::workspace_origin(viewport.width.0, width);
        let sheet_ref = element_ref();
        let select_all = element_ref();
        let dismiss = move || state.files_sheet_open.set(false);
        let enter_sheet = move || {
            if filtered.with_untracked(Vec::is_empty) || state.busy.get_untracked() {
                sheet_ref.focus();
            } else {
                select_all.focus();
            }
        };
        let was_confirming = std::cell::Cell::new(false);
        effect(move || {
            let confirming = state.pending_file_removal.with(Option::is_some);
            if was_confirming.replace(confirming) && !confirming {
                after_answer(enter_sheet);
            }
        });
        let sheet = crate::ui::expressive::sheet(palette)
            .bind_motion(&motion.panel)
            .test_id("rton-file-sheet")
            .element_ref(&sheet_ref)
            .focusable(true)
            .absolute()
            .left_0()
            .bottom_0()
            .rounded(px(28.0))
            .style_with(move |style| {
                if compact {
                    style
                        .w_full()
                        .h(move || px(sheet_height.get()))
                        .max_h(percentage(0.78))
                        .rounded_b(px(0.0))
                        .pt(px(9.0))
                } else {
                    style
                        .top_0()
                        .w(px((width - 44.0).clamp(0.0, 390.0)))
                        .rounded_l(px(0.0))
                }
            })
            .child(compact.then(|| {
                // The original grip was a visual affordance only.
                view()
                    .test_id("rton-file-sheet-grabber")
                    .self_center()
                    .w(px(38.0))
                    .h(px(4.0))
                    .mb(px(2.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(rgb(palette.faint))
            }))
            .child(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .p(px(17.0))
                    .gap(px(10.0))
                    .child(toolbar(list, palette, i18n, width <= 640.0, select_all))
                    .child(search(list, palette, i18n, state.files_sheet_open, 38.0))
                    .child(tree.rail(palette, i18n))
                    .child(batch_status(state, palette, i18n)),
            );
        crate::ui::dialog::workspace_modal()
            .animation(ModalAnimation::None)
            .pointer_events(PointerEvents::Auto)
            .role(AccessibilityRole::Dialog)
            .label(i18n.t("file-list-title"))
            .capture_keys(KeyCapture::keys(
                Keystroke::parse_with("escape", false).ok(),
            ))
            .close_on_escape(true)
            .on_cancel(dismiss)
            .auto_focus(false)
            .on_open(enter_sheet)
            .child(
                view()
                    .absolute()
                    .left(px(left))
                    .right(px(if compact { 0.0 } else { 12.0 }))
                    .top(px(top))
                    .bottom(px(if compact { 7.0 } else { 12.0 }))
                    .child(
                        view()
                            .bind_motion(&motion.backdrop)
                            .test_id("rton-file-sheet-backdrop")
                            .absolute()
                            .inset_0()
                            .bg(crate::ui::dialog::scrim())
                            .rounded(px(16.0))
                            .role(AccessibilityRole::Button)
                            .label(i18n.t("toolbar-close-menu"))
                            .focusable(false)
                            .on_press(dismiss),
                    )
                    .child(sheet),
            )
    })
}

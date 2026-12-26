//! The RTON file list shows staged files and open tabs in the same tree.
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    rc::Rc,
};

use nsh_base::{
    CheckboxElement, SelectValue, TreeEntry, TreeItem, checkbox as nsh_checkbox, input, tooltip,
    tree,
};
use nsh_core::{Checked, element::ImageSrc, keymap::Keystroke, overlay::Placement, prelude::*};
use rton_editor_core::BatchExportMode;

use super::{CLOSE, I18n, Palette, button, card, control, icon, label, sheet_header_card, unsaved};
use crate::workspaces::rton::{
    MONO_FONT_FAMILY,
    workspace::{FileListItem, FileListKey, RtonWorkspace},
};

const ROW_HEIGHT: f32 = 54.0;
const COMPACT_CHROME_HEIGHT: f32 = 232.5;
const EMPTY_HEIGHT: f32 = 44.0;
const SHEET_HEIGHT_CAP: f32 = 640.0;
const MAX_TREE_FOLDER_DEPTH: usize = 64;
const FILE_ARCHIVE: &str = "M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z M14 2v6h6 M10 12v-1 M10 15v-1 M10 18h2";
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

#[derive(Clone, PartialEq)]
enum Row {
    Folder {
        name: String,
        path: String,
        depth: usize,
        count: usize,
        selected: usize,
        collapsed: bool,
    },
    File {
        item: FileListItem,
        name: String,
        depth: usize,
        selected: bool,
    },
}

impl Row {
    fn key(&self) -> SharedString {
        match self {
            Self::Folder { path, .. } => format!("folder:{path}").into(),
            Self::File { item, .. } => file_row_key(item.key),
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Folder { name, .. } | Self::File { name, .. } => name,
        }
    }

    fn depth(&self) -> usize {
        match self {
            Self::Folder { depth, .. } | Self::File { depth, .. } => *depth,
        }
    }
}

fn file_row_key(key: FileListKey) -> SharedString {
    match key {
        FileListKey::File(id) => format!("file:{id}").into(),
        FileListKey::Tab(id) => format!("tab:{id}").into(),
    }
}

/// Flat arena avoids recursion through paths supplied by a dropped folder.
#[derive(Default)]
struct Directory {
    path: String,
    children: BTreeMap<(String, String), usize>,
    files: Vec<(String, FileListItem)>,
    count: usize,
    selected: usize,
}

fn path_parts(path: &str) -> impl Iterator<Item = &str> {
    path.split(['/', '\\']).filter(|part| !part.is_empty())
}

fn in_folder(path: &str, folder: &str) -> bool {
    let mut parts = path_parts(path);
    path_parts(folder).all(|part| parts.next() == Some(part)) && parts.next().is_some()
}

fn matches_query(item: &FileListItem, needle: &str) -> bool {
    needle.is_empty()
        || item.path.to_lowercase().contains(needle)
        || item.detail.to_lowercase().contains(needle)
}

fn tree_rows(
    items: &[FileListItem],
    selected: &HashSet<FileListKey>,
    collapsed: &HashSet<String>,
) -> Vec<Row> {
    let mut directories = vec![Directory::default()];
    for item in items {
        let mut parts = path_parts(&item.path).peekable();
        let mut directory = 0;
        let mut depth = 0;
        while let Some(part) = parts.next() {
            if parts.peek().is_none() || depth == MAX_TREE_FOLDER_DEPTH {
                // NSH flattens nested items recursively. Keep unusual dropped
                // paths accessible as files without making a deep widget tree.
                let name = std::iter::once(part)
                    .chain(parts)
                    .collect::<Vec<_>>()
                    .join("/");
                directories[directory].files.push((name, item.clone()));
                break;
            }
            let key = (part.to_lowercase(), part.to_owned());
            let child = if let Some(child) = directories[directory].children.get(&key) {
                *child
            } else {
                let child = directories.len();
                let parent = &directories[directory].path;
                let path = if parent.is_empty() {
                    part.to_owned()
                } else {
                    format!("{parent}/{part}")
                };
                directories.push(Directory {
                    path,
                    ..Directory::default()
                });
                directories[directory].children.insert(key, child);
                child
            };
            directory = child;
            depth += 1;
            directories[directory].count += 1;
            directories[directory].selected += usize::from(selected.contains(&item.key));
        }
    }
    for directory in &mut directories {
        directory
            .files
            .sort_by_cached_key(|(name, _)| name.to_lowercase());
    }

    enum Visit<'a> {
        Folder(&'a str, usize, usize),
        File(&'a str, &'a FileListItem, usize),
    }
    fn push_children<'a>(queue: &mut Vec<Visit<'a>>, directory: &'a Directory, depth: usize) {
        queue.extend(
            directory
                .files
                .iter()
                .rev()
                .map(|(name, item)| Visit::File(name, item, depth)),
        );
        queue.extend(
            directory
                .children
                .iter()
                .rev()
                .map(|((_, name), &child)| Visit::Folder(name, child, depth)),
        );
    }

    let mut queue = Vec::new();
    push_children(&mut queue, &directories[0], 0);
    let mut rows = Vec::new();
    while let Some(row) = queue.pop() {
        match row {
            Visit::Folder(name, child, depth) => {
                let folder = &directories[child];
                let closed = collapsed.contains(&folder.path);
                rows.push(Row::Folder {
                    name: name.to_owned(),
                    path: folder.path.clone(),
                    depth,
                    count: folder.count,
                    selected: folder.selected,
                    collapsed: closed,
                });
                if !closed {
                    push_children(&mut queue, folder, depth + 1);
                }
            }
            Visit::File(name, item, depth) => rows.push(Row::File {
                item: item.clone(),
                name: name.to_owned(),
                depth,
                selected: selected.contains(&item.key),
            }),
        }
    }
    rows
}

fn tree_items(rows: &[Row]) -> Vec<TreeItem> {
    fn level(rows: &[Row], next: &mut usize, depth: usize) -> Vec<TreeItem> {
        let mut items = Vec::new();
        while let Some(row) = rows.get(*next).filter(|row| row.depth() == depth) {
            *next += 1;
            let item = TreeItem::new(row.key(), row.name().to_owned());
            items.push(if matches!(row, Row::Folder { .. }) {
                item.children(level(rows, next, depth + 1))
            } else {
                item
            });
        }
        items
    }
    level(rows, &mut 0, 0)
}

/// The native Tree needs the complete projection to expand folders. Size the
/// compact drawer from the visible preorder rows without replacing that tree.
fn compact_height(rows: &[Row], collapsed: &HashSet<String>) -> f32 {
    if rows.is_empty() {
        return COMPACT_CHROME_HEIGHT + EMPTY_HEIGHT;
    }
    let mut hidden_below = None;
    let mut height = COMPACT_CHROME_HEIGHT;
    for row in rows {
        let depth = row.depth();
        if hidden_below.is_some_and(|folder_depth| depth > folder_depth) {
            continue;
        }
        hidden_below = match row {
            Row::Folder { path, .. } if collapsed.contains(path) => Some(depth),
            _ => None,
        };
        height += ROW_HEIGHT;
        if height >= SHEET_HEIGHT_CAP {
            return SHEET_HEIGHT_CAP;
        }
    }
    height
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

pub(super) fn panel(
    state: RtonWorkspace,
    panel: Panel,
    width: Memo<f32>,
    locale: Signal<&'static str>,
) -> impl IntoElement {
    let confirmation_compact = computed(move || width.get() <= 640.0);
    #[cfg(target_arch = "wasm32")]
    let _tab_scope = stored(web_tab_scope::TabScope::install());
    let motion = crate::sheet_motion::SheetMotion::open(if width.get_untracked() <= 720.0 {
        crate::sheet_motion::Edge::Bottom
    } else {
        crate::sheet_motion::Edge::Left
    });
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
        let [left, top] = crate::shell::drawer_workspace_origin(viewport.width.0, width);
        let sheet_ref = element_ref();
        let select_all = element_ref();
        let dismiss = move || state.files_open.set(false);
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
        let sheet = view()
            .bind_motion(&motion.panel)
            .test_id("rton-file-sheet")
            .element_ref(&sheet_ref)
            .focusable(true)
            .absolute()
            .left_0()
            .bottom_0()
            .min_h(px(0.0))
            .overflow_hidden()
            .rounded(px(28.0))
            .border_1()
            .border_color(rgb(0xdddfe2).alpha(if palette.dark { 0.12 } else { 0.90 }))
            .bg(rgb(palette.card).alpha(0.72 * 0.94))
            .shadow([BoxShadow {
                offset_x: px(if compact { 0.0 } else { 24.0 }),
                offset_y: px(if compact { -24.0 } else { 0.0 }),
                blur: px(70.0),
                color: rgb(0x0a221d)
                    .alpha(if compact { 0.20 } else { 0.18 })
                    .into(),
                ..Default::default()
            }])
            .backdrop_blur(px(30.0))
            .backdrop_saturate(1.45)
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
                    .child(search(list, palette, i18n))
                    .child(
                        card(palette, 16.0)
                            .test_id("rton-files-rail")
                            .bg(rgb(palette.control).alpha(0.62))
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
                                        .left(px(8.0))
                                        .right(px(8.0))
                                        .top(px(8.0))
                                        .pointer_events(PointerEvents::None)
                                        .h(px(EMPTY_HEIGHT))
                                        .justify_center()
                                        .px(px(12.0))
                                        .bg(rgb(palette.control))
                                        .child(dynamic(move || {
                                            label(
                                                if list
                                                    .panel
                                                    .query
                                                    .with(|query| query.trim().is_empty())
                                                {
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
                                    // Also exclude the retained rows from the
                                    // Web modal's explicit Tab-stop cycle.
                                    .disabled(move || !has_rows.get())
                                    .style_when(move || !has_rows.get(), |style| style.invisible())
                                    .accessibility_label(SharedString::from(
                                        i18n.t("file-list-loaded-files"),
                                    ))
                                    .items(move || nodes.get())
                                    .expanded(move || {
                                        Some(projected_rows.with(|rows| {
                                            panel.collapsed.with(|collapsed| {
                                                rows.iter()
                                                    .filter_map(|row| match row {
                                                        Row::Folder { path, .. }
                                                            if !collapsed.contains(path) =>
                                                        {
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
                                                .filter(|id| {
                                                    by_id.with(|rows| rows.contains_key(id))
                                                })
                                                .or_else(|| {
                                                    projected_rows.with(|rows| {
                                                        rows.iter().find_map(|row| match row {
                                                            Row::File { item, .. }
                                                                if item.active =>
                                                            {
                                                                Some(row.key())
                                                            }
                                                            _ => None,
                                                        })
                                                    })
                                                }),
                                        )
                                    })
                                    .on_selected_change(move |id: &SharedString| {
                                        panel.cursor.set(Some(id.clone()))
                                    })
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
                                        let row = computed(move || {
                                            by_id.with(|rows| rows.get(&key).cloned())
                                        });
                                        dynamic(move || {
                                            row.get().map_or_else(view, |row| {
                                                row_view(list, row, palette, i18n)
                                            })
                                        })
                                    })
                                    .list_style(|style| style.p(px(8.0)))
                                    .flex_1()
                                    .min_h(px(0.0)),
                            ),
                    )
                    .child(batch_status(state, palette, i18n)),
            );
        nsh_core::element::modal()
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
                            .bg(rgb(0x0c1a17).alpha(0.22))
                            .rounded(px(16.0))
                            .backdrop_blur(px(5.0))
                            .role(AccessibilityRole::Button)
                            .label(i18n.t("toolbar-close-menu"))
                            .focusable(false)
                            .on_press(dismiss),
                    )
                    .child(sheet),
            )
            .child(dynamic(move || {
                state.pending_file_removal.get().map(|keys| {
                    let name = list.items.with_untracked(|items| {
                        items
                            .iter()
                            .find(|item| item.dirty && keys.contains(&item.key))
                            .map(|item| item.path.clone())
                            .unwrap_or_default()
                    });
                    unsaved::dialog(
                        state,
                        unsaved::Request::Files(keys),
                        name,
                        palette,
                        i18n,
                        confirmation_compact,
                    )
                })
            }))
    })
}

#[cfg(target_arch = "wasm32")]
mod web_tab_scope {
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{Document, HtmlElement, KeyboardEvent};

    pub(super) struct TabScope {
        document: Document,
        listener: Closure<dyn FnMut(KeyboardEvent)>,
    }

    impl TabScope {
        pub(super) fn install() -> Option<Self> {
            let document = web_sys::window()?.document()?;
            let target = document.clone();
            let listener = Closure::new(move |event: KeyboardEvent| {
                if event.key() != "Tab"
                    || event.default_prevented()
                    || event.is_composing()
                    || event.alt_key()
                    || event.ctrl_key()
                    || event.meta_key()
                {
                    return;
                }
                let Some(active) = target.active_element() else {
                    return;
                };
                let Some(sheet) = active
                    .closest("[data-testid='rton-file-sheet']")
                    .ok()
                    .flatten()
                else {
                    return;
                };
                if sheet.closest("[inert]").ok().flatten().is_some() {
                    return;
                }
                // A browser can otherwise tab out of the newest modal at a
                // boundary, despite NSH making the underlying app inert.
                let Ok(nodes) = sheet.query_selector_all("[tabindex], button, input") else {
                    return;
                };
                let stops = (0..nodes.length())
                    .filter_map(|index| nodes.item(index)?.dyn_into::<HtmlElement>().ok())
                    .filter(|el| {
                        el.tab_index() >= 0
                            && el.get_client_rects().length() != 0
                            && el.closest(":disabled, [aria-disabled='true'], [inert], [aria-hidden='true']")
                                .ok()
                                .flatten()
                                .is_none()
                    })
                    .collect::<Vec<_>>();
                if stops.is_empty() {
                    return;
                }
                let current = stops.iter().position(|el| el.is_same_node(Some(&active)));
                let next = match (current, event.shift_key()) {
                    (Some(index), true) => (index + stops.len() - 1) % stops.len(),
                    (Some(index), false) => (index + 1) % stops.len(),
                    (None, true) => stops.len() - 1,
                    (None, false) => 0,
                };
                event.prevent_default();
                event.stop_propagation();
                let _ = stops[next].focus();
            });
            document
                .add_event_listener_with_callback_and_bool(
                    "keydown",
                    listener.as_ref().unchecked_ref(),
                    true,
                )
                .ok()?;
            Some(Self { document, listener })
        }
    }

    impl Drop for TabScope {
        fn drop(&mut self) {
            let _ = self.document.remove_event_listener_with_callback_and_bool(
                "keydown",
                self.listener.as_ref().unchecked_ref(),
                true,
            );
        }
    }
}

fn toolbar(
    list: List,
    palette: Palette,
    i18n: I18n,
    compact: bool,
    select_all: ElementRef,
) -> View {
    let state = list.state;
    let no_visible_selection = move || {
        list.filtered.with(|items| {
            state
                .file_selection
                .with(|selected| !items.iter().any(|item| selected.contains(&item.key)))
        })
    };
    sheet_header_card(palette)
        .test_id("rton-files-header")
        .gap(px(10.0))
        .child(
            view()
                .flex_row()
                .items_start()
                .gap(px(10.0))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(9.0))
                                .h(px(16.0))
                                .child(icon(FILE_ARCHIVE, palette.accent_text, 16.0))
                                .child(
                                    label(i18n.t("file-list-title"), 15.0, 600, palette.ink)
                                        .line_height(px(15.0))
                                        .letter_spacing(px(-0.3))
                                        .truncate(),
                                ),
                        )
                        .child(selection_summary(list, palette, i18n)),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(5.0))
                        .flex_shrink_0()
                        .child(
                            selection_control(
                                palette,
                                i18n.t("file-list-select-all"),
                                SELECT_ALL,
                                compact,
                                move || list.select_visible(true),
                            )
                            .element_ref(&select_all)
                            .test_id("rton-files-select-all")
                            .disabled(move || {
                                state.busy.get() || list.filtered.with(Vec::is_empty)
                            }),
                        )
                        .child(
                            selection_control(
                                palette,
                                i18n.t("file-list-select-none"),
                                SELECT_NONE,
                                compact,
                                move || list.select_visible(false),
                            )
                            .test_id("rton-files-select-none")
                            .disabled(move || state.busy.get() || no_visible_selection()),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap(px(5.0))
                .children(BatchExportMode::ALL.into_iter().map(move |mode| {
                    file_button(
                        palette,
                        mode.label(),
                        mode == BatchExportMode::Rton,
                        move || state.export_selected(mode, i18n),
                    )
                    .test_id(&format!("rton-files-export-{}", mode.extension()))
                    .flex_1()
                    .min_w(px(0.0))
                    .disabled(move || {
                        state.busy.get() || state.file_selection.with(HashSet::is_empty)
                    })
                })),
        )
}

fn selection_control(
    palette: Palette,
    title: String,
    path: &str,
    compact: bool,
    action: impl Fn() + 'static,
) -> View {
    file_button_base(palette, title.clone(), false, action)
        .px(px(10.0))
        .style_when(move || compact, |style| style.w(px(42.0)))
        .child(icon(path, palette.ink, 14.0))
        .child((!compact).then(|| label(title, 11.0, 750, palette.ink).line_height(px(11.0))))
}

fn file_button(
    palette: Palette,
    title: &'static str,
    primary: bool,
    action: impl Fn() + 'static,
) -> View {
    file_button_base(palette, title.to_owned(), primary, action).child(
        label(
            title,
            11.0,
            if primary { 650 } else { 750 },
            if primary { 0xffffff } else { palette.ink },
        )
        .line_height(px(11.0)),
    )
}

fn file_button_base(
    palette: Palette,
    title: String,
    primary: bool,
    action: impl Fn() + 'static,
) -> View {
    button(title, action)
        .focusable(true)
        .flex_shrink_0()
        .h(px(34.0))
        .px(px(11.0))
        .gap(px(6.0))
        .rounded(px(14.0))
        .border_1()
        .border_color(if primary {
            rgb(0x52d4c5)
        } else if palette.dark {
            rgb(0x646669).alpha(0.314)
        } else {
            rgb(palette.border).alpha(0.922)
        })
        .bg(rgb(if primary { 0x50d3c5 } else { palette.control }))
        .style_when(
            move || primary,
            move |style| {
                style.shadow([BoxShadow {
                    offset_y: px(8.0),
                    blur: px(24.0),
                    color: rgb(palette.accent).alpha(0.28).into(),
                    ..Default::default()
                }])
            },
        )
        .disabled_style(|style| style.opacity(0.46).cursor(Cursor::Default))
        .focus_visible(move |style| {
            let ring = if palette.dark {
                rgb(0x62e0d3).alpha(0.40)
            } else {
                rgb(palette.accent).alpha(0.28)
            };
            style
                .outline(px(2.0))
                .outline_offset(px(1.0))
                .outline_color(ring)
        })
        .hover(move |style| {
            style.bg(rgb(if primary {
                palette.accent
            } else {
                palette.control_hover
            }))
        })
}

fn selection_summary(list: List, palette: Palette, i18n: I18n) -> impl IntoElement {
    dynamic(move || {
        let selection = list.state.file_selection.with(HashSet::len).to_string();
        let total = list.items.with(Vec::len).to_string();
        let summary = if list.panel.query.with(|query| query.trim().is_empty()) {
            i18n.t_args(
                "file-list-selected-count",
                &[("selected", selection), ("total", total)],
            )
        } else {
            i18n.t_args(
                "file-list-match-count",
                &[
                    ("visible", list.filtered.with(Vec::len).to_string()),
                    ("total", total),
                    ("selected", selection),
                ],
            )
        };
        label(summary, 11.0, 400, palette.muted)
            .line_height(px(16.5))
            .test_id("rton-files-selection")
    })
}

fn search(list: List, palette: Palette, i18n: I18n) -> View {
    let hint = i18n.t("file-list-search-placeholder");
    let composing = signal(false);
    let focused = signal(false);
    let focus_ink = if palette.dark {
        palette.accent
    } else {
        palette.accent_text
    };
    let frame = element_ref();
    frame.on_focus_in(move || focused.set(true));
    frame.on_focus_out(move || focused.set(false));
    card(palette, 14.0)
        .test_id("rton-file-search-frame")
        .element_ref(&frame)
        .relative()
        .bg(rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        }))
        .border_color(move || {
            rgb(if focused.get() {
                focus_ink
            } else {
                palette.border
            })
        })
        .style_when(
            move || focused.get(),
            move |style| {
                style.shadow([BoxShadow {
                    spread: px(1.0),
                    color: rgb(focus_ink).into(),
                    ..Default::default()
                }])
            },
        )
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h(px(38.0))
        .px(px(10.0))
        .child(
            view()
                .absolute()
                .top(px(6.0))
                .left(px(8.0))
                .pointer_events(PointerEvents::None)
                .child(icon(SEARCH, palette.faint, 16.0)),
        )
        .child(
            input()
                .label(hint.clone())
                .placeholder(hint)
                .placeholder_color(rgb(palette.faint))
                .value(move || list.panel.query.get())
                .on_change(move |text: &str| list.panel.query.set(text.to_owned()))
                .test_id("rton-file-search")
                .flex_1()
                .min_w(px(0.0))
                .h(px(20.0))
                .px(px(30.0))
                .bg(rgba(0))
                .text_color(rgb(palette.ink))
                .text_size(px(13.0))
                .disabled_style(|style| style.opacity(0.46))
                // Native inputs get their own key events before raw workspace
                // capture on both Web and native hosts.
                .on_composition_change(move |event: &Composition| composing.set(event.composing))
                .on_key_press(move |key: &str| {
                    if key == "Escape" && !composing.get_untracked() {
                        list.state.files_open.set(false);
                    }
                })
                .disabled(move || list.items.with(Vec::is_empty)),
        )
        .child(when(
            move || list.panel.query.with(|value| !value.is_empty()),
            move || {
                button(i18n.t("file-list-clear-search"), move || {
                    list.panel.query.set(String::new())
                })
                .test_id("rton-file-search-clear")
                .absolute()
                .right(px(5.0))
                .top(px(4.0))
                .focusable(true)
                .size(px(26.0))
                .rounded(px(8.0))
                .hover(move |style| style.bg(rgb(palette.accent_soft)))
                .child(label("×", 13.0, 400, palette.muted))
            },
        ))
}

fn batch_status(state: RtonWorkspace, palette: Palette, i18n: I18n) -> impl IntoElement {
    dynamic(move || {
        if let Some(progress) = state.batch_progress.get() {
            let status = i18n.t_args(
                "status-batch-progress",
                &[
                    ("format", progress.mode.label().to_owned()),
                    ("completed", progress.completed.to_string()),
                    ("total", progress.total.to_string()),
                ],
            );
            Some(
                view()
                    .flex_shrink_0()
                    .gap(px(4.0))
                    .child(
                        label(status, 11.0, 550, palette.muted).test_id("rton-files-batch-status"),
                    )
                    .child(
                        control(
                            palette,
                            i18n.t("unsaved-changes-cancel"),
                            false,
                            move || state.cancel_batch_export(i18n),
                        )
                        .test_id("rton-files-cancel-export"),
                    ),
            )
        } else {
            state.file_list_feedback().map(|(status, error)| {
                view().flex_shrink_0().child(
                    label(
                        status,
                        11.0,
                        550,
                        if error { palette.error } else { palette.muted },
                    )
                    .number_of_lines(2)
                    .test_id("rton-files-batch-status"),
                )
            })
        }
    })
}

fn row_view(list: List, row: Row, palette: Palette, i18n: I18n) -> View {
    let state = list.state;
    match row {
        Row::Folder {
            name,
            path,
            depth,
            count,
            selected,
            ..
        } => {
            let checked = match selected {
                0 => Checked::False,
                n if n == count => Checked::True,
                _ => Checked::Mixed,
            };
            let selection_path = path.clone();
            let collapse_path = path.clone();
            let shape_path = path.clone();
            let removal_path = path.clone();
            let expanded = computed(move || {
                list.panel
                    .collapsed
                    .with(|paths| !paths.contains(&shape_path))
            });
            let disclosure = element_ref();
            row_shell(depth).child(
                view()
                    .test_id("rton-file-folder")
                    .flex_1()
                    .min_w(px(0.0))
                    .flex_row()
                    .items_center()
                    .h(px(46.0))
                    .gap(px(8.0))
                    .px(px(8.0))
                    .rounded(px(10.0))
                    .hover(move |style| style.bg(rgb(palette.accent_soft)))
                    .child(
                        button(path.clone(), move || {
                            disclosure.focus();
                            list.panel.toggle_folder(&collapse_path)
                        })
                        .test_id("rton-file-collapse")
                        .element_ref(&disclosure)
                        .accessibility_state(move || AccessibilityState {
                            expanded: Some(expanded.get()),
                            ..Default::default()
                        })
                        .focusable(true)
                        .flex_shrink_0()
                        .size(px(18.0))
                        .rounded(px(4.0))
                        .child(folder_triangle(palette.faint, expanded)),
                    )
                    .child(check_slot(
                        16.0,
                        checkbox(
                            state,
                            palette,
                            i18n,
                            &path,
                            checked,
                            "rton-file-subtree-select",
                            move || {
                                state.select_files(
                                    list.folder_keys(&selection_path, false),
                                    checked != Checked::True,
                                );
                            },
                        ),
                    ))
                    .child(
                        label(name, 12.0, 650, palette.muted)
                            .flex_1()
                            .font_family(MONO_FONT_FAMILY)
                            .line_height(px(18.0))
                            .truncate(),
                    )
                    .child(
                        label(
                            i18n.t_args("file-list-file-count", &[("count", count.to_string())]),
                            12.0,
                            500,
                            palette.faint,
                        )
                        .truncate(),
                    )
                    .child(
                        remove_button(
                            palette,
                            i18n.t("title-remove-path"),
                            "rton-file-remove",
                            move || {
                                state.remove_files(list.folder_keys(&removal_path, true), i18n);
                            },
                        )
                        .size(px(20.0))
                        .rounded(px(4.0))
                        .disabled(move || state.busy.get()),
                    ),
            )
        }
        Row::File {
            item,
            name,
            depth,
            selected,
        } => {
            let key = item.key;
            row_shell(depth).child(
                card(palette, 10.0)
                    .bg(rgb(if item.active {
                        palette.accent_soft
                    } else {
                        palette.control
                    }))
                    .border_color(if item.active {
                        rgb(palette.accent).alpha(0.46)
                    } else {
                        rgb(palette.border)
                    })
                    .hover(move |style| {
                        style
                            .bg(rgb(palette.accent_soft))
                            .border_color(rgb(palette.faint))
                    })
                    .flex_row()
                    .items_center()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(48.0))
                    .test_id("rton-file-row")
                    .child(check_slot(
                        32.0,
                        checkbox(
                            state,
                            palette,
                            i18n,
                            &item.path,
                            if selected {
                                Checked::True
                            } else {
                                Checked::False
                            },
                            "rton-file-select",
                            move || {
                                state.select_files(vec![key], !selected);
                            },
                        ),
                    ))
                    .child(
                        button(name.clone(), move || {
                            list.panel.cursor.set(Some(file_row_key(key)));
                            state.open_list_item(key, i18n);
                        })
                        .test_id("rton-file-open-row")
                        .accessibility_description(item.path.clone())
                        .tooltip(
                            tooltip()
                                .placement(Placement::Bottom)
                                .offset(Points(8.0))
                                .margin(Points(8.0))
                                .delay(450.0)
                                .disabled(move || state.busy.get())
                                .child(file_path_hint(item.path, palette)),
                        )
                        .focusable(true)
                        .flex_1()
                        .min_w(px(0.0))
                        .justify_start()
                        .h(px(44.0))
                        .px(px(10.0))
                        .disabled(move || state.busy.get())
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(4.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(
                                            label(name, 13.0, 650, palette.ink)
                                                .test_id("rton-file-name")
                                                // Give the text its actual lane width before
                                                // deciding whether it needs an ellipsis.
                                                .flex_shrink(1.0)
                                                .line_height(px(19.5))
                                                .truncate(),
                                        )
                                        .child(item.dirty.then(|| {
                                            label("*", 11.0, 700, palette.warning)
                                                .test_id("rton-file-dirty-mark")
                                                .flex_shrink_0()
                                        })),
                                )
                                .child(
                                    label(item.detail, 12.0, 400, palette.muted)
                                        .line_height(px(18.0))
                                        .truncate(),
                                ),
                        ),
                    )
                    .child(
                        remove_button(
                            palette,
                            i18n.t("title-remove-file"),
                            "rton-file-remove",
                            move || {
                                state.remove_files(vec![key], i18n);
                            },
                        )
                        .size(px(24.0))
                        .mr(px(4.0))
                        .disabled(move || state.busy.get()),
                    ),
            )
        }
    }
}

fn file_path_hint(path: String, palette: Palette) -> View {
    card(palette, 8.0)
        .max_w(|| px((window().width.0 - 16.0).clamp(0.0, 360.0)))
        .px(px(10.0))
        .py(px(7.0))
        .shadow_sm()
        .child(label(path, 12.0, 450, palette.ink).line_height(px(17.4)))
}

fn row_shell(depth: usize) -> View {
    view()
        .flex_row()
        .items_start()
        .w_full()
        .min_w(px(0.0))
        .h(px(ROW_HEIGHT))
        .pl(px(depth.min(7) as f32 * 14.0))
}

fn folder_triangle(ink: u32, expanded: Memo<bool>) -> Svg {
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><path d="M1.5 0l5 4-5 4z" fill="#{ink:06x}"/></svg>"##,
    );
    svg(ImageSrc::svg_markup(&markup))
        .size(px(8.0))
        .flex_shrink_0()
        .rotate(move || deg(if expanded.get() { 90.0 } else { 0.0 }))
}

fn check_slot(width: f32, content: CheckboxElement) -> View {
    view()
        .w(px(width))
        .h(px(16.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .child(content)
}

fn checkbox(
    state: RtonWorkspace,
    palette: Palette,
    i18n: I18n,
    path: &str,
    checked: Checked,
    id: &'static str,
    action: impl Fn() + 'static,
) -> CheckboxElement {
    let title = i18n.t_args("aria-select-file", &[("name", path.to_owned())]);
    nsh_checkbox()
        .accessibility_label(SharedString::from(title))
        .checked(checked == Checked::True)
        .indeterminate(checked == Checked::Mixed)
        .on_change(move |_: &bool| action())
        .test_id(id)
        .items_center()
        .justify_center()
        .w(px(14.0))
        .h(px(14.0))
        .flex_shrink_0()
        .rounded(px(4.0))
        .border_1()
        .border_color(rgb(match (checked, palette.dark) {
            (Checked::False, true) => 0x858585,
            (Checked::False, false) => 0x767676,
            _ => palette.accent,
        }))
        .bg(rgb(if checked == Checked::False {
            if palette.dark { 0x3b3b3b } else { 0xffffff }
        } else {
            palette.accent
        }))
        .disabled(move || state.busy.get())
        .indicator(view().child(match checked {
            Checked::False => None,
            Checked::Mixed => Some(label("−", 12.0, 700, 0x062d2a)),
            Checked::True => Some(label("✓", 12.0, 700, 0x062d2a)),
        }))
}

fn remove_button(
    palette: Palette,
    title: String,
    id: &'static str,
    action: impl Fn() + 'static,
) -> View {
    button(title, action)
        .test_id(id)
        .focusable(true)
        .flex_shrink_0()
        .w(px(26.0))
        .h(px(26.0))
        .rounded(px(6.0))
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .child(icon(CLOSE, palette.muted, 12.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: u64, path: &str, detail: &str) -> FileListItem {
        FileListItem {
            key: FileListKey::File(id),
            path: path.into(),
            detail: detail.into(),
            active: false,
            dirty: false,
            open: false,
        }
    }

    #[test]
    fn folders_precede_files_and_keep_a_stable_path_when_collapsed() {
        let items = vec![
            item(1, "top.json", "JSON"),
            item(2, "Zone/first.json", "JSON"),
            item(3, "Zone\\Child\\nested.rton", "RTON"),
            item(4, "alphabet/file.json", "JSON"),
        ];
        let selected = HashSet::from([FileListKey::File(2)]);
        let rows = tree_rows(&items, &selected, &HashSet::new());
        assert!(matches!(&rows[0], Row::Folder { path, depth: 0, .. } if path == "alphabet"));
        assert!(
            matches!(&rows[2], Row::Folder { path, count: 2, selected: 1, .. } if path == "Zone")
        );
        assert!(matches!(&rows[3], Row::Folder { path, depth: 1, .. } if path == "Zone/Child"));
        assert!(matches!(&rows[4], Row::File { name, depth: 2, .. } if name == "nested.rton"));
        let collapsed = tree_rows(&items, &selected, &HashSet::from(["Zone".into()]));
        assert!(matches!(
            &collapsed[2],
            Row::Folder {
                collapsed: true,
                count: 2,
                selected: 1,
                ..
            }
        ));
        assert!(rows[2].key() == collapsed[2].key());
        assert!(matches!(&collapsed[3], Row::File { name, depth: 0, .. } if name == "top.json"));
    }

    #[test]
    fn subtree_matching_uses_path_components_and_search_matches_details() {
        assert!(in_folder("parent\\child/one.rton", "parent/child"));
        assert!(!in_folder("parent/child-other/one.rton", "parent/child"));
        assert!(!in_folder("parent/child", "parent/child"));
        let file = item(1, "World/Foo.tml", "2 KiB · TOML · unopened");
        assert!(matches_query(&file, "world/"));
        assert!(matches_query(&file, "unopened"));
        assert!(!matches_query(&file, "rton"));
    }

    #[test]
    fn compact_drawer_counts_only_visible_rows_and_clamps_long_lists() {
        let children = [
            item(1, "Root/Child/a.json", "JSON"),
            item(2, "Root/Child/b.json", "JSON"),
            item(3, "Root/other.toml", "TOML"),
            item(4, "top.json", "JSON"),
        ];
        let unselected = HashSet::new();
        let expanded = HashSet::new();
        let rows = tree_rows(&children, &unselected, &expanded);
        assert_eq!(compact_height(&rows, &expanded), 556.5);
        assert_eq!(
            compact_height(&rows, &HashSet::from(["Root/Child".into()])),
            448.5
        );
        assert_eq!(
            compact_height(&rows, &HashSet::from(["Root".into(), "Root/Child".into()])),
            340.5
        );
        assert_eq!(compact_height(&[], &expanded), 276.5);

        let many = (0..100)
            .map(|id| item(id, &format!("file-{id}.json"), "JSON"))
            .collect::<Vec<_>>();
        assert_eq!(
            compact_height(&tree_rows(&many, &unselected, &expanded), &expanded),
            640.0
        );
    }

    #[test]
    fn native_tree_uses_stable_ids_and_bounds_dropped_path_depth() {
        let long = format!(
            "{}nested.rton",
            "folder/".repeat(MAX_TREE_FOLDER_DEPTH + 10)
        );
        let items = vec![item(3, "Zone/same.json", "JSON"), item(4, &long, "RTON")];
        let rows = tree_rows(&items, &HashSet::new(), &HashSet::new());
        let nodes = tree_items(&rows);
        assert_eq!(nodes[0].id.as_str(), "folder:folder");
        assert_eq!(nodes[1].id.as_str(), "folder:Zone");
        assert_eq!(nodes[1].children[0].id.as_str(), "file:3");
        let mut node = &nodes[0];
        for _ in 0..MAX_TREE_FOLDER_DEPTH {
            assert_eq!(node.children.len(), 1);
            node = &node.children[0];
        }
        assert!(node.children.is_empty());
        assert_eq!(node.id.as_str(), "file:4");
        assert!(node.label.as_str().ends_with("/nested.rton"));
        assert_ne!(file_row_key(FileListKey::Tab(3)), nodes[1].children[0].id);
    }
}

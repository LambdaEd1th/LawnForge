use lawnforge_handoff::ToolKind;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

use lawnforge_browser::BrowserSortKey;
use nsh_base::{
    ContextMenuElement, ContextMenuEvents, SelectItem, SelectValue, TreeEntry, TreeItem, tree,
};
use nsh_core::{LiveRegion, keymap::Keystroke, prelude::*};
use pak_archive::{
    CompressionLevel, PakArchive, PakCompression, PakEntryKind, PakFormat, PathSeparator,
    ZipCompression,
};
use pak_tool::model as pak;

use crate::{
    file_io::with_drop,
    ui::workspace::{self as ui, ARCHIVE, DOWNLOAD, FILE, FOLDER},
    ui::{
        Palette, button, card, file_menu,
        form::select_field,
        icon, label,
        list::live_rows,
        mix,
        sections::{Pane, pane_selector},
        studio,
        tree::{FOCUS_CLASS, NODE_LIMIT, bounded_items},
    },
    workspaces::archive_browser::{self as browser, SelectionList},
};

use super::{
    forms,
    model::{
        self, Data, Document, Kind, Row, RowDetail, Scope, Selection, Target, compression_label,
        leaf, parent, parse_compression,
    },
    workspace::{Dialog, Tab, Workspace},
};

mod toolbar;

mod folders;
use folders::directory_tree;
mod table;
use table::file_table;
mod inspector;
use inspector::inspector;

const PANELS: &str = "M3 4h18v16H3V4Zm6 0v16m6-16v16";
const TREE: &str = "M4 4v16m0-12h5m-5 8h5m2-10h9v4h-9V6Zm0 8h9v4h-9v-4Z";
const NEW: &str = "M12 5v14M5 12h14";
const REPLACE: &str = "M4 7h16l-4-4m4 14H4l4 4";
const PENCIL: &str = "m4 16 11-11 4 4L8 20H4v-4Zm9-9 4 4";
const DELETE: &str = "M4 6h16m-13 0 1 14h8l1-14m-8 0V3h6v3";
const LINK: &str =
    "M10 14l4-4m-6 6-2 2a3 3 0 0 1-4-4l5-5a3 3 0 0 1 4 0m2 6a3 3 0 0 0 4 0l5-5a3 3 0 0 0-4-4l-2 2";
const SEARCH: &str = "M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0Zm-2 4 6 6";
const ARCHIVE_MONO: &str = "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
const WARNING: &str = "M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0ZM12 9v4m0 4h.01";

pub(crate) fn page(
    state: Workspace,
    palette: Palette,
    width: Memo<f32>,
    viewport: Memo<f32>,
) -> View {
    let drop_hint = move || match state.kind {
        Kind::Pak => "launch.pak-drop",
        Kind::Dzip if state.active.get().is_some() => "launch.dzip-drop-add",
        Kind::Dzip => "launch.dzip-drop",
    };
    let page = ui::document_frame(viewport)
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
        .capture_keys(KeyCapture::keys(
            ["ctrl+s", "cmd+s", "ctrl+o", "cmd+o"]
                .into_iter()
                .filter_map(|binding| Keystroke::parse_with(binding, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if (event.modifiers.cmd || event.modifiers.ctrl)
                && !event.modifiers.alt
                && state.dialog.get_untracked().is_none()
                && !state.viewer.is_open()
            {
                match event.key.as_str() {
                    "o" | "O" => state.choose(),
                    "s" | "S" => {
                        if let Some(tab) = state.active.get_untracked() {
                            state.save(tab);
                        }
                    }
                    _ => {}
                }
            }
        })
        .child(when(
            move || state.active.get().is_some(),
            move || dynamic(move || tabs(state, palette, width.get())),
        ))
        .child(
            ui::document_card(palette, state.io, drop_hint)
                .test_id("archive-workspace-card")
                .border(px(0.0))
                .rounded(px(0.0))
                .bg(rgb(palette.background))
                .child(dynamic(move || match state.active.get() {
                    Some(tab) => document(state, tab, palette),
                    None => empty(state, palette),
                }))
                .child(archive_notice(state, palette))
                .child(when(
                    move || state.processing.get(),
                    move || archive_busy(state.kind, palette),
                )),
        )
        .child(dynamic(move || {
            state
                .dialog
                .get()
                .map(|dialog| forms::dialog(state, dialog, palette, viewport))
        }));
    with_drop(page, state.kind.test_id(), state.io, move |files| {
        state.drop_files(files)
    })
}

fn archive_notice(state: Workspace, palette: Palette) -> impl IntoElement {
    dynamic(move || {
        let (message, tone) = state.io.status.get()?;
        let busy = state.processing.get() || state.io.busy.get();
        Some(
            browser::status_surface(palette)
                .test_id("archive-status")
                .mx(px(9.0))
                .mt(px(6.0))
                .child(
                    browser::notice(palette, message, tone, busy)
                        .test_id("archive-status-message")
                        .min_h(px(30.0)),
                ),
        )
    })
}

fn archive_busy(kind: Kind, palette: Palette) -> View {
    let pak = kind == Kind::Pak;
    let size = if pak { 7.0 } else { 18.0 };
    let accent = palette.accent;
    let indicator = view()
        .test_id("archive-busy-spinner")
        .size(px(size))
        .rounded_full()
        .border(px(2.0))
        .border_color(rgba((accent << 8) | 0x3d))
        .border_t_color(rgb(accent))
        .flex_shrink_0()
        .when(!reduce_motion(), |ring| {
            ring.animation(KeyframeAnimation::new(Keyframes::Spin).duration(700.0))
        });
    let overlay = view()
        .test_id("archive-busy-presentation")
        .absolute()
        .z_index(if pak { 40 } else { 45 })
        .flex_row()
        .items_center()
        .justify_center()
        .role(AccessibilityRole::Summary)
        .accessibility_live_region(|| LiveRegion::Polite);
    if pak {
        let [edge, contact, _] = ui::document_shadow(palette.dark);
        overlay
            .right(px(20.0))
            .top(px(15.0))
            .py(px(7.0))
            .px(px(10.0))
            .gap(px(8.0))
            .rounded_full()
            .border_1()
            .border_color(rgba((accent << 8) | 0x52))
            .bg(rgb(palette.card))
            .shadow([edge, contact])
            .pointer_events(PointerEvents::None)
            .child(indicator)
            .child(
                label(
                    nsh_core::t!("archive.processing"),
                    11.0,
                    400,
                    palette.accent_text,
                )
                .line_height(px(16.0)),
            )
    } else {
        overlay
            .inset_0()
            .bg(crate::ui::dialog::scrim())
            .on_press(|| {})
            .child(ui::busy_badge(palette).child(indicator).child(label(
                nsh_core::t!("archive.processing-dzip"),
                13.0,
                600,
                palette.ink,
            )))
    }
}

/// Keep extraction prominent while browsing. Save takes over only when
/// there are edits that the archive format can actually write.
fn emphasize_save(tab: Tab) -> bool {
    tab.doc.with(|doc| doc.dirty && doc.can_save())
}

fn tabs(state: Workspace, palette: Palette, width: f32) -> View {
    use crate::ui::commands as bar;
    use crate::ui::document_tabs;
    let entries = document_tabs::list().child(each(
        state.tabs,
        |tab| tab.id,
        move |tab, _| {
            let tab = tab.get_untracked();
            dynamic(move || {
                tab.doc.with(|doc| {
                    ui::file_tab(
                        palette,
                        width,
                        doc.name.clone(),
                        state.active.get() == Some(tab),
                        doc.dirty.then_some(ui::TabChange::Edited),
                        move || state.activate(tab),
                        move || state.close_request(tab),
                    )
                    .test_id(if doc.dirty {
                        "archive-dirty-tab"
                    } else {
                        "archive-tab"
                    })
                })
            })
        },
    ));
    document_tabs::strip(palette)
        .child(document_tabs::with_actions(
            document_tabs::scroll(nsh_core::t!("desk-documents")),
            entries,
            ui::add_tab(palette, move || state.choose())
                .test_id("archive-open-tab")
                .disabled(move || state.io.busy.get()),
        ))
        .child(bar::group(state.active, move |tab, row| {
            row.child(
                bar::command(
                    palette,
                    "archive-quick-check",
                    nsh_core::t!("desk-validate"),
                    bar::CHECK,
                    bar::Action::First,
                    move || state.validate(tab),
                )
                .disabled(move || state.io.busy.get()),
            )
            .child(
                bar::command(
                    palette,
                    "archive-quick-save",
                    nsh_core::t!(if state.kind == Kind::Pak {
                        "desk-save-as"
                    } else {
                        "desk-save"
                    }),
                    bar::SAVE,
                    bar::Action::PrimaryWhen(computed(move || emphasize_save(tab))),
                    move || state.save(tab),
                )
                .disabled(move || state.io.busy.get() || !tab.doc.with(Document::can_save)),
            )
        }))
}

fn empty(state: Workspace, palette: Palette) -> View {
    use crate::ui::launch;
    let (route, title, description, open, hint) = match state.kind {
        Kind::Pak => (
            ToolKind::Pak,
            nsh_core::t!("launch.pak-title"),
            nsh_core::t!("launch.pak-intro"),
            nsh_core::t!("launch.pak-open"),
            nsh_core::t!("launch.pak-hint"),
        ),
        Kind::Dzip => (
            ToolKind::Dzip,
            nsh_core::t!("launch.dzip-title"),
            nsh_core::t!("launch.dzip-intro"),
            nsh_core::t!("launch.dzip-open"),
            nsh_core::t!("launch.dzip-hint"),
        ),
    };
    let dzip = state.kind == Kind::Dzip;
    let busy = move || state.io.busy.get();
    launch::landing(
        palette,
        route,
        "archive-empty-mark",
        view()
            .child(launch::title(palette, title))
            .child(launch::description(palette, description))
            .child(
                launch::actions()
                    .test_id("archive-empty-actions")
                    .child(
                        launch::action(palette, open, Some(ui::OPEN_FOLDER), true, move || {
                            state.choose()
                        })
                        .disabled(busy)
                        .test_id("archive-open"),
                    )
                    .child(dzip.then(|| {
                        launch::action(
                            palette,
                            nsh_core::t!("launch.new-archive"),
                            Some(NEW),
                            false,
                            move || state.blank(),
                        )
                        .disabled(busy)
                        .test_id("archive-new")
                    })),
            )
            .child(launch::note(palette, hint)),
    )
}

#[derive(Clone, Copy)]
struct ArchiveRows {
    data: Memo<Arc<Vec<Row>>>,
    visible: Memo<usize>,
}

impl ArchiveRows {
    fn new(tab: Tab) -> Self {
        let data = computed(move || {
            tab.doc.with(|doc| {
                Arc::new(doc.catalog.rows(
                    &tab.directory.get(),
                    &tab.query.get(),
                    tab.sort.get(),
                    tab.scope.get(),
                ))
            })
        });
        Self {
            data,
            visible: computed(move || data.with(|rows| rows.len()).min(tab.limit.get())),
        }
    }

    fn choices(self, tab: Tab) -> SelectionList<Row> {
        SelectionList {
            items: self.data,
            selection: tab.selection,
            clicks: tab.clicks,
        }
    }

    fn more(self) -> usize {
        self.data
            .with(|rows| rows.len())
            .saturating_sub(self.visible.get())
    }
}

fn document(state: Workspace, tab: Tab, palette: Palette) -> View {
    let width = signal(untracked(window).width.0);
    let compact = computed(move || width.get() < 820.0);
    let show_tree = move || {
        if compact.get() {
            tab.pane.get() == Pane::Navigation
        } else {
            state.tree.get()
        }
    };
    let show_inspector = move || {
        if compact.get() {
            tab.pane.get() == Pane::Inspector
        } else {
            state.inspector.get()
        }
    };
    let keys = match state.kind {
        Kind::Pak => ["panels/pak-folders-width", "panels/pak-details-width"],
        Kind::Dzip => ["panels/dzip-folders-width", "panels/dzip-details-width"],
    };
    let panes = browser::Panes::new(
        keys,
        move || width.get(),
        334.0,
        move || !compact.get() && state.tree.get(),
        move || !compact.get() && state.inspector.get(),
    );
    let settings_focus = element_ref();
    let rows = ArchiveRows::new(tab);
    let incomplete = move || {
        tab.doc
            .with(|doc| matches!(&doc.data, Data::Dzip(draft) if !draft.complete))
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(9.0))
        .on_layout(move |bounds: &Bounds<Points>| width.set(bounds.size.width.0))
        .child(toolbar::summary(
            state,
            tab,
            palette,
            compact,
            width,
            settings_focus,
        ))
        .child(when(
            move || compact.get(),
            move || {
                pane_selector(
                    palette,
                    tab.pane,
                    [
                        (Pane::Navigation, "archive-show-folders", "studio-folders"),
                        (Pane::Content, "archive-show-entries", "studio-entries"),
                        (Pane::Inspector, "archive-show-properties", "desk-details"),
                    ],
                )
            },
        ))
        .child(when(incomplete, move || {
            card(palette, 11.0)
                .test_id("archive-volume-warning")
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .min_h(px(32.0))
                .px(px(10.0))
                .py(px(6.0))
                .gap(px(8.0))
                .bg(rgb(mix(palette.tool_surface(), palette.warning, 9)))
                .border_color(rgb(mix(palette.border, palette.warning, 26)))
                .child(icon(WARNING, palette.warning, 15.0).flex_shrink_0())
                .child(
                    label(nsh_core::t!("archive.partial"), 11.0, 400, palette.warning)
                        .flex_1()
                        .min_w(px(0.0)),
                )
        }))
        .child(
            panes
                .body(
                    palette,
                    ["archive-folders-splitter", "archive-inspector-splitter"],
                    when(show_tree, move || {
                        directory_tree(state, tab, palette)
                            .w(move || {
                                px(if compact.get() {
                                    width.get()
                                } else {
                                    panes.left.width()
                                })
                            })
                            .flex_shrink_0()
                    }),
                    file_table(state, tab, palette, rows).style_when(
                        move || compact.get() && tab.pane.get() != Pane::Content,
                        |s| s.hidden(),
                    ),
                    when(show_inspector, move || {
                        view()
                            .min_h(px(0.0))
                            .flex_shrink_0()
                            .w(move || {
                                px(if compact.get() {
                                    width.get()
                                } else {
                                    panes.right.width()
                                })
                            })
                            .child(dynamic(move || {
                                if !compact.get() && tab.settings.shown.get() {
                                    tab.settings
                                        .panel(state, tab, palette)
                                        .element_ref(&settings_focus)
                                } else {
                                    inspector(state, tab, palette).flex_1()
                                }
                            }))
                    }),
                )
                .test_id("archive-browser-grid"),
        )
}

fn breadcrumb(state: Workspace, tab: Tab, palette: Palette) -> Scroll {
    scroll()
        .horizontal()
        .min_w(px(0.0))
        .h(px(36.0))
        .flex_1()
        .test_id("archive-breadcrumb")
        .child(dynamic(move || {
            let dir = tab.directory.get();
            let name = tab.doc.with(|doc| doc.name.clone());
            let mut ancestors = Vec::new();
            let mut path = String::new();
            for part in dir.split('/').filter(|part| !part.is_empty()) {
                path = model::join(&path, part);
                ancestors.push((part.to_owned(), path.clone()));
            }
            view()
                .flex_row()
                .gap(px(5.0))
                .items_center()
                .h_full()
                .child(
                    button(name.clone(), move || {
                        tab.navigate(state.kind, String::new())
                    })
                    .focusable(true)
                    .h(px(32.0))
                    .flex_shrink_0()
                    .gap(px(5.0))
                    .px(px(5.0))
                    .rounded(px(7.0))
                    .when(dir.is_empty(), |button| {
                        button.bg(rgb(palette.control_hover))
                    })
                    .hover(move |style| style.bg(rgb(palette.control_hover)))
                    .child(icon(ARCHIVE, palette.muted, 13.0))
                    .child(label(name, 13.0, 550, palette.ink)),
                )
                .children(ancestors.into_iter().map(move |(name, path)| {
                    view()
                        .flex_row()
                        .gap(px(5.0))
                        .items_center()
                        .h_full()
                        .flex_shrink_0()
                        .child(label("/", 11.0, 550, palette.muted))
                        .child(
                            button(name.clone(), move || tab.navigate(state.kind, path.clone()))
                                .focusable(true)
                                .h(px(32.0))
                                .px(px(5.0))
                                .rounded(px(7.0))
                                .hover(move |style| style.bg(rgb(palette.control_hover)))
                                .child(label(name, 13.0, 550, palette.ink)),
                        )
                }))
        }))
}

fn entry_kind(kind: PakEntryKind) -> String {
    match kind {
        PakEntryKind::Directory => nsh_core::t!("archive-folder"),
        PakEntryKind::File => nsh_core::t!("desk-file"),
        PakEntryKind::Symlink => nsh_core::t!("archive-symlink"),
    }
}

fn entry_icon(kind: PakEntryKind) -> &'static str {
    match kind {
        PakEntryKind::Directory => FOLDER,
        PakEntryKind::File => FILE,
        PakEntryKind::Symlink => LINK,
    }
}

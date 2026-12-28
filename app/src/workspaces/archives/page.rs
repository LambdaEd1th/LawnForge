use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

use nsh_base::{
    ContextMenuElement, ContextMenuEvents, SelectItem, SelectValue, TreeEntry, TreeItem, tree,
};
use nsh_core::{LiveRegion, keymap::Keystroke, prelude::*};
use pak_archive::{
    CompressionLevel, PakArchive, PakCompression, PakEntryKind, PakFormat, PathSeparator,
    ZipCompression,
};
use pak_tool::model as pak;
use rsb_tool::view_model::BrowserSortKey;

use crate::{
    file_io::{Tone, with_drop},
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
const INCOMPLETE: &str = "当前只加载了部分分卷；浏览可用，但读取相关文件时可能失败。";
const WARNING: &str = "M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0ZM12 9v4m0 4h.01";

pub(crate) fn page(state: Workspace, palette: Palette, width: f32) -> View {
    let drop_hint = move || match state.kind {
        Kind::Pak => "拖放一个或多个 PAK 以打开",
        Kind::Dzip if state.active.get().is_some() => "拖放 DZip 归档或要添加的文件",
        Kind::Dzip => "拖放 DZip 主文件及其分卷",
    };
    let viewport = untracked(window).width.0;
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
            move || tabs(state, palette, width),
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
                .map(|dialog| forms::dialog(state, dialog, palette, untracked(window).width.0))
        }));
    with_drop(page, state.kind.test_id(), state.io, move |files| {
        state.drop_files(files)
    })
}

fn archive_notice(state: Workspace, palette: Palette) -> impl IntoElement {
    dynamic(move || {
        let (message, tone) = state.io.status.get()?;
        let color = match tone {
            Tone::Normal if state.processing.get() => palette.muted,
            Tone::Normal => palette.accent_text,
            Tone::Warning => palette.warning,
            Tone::Error => palette.error,
        };
        Some(
            view()
                .test_id("archive-status")
                .min_w(px(0.0))
                .flex_shrink_0()
                .child(
                    view()
                        .test_id("archive-status-message")
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .min_h(px(30.0))
                        .min_w(px(0.0))
                        .mx(px(9.0))
                        .mt(px(6.0))
                        .px(px(12.0))
                        .rounded(px(13.0))
                        .bg(rgb(mix(palette.tool_surface(), color, 6)))
                        .tooltip(crate::ui::tooltip(message.clone()))
                        .role(if tone == Tone::Error {
                            AccessibilityRole::Alert
                        } else {
                            AccessibilityRole::Summary
                        })
                        .accessibility_live_region(|| LiveRegion::Polite)
                        .child(ui::notice_mark(color, tone, state.io.busy.get()))
                        .child(label(message, 12.0, 510, color).flex_1().number_of_lines(2)),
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
            .child(label("正在处理归档…", 11.0, 400, palette.accent_text).line_height(px(16.0)))
    } else {
        overlay
            .inset_0()
            .bg(crate::ui::dialog::scrim())
            .on_press(|| {})
            .child(ui::busy_badge(palette).child(indicator).child(label(
                "正在处理 DZip…",
                13.0,
                600,
                palette.ink,
            )))
    }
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
        .h(px(35.0))
        .child(document_tabs::with_actions(
            document_tabs::scroll("打开的文件").h(px(34.0)),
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
                    bar::Action::Primary,
                    move || state.save(tab),
                )
                .disabled(move || state.io.busy.get() || !tab.doc.with(Document::can_save)),
            )
        }))
}

fn empty(state: Workspace, palette: Palette) -> View {
    use crate::ui::launch::{self, AppRoute};
    let (route, title, description, open, hint) = match state.kind {
        Kind::Pak => (
            AppRoute::Pak,
            "打开 PopCap PAK",
            "浏览 PC XOR、Plain、Xbox 360 与 TV ZIP 归档，编辑文件后以校验过的格式重新保存。",
            "选择 PAK",
            "也可以把一个或多个 .pak / TV ZIP 文件拖到这里",
        ),
        Kind::Dzip => (
            AppRoute::Dzip,
            "打开或创建归档",
            "选择主 .dz/.dzip 与所有数字分卷。文件只在本地解析和重建。",
            "选择归档与分卷",
            "支持 DZ · Zlib · BZip · LZMA · Copy · Zero",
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
                        launch::action(palette, "新建归档", Some(NEW), false, move || {
                            state.blank()
                        })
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
                    label(INCOMPLETE, 11.0, 400, palette.warning)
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

fn directory_tree(state: Workspace, tab: Tab, palette: Palette) -> View {
    let directories = computed(move || {
        tab.doc
            .with(|doc| Arc::new(doc.catalog.directories.iter().cloned().collect::<Vec<_>>()))
    });
    let items = computed(move || {
        let root = nsh_core::t!("archive-root");
        directories.with(|paths| archive_tree_items(paths, &root))
    });
    let collapsed = tab.collapsed;
    studio::surface(palette)
        .min_h(px(0.0))
        .overflow_hidden()
        .test_id("archive-directories")
        .child(
            browser::panel_title(palette, nsh_core::t!("studio-folders"), TREE).child(dynamic(
                move || {
                    studio::badge(palette, directories.with(|paths| paths.len()).to_string())
                        .test_id("archive-directory-count")
                },
            )),
        )
        .child(dynamic(move || {
            let Some((items, folders)) = items.get() else {
                return view()
                    .flex_1()
                    .min_h(px(0.0))
                    .p(px(7.0))
                    .child(directory_button(
                        state,
                        tab,
                        palette,
                        String::new(),
                        false,
                        None,
                    ))
                    .child(live_rows(
                        move || directories.with(|dirs| dirs.len()),
                        browser::tree::ROW_HEIGHT,
                        move |row| {
                            directories
                                .with(|dirs| dirs.get(row).cloned())
                                .map_or_else(view, |path| {
                                    directory_button(state, tab, palette, path, false, None)
                                })
                        },
                    ))
                    .into_element();
            };
            let branches = folders.clone();
            tree()
                .items(items)
                .item_class(FOCUS_CLASS)
                .list_style(|style| style.p(px(7.0)))
                .test_id("archive-native-tree")
                .accessibility_label(nsh_core::t!("archive-tree"))
                .flex_1()
                .min_h(px(0.0))
                .expanded(move || {
                    Some(collapsed.with(|closed| {
                        folders
                            .iter()
                            .filter(|id| !closed.contains(id.as_ref()))
                            .cloned()
                            .collect::<Vec<_>>()
                    }))
                })
                .on_expanded_change(move |opened: &Vec<SharedString>| {
                    let opened: HashSet<&str> = opened.iter().map(SharedString::as_ref).collect();
                    collapsed.set(
                        branches
                            .iter()
                            .filter(|id| !opened.contains(id.as_ref()))
                            .map(ToString::to_string)
                            .collect(),
                    );
                })
                .selected(move || SelectValue::from(tab.directory.get()))
                .on_selected_change(move |path: &SharedString| {
                    tab.navigate(state.kind, path.to_string())
                })
                .render_item(move |entry: &TreeEntry| {
                    styled_archive_tree_row(state, tab, palette, collapsed, entry)
                })
                .into_element()
        }))
}

fn archive_tree_items(
    paths: &[String],
    root: &str,
) -> Option<(Vec<TreeItem>, Arc<Vec<SharedString>>)> {
    if paths.len() >= NODE_LIMIT {
        return None;
    }
    let mut children = BTreeMap::<&str, Vec<&str>>::new();
    for path in paths {
        children.entry(parent(path)).or_default().push(path);
    }
    let items = bounded_items("", paths.len() + 1, |path| {
        let label = if path.is_empty() { root } else { leaf(path) };
        Some((label, children.get(path).into_iter().flatten().copied()))
    })?;
    Some((
        items,
        Arc::new(
            children
                .keys()
                .map(|path| SharedString::from((*path).to_owned()))
                .collect(),
        ),
    ))
}

#[cfg(test)]
#[test]
fn archive_directory_tree_preserves_paths_and_includes_empty_directories() {
    let paths = ["audio", "audio/empty", "images"].map(String::from);
    let (items, opened) = archive_tree_items(&paths, "Archive root").unwrap();
    let root = &items[0];
    assert_eq!(root.label.as_ref(), "Archive root");
    assert_eq!(root.children[0].id.as_ref(), "audio");
    assert_eq!(root.children[0].children[0].id.as_ref(), "audio/empty");
    assert!(root.children[0].children[0].children.is_empty());
    assert_eq!(root.children[1].id.as_ref(), "images");
    assert_eq!(
        opened.iter().map(SharedString::as_ref).collect::<Vec<_>>(),
        ["", "audio"]
    );
    assert!(archive_tree_items(&["missing/parent".into()], "Archive root").is_none());
}

fn styled_archive_tree_row(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    collapsed: Signal<BTreeSet<String>>,
    entry: &TreeEntry,
) -> View {
    let toggle = entry.folder.then(|| {
        let path = entry.id.to_string();
        let key = path.clone();
        browser::tree::disclosure(
            palette,
            "archive-directory-toggle",
            move || collapsed.with(|closed| !closed.contains(&path)),
            move || {
                collapsed.update(|closed| {
                    if !closed.remove(&key) {
                        closed.insert(key.clone());
                    }
                });
            },
        )
    });
    directory_button(state, tab, palette, entry.id.to_string(), true, toggle)
}

fn directory_button(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    path: String,
    native: bool,
    toggle: Option<View>,
) -> View {
    let root = path.is_empty();
    let current = path.clone();
    browser::tree::DirectoryRow {
        name: if root {
            nsh_core::t!("archive-root")
        } else {
            leaf(&path).to_owned()
        },
        glyph: if root { ARCHIVE } else { FOLDER },
        depth: if root { 0 } else { path.split('/').count() },
        count: None,
        native,
    }
    .render(
        palette,
        move || tab.directory.with(|dir| *dir == current),
        move || tab.navigate(state.kind, path.clone()),
        toggle,
    )
}

fn file_table(state: Workspace, tab: Tab, palette: Palette, rows: ArchiveRows) -> View {
    let kind = state.kind;
    let width = signal(0.0);
    let height = signal(0.0);
    let narrow = computed(move || width.get() < 575.0);
    let columns = computed(move || {
        if tab.tiles.get() {
            browser::tile_columns(width.get())
        } else {
            1
        }
    });
    let count = computed(move || rows.visible.get().div_ceil(columns.get()));
    let blank_height =
        move || (height.get() - count.get() as f32 * browser::row_pitch(tab.tiles.get())).max(0.0);
    let choices = rows.choices(tab);
    browser::table(palette, "archive-file-table")
        .child(toolbar::list_header(state, tab, palette, narrow, choices))
        .child(
            choices.region(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(dynamic(move || {
                        table_header(kind, tab, palette, narrow.get() || tab.tiles.get(), choices)
                    }))
                    .child(
                        browser::entries().child(
                            view()
                                .flex_1()
                                .min_h(px(0.0))
                                .relative()
                                .on_layout(move |bounds: &Bounds<Points>| {
                                    height.set(bounds.size.height.0);
                                    width.set(bounds.size.width.0);
                                })
                                .child(when(
                                    move || count.get() > 0,
                                    move || {
                                        dynamic(move || {
                                            let tiles = tab.tiles.get();
                                            let cols = columns.get();
                                            let compact = narrow.get();
                                            browser::entry_rows(
                                                move || rows.visible.get(),
                                                cols,
                                                tiles,
                                                move |index| {
                                                    file_row(
                                                        state, tab, palette, rows, index, compact,
                                                        tiles,
                                                    )
                                                },
                                            )
                                            .test_id("archive-entry-list")
                                        })
                                    },
                                ))
                                // The blank area is a sibling of the rows, not an ancestor.
                                // NSH then never sees a row's held finger on both triggers.
                                .child(when(
                                    move || blank_height() > 0.5,
                                    move || {
                                        archive_menu(state, tab, palette, None, false)
                                            .absolute()
                                            .left_0()
                                            .right_0()
                                            .bottom_0()
                                            .h(move || px(blank_height()))
                                            .trigger(
                                                view()
                                                    .w_full()
                                                    .h_full()
                                                    .focusable(true)
                                                    .role(AccessibilityRole::Group)
                                                    .label(nsh_core::t!("archive-actions"))
                                                    .test_id("archive-list-blank")
                                                    .child(when(
                                                        move || rows.visible.get() == 0,
                                                        move || {
                                                            empty_file_list(
                                                                state.kind, tab, palette,
                                                            )
                                                        },
                                                    )),
                                            )
                                    },
                                )),
                        ),
                    ),
            ),
        )
        .child(when(
            move || rows.more() > 0,
            move || {
                button("再显示更多项目", move || {
                    tab.limit.update(|limit| *limit += state.kind.page_size())
                })
                .h(px(32.0))
                .focusable(true)
                .flex_shrink_0()
                .child(dynamic(move || {
                    let shown = rows.visible.get();
                    let total = rows.data.with(|rows| rows.len());
                    label(
                        format!(
                            "再显示 {} 项 · {shown} / {total}",
                            (total - shown).min(state.kind.page_size())
                        ),
                        11.0,
                        600,
                        palette.accent_text,
                    )
                }))
            },
        ))
}

fn empty_file_list(kind: Kind, tab: Tab, palette: Palette) -> View {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .p(px(12.0))
        .child(dynamic(move || {
            let (glyph, title, hint) =
                if !tab.query.with(String::is_empty) || tab.scope.get() != Scope::Directory {
                    (SEARCH, "没有匹配项", "尝试其他搜索关键词")
                } else {
                    let hint = match kind {
                        Kind::Pak => "可添加文件或新建文件夹",
                        Kind::Dzip => "可添加文件到当前目录",
                    };
                    (FOLDER, "此目录为空", hint)
                };
            view()
                .items_center()
                .gap(px(4.0))
                .child(icon(glyph, palette.muted, 24.0))
                .child(label(title, 12.0, 620, palette.muted))
                .child(label(hint, 11.0, 500, palette.faint))
        }))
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
                        .child(label("/", 11.0, 550, palette.faint))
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

fn table_cells(kind: Kind, compact: bool) -> View {
    browser::columns(match (kind, compact) {
        (_, true) => "minmax(0px,1fr) 62px 68px",
        (Kind::Pak, false) => "minmax(0px,1fr) 67px 81px 158px",
        (Kind::Dzip, false) => "minmax(0px,1fr) 89px 84px 78px 54px",
    })
}

fn table_header(
    kind: Kind,
    tab: Tab,
    palette: Palette,
    compact: bool,
    choices: SelectionList<Row>,
) -> View {
    let sort = move |title, key, right| {
        browser::sort_button(palette, tab.sort, title, key, right, move || {
            tab.selection.update(Selection::clear_press);
        })
    };
    if tab.tiles.get() {
        return choices.grid_header(palette, tab.sort, "archive-table-head");
    }
    browser::table_header(table_cells(kind, compact), palette, "archive-table-head")
        .px(px(17.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .min_w(px(0.0))
                .h_full()
                .child(choices.master(palette))
                .child(sort(nsh_core::t!("archive-name"), BrowserSortKey::Name, false).flex_1()),
        )
        .children(columns_for(kind, compact).into_iter().map(|(title, key)| {
            match key {
                Some(key) => sort(
                    title,
                    key,
                    key == BrowserSortKey::Size || kind == Kind::Dzip,
                ),
                None => view().child(
                    label(title, 11.0, 600, palette.muted)
                        .when(kind == Kind::Dzip, |text| text.text_right())
                        .when(kind == Kind::Pak, |t| t.ml(px(12.0))),
                ),
            }
        }))
}

fn columns_for(kind: Kind, compact: bool) -> Vec<(String, Option<BrowserSortKey>)> {
    use BrowserSortKey::{Size, Type};
    match kind {
        Kind::Pak if compact => vec![
            (nsh_core::t!("archive-type"), Some(Type)),
            (nsh_core::t!("archive-size"), Some(Size)),
        ],
        Kind::Dzip if compact => vec![
            (nsh_core::t!("archive-codec"), Some(Type)),
            (nsh_core::t!("archive-original"), Some(Size)),
        ],
        Kind::Pak => vec![
            (nsh_core::t!("archive-type"), Some(Type)),
            (nsh_core::t!("archive-size"), Some(Size)),
            (nsh_core::t!("desk-properties"), None),
        ],
        Kind::Dzip => vec![
            (nsh_core::t!("archive-original"), Some(Size)),
            (nsh_core::t!("archive-packed"), None),
            (nsh_core::t!("archive-codec"), Some(Type)),
            (nsh_core::t!("studio-volumes"), None),
        ],
    }
}

fn file_row(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    rows: ArchiveRows,
    index: usize,
    compact: bool,
    tiles: bool,
) -> View {
    let Some(row) = rows.data.with(|items| items.get(index).cloned()) else {
        return view();
    };
    let choices = rows.choices(tab);
    let styled = row.target.clone();
    let opened = styled.clone();
    let check = choices.checkbox(palette, &row.path, "archive-row-check", index, &row.target);
    let name = row.name().to_owned();
    let is_folder = row.kind == PakEntryKind::Directory;
    let pak = state.kind == Kind::Pak;
    let size = if pak {
        pak::format_bytes(row.size)
    } else {
        ui::units(row.size)
    };
    let codec = match row.compression {
        Some(value) => compression_label(value).to_string(),
        None if is_folder => nsh_core::t!("studio-folders"),
        None => "—".into(),
    };
    let packed = row.packed.map_or_else(|| "—".into(), ui::units);
    let volume = row
        .volume
        .map_or_else(|| "—".into(), |volume| volume.to_string());
    let detail = match &row.detail {
        RowDetail::Folder(count) if pak => nsh_core::t!("archive-entry-count", count = count),
        RowDetail::Folder(count) => nsh_core::t!("archive-file-count", count = count),
        RowDetail::Pak(metadata) => metadata.clone(),
        RowDetail::Dzip => format!("{packed} · Vol. {volume}"),
    };
    let outside = tab.scope.get() != Scope::Directory || !tab.query.with(String::is_empty);
    let subtitle = if outside {
        row.path.clone()
    } else {
        detail.clone()
    };
    let values = match (pak, compact) {
        (true, true) => vec![entry_kind(row.kind), size.clone()],
        (true, false) => vec![entry_kind(row.kind), size.clone(), detail],
        (false, true) => vec![codec.clone(), size.clone()],
        (false, false) => vec![size.clone(), packed, codec.clone(), volume],
    };
    let marked = move || tab.selection.with(|s| s.targets.contains(&styled));
    let ink_selected = marked.clone();
    let hover_ink = marked.clone();
    let trigger = if tiles {
        view()
            .w_full()
            .h_full()
            .gap(px(5.0))
            .p(px(11.0))
            .justify_center()
    } else {
        table_cells(state.kind, compact)
            .h(px(browser::ROW_HEIGHT))
            .px(px(9.0))
    };
    let trigger = browser::row(trigger, palette, marked, tiles)
        .label(name.clone())
        .test_id(if is_folder {
            "archive-directory-row"
        } else {
            "archive-file-row"
        })
        .text_color(move || {
            rgb(if ink_selected() {
                palette.ink
            } else {
                palette.muted
            })
        })
        .hover(move |s| {
            s.text_color(move || {
                rgb(if pak || hover_ink() {
                    palette.ink
                } else {
                    palette.muted
                })
            })
        });
    let trigger = choices.bind(trigger, index, row.target.clone(), move || {
        state.open_target(tab, opened.clone());
    });
    let title = table_row_text(name, 13.0, 630)
        .text_color(rgb(palette.ink))
        .test_id("archive-row-name");
    let badge = table_row_badge(pak, row.kind, &row.path, palette);
    let trigger = if tiles {
        let meta = if is_folder {
            size
        } else {
            format!("{size} · {codec}")
        };
        trigger
            .items_center()
            .child(check.absolute().top(px(9.0)).left(px(9.0)))
            .child(badge)
            .child(title.text_center())
            .child(label(meta, 11.0, 550, palette.muted).truncate())
    } else {
        trigger
            .child(
                browser::name_cell(
                    Some(check),
                    badge,
                    title,
                    (compact || outside || (!pak && is_folder))
                        .then(|| label(subtitle, 11.0, 450, palette.muted)),
                    compact,
                )
                .pr(px(9.0)),
            )
            .children(values.into_iter().enumerate().map(move |(index, value)| {
                table_row_text(value, 12.0, 510)
                    .when(pak && index == 2, |t| t.ml(px(12.0)))
                    .when(!pak || index == 1, |text| {
                        text.text_right().font_family(ARCHIVE_MONO)
                    })
                    .when(!pak && index == if compact { 0 } else { 2 }, |text| {
                        text.text_color(rgb(palette.accent_text))
                    })
            }))
    };
    view()
        .h_full()
        .min_w(px(0.0))
        .child(archive_menu(state, tab, palette, Some(row.target), is_folder).trigger(trigger))
}

fn table_row_text(value: String, size: f32, weight: u16) -> Text {
    text(value)
        .text_size(px(size))
        .line_height(px(size * 1.35))
        .font_weight(FontWeight(weight))
        .min_w(px(0.0))
        .number_of_lines(1)
}

fn table_row_badge(pak: bool, kind: PakEntryKind, path: &str, palette: Palette) -> View {
    let glyph = if pak && kind == PakEntryKind::File {
        Workspace::destination(path)
            .map(|kind| crate::ui::icons::route(kind.into()))
            .unwrap_or_else(|| entry_icon(kind))
    } else {
        entry_icon(kind)
    };
    let (fill, ink) = match kind {
        PakEntryKind::Directory => (rgb(palette.warning).alpha(0.12), palette.warning),
        PakEntryKind::File => (rgb(palette.accent_soft), palette.on_soft),
        PakEntryKind::Symlink => (
            rgb(if palette.dark { 0x2c3f4f } else { 0xebf6ff }),
            if palette.dark { 0x6dbeff } else { 0x0075b1 },
        ),
    };
    browser::file_badge(glyph, ink, fill).test_id("archive-row-icon")
}

fn archive_menu(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    target: Option<Target>,
    dir: bool,
) -> ContextMenuElement {
    let select = target.clone();
    let can_edit = target.is_some();
    let multiple = move || tab.selection.with(|s| s.targets.len() > 1);
    file_menu::context(palette)
        .disabled(move || state.io.busy.get())
        .on_open_change(move |event: &ContextMenuEvents| {
            if matches!(event, ContextMenuEvents::OpenChange(true, _))
                && let Some(target) = &select
                && !tab.selection.with_untracked(|s| s.targets.contains(target))
            {
                tab.selection.set(Selection::one(target.clone()));
            }
        })
        .child(
            target
                .clone()
                .filter(|_| dir || state.kind == Kind::Pak)
                .map(|open| {
                    file_menu::item(palette, nsh_core::t!("archive-open"), FOLDER, move || {
                        state.open_target(tab, open.clone());
                    })
                    .disabled(multiple)
                }),
        )
        .child(file_menu::item(
            palette,
            nsh_core::t!("archive-extract"),
            DOWNLOAD,
            move || state.extract(tab),
        ))
        .child(file_menu::divider(palette))
        .child((state.kind == Kind::Pak).then(|| {
            file_menu::item(
                palette,
                nsh_core::t!("studio-folder-new"),
                file_menu::FOLDER_ADD,
                move || state.show(Dialog::Folder(tab)),
            )
        }))
        .child(
            file_menu::item(palette, nsh_core::t!("archive-rename"), PENCIL, move || {
                if let Some(rename) = &target {
                    state.ask_rename(tab, rename.clone());
                }
            })
            .disabled(move || !can_edit || multiple()),
        )
        .child(
            file_menu::remove(palette, nsh_core::t!("archive-delete"), move || {
                state.ask_delete(tab)
            })
            .disabled(!can_edit),
        )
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

fn inspector(state: Workspace, tab: Tab, palette: Palette) -> View {
    studio::surface(palette)
        .overflow_hidden()
        .test_id("archive-inspector")
        .child(browser::panel_title(
            palette,
            nsh_core::t!("desk-properties"),
            PANELS,
        ))
        .child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
            tab.selection.with(|selection| {
                tab.doc.with(|doc| {
                    if selection.targets.len() > 1 {
                        multi_inspector(state, tab, palette, doc, selection)
                    } else {
                        inspector_body(state, tab, doc, selection.only().cloned(), palette)
                    }
                })
            })
        })))
}

fn multi_inspector(
    state: Workspace,
    tab: Tab,
    p: Palette,
    doc: &Document,
    selection: &Selection,
) -> View {
    let indices = doc.catalog.selected_indices(selection);
    let total = indices.iter().fold(0_u64, |size, &index| {
        size.saturating_add(doc.catalog.entries[index].size)
    });
    let paths = selection.targets.iter().filter_map(|target| {
        Some((
            doc.catalog.path(target)?,
            matches!(target, Target::Directory(_)),
        ))
    });
    browser::selection_summary(
        p,
        selection.targets.len(),
        indices.len(),
        Some(total),
        paths,
    )
    .p(px(14.0))
    .child(
        studio::action(
            p,
            nsh_core::t!("archive-delete-selected"),
            DELETE,
            false,
            move || state.ask_delete(tab),
        )
        .test_id("archive-delete-selected")
        .disabled(move || state.io.busy.get()),
    )
}

fn inspector_body(
    state: Workspace,
    tab: Tab,
    doc: &Document,
    selection: Option<Target>,
    palette: Palette,
) -> View {
    if let Data::Dzip(draft) = &doc.data {
        return dzip_inspector_body(state, tab, palette, doc, draft, selection);
    }
    let body = view().p(px(10.0)).gap(px(7.0));
    if let Some(target) = selection {
        match &target {
            Target::Directory(dir) => {
                return body
                    .child(browser::hero(palette, FOLDER, leaf(dir), "目录".into()))
                    .child(ui::fact(palette, "路径", dir.clone()))
                    .child(ui::fact(
                        palette,
                        "条目",
                        doc.catalog.entries_in(dir).to_string(),
                    ))
                    .child(edit_actions(state, tab, target, palette, false));
            }
            Target::Entry(id) => {
                let id = *id;
                match &doc.data {
                    Data::Pak(archive) => {
                        if let Some(entry) = archive.entry_at(id as usize) {
                            let path = model::normalized(&entry.path().to_string_lossy());
                            let open = Workspace::destination(&path).map(|kind| {
                                let entry = target.clone();
                                studio::action(
                                    palette,
                                    format!("{} · {}", nsh_core::t!("desk-open"), kind.label()),
                                    studio::PREVIEW,
                                    true,
                                    move || state.open_target(tab, entry.clone()),
                                )
                                .disabled(move || state.io.busy.get())
                                .test_id("archive-open-entry")
                            });
                            let mut details = body
                                .child(browser::hero(
                                    palette,
                                    entry_icon(entry.kind()),
                                    leaf(&path),
                                    format!("条目 #{id}"),
                                ))
                                .child(ui::fact(palette, "路径", path))
                                .child(ui::fact(palette, "类型", entry_kind(entry.kind())))
                                .child(ui::fact(
                                    palette,
                                    "大小",
                                    pak::format_bytes(entry.data().len() as u64),
                                ))
                                .child(ui::fact(
                                    palette,
                                    "时间",
                                    pak::timestamp_label(entry.timestamp()),
                                ));
                            if let Some(zip) = entry.zip_metadata() {
                                details = details
                                    .child(ui::fact(
                                        palette,
                                        "压缩",
                                        pak::zip_compression_label(zip.compression()).into(),
                                    ))
                                    .child(ui::fact(
                                        palette,
                                        "权限",
                                        pak::unix_mode_label(zip.unix_mode()),
                                    ));
                            }
                            return details.child(open).child(edit_actions(
                                state,
                                tab,
                                target,
                                palette,
                                entry.kind() != PakEntryKind::Directory,
                            ));
                        }
                    }
                    Data::Dzip(_) => unreachable!("DZip uses its own inspector layout"),
                }
            }
        }
    }
    match &doc.data {
        Data::Pak(archive) => body.child(pak_overview(palette, &doc.name, archive)),
        Data::Dzip(_) => unreachable!("DZip uses its own inspector layout"),
    }
}

fn dzip_facts<const N: usize>(palette: Palette, rows: [(&'static str, String); N]) -> View {
    let height = 34.0;
    view().pb(px(10.0)).children(rows.map(|(key, value)| {
        view()
            .h(px(height))
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .border_b_1()
            .border_color(rgba((palette.border << 8) | 0xb3))
            .child(
                label(key, 11.0, 400, palette.faint)
                    .w(px(68.0))
                    .flex_shrink_0(),
            )
            .child(
                label(value, 11.0, 400, palette.muted)
                    .flex_1()
                    .min_w(px(0.0))
                    .text_right()
                    .number_of_lines(1),
            )
    }))
}

fn dzip_inspector_body(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    doc: &Document,
    draft: &model::DzipDraft,
    selection: Option<Target>,
) -> View {
    let selected_hero = |glyph, title: &str, detail: String| {
        view()
            .h(px(62.0))
            .px(px(13.0))
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(ui::badge(palette, glyph, 36.0))
            .child(
                view()
                    .min_w(px(0.0))
                    .gap(px(3.0))
                    .child(label(title.to_owned(), 15.0, 640, palette.ink).number_of_lines(1))
                    .child(label(detail, 11.0, 400, palette.faint).number_of_lines(1)),
            )
    };
    let actions = |target: &Target, is_file| {
        edit_actions(state, tab, target.clone(), palette, is_file)
            .px(px(13.0))
            .pt(px(3.0))
            .pb(px(13.0))
    };
    match selection.as_ref() {
        Some(target @ Target::Directory(path)) => {
            return view()
                .child(selected_hero(FOLDER, leaf(path), "目录".into()))
                .child(
                    dzip_facts(
                        palette,
                        [
                            ("路径", path.clone()),
                            ("文件", doc.catalog.entries_in(path).to_string()),
                        ],
                    )
                    .px(px(13.0)),
                )
                .child(actions(target, false));
        }
        Some(target @ Target::Entry(id)) => {
            let id = *id;
            if let Some(entry) = draft.entry(id) {
                let codec = entry.compression.name().to_owned();
                let volume = entry.volume.to_string();
                return view()
                    .child(selected_hero(
                        FILE,
                        leaf(&entry.path),
                        format!("条目 #{}", entry.source_id.map_or(id as usize, |id| id + 1)),
                    ))
                    .child(
                        dzip_facts(
                            palette,
                            [
                                ("路径", entry.path.clone()),
                                ("原始大小", ui::units(entry.size)),
                                (
                                    "压缩大小",
                                    entry.packed_size.map_or_else(|| "—".into(), ui::units),
                                ),
                                (
                                    "数据块",
                                    entry.segments.as_ref().map_or(1, Vec::len).to_string(),
                                ),
                            ],
                        )
                        .px(px(13.0)),
                    )
                    .child(
                        select_field(
                            palette,
                            "压缩算法",
                            move || codec.clone(),
                            forms::compression_options(),
                            move |value| state.dzip_entry(tab, id, parse_compression(&value), None),
                        )
                        .px(px(13.0))
                        .pb(px(10.0)),
                    )
                    .child(
                        select_field(
                            palette,
                            "分卷",
                            move || volume.clone(),
                            (0..draft.options.volumes)
                                .map(|v| SelectItem::new(v.to_string(), format!("Volume {v}")))
                                .collect(),
                            move |value| state.dzip_entry(tab, id, None, value.parse().ok()),
                        )
                        .px(px(13.0))
                        .pb(px(10.0)),
                    )
                    .child(actions(target, true));
            }
        }
        None => {}
    }
    view()
        .pt(px(18.0))
        .pb(px(26.0))
        .px(px(26.0))
        .child(
            view()
                .items_center()
                .child(ui::badge(palette, ARCHIVE, 36.0).mb(px(12.0)))
                .child(
                    label(doc.name.clone(), 15.0, 650, palette.ink)
                        .line_height(px(15.0))
                        .number_of_lines(1),
                )
                .child(
                    label(
                        if draft.opened() {
                            "已打开的 DZip 归档"
                        } else {
                            "新建 DZip 归档"
                        },
                        12.0,
                        440,
                        palette.muted,
                    )
                    .line_height(px(16.0))
                    .mt(px(3.0))
                    .number_of_lines(1),
                ),
        )
        .child(toolbar::volumes(tab, doc, palette))
        .child(dzip_facts(
            palette,
            [
                ("文件", draft.entries.len().to_string()),
                ("数据块", draft.chunks.to_string()),
                ("源大小", ui::units(draft.source_size)),
                (
                    "默认算法",
                    compression_label(draft.options.compression).into(),
                ),
                (
                    "对齐",
                    if draft.options.alignment == 0 {
                        "无".into()
                    } else {
                        format!("{} B", draft.options.alignment)
                    },
                ),
            ],
        ))
}

fn pak_overview(palette: Palette, title: &str, archive: &PakArchive) -> View {
    let options = archive.options();
    let separator = match options.path_separator {
        PathSeparator::Preserve => "保留原样",
        PathSeparator::ForwardSlash => "/",
        PathSeparator::Backslash => "\\",
    };
    let compressed = matches!(
        options.format,
        PakFormat::Flat {
            compression: PakCompression::Zlib,
            ..
        } | PakFormat::TvZip {
            compression: ZipCompression::Deflated
        }
    );
    let header = view()
        .items_center()
        .gap(px(5.0))
        .py(px(8.0))
        .child(ui::badge(palette, ARCHIVE, 38.0).mb(px(4.0)))
        .child(label(title.to_owned(), 15.0, 640, palette.ink).number_of_lines(1));
    view()
        .test_id("pak-archive-properties")
        .gap(px(7.0))
        .child(header)
        .child(ui::fact(
            palette,
            "源格式",
            pak::source_format_label(archive).into(),
        ))
        .child(
            (archive.source_info().map(|info| info.format) != Some(options.format)).then(|| {
                ui::fact(
                    palette,
                    "输出格式",
                    pak::format_label(options.format).into(),
                )
            }),
        )
        .child(ui::fact(palette, "路径分隔符", separator.into()))
        .child(compressed.then(|| {
            let level = match options.compression_level {
                CompressionLevel::Fast => "快速",
                CompressionLevel::Default => "默认",
                CompressionLevel::Best => "最佳",
            };
            ui::fact(palette, "输出压缩级别", level.into())
        }))
}

fn edit_actions(
    state: Workspace,
    tab: Tab,
    target: Target,
    palette: Palette,
    replace: bool,
) -> View {
    let id = match &target {
        Target::Entry(id) if replace => Some(*id),
        _ => None,
    };
    let busy = move || state.io.busy.get();
    let rename = ui::action(palette, "重命名", Some(PENCIL), false, move || {
        state.ask_rename(tab, target.clone())
    })
    .h(px(40.0))
    .flex_1()
    .min_w(px(0.0))
    .disabled(busy);
    let delete = ui::action(palette, "删除", Some(DELETE), false, move || {
        state.ask_delete(tab)
    })
    .h(px(40.0))
    .flex_1()
    .min_w(px(0.0))
    .disabled(busy);
    let edits = view().flex_row().gap(px(6.0)).child(rename).child(delete);
    if let Some(id) = id {
        let replace = ui::action(palette, "替换", Some(REPLACE), false, move || {
            state.replace(tab, id)
        })
        .h(px(40.0))
        .flex_1()
        .min_w(px(0.0))
        .disabled(busy);
        view()
            .gap(px(6.0))
            .child(view().flex_row().child(replace))
            .child(edits)
    } else {
        edits
    }
}

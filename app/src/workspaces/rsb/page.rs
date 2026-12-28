use std::sync::Arc;

use nsh_base::CheckboxElement;
use nsh_core::{keymap::Keystroke, prelude::*};
use rsb_tool::{
    domain::{BrowserItem, PacketDocument, RowSelection, file_kind, format_bytes},
    editing::visible_packet_count,
    view_model::{ArchiveRowFilter, ArchiveRowSource, BrowserSortKey, PacketItemSource},
};

use super::{
    context, file_panes, packet_ops, resources,
    session::{ArchiveSnapshot, FileDialogMode, PacketFileDialog, RsbTab, RsbWorkspace},
    texture_dialog,
};
use crate::ui::{
    Palette,
    dialog::{self, Action},
    document_tabs as tabs,
    expressive::{self, Edge},
    file_menu,
    form::input_field,
    label,
    list::live_rows,
    panels, studio,
};
use crate::workspaces::archive_browser as browser;

pub(super) const ARCHIVE: &str = "M4 7h16v13H4V7Zm-1-3h18v3H3V4Zm6 7h6";
pub(super) const FOLDER: &str = "M3 7V5h7l2 2h9v12H3V7Z";
pub(super) const FILE: &str = "M6 3h8l4 4v14H6V3Zm8 0v5h4";
pub(super) const LEFT: &str = "m14 6-6 6 6 6";
pub(super) const RIGHT: &str = "m10 6 6 6-6 6";
pub(super) const PACKAGE: &str = "m12 3 8 4.5v9L12 21l-8-4.5v-9L12 3Zm-8 4.5 8 4.5 8-4.5M12 12v9";
const FOLDER_BADGE: &str = "M3 6.5A2.5 2.5 0 0 1 5.5 4H10l2 2h6.5A2.5 2.5 0 0 1 21 8.5v8A2.5 2.5 0 0 1 18.5 19h-13A2.5 2.5 0 0 1 3 16.5v-10Z";
const IMAGE_BADGE: &str = "M4 4h16v16H4V4Zm0 12 5-5 4 4 2-2 5 5M15.5 8.5h.01";
const OPEN_ARCHIVE: &str = "M3 6.75A2.75 2.75 0 0 1 5.75 4h4l2 2h6.5A2.75 2.75 0 0 1 21 8.75v8.5A2.75 2.75 0 0 1 18.25 20H5.75A2.75 2.75 0 0 1 3 17.25V6.75Zm0 3.25h18";

pub(crate) fn rsb_page(
    state: RsbWorkspace,
    palette: Palette,
    width: f32,
    height: Memo<f32>,
) -> View {
    #[cfg(target_arch = "wasm32")]
    watch_drops(state);
    let viewport = untracked(window).width.0;
    let narrow = viewport <= 720.0;
    let shallow = computed(move || height.get() < 685.0);
    let inset = if narrow { 6.0 } else { 10.0 };
    let page = view()
        .test_id("rsb-workspace")
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .px(px(inset))
        .pt(px(if narrow { 2.0 } else { 4.0 }))
        .pb(px(if narrow { 6.0 } else { 10.0 }))
        .gap(px(if narrow { 7.0 } else { 10.0 }))
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
        .capture_keys(KeyCapture::keys(
            [
                "ctrl+s",
                "cmd+s",
                "ctrl+shift+s",
                "cmd+shift+s",
                "ctrl+o",
                "cmd+o",
            ]
            .into_iter()
            .filter_map(|binding| Keystroke::parse_with(binding, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if (event.modifiers.cmd || event.modifiers.ctrl) && !event.modifiers.alt {
                match event.key.as_str() {
                    "o" | "O" => state.choose(),
                    "s" | "S" => {
                        if let Some(tab) = state.active.get_untracked() {
                            state.save(tab, event.modifiers.shift);
                        }
                    }
                    _ => {}
                }
            }
        })
        .child(when(
            move || state.active.get().is_some(),
            move || archive_tabs(state, palette, width),
        ))
        .child(
            view()
                .test_id("rsb-workspace-card")
                .gap(px(8.0))
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || {
                    let Some(tab) = state.active.get() else {
                        return empty_stage(state, palette);
                    };
                    let available = width - 2.0 * inset;
                    let resources = state.explorer.get();
                    let body = if resources {
                        resources::explorer(state, tab, palette, available, height)
                    } else {
                        file_browser(state, tab, palette, available)
                    };
                    // A short landscape window must still have room for a
                    // selectable row when filters or export controls expand.
                    if shallow.get() {
                        // Leave a full row below expanded filters, even with a
                        // two-line status. The desktop heading is 14 points taller.
                        let min_height = if !resources {
                            315.0
                        } else if resources::stacked_address(available, height.get()) {
                            472.0 + 40.0
                        } else if narrow {
                            472.0
                        } else {
                            472.0 + 14.0
                        };
                        view().flex_1().min_h(px(0.0)).child(
                            scroll()
                                .flex_1()
                                .min_h(px(0.0))
                                .test_id("rsb-short-scroll")
                                .child(
                                    body.min_h(px(min_height))
                                        .h(move || px((height.get() - 152.0).max(min_height))),
                                ),
                        )
                    } else {
                        body
                    }
                }))
                .child(when(
                    move || {
                        let active = state.active.get();
                        if state.explorer.get()
                            && active.is_some_and(|tab| {
                                tab.scan
                                    .with(|scan| matches!(scan, super::session::Scan::Ready(_)))
                            })
                        {
                            return false;
                        }
                        active.is_some()
                            || state.opening.get() > 0
                            || state.notice.with(Option::is_some)
                    },
                    move || status_bar(state, palette),
                ))
                .child(when(
                    move || state.drag_over.get(),
                    move || crate::ui::workspace::drop_indicator(palette, "释放以打开 RSB 归档"),
                )),
        )
        .child(dynamic(move || {
            state
                .pending_close
                .get()
                .map(|tab| discard_dialog(state, tab, palette))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            tab.physical_deletion.with(|draft| {
                draft
                    .as_ref()
                    .map(|draft| packet_ops::delete_selected(tab, palette, draft.prompt.clone()))
            })
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            tab.file_dialog
                .get()
                .map(|draft| packet_file_dialog(tab, palette, draft))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            tab.rsg_dialog
                .get()
                .map(|draft| packet_ops::dialog(tab, palette, draft))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            tab.import_dialog.with(|draft| {
                draft
                    .as_ref()
                    .map(|draft| texture_dialog::import_dialog(tab, palette, draft))
            })
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            tab.attributes_dialog
                .get()
                .map(|draft| texture_dialog::attributes_dialog(tab, palette, draft))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            (tab.show_file_properties.get() && !state.explorer.get())
                .then(|| file_panes::properties_dialog(tab, palette))
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            let mode = computed(move || {
                tab.draft
                    .with(|draft| draft.as_ref().map(|draft| draft.mode))
            });
            Some(dynamic(move || {
                mode.get().map(|mode| resources::editor(tab, palette, mode))
            }))
        }));
    #[cfg(not(target_arch = "wasm32"))]
    let page = page
        .on_file_drag_enter(move || state.drag_over.set(true))
        .on_file_drag_leave(move || state.drag_over.set(false))
        .on_file_drop(move |event: &FileDropEvent| state.drop_native(event));
    page
}

#[cfg(target_arch = "wasm32")]
fn watch_drops(state: RsbWorkspace) {
    use crate::browser_files::{FileDrag, drops};
    use futures_util::StreamExt;

    if let Ok(mut incoming) = drops("[data-testid='rsb-workspace']", false) {
        drop(spawn(async move {
            while let Some(event) = incoming.next().await {
                match event {
                    FileDrag::Hovered(hovered) => state.drag_over.set(hovered),
                    FileDrag::Dropped(files) => state.open(files.files),
                }
            }
        }));
    }
}

fn archive_tabs(state: RsbWorkspace, palette: Palette, width: f32) -> View {
    use crate::ui::commands as bar;
    let width = tabs::width(width);
    tabs::strip(palette)
        .child(tabs::with_actions(
            tabs::scroll("RSB 归档"),
            tabs::list().child(each(
                state.tabs,
                |tab| tab.id,
                move |tab, _| {
                    let tab = tab.get_untracked();
                    let name = computed(move || {
                        tab.data
                            .with(|data| SharedString::from(data.document.display_name.clone()))
                    });
                    let selected = move || state.active.get() == Some(tab);
                    let dirty = move || tab.data.with(ArchiveSnapshot::dirty);
                    tabs::tab(
                        palette,
                        width,
                        selected,
                        tabs::tab_label(
                            palette,
                            move || name.get(),
                            selected,
                            dirty,
                            move || state.activate(tab),
                        )
                        .test_id("rsb-tab")
                        .focusable(true)
                        .child(when(dirty, move || {
                            tabs::unsaved_dot(palette).test_id("rsb-unsaved")
                        })),
                        tabs::close_button(
                            palette,
                            move || SharedString::from(format!("关闭 {}", name.get())),
                            selected,
                            move || state.request_close(tab),
                        )
                        .disabled(move || tab.busy()),
                    )
                },
            )),
            tabs::add_button(palette, "打开新标签页", move || state.choose())
                .test_id("rsb-new-tab"),
        ))
        .child(bar::group(state.active, move |tab, row| {
            row.child(
                bar::command(
                    palette,
                    "rsb-quick-save-as",
                    nsh_core::t!("desk-save-as"),
                    bar::SAVE_AS,
                    bar::Action::First,
                    move || state.save(tab, true),
                )
                .disabled(move || tab.busy()),
            )
            .child(
                bar::command(
                    palette,
                    "rsb-quick-save",
                    nsh_core::t!("desk-save"),
                    bar::SAVE,
                    bar::Action::Primary,
                    move || state.save(tab, false),
                )
                .disabled(move || tab.busy() || !tab.data.with(ArchiveSnapshot::dirty)),
            )
        }))
}

fn empty_stage(state: RsbWorkspace, palette: Palette) -> View {
    use crate::ui::{
        launch::{self, AppRoute},
        workspace,
    };
    launch::landing(
        palette,
        AppRoute::Rsb,
        "rsb-empty-mark",
        view()
            .test_id("rsb-empty")
            .child(launch::title(palette, "打开 RSB 归档").test_id("rsb-empty-title"))
            .child(
                launch::description(
                    palette,
                    "浏览 RSG 数据包、编辑文件与属性，并直接预览或导出 PTX 纹理。",
                )
                .test_id("rsb-empty-caption"),
            )
            .child(
                workspace::formats(palette, ["RSB", "RSG", "PTX", "RTON"])
                    .test_id("rsb-empty-formats"),
            )
            .child(
                launch::action(palette, "打开", Some(OPEN_ARCHIVE), true, move || {
                    state.choose()
                })
                .mt(px(10.0))
                .test_id("rsb-open"),
            ),
    )
}

pub(super) fn workspace_notice(
    state: RsbWorkspace,
    active: Option<RsbTab>,
) -> Option<(String, bool)> {
    state
        .notice
        .get()
        .or_else(|| (state.opening.get() > 0).then(|| ("正在读取归档索引…".into(), false)))
        .or_else(|| {
            active.and_then(|tab| {
                tab.operation
                    .get()
                    .map(|work| (work.to_string(), false))
                    .or_else(|| tab.notice.get())
            })
        })
}

fn status_bar(state: RsbWorkspace, palette: Palette) -> View {
    let physical = computed(move || !state.explorer.get() && state.active.with(Option::is_some));
    let count = computed(move || {
        if !physical.get() {
            return None;
        }
        let tab = state.active.get()?;
        if let Some(packet) = tab.packet.get() {
            Some(tab.packet_dir.with(|directory| {
                packet
                    .directory_index
                    .item_count_with_virtual(directory, &tab.virtual_dirs(packet.record.index))
            }))
        } else {
            Some(
                tab.data
                    .with(|data| visible_packet_count(&data.document, &data.edits, &data.removed)),
            )
        }
    });
    view()
        .h(move || px(if physical.get() { 36.0 } else { 30.0 }))
        .flex_shrink_0()
        .px(move || px(if physical.get() { 16.0 } else { 12.0 }))
        .flex_row()
        .items_center()
        .rounded(px(14.0))
        .bg(rgb(crate::ui::mix(
            palette.tool_surface(),
            palette.accent_text,
            7,
        )))
        .test_id("rsb-status")
        .child(dynamic(move || {
            let active = state.active.get();
            let physical = physical.get();
            let (message, error) = workspace_notice(state, active).unwrap_or_else(|| {
                active.map_or_else(
                    || ("打开或拖入一个 RSB 归档".into(), false),
                    |tab| {
                        tab.data.with(|data| {
                            let document = &data.document;
                            let message = if physical {
                                format!(
                                    "已打开 {} · {} 个 RSG 包",
                                    document.display_name,
                                    visible_packet_count(document, &data.edits, &data.removed),
                                )
                            } else {
                                format!(
                                    "{} · {}",
                                    document.display_name,
                                    format_bytes(document.byte_len)
                                )
                            };
                            (message, false)
                        })
                    },
                )
            });
            view()
                .w_full()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .min_w(px(0.0))
                .child(
                    view()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded(px(3.0))
                        .flex_shrink_0()
                        .bg(rgb(if error {
                            palette.error
                        } else if physical {
                            0x4caf7d
                        } else {
                            palette.accent
                        })),
                )
                .child(
                    label(
                        message,
                        11.0,
                        if physical { 400 } else { 530 },
                        if error { palette.error } else { palette.muted },
                    )
                    .flex_1()
                    .number_of_lines(1),
                )
                .child(count.get().map(|count| {
                    label(format!("{count} 个项目"), 11.0, 400, palette.muted)
                        .flex_shrink_0()
                        .number_of_lines(1)
                }))
        }))
}

// Physical files and logical resources share their column widths. Each
// view retains its own choice of whether to show the details pane.
pub(super) fn browser_panes(
    state: RsbWorkspace,
    details: Signal<bool>,
    width: f32,
) -> browser::Panes {
    browser::Panes::new(
        ["panels/rsb-folders-width", "panels/rsb-details-width"],
        move || width,
        if width > 1220.0 { 470.0 } else { 420.0 },
        move || width > 700.0 && state.folders.get(),
        move || width > 920.0 && details.get(),
    )
}

pub(super) fn browser_heading(
    state: RsbWorkspace,
    tab: RsbTab,
    p: Palette,
    host_width: f32,
) -> View {
    let resources = state.explorer.get_untracked();
    let wide = host_width > 700.0;
    let mut heading = browser::heading(
        p,
        if resources {
            "rsb-resource-heading"
        } else {
            "rsb-file-heading"
        },
    )
    .when(!wide, |s| s.px(px(8.0)).py(px(7.0)));
    if wide {
        heading = heading.child(dynamic(move || {
            tab.data.with(|data| {
                let archive = &data.document;
                studio::identity(
                    p,
                    crate::navigation::AppRoute::Rsb,
                    "rsb-document-name",
                    archive.display_name.clone(),
                    format!(
                        "RSB v{}  ·  {}  ·  {} RSG  ·  {} PTX",
                        archive.header.version,
                        format_bytes(archive.byte_len),
                        visible_packet_count(archive, &data.edits, &data.removed),
                        data.ptx.len()
                    ),
                )
                .flex_1()
            })
        }));
    }
    heading
        .child(
            expressive::connected()
                .test_id("rsb-browser-views")
                .when(!wide, |s| s.flex_1())
                .children(
                    [
                        (
                            false,
                            "文件浏览",
                            "rsb-show-files",
                            nsh_core::t!("studio-rsb-material"),
                        ),
                        (
                            true,
                            "资源管理器",
                            "rsb-show-resources",
                            nsh_core::t!("studio-rsb-resources"),
                        ),
                    ]
                    .map(|(target, name, id, title)| {
                        expressive::choice(
                            p,
                            title,
                            if target { Edge::Last } else { Edge::First },
                            move || target == resources,
                            move || {
                                if target != resources {
                                    state.show_resources(target);
                                }
                            },
                        )
                        .label(name)
                        .test_id(id)
                        .when(!wide, |s| s.flex_1())
                    }),
                ),
        )
        .child(wide.then(|| {
            when(
                move || {
                    !resources
                        || tab
                            .scan
                            .with(|scan| matches!(scan, super::session::Scan::Ready(_)))
                },
                move || {
                    let tree = panels::toggle(
                        p,
                        "rsb-toggle-folders",
                        nsh_core::t!("studio-folders"),
                        crate::ui::commands::LIST,
                        state.folders,
                    );
                    if host_width <= 920.0 {
                        return tree;
                    }
                    let (id, flag) = if resources {
                        ("rsb-toggle-details", tab.details)
                    } else {
                        ("rsb-toggle-file-details", state.file_details)
                    };
                    expressive::pair(
                        tree,
                        panels::toggle(p, id, nsh_core::t!("desk-details"), panels::DETAILS, flag),
                        36.0,
                    )
                },
            )
        }))
        .child(resources.then(|| {
            let import = move || tab.import_manifest();
            let glyph = "M13 3h6v18h-6M3 12h12m-5-5 5 5-5 5";
            expressive::pair(
                studio::icon_action(
                    p,
                    "重新扫描",
                    "M3 12a9 9 0 1 1 3 7M3 5v7h7",
                    move || tab.rescan(),
                )
                .size(px(40.0))
                .test_id("rsb-rescan-catalog")
                .disabled(move || !tab.can_import()),
                (if wide {
                    studio::action(p, "导入清单", glyph, true, import)
                } else {
                    studio::icon_action(p, "导入清单", glyph, import)
                        .size(px(40.0))
                        .bg(rgb(p.accent_soft))
                })
                .test_id("rsb-import-manifest")
                .disabled(move || !tab.can_import()),
                40.0,
            )
        }))
        .child((!resources).then(|| {
            dynamic(move || {
                let packet = tab.packet.with(Option::is_some);
                let open = signal(false);
                let plus = if packet {
                    "M12 5v14M5 12h14"
                } else {
                    file_menu::ADD
                };
                let button = move |title: SharedString, run: fn(RsbTab)| {
                    let add = move || run(tab);
                    (if wide {
                        studio::action(p, title, plus, true, add).child(
                            packet
                                .then(|| expressive::arrow(Palette::ON_ACCENT, move || open.get())),
                        )
                    } else {
                        studio::icon_action(p, title, plus, add)
                    })
                    .test_id("rsb-new-item")
                    .disabled(move || tab.busy())
                };
                if !packet {
                    return button(nsh_core::t!("studio-rsb-add").into(), |tab| {
                        tab.open_rsg_dialog(super::session::RsgEditMode::Add)
                    });
                }
                view().child(
                    file_menu::anchored(p, open, button(nsh_core::t!("desk-new").into(), |_| {}))
                        .align(Align::End)
                        .child(
                            file_menu::item(
                                p,
                                nsh_core::t!("studio-import-files"),
                                file_menu::ADD,
                                move || tab.add_packet_files(),
                            )
                            .test_id("rsb-packet-add-files"),
                        )
                        .child(
                            file_menu::item(
                                p,
                                nsh_core::t!("studio-folder-new"),
                                file_menu::FOLDER_ADD,
                                move || tab.open_file_dialog(FileDialogMode::CreateDirectory),
                            )
                            .test_id("rsb-packet-new-folder"),
                        ),
                )
            })
        }))
}

fn file_browser(state: RsbWorkspace, tab: RsbTab, palette: Palette, host_width: f32) -> View {
    let narrow = host_width <= 700.0;
    let panes = browser_panes(state, state.file_details, host_width);
    let columns = computed(move || {
        PhysicalColumns::for_width(host_width - panes.left.space() - panes.right.space())
    });
    let show_details = move || host_width > 920.0 && state.file_details.get();
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-file-browser")
        .gap(px(8.0))
        .child(browser_heading(state, tab, palette, host_width))
        .child(
            panes.body(
                palette,
                ["rsb-folders-splitter", "rsb-inspector-splitter"],
                (!narrow).then(|| panes.left.dock(file_panes::tree(tab, palette).flex_1())),
                browser::table(palette, "rsb-file-table")
                    .child(file_panes::address(tab, palette, host_width))
                    .child(dynamic(move || {
                        tab.file_route_revision.get();
                        let columns = columns.get();
                        match tab.packet.get() {
                            Some(packet) => {
                                packet_files(tab, palette, packet, columns, show_details())
                            }
                            None => archive_packets(tab, palette, columns, show_details()),
                        }
                    })),
                when(show_details, move || {
                    panes
                        .right
                        .dock(file_panes::inspector(tab, palette).flex_1())
                }),
            ),
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PhysicalColumns {
    Desktop,
    Compact,
    Phone,
}

impl PhysicalColumns {
    fn for_width(host_width: f32) -> Self {
        if host_width < 455.0 {
            Self::Phone
        } else if host_width < 600.0 {
            Self::Compact
        } else {
            Self::Desktop
        }
    }

    fn grid(self) -> View {
        let tracks = match self {
            Self::Desktop => "minmax(0px, 1.8fr) minmax(100px, 0.9fr) 90px 90px 62px",
            Self::Compact => "minmax(0px, 1fr) 100px 86px 58px",
            Self::Phone => "minmax(0px, 1fr) 74px 52px",
        };
        browser::columns(tracks)
            .gap(px(if self == Self::Phone { 6.0 } else { 10.0 }))
            .px(px(if self == Self::Phone { 9.0 } else { 14.0 }))
    }

    fn entry_cells(
        self,
        row: View,
        palette: Palette,
        kind: impl Into<SharedString>,
        size: impl Into<SharedString>,
        packed: impl Into<SharedString>,
        ratio: impl Into<SharedString>,
    ) -> View {
        row.child(
            label(kind, 11.0, 400, palette.muted)
                .line_height(px(14.0))
                .number_of_lines(2),
        )
        .child((self != Self::Phone).then(|| physical_number(palette.faint, size, 400)))
        .child((self == Self::Desktop).then(|| physical_number(palette.faint, packed, 400)))
        .child(physical_number(palette.faint, ratio, 400))
    }
}

enum FileBadge {
    Packet,
    BrokenPacket,
    Directory,
    File,
    Texture,
}

fn physical_entry(
    palette: Palette,
    name: impl Into<SharedString>,
    details: impl Into<SharedString>,
    badge: FileBadge,
    check: CheckboxElement,
    narrow: bool,
) -> View {
    let (glyph, ink, tint) = match badge {
        FileBadge::Packet => (
            PACKAGE,
            palette.accent_text,
            (palette.accent_soft << 8) | 0xff,
        ),
        FileBadge::BrokenPacket => (PACKAGE, 0xba5c5c, 0xc9676721),
        FileBadge::Directory => (FOLDER_BADGE, 0xb18436, 0xd6a64d26),
        FileBadge::File => (FILE, 0x6682a4, 0x708eb31f),
        FileBadge::Texture => (IMAGE_BADGE, 0x6682a4, 0x708eb31f),
    };
    browser::name_cell(
        Some(check),
        browser::file_badge(glyph, ink, rgba(tint)).test_id("rsb-file-badge"),
        label(name, 13.0, 620, palette.ink),
        Some(label(details, 11.0, 490, palette.muted)),
        narrow,
    )
}

fn physical_number(ink: u32, text: impl Into<SharedString>, weight: u16) -> Text {
    label(text, 12.0, weight, ink)
        .tabular_nums()
        .text_right()
        .number_of_lines(1)
}

pub(super) type PhysicalList = browser::SelectionList<RowSelection, RsbTab>;

fn focused_position(choices: PhysicalList) -> Option<usize> {
    choices
        .selection
        .file_selection
        .with_untracked(|selection| {
            let focused = selection.focused.as_ref()?;
            choices
                .items
                .with_untracked(|keys| keys.iter().position(|key| key == focused))
        })
}

fn physical_table(
    choices: PhysicalList,
    palette: Palette,
    columns: PhysicalColumns,
    show_details: bool,
    list: impl IntoElement,
) -> View {
    let narrow = columns == PhysicalColumns::Phone;
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(file_panes::toolbar(choices, palette, show_details, narrow))
        .child(
            choices.region(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .min_w(px(0.0))
                    .child(file_table_header(choices, palette, columns))
                    .child(list),
            ),
        )
}

fn archive_packets(
    tab: RsbTab,
    palette: Palette,
    columns: PhysicalColumns,
    show_details: bool,
) -> View {
    let rows = computed(move || {
        tab.data.with(|data| {
            ArchiveRowSource::new(&data.document, data.edits.clone(), data.removed.clone())
                .build_rows()
        })
    });
    let indices = computed(move || {
        if !tab
            .file_kind
            .with(|kind| matches!(kind.as_str(), "" | "all" | "packet"))
        {
            return Arc::new(Vec::new());
        }
        ArchiveRowFilter {
            rows: rows.get(),
            query: tab.packet_query.get(),
            sort: tab.packet_sort.get(),
        }
        .indices()
    });
    let choices = browser::SelectionList {
        selection: tab,
        items: computed(move || {
            rows.with(|rows| {
                indices.with(|indices| {
                    Arc::new(
                        indices
                            .iter()
                            .map(|&i| RowSelection::Packet(rows[i].index))
                            .collect(),
                    )
                })
            })
        }),
    };
    physical_table(
        choices,
        palette,
        columns,
        show_details,
        restore_file_list(
            tab,
            live_rows(
                move || indices.with(|indices| indices.len()),
                browser::ROW_HEIGHT,
                move |position| {
                    let index = indices.with(|indices| indices.get(position).copied());
                    let Some(row) = index.and_then(|i| rows.with(|rows| rows.get(i).cloned()))
                    else {
                        return view();
                    };
                    let target = RowSelection::Packet(row.index);
                    let check =
                        choices.checkbox(palette, &row.name, "rsb-file-check", position, &target);
                    let trigger = physical_row(choices, position, palette, target.clone(), columns)
                        .test_id("rsb-packet-row")
                        .label(row.name.clone())
                        .child(physical_entry(
                            palette,
                            row.name,
                            row.subtitle,
                            if row.error {
                                FileBadge::BrokenPacket
                            } else {
                                FileBadge::Packet
                            },
                            check,
                            columns == PhysicalColumns::Phone,
                        ));
                    let trigger = columns.entry_cells(
                        trigger,
                        palette,
                        row.compression,
                        row.unpacked_size,
                        row.stored_size,
                        row.ratio,
                    );
                    context::row(tab, palette, target, trigger)
                },
            ),
            browser::ROW_HEIGHT,
            focused_position(choices),
        )
        .test_id("rsb-packets"),
    )
}

fn packet_files(
    tab: RsbTab,
    palette: Palette,
    packet: Arc<PacketDocument>,
    columns: PhysicalColumns,
    show_details: bool,
) -> View {
    let items = computed({
        let packet = packet.clone();
        move || {
            let kind = tab.file_kind.get();
            PacketItemSource {
                index: Some(packet.directory_index.clone()),
                files: Some(packet.files.clone()),
                directory: tab.packet_dir.get(),
                virtual_directories: tab.virtual_dirs(packet.record.index),
                query: tab.packet_query.get(),
                sort: tab.packet_sort.get(),
            }
            .filtered_items(|item| {
                matches!(
                    (kind.as_str(), item),
                    ("" | "all", _)
                        | ("directory", BrowserItem::Directory { .. })
                        | ("file", BrowserItem::File { .. })
                )
            })
        }
    });
    let choices = browser::SelectionList {
        selection: tab,
        items: computed(move || {
            items.with(|items| {
                Arc::new(
                    items
                        .iter()
                        .map(|item| match item {
                            BrowserItem::File { file_index, .. } => RowSelection::File(*file_index),
                            BrowserItem::Directory { path, .. } => {
                                RowSelection::Directory(path.clone())
                            }
                        })
                        .collect(),
                )
            })
        }),
    };
    physical_table(
        choices,
        palette,
        columns,
        show_details,
        context::packet_list(
            tab,
            palette,
            restore_file_list(
                tab,
                live_rows(
                    move || items.with(|items| items.len()),
                    browser::ROW_HEIGHT,
                    move |position| match items.with(|items| items.get(position).cloned()) {
                        Some(BrowserItem::Directory {
                            name,
                            path,
                            byte_len,
                            file_count,
                        }) => {
                            let target = RowSelection::Directory(path);
                            let check = choices.checkbox(
                                palette,
                                &name,
                                "rsb-file-check",
                                position,
                                &target,
                            );
                            let row =
                                physical_row(choices, position, palette, target.clone(), columns)
                                    .label(name.clone())
                                    .test_id("rsb-packet-directory-row")
                                    .child(physical_entry(
                                        palette,
                                        name,
                                        format!("{file_count} 个文件"),
                                        FileBadge::Directory,
                                        check,
                                        columns == PhysicalColumns::Phone,
                                    ));
                            let row = columns.entry_cells(
                                row,
                                palette,
                                "文件夹",
                                format_bytes(byte_len),
                                "—",
                                "—",
                            );
                            context::row(tab, palette, target, row)
                        }
                        Some(BrowserItem::File { name, file_index }) => {
                            let file = &packet.files[file_index];
                            let kind = file_kind(&file.path, file.is_part1);
                            let size = format_bytes(file.data.len() as u64);
                            let part = if file.is_part1 {
                                "Part 1 texture"
                            } else {
                                "Part 0 resource"
                            };
                            let target = RowSelection::File(file_index);
                            let check = choices.checkbox(
                                palette,
                                &name,
                                "rsb-file-check",
                                position,
                                &target,
                            );
                            let row =
                                physical_row(choices, position, palette, target.clone(), columns)
                                    .label(name.clone())
                                    .test_id("rsb-packet-file-row")
                                    .child(physical_entry(
                                        palette,
                                        name,
                                        part,
                                        if file.is_part1 {
                                            FileBadge::Texture
                                        } else {
                                            FileBadge::File
                                        },
                                        check,
                                        columns == PhysicalColumns::Phone,
                                    ));
                            let row = columns.entry_cells(row, palette, kind, size, "—", "—");
                            context::row(tab, palette, target, row)
                        }
                        None => view(),
                    },
                ),
                browser::ROW_HEIGHT,
                focused_position(choices),
            )
            .test_id("rsb-packet-files"),
            move || items.with(|items| items.len()) as f32 * browser::ROW_HEIGHT,
        ),
    )
}

fn file_table_header(choices: PhysicalList, palette: Palette, columns: PhysicalColumns) -> View {
    let tab = choices.selection;
    let sort_header = |title, key| {
        browser::sort_button(
            palette,
            tab.packet_sort,
            title,
            key,
            key == BrowserSortKey::Size,
            move || tab.reset_file_scroll(),
        )
    };
    browser::table_header(columns.grid(), palette, "rsb-file-table-header")
        .child(
            view()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(if columns == PhysicalColumns::Phone {
                    6.0
                } else {
                    10.0
                }))
                .child(choices.master(palette))
                .child(sort_header(nsh_core::t!("archive-name"), BrowserSortKey::Name).flex_1()),
        )
        .child(sort_header(
            nsh_core::t!("archive-type"),
            BrowserSortKey::Type,
        ))
        .child(
            (columns != PhysicalColumns::Phone)
                .then(|| sort_header(nsh_core::t!("archive-raw-size"), BrowserSortKey::Size)),
        )
        .child(
            (columns == PhysicalColumns::Desktop)
                .then(|| physical_number(palette.muted, nsh_core::t!("archive-packed-size"), 600)),
        )
        .child(physical_number(
            palette.muted,
            nsh_core::t!("archive-ratio"),
            600,
        ))
}

fn physical_row(
    choices: PhysicalList,
    position: usize,
    palette: Palette,
    target: RowSelection,
    columns: PhysicalColumns,
) -> View {
    let tab = choices.selection;
    let focused = stored(false);
    let control = element_ref();
    let down = target.clone();
    let press = target.clone();
    let select = target.clone();
    let selected = move || {
        tab.file_selection
            .with(|current| current.targets.contains(&select))
    };
    let a11y = selected.clone();
    browser::row(columns.grid(), palette, selected, false)
        .element_ref(&control)
        .h(px(browser::ROW_HEIGHT))
        .role(AccessibilityRole::Row)
        .accessibility_state(move || AccessibilityState {
            selected: a11y(),
            ..Default::default()
        })
        .on_press_down(move |event: &PressEvent| tab.start_file_press(down.clone(), event))
        .on_press(move |event: &PressEvent| {
            if event.clicks > 0 {
                control.focus_in_place();
            }
            choices
                .items
                .with_untracked(|keys| tab.press_file_row(keys, position, &press, event))
        })
        .on_focus(move || {
            focused.replace(true);
        })
        .on_blur(move || {
            focused.replace(false);
        })
        .on_key_down(move |event: &KeyEvent| {
            if event.key.as_str() == "Enter"
                && !event.repeat
                && focused.get()
                && choices
                    .items
                    .with_untracked(|keys| keys.get(position) == Some(&target))
            {
                tab.activate_file_row(target.clone());
            }
        })
}

fn restore_file_list(tab: RsbTab, list: List, height: f32, located: Option<usize>) -> List {
    let offset = tab
        .file_scroll_y
        .get_untracked()
        .unwrap_or_else(|| located.unwrap_or_default() as f32 * height);
    let revision = tab.file_route_revision.get_untracked();
    let restore = stored(Some(offset));
    list.initial_scroll_index((offset / height) as usize)
        .element_ref(&tab.file_list)
        .on_layout(move |bounds: &Bounds<Points>| {
            if bounds.size.height.0 > 0.0
                && tab.file_route_revision.get_untracked() == revision
                && let Some(offset) = restore.replace(None)
            {
                // The initial virtual cell is already close to the desired position;
                // once mounted, restore the remaining offset within that cell.
                tab.file_scroll_y.set(Some(offset));
                tab.file_list.scroll_to_offset(Points(offset), false);
            }
        })
        .on_scroll(move |event: &ScrollEvent| {
            let offset = event.offset.y.0;
            if offset.is_finite()
                && restore.with(|offset| offset.is_none())
                && tab.file_route_revision.get_untracked() == revision
            {
                tab.file_scroll_y.set(Some(offset.max(0.0)));
            }
        })
}

fn packet_file_dialog(tab: RsbTab, palette: Palette, draft: PacketFileDialog) -> Dialog {
    let folder = matches!(draft.target, RowSelection::Directory(_));
    let (title, accept) = match draft.mode {
        FileDialogMode::CreateDirectory => ("新建文件夹", "创建"),
        FileDialogMode::Rename if folder => ("重命名文件夹", "确认重命名"),
        FileDialogMode::Rename => ("重命名包内文件", "确认重命名"),
        FileDialogMode::Delete if folder => ("删除文件夹", "确认删除"),
        FileDialogMode::Delete => ("删除包内文件", "确认删除"),
    };
    let name_entry = draft.mode != FileDialogMode::Delete;
    dialog::dialog_layer(title, move || tab.dismiss_file_dialog()).child(
        dialog::panel(palette)
            .test_id("rsb-packet-file-dialog")
            .w_full()
            .max_w(px(450.0))
            .p(px(20.0))
            .gap(px(9.0))
            .child(label(title, 20.0, 600, palette.ink).role(AccessibilityRole::Header))
            .child(label(draft.path, 11.0, 530, palette.muted))
            .child(name_entry.then(|| {
                input_field(palette, if folder { "文件夹名称" } else { "文件名" }, tab.file_name, || {}).disabled(move || tab.busy())
            }))
            .child((!name_entry).then(|| {
                label(
                    if folder { "将删除此文件夹和全部子文件。包含纹理时会重排 PTX 序号；资源清单定义不会一并删除。" } else { "删除仅作用于当前 RSG，保存 RSB 后才会写入归档。资源清单中的定义不会一并删除。" },
                    12.0,
                    550,
                    palette.muted,
                )
            }))
            .child(dynamic(move || {
                tab.file_error.get().map(|error| {
                    view().role(AccessibilityRole::Alert).child(label(
                        error,
                        11.0,
                        620,
                        palette.error,
                    ))
                })
            }))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(
                        dialog::action(palette, "取消", Action::Cancel, move || tab.dismiss_file_dialog())
                            .disabled(move || tab.busy()),
                    )
                    .child(
                        dialog::action(
                            palette,
                            accept,
                            if name_entry { Action::Confirm } else { Action::Destructive },
                            move || tab.apply_file_dialog(),
                        )
                        .disabled(move || {
                            tab.busy()
                                || name_entry && tab.file_name.with(|name| name.trim().is_empty())
                        }),
                    ),
            ),
    )
}

fn discard_dialog(state: RsbWorkspace, tab: RsbTab, palette: Palette) -> Dialog {
    let name = tab
        .data
        .with_untracked(|data| data.document.display_name.clone());
    dialog::discard(
        palette,
        "rsb-discard",
        "未保存的修改",
        format!("{name} 有未保存的修改。要放弃修改并关闭吗？"),
        "放弃修改",
        move || state.pending_close.set(None),
        move || state.close(tab),
    )
}

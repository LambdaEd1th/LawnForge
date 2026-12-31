use lawnforge_handoff::ToolKind;
mod dialogs;
mod documents;
mod physical;

use dialogs::{discard_dialog, packet_file_dialog};
use documents::{archive_tabs, empty_stage};
use physical::file_browser;

use std::sync::Arc;

use nsh_base::CheckboxElement;
use nsh_core::{keymap::Keystroke, prelude::*};
use rsb_tool::{
    archive::domain::{BrowserItem, PacketDocument, RowSelection, file_kind, format_bytes},
    archive::editing::visible_packet_count,
    archive::view_model::{ArchiveRowFilter, ArchiveRowSource, BrowserSortKey, PacketItemSource},
};

use super::{
    context, file_panes, packet_ops, resource_dialog, resources,
    session::{ArchiveSnapshot, FileDialogMode, PacketFileDialog, RsbTab, RsbWorkspace},
    texture_dialog,
};
use crate::file_io::Tone;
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

/// Keep the browser mounted across resizes within a pane arrangement.
/// The splitters, column widths and search fields follow the live width.
#[derive(Clone, Copy)]
pub(super) struct BrowserLayout {
    pub panes: browser::Panes,
    pub width: Memo<f32>,
    pub folders: bool,
    pub details: bool,
}

pub(crate) fn rsb_page(
    state: RsbWorkspace,
    palette: Palette,
    frame: panels::Frame,
    narrow: Memo<bool>,
    height: Memo<f32>,
) -> View {
    #[cfg(target_arch = "wasm32")]
    watch_drops(state);
    let shallow = computed(move || height.get() < 685.0);
    let inset = move || if narrow.get() { 6.0 } else { 10.0 };
    let area = frame.padded(inset);
    let available = area.width;
    let layout = browser_layout(state, area);
    let stacked = computed(move || resources::stacked_address(available.get(), height.get()));
    let page = view()
        .test_id("rsb-workspace")
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .px(move || px(inset()))
        .pt(move || px(if narrow.get() { 2.0 } else { 4.0 }))
        .pb(move || px(inset()))
        .gap(move || px(if narrow.get() { 7.0 } else { 10.0 }))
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
            move || archive_tabs(state, palette, frame.width),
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
                    let layout = layout();
                    let resources = state.explorer.get();
                    let body = if resources {
                        resources::explorer(state, tab, palette, layout, stacked)
                    } else {
                        file_browser(state, tab, palette, layout)
                    };
                    // A short landscape window must still have room for a
                    // selectable row when filters or export controls expand.
                    if shallow.get() {
                        // Leave a full row below expanded filters, even with a
                        // two-line status. The desktop heading is 14 points taller.
                        let min_height = if !resources {
                            315.0
                        } else if stacked.get() {
                            472.0 + 40.0
                        } else if narrow.get() {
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
                    move || {
                        crate::ui::workspace::drop_indicator(
                            palette,
                            nsh_core::t!("launch.rsb-drop"),
                        )
                    },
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
            tab.save_review.with(|review| {
                review
                    .as_ref()
                    .map(|(_, messages)| dialogs::save_review(state, tab, palette, messages))
            })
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
                mode.get()
                    .map(|mode| resource_dialog::editor(tab, palette, mode))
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
    use crate::platform::files::web::{FileDrag, drops};
    use futures_util::StreamExt;

    if let Ok(mut incoming) = drops("rsb-workspace", false) {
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

pub(super) fn workspace_notice(
    state: RsbWorkspace,
    active: Option<RsbTab>,
) -> Option<(String, bool)> {
    state
        .notice
        .get()
        .or_else(|| (state.opening.get() > 0).then(|| (nsh_core::t!("rsb.reading-index"), false)))
        .or_else(|| {
            active.and_then(|tab| {
                tab.operation
                    .get()
                    .map(|work| (work, false))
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
    browser::status_surface(palette)
        .min_h(px(36.0))
        .justify_center()
        .test_id("rsb-status")
        .child(dynamic(move || {
            let active = state.active.get();
            let physical = physical.get();
            let (message, error) = workspace_notice(state, active).unwrap_or_else(|| {
                active.map_or_else(
                    || (nsh_core::t!("launch.rsb-open"), false),
                    |tab| {
                        tab.data.with(|data| {
                            let document = &data.document;
                            let message = if physical {
                                nsh_core::t!(
                                    "rsb.opened",
                                    name = document.display_name,
                                    count =
                                        visible_packet_count(document, &data.edits, &data.removed)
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
            let tone = if error { Tone::Error } else { Tone::Normal };
            let busy = state.opening.get() > 0 || active.is_some_and(|tab| tab.busy());
            browser::notice(palette, message, tone, busy).child(count.get().map(|count| {
                label(
                    nsh_core::t!("rsb.items", count = count),
                    11.0,
                    400,
                    palette.muted,
                )
                .flex_shrink_0()
                .number_of_lines(1)
            }))
        }))
}

// Physical files and logical resources share their column widths. Each
// view retains its own choice of whether to show the details pane.
// The pane widths belong to the workspace. Either browser can be replaced
// at a breakpoint while its splitters are still processing the same resize.
fn browser_layout(state: RsbWorkspace, area: panels::Frame) -> impl Fn() -> BrowserLayout + Copy {
    let width = area.width;
    let folders = computed(move || width.get() > 700.0);
    let can_inspect = |w: f32| w > 920.0;
    let details = computed(move || can_inspect(area.widest()));
    let panes = browser::Panes::new(
        ["panels/rsb-folders-width", "panels/rsb-details-width"],
        area,
        |w| if w > 1220.0 { 470.0 } else { 420.0 },
        move |_| folders.get() && state.folders.get(),
        move |w| {
            can_inspect(w)
                && if state.explorer.get() {
                    state.active.get().is_some_and(|tab| tab.details.get())
                } else {
                    state.file_details.get()
                }
        },
    );
    move || BrowserLayout {
        width,
        folders: folders.get(),
        details: details.get(),
        panes,
    }
}

pub(super) fn browser_heading(
    state: RsbWorkspace,
    tab: RsbTab,
    p: Palette,
    layout: BrowserLayout,
) -> View {
    let resources = state.explorer.get_untracked();
    let action_size = crate::ui::target_size(40.0);
    let wide = layout.folders;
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
                    ToolKind::Rsb,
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
                            nsh_core::t!("rsb.browser"),
                            "rsb-show-files",
                            nsh_core::t!("studio-rsb-material"),
                        ),
                        (
                            true,
                            nsh_core::t!("rsb.explorer"),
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
                        .h(px(crate::ui::target_size(36.0)))
                        .when(!wide, |s| s.flex_1())
                        .when(!is_desktop() && !wide, |s| s.px(px(4.0)))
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
                    if !layout.details {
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
                    nsh_core::t!("rsb.rescan"),
                    "M3 12a9 9 0 1 1 3 7M3 5v7h7",
                    move || tab.rescan(),
                )
                .size(px(action_size))
                .test_id("rsb-rescan-catalog")
                .disabled(move || !tab.can_import()),
                (if wide {
                    studio::action(p, nsh_core::t!("rsb.import"), glyph, true, import)
                } else {
                    studio::icon_action(p, nsh_core::t!("rsb.import"), glyph, import)
                        .size(px(action_size))
                        .bg(rgb(p.accent_soft))
                })
                .test_id("rsb-import-manifest")
                .h(px(action_size))
                .disabled(move || !tab.can_import()),
                action_size,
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
                    .when(!is_desktop(), |v| {
                        v.h(px(action_size)).min_w(px(action_size))
                    })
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

pub(super) type PhysicalList = browser::SelectionList<RowSelection, RsbTab>;

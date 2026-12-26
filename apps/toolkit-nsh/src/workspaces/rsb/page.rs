use std::sync::Arc;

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
use crate::{
    tool_drawer::DrawerSurface,
    ui::{
        Palette, button, card,
        controls::{action, primary},
        dialog::dialog_layer,
        document_tabs as tabs,
        form::input_field,
        icon, label,
        list::live_rows,
        workspace::document_shadow,
    },
};

pub(super) const ARCHIVE: &str = "M4 7h16v13H4V7Zm-1-3h18v3H3V4Zm6 7h6";
pub(super) const FOLDER: &str = "M3 7V5h7l2 2h9v12H3V7Z";
pub(super) const FILE: &str = "M6 3h8l4 4v14H6V3Zm8 0v5h4";
pub(super) const LEFT: &str = "m14 6-6 6 6 6";
pub(super) const RIGHT: &str = "m10 6 6 6-6 6";
pub(super) const PACKAGE: &str = "m12 3 8 4.5v9L12 21l-8-4.5v-9L12 3Zm-8 4.5 8 4.5 8-4.5M12 12v9";
const FOLDER_BADGE: &str = "M3 6.5A2.5 2.5 0 0 1 5.5 4H10l2 2h6.5A2.5 2.5 0 0 1 21 8.5v8A2.5 2.5 0 0 1 18.5 19h-13A2.5 2.5 0 0 1 3 16.5v-10Z";
const IMAGE_BADGE: &str = "M4 4h16v16H4V4Zm0 12 5-5 4 4 2-2 5 5M15.5 8.5h.01";
const OPEN_ARCHIVE: &str = "M3 6.75A2.75 2.75 0 0 1 5.75 4h4l2 2h6.5A2.75 2.75 0 0 1 21 8.75v8.5A2.75 2.75 0 0 1 18.25 20H5.75A2.75 2.75 0 0 1 3 17.25V6.75Zm0 3.25h18";
const FILE_ROW_HEIGHT: f32 = 50.0;

pub(crate) fn rsb_page(state: RsbWorkspace, palette: Palette, width: f32) -> View {
    #[cfg(target_arch = "wasm32")]
    watch_drops(state);
    // This is the width of the legacy rsb-workspace container, before it
    // reserves space for a docked drawer or the workspace frame insets.
    let viewport = untracked(window).width.0;
    let host_width = if viewport <= 1200.0 {
        viewport
    } else {
        width + 12.0
    };
    let narrow = viewport <= 720.0;
    let inset = if narrow {
        6.0
    } else if viewport <= 1200.0 {
        10.0
    } else {
        22.0
    };
    let page = view()
        .test_id("rsb-workspace")
        .element_ref(&state.drawer.content_ref())
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .mx(px(crate::ui::workspace::drawer_margin(viewport)))
        .pl(move || state.drawer.content_padding(width, inset, 0.0))
        .pr(px(inset))
        .pt(px(if narrow { 2.0 } else { 4.0 }))
        .pb(px(if narrow { 6.0 } else { 10.0 }))
        .gap(px(if narrow { 7.0 } else { 10.0 }))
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
        .child(archive_tabs(state, palette, width))
        .child(
            card(palette, 16.0)
                .test_id("rsb-workspace-card")
                .shadow(document_shadow(palette.dark))
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || match state.active.get() {
                    Some(tab) if state.explorer.get() => {
                        resources::explorer(state, tab, palette, host_width)
                    }
                    Some(tab) => file_browser(state, tab, palette, host_width),
                    None => empty_stage(state, palette, host_width),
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
        .child(state.drawer.overlay_with_surface(
            palette,
            width,
            move || {
                if state.explorer.get() && state.active.get().is_some() {
                    DrawerSurface::Opaque
                } else {
                    DrawerSurface::DenseGlass
                }
            },
            move || drawer_content(state, palette, host_width),
        ))
        .child(dynamic(move || {
            state
                .pending_close
                .get()
                .map(|tab| discard_dialog(state, tab, palette))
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
    let width = tabs::width(width);
    tabs::strip(palette).child(
        tabs::scroll("RSB 归档").child(
            tabs::list()
                .child(each(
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
                ))
                .child(
                    tabs::add_button(palette, "打开新标签页", move || state.choose())
                        .test_id("rsb-new-tab"),
                ),
        ),
    )
}

fn empty_stage(state: RsbWorkspace, palette: Palette, host_width: f32) -> View {
    let icon_only = host_width <= 460.0;
    view()
        .test_id("rsb-empty")
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .p(px(if host_width <= 720.0 { 20.0 } else { 32.0 }))
        .child(
            card(palette, 19.0)
                .test_id("rsb-empty-mark")
                .w(px(58.0))
                .h(px(58.0))
                .mb(px(3.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .border_color(rgb(if palette.dark { 0x315755 } else { 0xb4dad9 }))
                .shadow([rsb_accent_shadow(palette, 16.0, 36.0, 0x1f)])
                .child(icon(ARCHIVE, palette.accent_text, 25.0)),
        )
        .child(
            label("打开 RSB 归档", 17.0, 780, palette.ink)
                .test_id("rsb-empty-title")
                .role(AccessibilityRole::Header)
                .letter_spacing(px(-0.425))
                .line_height(px(24.0))
                .mt(px(3.0))
                .text_center(),
        )
        .child(
            label(
                "浏览 RSG 数据包、编辑文件与属性，并直接预览或导出 PTX 纹理。",
                11.0,
                400,
                palette.muted,
            )
            .test_id("rsb-empty-caption")
            .max_w(px(460.0))
            .line_height(px(18.15))
            .mb(px(4.0))
            .text_center(),
        )
        .child(
            button("打开", move || state.choose())
                .h(px(36.0))
                .min_w(px(36.0))
                .flex_shrink_0()
                .px(px(if icon_only { 0.0 } else { 12.0 }))
                .rounded(px(12.0))
                .border_1()
                .border_color(rgba(0))
                .gap(px(7.0))
                .bg(rgb(palette.accent))
                .focusable(true)
                .shadow([rsb_accent_shadow(palette, 7.0, 18.0, 0x3b)])
                .hover(move |style| style.bg(rgb(palette.accent_text)))
                .child(icon(OPEN_ARCHIVE, 0xffffff, 16.0))
                .child(
                    (!icon_only).then(|| label("打开", 11.0, 720, 0xffffff).line_height(px(11.0))),
                )
                .test_id("rsb-open"),
        )
        .child(
            view()
                .test_id("rsb-empty-formats")
                .flex_row()
                .flex_wrap()
                .justify_center()
                .gap(px(6.0))
                .mt(px(4.0))
                .accessibility_elements_hidden(true)
                .children(["RSB", "RSG", "PTX", "RTON"].map(|name| {
                    card(palette, 8.0)
                        .bg(rgb(palette.control))
                        .h(px(30.0))
                        .px(px(12.0))
                        .justify_center()
                        .child(label(name, 11.0, 600, palette.muted).line_height(px(15.0)))
                })),
        )
}

fn rsb_accent_shadow(palette: Palette, y: f32, blur: f32, alpha: u32) -> BoxShadow {
    BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        color: rgba(palette.accent << 8 | alpha).into(),
        ..Default::default()
    }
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
        .bg(move || {
            rgba(if physical.get() {
                palette.control << 8 | 0xff
            } else {
                0
            })
        })
        .border_t_1()
        .border_color(rgb(palette.border))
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
                        }))
                        .when(physical && !error, |dot| {
                            dot.ring(px(4.0)).ring_color(rgba(0x4caf7d1a))
                        }),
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

fn file_browser_heading(
    state: RsbWorkspace,
    palette: Palette,
    description: String,
    host_width: f32,
) -> View {
    let stacked = host_width <= 460.0;
    view()
        .test_id("rsb-file-heading")
        .h(px(if stacked { 89.0 } else { 61.0 }))
        .flex_shrink_0()
        .px(px(16.0))
        .py(px(12.0))
        .gap(px(if stacked { 8.0 } else { 12.0 }))
        .border_b_1()
        .border_color(rgb(palette.border))
        .when(stacked, |s| s.items_start())
        .when(!stacked, |s| s.flex_row().items_center().justify_between())
        .child(
            view()
                .h(px(20.0))
                .flex_row()
                .min_w(px(0.0))
                .items_center()
                .gap(px(10.0))
                .child(icon(ARCHIVE, palette.accent_text, 18.0))
                .child(
                    label("文件浏览", 14.0, 650, palette.ink)
                        .letter_spacing(px(-0.14))
                        .number_of_lines(1),
                )
                .child(
                    (host_width > 1100.0)
                        .then(|| label(description, 11.0, 400, palette.muted).number_of_lines(1)),
                ),
        )
        .child(
            file_panes::browser_action(
                palette,
                "资源管理器",
                palette.accent_text,
                600,
                move || {
                    state.show_resources(true);
                },
            )
            .px(px(12.0))
            .rounded(px(8.0))
            .test_id("rsb-show-resources"),
        )
}

fn file_browser(state: RsbWorkspace, tab: RsbTab, palette: Palette, host_width: f32) -> View {
    let narrow = host_width <= 700.0;
    let full = host_width > 1100.0;
    let show_details = host_width > 900.0;
    let columns = PhysicalColumns::for_width(host_width);
    let version = tab.data.with_untracked(|data| data.document.header.version);
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-file-browser")
        .child(file_browser_heading(
            state,
            palette,
            format!("RSB v{version} · 物理文件结构"),
            host_width,
        ))
        .child(file_panes::address(tab, palette, host_width))
        .child(file_panes::toolbar(tab, palette, host_width, show_details))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .flex_row()
                .border_t_1()
                .border_color(rgb(palette.border))
                .child(
                    (!narrow)
                        .then(|| file_panes::tree(tab, palette, if full { 220.0 } else { 190.0 })),
                )
                .child(
                    view()
                        .test_id("rsb-file-table")
                        .flex_1()
                        .min_h(px(0.0))
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .child(dynamic(move || {
                            tab.file_route_revision.get();
                            match tab.packet.get() {
                                Some(packet) => packet_files(tab, palette, packet, columns),
                                None => archive_packets(tab, palette, columns),
                            }
                        })),
                )
                .child(show_details.then(|| {
                    file_panes::inspector(tab, palette)
                        .w(px(if full { 270.0 } else { 240.0 }))
                        .flex_shrink_0()
                        .border_l_1()
                        .border_color(rgb(palette.border))
                })),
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
        if host_width <= 460.0 {
            Self::Phone
        } else if host_width <= 720.0 {
            Self::Compact
        } else {
            Self::Desktop
        }
    }

    fn grid(self) -> View {
        let (min, tracks) = match self {
            Self::Desktop => (
                650.0,
                "minmax(235px, 1.8fr) minmax(110px, 0.9fr) 94px 94px 70px",
            ),
            Self::Compact => (480.0, "minmax(220px, 1fr) 108px 84px 62px"),
            Self::Phone => (350.0, "minmax(205px, 1fr) 76px 58px"),
        };
        view()
            .grid()
            .grid_template_columns(SharedString::from(tracks))
            .grid_template_rows(SharedString::from("minmax(0px, 1fr)"))
            .min_w(px(min))
            .w_full()
            .items_center()
            .gap(px(10.0))
            .px(px(14.0))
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
                .line_height(px(12.5))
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
    view()
        .flex_row()
        .min_w(px(0.0))
        .items_center()
        .gap(px(9.0))
        .child(
            view()
                .test_id("rsb-file-badge")
                .size(px(30.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .bg(rgba(tint))
                .child(icon(glyph, ink, 16.0)),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(
                    label(name, 11.0, 600, palette.ink)
                        .line_height(px(13.0))
                        .number_of_lines(1),
                )
                .child(
                    label(details, 10.0, 500, palette.faint)
                        .line_height(px(12.0))
                        .number_of_lines(1),
                ),
        )
}

fn physical_number(ink: u32, text: impl Into<SharedString>, weight: u16) -> Text {
    label(text, 11.0, weight, ink)
        .tabular_nums()
        .text_right()
        .number_of_lines(1)
}

fn archive_packets(tab: RsbTab, palette: Palette, columns: PhysicalColumns) -> View {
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
    let located = tab.file_selection.with_untracked(|selection| {
        let Some(RowSelection::Packet(packet)) = selection else {
            return None;
        };
        rows.with_untracked(|rows| {
            indices.with_untracked(|indices| {
                indices
                    .iter()
                    .position(|index| rows[*index].index == *packet)
            })
        })
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(file_table_header(tab, palette, columns))
        .child(
            restore_file_list(
                tab,
                live_rows(
                    move || indices.with(|indices| indices.len()),
                    FILE_ROW_HEIGHT,
                    move |position| {
                        let index = indices.with(|indices| indices.get(position).copied());
                        let Some(row) = index.and_then(|i| rows.with(|rows| rows.get(i).cloned()))
                        else {
                            return view();
                        };
                        let target = RowSelection::Packet(row.index);
                        let trigger = physical_row(tab, palette, target.clone(), columns)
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
                FILE_ROW_HEIGHT,
                located,
            )
            .test_id("rsb-packets"),
        )
}

fn packet_files(
    tab: RsbTab,
    palette: Palette,
    packet: Arc<PacketDocument>,
    columns: PhysicalColumns,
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
    let located = tab.file_selection.with_untracked(|selection| {
        items.with_untracked(|items| {
            items.iter().position(|item| match (item, selection) {
                (BrowserItem::File { file_index, .. }, Some(RowSelection::File(index))) => {
                    file_index == index
                }
                (BrowserItem::Directory { path, .. }, Some(RowSelection::Directory(directory))) => {
                    path == directory
                }
                _ => false,
            })
        })
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(file_table_header(tab, palette, columns))
        .child(context::packet_list(
            tab,
            palette,
            restore_file_list(
                tab,
                live_rows(
                    move || items.with(|items| items.len()),
                    FILE_ROW_HEIGHT,
                    move |position| match items.with(|items| items.get(position).cloned()) {
                        Some(BrowserItem::Directory {
                            name,
                            path,
                            byte_len,
                            file_count,
                        }) => {
                            let target = RowSelection::Directory(path);
                            let row = physical_row(tab, palette, target.clone(), columns)
                                .label(name.clone())
                                .test_id("rsb-packet-directory-row")
                                .child(physical_entry(
                                    palette,
                                    name,
                                    format!("{file_count} 个文件"),
                                    FileBadge::Directory,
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
                            let row = physical_row(tab, palette, target.clone(), columns)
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
                                ));
                            let row = columns.entry_cells(row, palette, kind, size, "—", "—");
                            context::row(tab, palette, target, row)
                        }
                        None => view(),
                    },
                ),
                FILE_ROW_HEIGHT,
                located,
            )
            .test_id("rsb-packet-files"),
            move || items.with(|items| items.len()) as f32 * FILE_ROW_HEIGHT,
        ))
}

fn file_table_header(tab: RsbTab, palette: Palette, columns: PhysicalColumns) -> View {
    let sort_header = |title, key| {
        let right = key == BrowserSortKey::Size;
        button(title, move || {
            tab.packet_sort.update(|sort| *sort = sort.toggled(key));
            tab.reset_file_scroll();
        })
        .h_full()
        .min_w(px(0.0))
        .when(right, |v| v.justify_end())
        .when(!right, |v| v.justify_start())
        .gap(px(4.0))
        .focusable(true)
        .child(dynamic(move || {
            let sort = tab.packet_sort.get();
            let ink = if sort.key == key {
                palette.accent_text
            } else {
                palette.muted
            };
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(label(title, 11.0, 600, ink))
                .child(
                    label(sort.indicator(key), 11.0, 600, ink)
                        .w(px(10.0))
                        .text_center(),
                )
        }))
    };
    columns
        .grid()
        .test_id("rsb-file-table-header")
        .h(px(38.0))
        .flex_shrink_0()
        .bg(rgb(palette.control))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(sort_header("名称", BrowserSortKey::Name))
        .child(sort_header("类型", BrowserSortKey::Type))
        .child(
            (columns != PhysicalColumns::Phone)
                .then(|| sort_header("原始大小", BrowserSortKey::Size)),
        )
        .child(
            (columns == PhysicalColumns::Desktop)
                .then(|| physical_number(palette.muted, "压缩后", 600)),
        )
        .child(physical_number(palette.muted, "压缩率", 600))
}

fn physical_row(
    tab: RsbTab,
    palette: Palette,
    target: RowSelection,
    columns: PhysicalColumns,
) -> View {
    let down = target.clone();
    let press = target.clone();
    let select = target.clone();
    let selected = move || {
        tab.file_selection
            .with(|current| current.as_ref() == Some(&select))
    };
    let a11y = selected.clone();
    let hover = selected.clone();
    columns
        .grid()
        .h(px(FILE_ROW_HEIGHT))
        .role(AccessibilityRole::Row)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .accessibility_state(move || AccessibilityState {
            selected: a11y(),
            ..Default::default()
        })
        .bg(move || {
            if selected() {
                rgb(palette.accent_soft)
            } else {
                rgba(0)
            }
        })
        .hover(move |style| {
            style.bg(move || {
                rgb(if hover() {
                    palette.accent_soft
                } else {
                    palette.control
                })
            })
        })
        .on_press_down(move |event: &PressEvent| tab.start_file_press(down.clone(), event))
        .on_press(move |event: &PressEvent| tab.press_file_row(press.clone(), event.clicks))
        .on_key_down(move |event: &KeyEvent| {
            if event.key.as_str() == "Enter" && !event.repeat {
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

fn drawer_content(state: RsbWorkspace, palette: Palette, host_width: f32) -> View {
    view().w_full().child(dynamic(move || {
        let tab = state.active.get();
        match tab.filter(|_| state.explorer.get()) {
            Some(tab) => resource_drawer_content(state, tab, palette),
            None => archive_drawer_content(state, tab, palette, host_width),
        }
    }))
}

fn archive_drawer_content(
    state: RsbWorkspace,
    tab: Option<RsbTab>,
    palette: Palette,
    host_width: f32,
) -> View {
    let compact = host_width <= 460.0;
    let dirty = move || tab.is_some_and(|tab| tab.data.with(ArchiveSnapshot::dirty));
    let files = view()
        .test_id("rsb-drawer-file-actions")
        .flex_row()
        .flex_wrap()
        .gap(px(5.0))
        .max_w(percentage(1.0))
        .child(
            rsb_toolbar_button(
                palette,
                "打开 RSB",
                "打开归档",
                OPEN_ARCHIVE,
                move || state.choose(),
            )
            .test_id("rsb-drawer-open")
            .bg(rgb(palette.accent))
            .shadow([rsb_accent_shadow(palette, 7.0, 18.0, 0x3b)])
            .hover(move |style| style.bg(rgb(palette.accent_text))),
        )
        .child(
            rsb_toolbar_button(
                palette,
                "保存",
                "保存 RSB",
                "M5 3h12l2 2v16H5V3Zm3 0v6h8V3M8 21v-7h8v7",
                move || {
                    if let Some(tab) = tab {
                        state.save(tab, false);
                    }
                },
            )
            .test_id("rsb-save")
            .disabled(move || tab.is_none_or(|tab| tab.busy()) || !dirty())
            .child(when(dirty, move || {
                tabs::unsaved_dot(palette)
                    .absolute()
                    .top(px(5.0))
                    .right(px(5.0))
            })),
        )
        .child(
            rsb_toolbar_button(
                palette,
                "另存为",
                "另存为",
                "M5 3h10l3 3v5M8 3v6h7V3M5 21V3m4 18 9-9 3 3-6 6H9Z",
                move || {
                    if let Some(tab) = tab {
                        state.save(tab, true);
                    }
                },
            )
            .test_id("rsb-save-as")
            .disabled(move || tab.is_none_or(|tab| tab.busy())),
        );
    let actions = view()
        .test_id("rsb-drawer-actions")
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(files)
        .child((!compact).then(|| {
            let limit = if host_width <= 720.0 {
                160.0
            } else {
                230.0_f32.min(untracked(window).width.0 * 0.22)
            };
            card(palette, 999.0)
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(11.0))
                .h(px(34.0))
                .max_w(px(limit))
                .bg(rgb(palette.control))
                .test_id("rsb-drawer-document")
                .child(
                    view()
                        .size(px(7.0))
                        .rounded_full()
                        .flex_shrink_0()
                        .bg(rgb(palette.accent))
                        .shadow([BoxShadow {
                            spread: px(4.0),
                            color: rgb(palette.accent_soft).into(),
                            ..Default::default()
                        }]),
                )
                .child(dynamic(move || {
                    let name = tab.map_or_else(
                        || "未打开归档".into(),
                        |tab| tab.data.with(|data| data.document.display_name.clone()),
                    );
                    label(name, 11.0, 700, palette.muted).number_of_lines(1)
                }))
        }));
    let Some(tab) = tab else {
        return actions;
    };
    actions
        .child((!compact).then(|| rsb_toolbar_divider(palette)))
        .children(packet_ops::drawer_actions(
            tab,
            palette,
            state.drawer.open,
            compact,
        ))
        .child((host_width <= 700.0).then(|| {
            view()
                .w_full()
                .child(file_panes::drawer_search(tab, palette, host_width))
        }))
}

pub(super) fn rsb_toolbar_button(
    palette: Palette,
    caption: &'static str,
    accessibility_label: &'static str,
    glyph: &'static str,
    press: impl Fn() + 'static,
) -> View {
    let primary = glyph == OPEN_ARCHIVE;
    let ink = if primary { 0xffffff } else { palette.muted };
    button(accessibility_label, press)
        .relative()
        .focusable(true)
        .flex_shrink_0()
        .h(px(36.0))
        .min_w(px(36.0))
        .px(px(10.0))
        .gap(px(6.0))
        .rounded_full()
        .border_1()
        .border_color(rgba(0))
        .hover(move |style| {
            style
                .bg(rgb(palette.accent_soft))
                .border_color(rgba(palette.accent << 8 | 0x47))
        })
        .active(|style| style.scale(0.97))
        .disabled_style(|style| style.opacity(0.36))
        .transition()
        .duration(150.0)
        .style_when(reduce_motion, |style| style.transition_none())
        .child(icon(glyph, ink, 16.0))
        .child(
            label(caption, 11.0, 650, ink)
                .line_height(px(11.0))
                .number_of_lines(1),
        )
}

pub(super) fn rsb_toolbar_divider(palette: Palette) -> View {
    view()
        .w_full()
        .h(px(9.0))
        .flex_shrink_0()
        .justify_center()
        .accessible(false)
        .test_id("rsb-drawer-divider")
        .child(view().w_full().h(px(1.0)).bg(rgb(palette.border)))
}

fn resource_drawer_content(state: RsbWorkspace, tab: RsbTab, palette: Palette) -> View {
    view()
        .gap(px(8.0))
        .w_full()
        .child(label("归档工具", 13.0, 710, palette.ink))
        .child(action(palette, "打开归档", move || state.choose()).justify_start())
        .child(
            view()
                .gap(px(6.0))
                .child(
                    action(palette, "保存 RSB", move || state.save(tab, false))
                        .test_id("rsb-save")
                        .justify_start()
                        .disabled(move || tab.busy() || !tab.data.with(ArchiveSnapshot::dirty)),
                )
                .child(
                    action(palette, "另存为", move || state.save(tab, true))
                        .test_id("rsb-save-as")
                        .justify_start()
                        .disabled(move || tab.busy()),
                )
                .child(
                    action(palette, "文件浏览", move || {
                        state.show_resources(false);
                    })
                    .justify_start(),
                )
                .child({
                    action(palette, "导入清单", move || {
                        state.drawer.open.set(false);
                        tab.import_manifest();
                    })
                    .test_id("rsb-import-manifest")
                    .justify_start()
                    .disabled(move || !tab.can_import())
                })
                .child({
                    action(palette, "重新扫描", move || {
                        state.drawer.open.set(false);
                        tab.rescan();
                    })
                    .test_id("rsb-rescan-catalog")
                    .justify_start()
                }),
        )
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
    dialog_layer(title, move || tab.dismiss_file_dialog()).child(
        card(palette, 16.0)
            .test_id("rsb-packet-file-dialog")
            .w_full()
            .max_w(px(450.0))
            .p(px(17.0))
            .gap(px(9.0))
            .child(label(title, 16.0, 710, palette.ink))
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
                    .gap(px(7.0))
                    .child(
                        action(palette, "取消", move || tab.dismiss_file_dialog())
                            .disabled(move || tab.busy()),
                    )
                    .child(
                        primary(
                            palette,
                            accept,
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
    dialog_layer("未保存的修改", move || state.pending_close.set(None)).child(
        card(palette, 18.0)
            .w_full()
            .max_w(px(420.0))
            .p(px(18.0))
            .gap(px(9.0))
            .child(label("未保存的修改", 16.0, 710, palette.ink))
            .child(label(
                format!("{name} 有未保存的修改。要放弃修改并关闭吗？"),
                12.0,
                520,
                palette.muted,
            ))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(action(palette, "取消", move || {
                        state.pending_close.set(None)
                    }))
                    .child(primary(palette, "放弃修改", move || state.close(tab))),
            ),
    )
}

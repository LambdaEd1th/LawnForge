use std::sync::Arc;

use crate::file_io::Tone;
use crate::workspaces::archive_browser::{self as browser, SelectionList};
use nsh_base::{SelectElement, SelectItem, SelectValue, TreeEntry, tree};
use nsh_core::prelude::*;
use rsb_tool::{
    archive::domain::format_bytes,
    archive::view_model::BrowserSortKey,
    resources::actions::{can_extract, can_preview},
    resources::browser::{
        BrowserFilter, BrowserItem, BrowserSelection, BrowserTarget, parent_path,
    },
    resources::edit::ResourceEditMode as Mode,
    resources::{MappedResource, MappingState},
};

use super::{
    page::{ARCHIVE, BrowserLayout, FILE, LEFT, RIGHT, workspace_notice},
    session::{ArchiveSnapshot, CatalogView, RsbTab, RsbWorkspace, Scan},
};
use crate::ui::{
    CHEVRON_UP as UP, Palette, button,
    controls::icon_action,
    icon, label,
    list::live_rows,
    select::{SelectAppearance, searchable_select, select_control, select_trigger},
    studio,
    tree::{FOCUS_CLASS, bounded_items},
};

mod folders;
use folders::{address_bar, folder_tree};
mod filters;
pub(super) use filters::resource_select;
use filters::resource_toolbar;
mod actions;
use actions::{operations, resource_action, resource_footer};
mod list;
use list::resource_list;
mod details;
use details::details;

const PANEL: &str = "M4 4h16v16H4V4Zm10 0v16";
const COLLAPSE: &str = "m6 10 6 6 6-6";
const PICTURE: &str = "M4 4h16v16H4V4Zm0 12 5-5 4 4 2-2 5 5M15.5 8.5h.01";
const RESOURCE_FOLDER: &str = "M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v10H3Z M3 10h18";
const FOLDER_INK: u32 = 0xd4a64d;
const ANIMATION: &str = "M4 3h16v18H4z M9 8l7 4-7 4z";
const AUDIO: &str = "M9 18V5l11-2v13 M9 5v4l11-2 M9 18a3 2 0 1 1-3-2h3 M20 16a3 2 0 1 1-3-2h3";

type Items = Memo<Arc<Vec<BrowserItem>>>;

pub(super) fn explorer(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    layout: BrowserLayout,
    stacked: Memo<bool>,
) -> View {
    // On a narrow touch screen the counter fits beside the selection export.
    let count_below = computed(move || !is_desktop() && layout.width.get() < 400.0);
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-resources")
        .gap(px(8.0))
        .role(AccessibilityRole::Region)
        .label(nsh_core::t!("rsb.explorer"))
        .child(super::page::browser_heading(state, tab, palette, layout))
        .child(address_bar(tab, palette, layout.width, stacked))
        .child(dynamic(move || match tab.scan.get() {
            Scan::Idle | Scan::Loading => {
                center_message(palette, nsh_core::t!("manifest.scanning"))
                    .test_id("rsb-scan-pending")
            }
            Scan::Failed(error) => center_message(palette, error),
            Scan::Ready(ready) => {
                catalog_browser(state, tab, palette, ready, layout, count_below.get())
            }
        }))
}

pub(super) fn stacked_address(width: f32, height: f32) -> bool {
    width <= 700.0 && height > 570.0
}

#[derive(Clone, Copy)]
struct SelectedResources {
    current: Memo<Option<MappedResource>>,
    indices: Memo<Arc<Vec<usize>>>,
}

#[derive(Clone, Copy)]
struct ResourceControls {
    compact: Memo<bool>,
    paired_edits: bool,
    editing: Signal<bool>,
}

fn catalog_browser(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    ready: Arc<CatalogView>,
    layout: BrowserLayout,
    count_below: bool,
) -> View {
    let items = computed({
        let ready = ready.clone();
        move || {
            tab.history.with(|history| {
                Arc::new(ready.tree.items(
                    &ready.catalog,
                    history.current(),
                    BrowserFilter {
                        query: &tab.query.get(),
                        group: &tab.group.get(),
                        kind: &tab.kind.get(),
                        state: &tab.mapping.get(),
                        sort: tab.sort.get(),
                    },
                ))
            })
        }
    });
    let indices = computed({
        let ready = ready.clone();
        move || {
            Arc::new(
                tab.selection
                    .with(|selection| ready.tree.selected_indices(selection)),
            )
        }
    });
    let selected = SelectedResources {
        current: computed(move || tab.selected_resource()),
        indices,
    };
    let controls = ResourceControls {
        compact: computed(move || layout.width.get() < 1070.0),
        paired_edits: !is_desktop() && !layout.folders,
        editing: signal(false),
    };
    let choices = SelectionList {
        items,
        selection: tab.selection,
        clicks: tab.clicks,
    };
    let panes = layout.panes;
    // A taller phone should gain list space, not suddenly dock an inspector.
    // Opening the sheet must not change the desktop pane preference.
    let sheet = (!layout.details).then(|| signal(false));
    let inspector = {
        let ready = ready.clone();
        move || details(state, tab, palette, selected, ready.clone(), sheet)
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rsb-catalog-ready")
        .gap(px(8.0))
        .child(dynamic({
            let ready = ready.clone();
            move || {
                resource_toolbar(
                    tab,
                    palette,
                    (!count_below).then_some(choices),
                    ready.clone(),
                    controls,
                    sheet,
                )
            }
        }))
        .child(
            panes
                .body(
                    palette,
                    ["rsb-folders-splitter", "rsb-inspector-splitter"],
                    layout.folders.then(|| {
                        panes
                            .left
                            .dock(folder_tree(tab, palette, ready.clone()).flex_1())
                    }),
                    resource_list(tab, palette, ready.clone(), items, panes),
                    when(move || sheet.is_none() && tab.details.get(), {
                        let inspector = inspector.clone();
                        move || panes.right.dock(inspector().flex_1())
                    }),
                )
                .test_id("rsb-resource-body"),
        )
        .child(sheet.map(|open| {
            when(
                move || open.get(),
                move || {
                    crate::ui::dialog::dialog_layer(nsh_core::t!("manifest.details"), move || {
                        open.set(false)
                    })
                    .child(
                        crate::ui::dialog::panel(palette)
                            .p(px(18.0))
                            .test_id("rsb-details-sheet")
                            .w_full()
                            .max_w(px(480.0))
                            .h(percentage(0.8))
                            .gap(px(8.0))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(studio::heading(
                                        palette,
                                        PANEL,
                                        nsh_core::t!("manifest.details"),
                                    ))
                                    .child(
                                        studio::icon_action(
                                            palette,
                                            nsh_core::t!("studio-close"),
                                            "M5 5l14 14M5 19 19 5",
                                            move || open.set(false),
                                        )
                                        .test_id("rsb-close-details"),
                                    ),
                            )
                            .child(inspector().flex_1()),
                    )
                },
            )
        }))
        .child(operations(
            tab,
            palette,
            selected,
            ready.clone(),
            controls,
            count_below.then_some(choices),
        ))
        .child(resource_footer(state, tab, palette, &ready, items))
}

/// Only synthetic folders get translated. Real manifest names, including
/// names that happen to match one of these labels, are user data.
fn folder_name<'a>(path: &str, name: &'a str) -> std::borrow::Cow<'a, str> {
    use rsb_tool::resources::browser::{PROGRAM_FOLDER, UNPATHED_FOLDER};
    let key = match path {
        "" => "archive-resources",
        PROGRAM_FOLDER => "studio-rsb-program",
        UNPATHED_FOLDER => "manifest.unpathed",
        _ => return name.into(),
    };
    nsh_core::t!(key).into()
}

fn mapping_badge(p: Palette, state: Option<MappingState>, grid: bool) -> View {
    let (tint, ink) = match state.map(MappingState::class) {
        Some("mapped") => (p.accent_soft, p.on_soft),
        Some("warning") => (crate::ui::mix(p.tool_surface(), p.warning, 9), p.warning),
        _ => (p.control, p.muted),
    };
    let title = nsh_core::t!(match state {
        None => "archive-folder",
        Some(MappingState::File) => "studio-rsb-mapped",
        Some(MappingState::AtlasChild) => "rsb.child-image",
        Some(MappingState::Missing) => "studio-rsb-missing",
        Some(MappingState::Ambiguous) => "studio-rsb-ambiguous",
        Some(MappingState::Unlisted) => "studio-rsb-unlisted",
        Some(MappingState::Program) => "studio-rsb-program",
    });
    view()
        .px(px(if grid { 4.0 } else { 5.0 }))
        .py(px(if grid { 1.0 } else { 3.0 }))
        .rounded(px(7.0))
        .max_w(relative(1.0))
        .bg(rgb(tint))
        .child(
            label(title, 11.0, 550, ink)
                .line_height(px(14.0))
                .truncate(),
        )
}

fn checked_state(selected: bool) -> nsh_core::Checked {
    if selected {
        nsh_core::Checked::True
    } else {
        nsh_core::Checked::False
    }
}

fn resource_glyph(palette: Palette, row: &MappedResource) -> (&'static str, u32) {
    match row.entry.kind.as_str() {
        "PopAnim" => (ANIMATION, 0xa696d9),
        "SoundBank" | "DecodedSoundBank" => (AUDIO, 0xcd9a75),
        "Image" => (PICTURE, 0x7aaf97),
        _ if can_preview(row) => (PICTURE, 0x7aaf97),
        _ => (FILE, palette.muted),
    }
}

fn center_message(palette: Palette, text: impl Into<SharedString>) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .p(px(8.0))
        .child(label(text, 12.0, 550, palette.muted).text_center())
}

fn reset_selection(tab: RsbTab) {
    tab.clicks.set(Default::default());
    tab.selection.set(BrowserSelection::default());
}

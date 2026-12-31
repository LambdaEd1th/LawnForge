use super::workspace::{
    ARCHIVE_ACCEPT, Input, PATCH_ACCEPT, RECORD_PAGE, Tab, Workflow, Workspace,
};
use lawnforge_handoff::ToolKind;
use std::sync::Arc;

use nsh_base::{
    DataTable, DataTableApi, DataTableCell, DataTableColumn, DataTableColumnPress,
    DataTableHeaderCell, DataTablePress, DataTableRows, DataTableSelection, DataTableStyles,
    data_table,
};
use nsh_core::{
    Color, PropertyValue, StyleKey,
    element::Style,
    keymap::{Keystroke, When},
    prelude::*,
};
use rsb_patch_tool::processing::{PatchMode, PatchRecordSummary, PatchSummary};

use crate::{
    file_io::{Tone, with_drop},
    ui::panels,
    ui::workspace::{self as ui, FOLDER},
    ui::{
        Palette, button, dialog,
        expressive::{self, Edge},
        form, icon, label, mix, studio,
    },
};

mod workflow;
use workflow::workflow_dialog;
mod records;
use records::records;
mod details;
use details::details;

const CHECK: &str = "m5 12 4 4L19 6";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";
const PACKAGE: &str = "M4 7l8-4 8 4v10l-8 4-8-4zM4 7l8 4 8-4M12 11v10";
// Leave room for three lines of feedback without shifting the record viewport.
const STATUS_SPACE: f32 = 48.0;
const SHORT_HEIGHT: f32 = 560.0;

pub fn page(
    state: Workspace,
    palette: Palette,
    width: Memo<f32>,
    viewport_width: Memo<f32>,
    height: Memo<f32>,
) -> View {
    let short = computed(move || height.get() < SHORT_HEIGHT);
    let keyboard_owner = stored(None::<ElementRef>);
    let (frame, available) = ui::document_frame(width, viewport_width);
    let page = frame
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
        .capture_keys(KeyCapture::keys(
            ["ctrl+o", "cmd+o", "ctrl+s", "cmd+s"]
                .into_iter()
                .filter_map(|binding| Keystroke::parse_with(binding, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if (event.modifiers.cmd || event.modifiers.ctrl)
                && !event.modifiers.alt
                && state.draft.workflow.get_untracked().is_none()
            {
                match event.key.as_str() {
                    "o" | "O" => state.choose(),
                    "s" | "S" => {
                        if let Some(tab) = state.active.get_untracked() {
                            state.export(tab);
                        }
                    }
                    _ => {}
                }
            }
        })
        .child(when(
            move || state.tabs.with(|tabs| !tabs.is_empty()),
            move || tabs(state, palette, width, keyboard_owner),
        ))
        .child(
            ui::document_card(palette, state.io, || "launch.patch-drop")
                .test_id("rsb-patch-board")
                .bg(rgb(palette.background))
                .rounded(px(0.0))
                .border(px(0.0))
                .child(dynamic(move || {
                    match state.active.get() {
                        Some(tab) => document(
                            tab,
                            palette,
                            width,
                            available,
                            short,
                            keyboard_owner,
                            state.show_details,
                        ),
                        None => empty(state, palette),
                    }
                    .style_when(
                        move || {
                            state.active.get().is_some() || state.io.status.with(Option::is_some)
                        },
                        |s| s.mb(px(STATUS_SPACE)),
                    )
                }))
                .child(workspace_status(state, palette)),
        )
        .child(dynamic(move || {
            state
                .draft
                .workflow
                .get()
                .map(|workflow| workflow_dialog(state, workflow, palette, width))
        }));
    with_drop(page, "rsb-patch-workspace", state.io, move |files| {
        state.open(files)
    })
}

fn workspace_status(state: Workspace, palette: Palette) -> impl IntoElement {
    dynamic(move || {
        if state.draft.workflow.get().is_some() {
            return None;
        }
        state.io.status.get().map(|(message, tone)| {
            let (ink, role) = match tone {
                Tone::Normal if !state.io.busy.get() => {
                    (palette.accent_text, AccessibilityRole::Summary)
                }
                Tone::Normal => (palette.muted, AccessibilityRole::Summary),
                Tone::Warning => (palette.warning, AccessibilityRole::Summary),
                Tone::Error => (palette.error, AccessibilityRole::Alert),
            };
            view()
                .test_id("rsb-patch-status")
                .absolute()
                .left(px(10.0))
                .right(px(10.0))
                .bottom(px(5.0))
                .min_h(px(36.0))
                .px(px(12.0))
                .rounded(px(14.0))
                .bg(rgb(crate::ui::mix(palette.tool_surface(), ink, 7)))
                .justify_center()
                .z_index(5)
                .pointer_events(PointerEvents::None)
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(ui::notice_mark(ink, tone, state.io.busy.get()))
                .child(
                    label(message, 12.0, 520, ink)
                        .flex_1()
                        .line_height(px(14.0))
                        .number_of_lines(3)
                        .role(role)
                        .pointer_events(PointerEvents::None),
                )
        })
    })
}

fn remember_focus(owner: Stored<Option<ElementRef>>) -> ElementRef {
    let field = element_ref();
    field.on_focus_in(move || {
        owner.replace(Some(field));
    });
    field.on_focus_out(move || {
        owner.replace(None);
    });
    field
}

fn tabs(
    state: Workspace,
    palette: Palette,
    width: Memo<f32>,
    owner: Stored<Option<ElementRef>>,
) -> View {
    let tab_layout = crate::ui::document_tabs::Layout::new(width);
    use crate::ui::commands as bar;
    ui::tab_row(
        palette,
        tab_layout,
        each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let tab = tab.get_untracked();
                dynamic(move || {
                    ui::file_tab(
                        palette,
                        tab_layout,
                        tab.summary().name.clone(),
                        state.active.get() == Some(tab),
                        None,
                        move || state.activate(tab),
                        move || state.close(tab),
                    )
                })
            },
        ),
        ui::add_tab(palette, move || state.choose())
            .element_ref(&remember_focus(owner))
            .test_id("rsb-patch-open-tab")
            .disabled(move || state.io.busy.get()),
    )
    .child(bar::group(state.active, move |tab, row| {
        row.child(
            bar::command(
                palette,
                "patch-quick-apply",
                nsh_core::t!("desk-apply"),
                bar::RUN,
                bar::Action::First,
                move || state.workflow(Workflow::Apply, Some(tab)),
            )
            .disabled(move || state.io.busy.get()),
        )
        .child(
            bar::command(
                palette,
                "patch-quick-export",
                nsh_core::t!("desk-export"),
                bar::DOWNLOAD,
                bar::Action::Primary,
                move || state.export(tab),
            )
            .disabled(move || state.io.busy.get()),
        )
    }))
}

fn empty(state: Workspace, palette: Palette) -> View {
    use crate::ui::launch;
    let action = |name: String, glyph: &'static str, workflow: Option<Workflow>| {
        launch::action(
            palette,
            name,
            Some(glyph),
            workflow.is_none(),
            move || match workflow {
                Some(workflow) => state.workflow(workflow, None),
                None => state.choose(),
            },
        )
        .disabled(move || state.io.busy.get())
    };
    let caption = nsh_core::t!("launch.patch-intro");
    let actions = launch::actions()
        .test_id("rsb-patch-hero-actions")
        .child(action(
            nsh_core::t!("launch.patch-open"),
            ui::OPEN_FOLDER,
            None,
        ))
        .child(action(
            nsh_core::t!("studio-patch-make"),
            "M4 5h7l2 2h7v12H4zM12 10v6M9 13h6",
            Some(Workflow::Create),
        ))
        .child(action(
            nsh_core::t!("desk-apply"),
            "M4 5h7l2 2h7v12H4zM8 13h8M13 10l3 3-3 3",
            Some(Workflow::Apply),
        ));
    launch::landing(
        palette,
        ToolKind::RsbPatch,
        "rsb-patch-hero-mark",
        view()
            .child(
                launch::title(palette, nsh_core::t!("launch.patch-title"))
                    .test_id("rsb-patch-hero-title"),
            )
            .child(launch::description(palette, caption))
            .child(actions),
    )
}

fn document(
    tab: Tab,
    palette: Palette,
    width: Memo<f32>,
    available: Memo<f32>,
    short: Memo<bool>,
    owner: Stored<Option<ElementRef>>,
    show_details: Signal<bool>,
) -> View {
    let summary = tab.summary();
    let narrow = computed(move || width.get() <= 720.0);
    let info = panels::Panel::new("panels/rsb-patch-details-width", 236.0, 520.0);
    let right = panels::Layout::responsive(
        move || available.get(),
        move || if width.get() >= 1024.0 { 520.0 } else { 420.0 },
        || None,
        move || {
            (!narrow.get() && show_details.get())
                .then(|| info.request((width.get() * 0.265).min(354.0)))
        },
    )
    .right(info);
    let table_width = computed(move || (available.get() - right.space()).max(0.0));
    let header = summary.clone();
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(8.0))
        .child(dynamic(move || {
            if narrow.get() {
                compact_summary(tab, &header, palette, short.get())
            } else {
                studio::bar(palette)
                    .test_id("rsb-patch-metrics")
                    .child(
                        studio::identity(
                            palette,
                            ToolKind::RsbPatch,
                            "rsb-patch-name",
                            header.name.clone(),
                            format!(
                                "RSBP  ·  {} RSG  ·  VCDIFF {}",
                                header.packet_count,
                                ui::units(header.total_delta_size)
                            ),
                        )
                        .flex_1(),
                    )
                    .child(
                        size_comparison(&header, palette)
                            .w(move || px((width.get() * 0.4).clamp(248.0, 416.0))),
                    )
                    .child(panels::toggle(
                        palette,
                        "rsb-patch-toggle-details",
                        nsh_core::t!("desk-details"),
                        panels::DETAILS,
                        show_details,
                    ))
            }
        }))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_row()
                .child(records(
                    tab,
                    summary.clone(),
                    palette,
                    width,
                    table_width,
                    short,
                    owner,
                ))
                .child(when(
                    move || !narrow.get(),
                    move || right.divider(palette, "rsb-patch-inspector-splitter"),
                ))
                .child(when(
                    move || !narrow.get(),
                    move || right.dock(details(tab, summary.clone(), palette).flex_1()),
                )),
        )
}

// A selected packet replaces the summary on a phone. Keep its height fixed so
// the next press or arrow key addresses the same table row.
fn compact_summary(tab: Tab, summary: &PatchSummary, p: Palette, short: bool) -> View {
    let selected = tab.selected.get().and_then(|i| summary.records.get(i));
    let (title, description) = match selected {
        Some(record) => (
            format!("{}  ·  {}", record.name, ui::units(record.delta_size)),
            format!("MD5  {}", record.before_md5),
        ),
        None => (
            format!(
                "{}  →  {}  RSB",
                ui::units(summary.container_size),
                ui::units(summary.target_archive_size)
            ),
            format!(
                "VCDIFF {}  ·  {} {}",
                ui::units(summary.total_delta_size),
                nsh_core::t!("studio-patch-header"),
                ui::units(summary.information_delta_size)
            ),
        ),
    };
    studio::surface(p)
        .test_id("rsb-patch-metrics")
        .flex_shrink_0()
        .h(px(if short { 52.0 } else { 68.0 }))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(13.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(label(title, 14.0, 640, p.ink).truncate())
                .child(label(description, 11.0, 520, p.muted).truncate()),
        )
        .child(if selected.is_some() {
            studio::icon_action(p, nsh_core::t!("studio-close"), CLOSE, move || {
                tab.selected.set(None)
            })
            .test_id("patch-clear-selection")
        } else {
            studio::badge(p, "RSBP")
        })
}

fn size_comparison(summary: &PatchSummary, p: Palette) -> View {
    let total = summary.container_size.max(summary.target_archive_size);
    view().gap(px(5.0)).children(
        [
            (
                nsh_core::t!("studio-patch-size"),
                summary.container_size,
                p.accent,
            ),
            (
                nsh_core::t!("studio-patch-target"),
                summary.target_archive_size,
                p.muted,
            ),
        ]
        .into_iter()
        .map(|(title, size, color)| {
            view()
                .flex_row()
                .gap(px(10.0))
                .items_center()
                .child(label(title, 12.0, 520, p.muted).w(px(86.0)).truncate())
                .child(view().flex_1().child(studio::meter(p, size, total, color)))
                .child(
                    label(ui::units(size), 12.0, 610, p.ink)
                        .w(px(78.0))
                        .text_right(),
                )
        }),
    )
}

fn change_badge(palette: Palette, text: String, changed: bool) -> View {
    view()
        .px(px(7.0))
        .py(px(4.0))
        .rounded_full()
        .bg(if changed {
            rgb(palette.accent_soft)
        } else {
            rgb(palette.muted).alpha(0.09)
        })
        .child(
            label(
                text,
                11.0,
                650,
                if changed {
                    palette.on_soft
                } else {
                    palette.muted
                },
            )
            .line_height(px(14.0)),
        )
}

//! Keep the editor mounted while changing display options, status or the inspector.
use lawnforge_handoff::ToolKind;
use nsh_base::EditorCommand;
use nsh_core::prelude::*;
use rton_editor_core::WorkerEditorMode;

use super::super::{INLINE_WIDTH, short_window};
use super::{I18n, Palette, RtonTab, RtonWorkspace, find::TextFind, label, mode_name, studio};
use crate::ui::{
    commands,
    expressive::{self, Edge},
    output, workspace,
};

const MODES: [WorkerEditorMode; 4] = [
    WorkerEditorMode::RtonHex,
    WorkerEditorMode::Json,
    WorkerEditorMode::Yaml,
    WorkerEditorMode::Toml,
];

const REDO: &str = "M15 5l6 6-6 6m6-6H10c-4 0-6 2-6 6v2";
const SEARCH: &str = "M10 3a7 7 0 1 0 0 14 7 7 0 1 0 0-14m5 12 6 6";
const WRAP: &str = "M3 5h18M3 11h14a4 4 0 0 1 0 8h-5m3-3-3 3 3 3M3 17h5";

/// The same format choice sets the opening preference before a file is loaded.
pub(super) fn formats(
    state: RtonWorkspace,
    p: Palette,
    i18n: I18n,
    fill: impl Fn() -> bool + Copy + 'static,
) -> View {
    expressive::connected()
        .test_id("rton-format-strip")
        .role(AccessibilityRole::Group)
        .label(nsh_core::t!(if state.active.get_untracked().is_some() {
            "studio-code-view"
        } else {
            "desk-default-format"
        }))
        .children(MODES.into_iter().enumerate().map(|(i, mode)| {
            let title = mode_name(mode);
            expressive::choice(
                p,
                title,
                Edge::at(i, MODES.len()),
                move || state.indicated_mode().unwrap_or(WorkerEditorMode::RtonHex) == mode,
                move || state.switch(mode, i18n),
            )
            .label(i18n.t_args("tabs-switch-to", &[("name", title.into())]))
            .test_id(&format!("rton-view-{}", title.to_ascii_lowercase()))
            .style_when(fill, |s| s.flex_1().px(px(4.0)))
            // A deliberate choice can supersede an automatic conversion on open.
            .disabled(move || state.busy.get())
        }))
}

pub(super) fn wrap(state: RtonWorkspace, p: Palette, i18n: I18n) -> View {
    studio::toggle(
        p,
        i18n.t("toolbar-wrap"),
        WRAP,
        move || state.wrap.get(),
        move || state.toggle_wrap(),
    )
    .test_id("rton-toggle-wrap")
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub area: crate::ui::panels::Frame,
    pub files: super::dock::Dock,
    pub inspector: super::dock::Dock,
}

pub(super) fn tools(
    state: RtonWorkspace,
    tab: RtonTab,
    p: Palette,
    i18n: I18n,
    find: TextFind,
    layout: Layout,
) -> View {
    let Layout {
        area,
        files,
        inspector,
    } = layout;
    let usable = area.width;
    let identity = area.reveal(|w| w >= super::IDENTITY_MIN_WIDTH);
    let moving = move || identity.get() > 0.0 && identity.get() < 1.0;
    let blocked = move || state.busy.get() || tab.opening_mode().is_some();
    let text = move || tab.surface.with(|s| s.mode().text_format().is_some());
    let short = move || !text() && short_window();
    let stacked = move || usable.get() < if short() { INLINE_WIDTH } else { 660.0 };
    let fit_formats = move || usable.get() < 660.0;
    let formats = formats(state, p, i18n, fit_formats);
    let controls = view()
        .flex_row()
        .items_center()
        // The format buttons move with the shrinking title. Keep the
        // actions at the trailing edge as the row takes over its space.
        .style_with(move |s| {
            if moving() {
                s.flex_grow(1.0 - identity.get()).justify_end()
            } else {
                s
            }
        })
        .gap(move || px(if usable.get() < 390.0 { 4.0 } else { 6.0 }))
        .child(expressive::pair(
            studio::icon_action(p, i18n.t("toolbar-undo"), studio::UNDO, move || {
                tab.command(EditorCommand::Undo)
            })
            .test_id("rton-history-undo")
            .disabled(move || !tab.undo.get() || blocked()),
            studio::icon_action(p, i18n.t("toolbar-redo"), REDO, move || {
                tab.command(EditorCommand::Redo)
            })
            .test_id("rton-history-redo")
            .disabled(move || !tab.redo.get() || blocked()),
            36.0,
        ))
        .child(when(text, move || wrap(state, p, i18n)))
        .child(
            studio::toggle(
                p,
                i18n.t("toolbar-search"),
                SEARCH,
                move || state.search_open.get(),
                move || {
                    if state.search_open.get_untracked() {
                        find.close(state)
                    } else {
                        find.show(state)
                    }
                },
            )
            .test_id("rton-toggle-find")
            .disabled(blocked),
        )
        .child(
            studio::toggle(
                p,
                i18n.t("file-list-title"),
                workspace::FOLDER,
                move || files.docked() || files.sheet_open(),
                move || files.toggle(),
            )
            .test_id("rton-toggle-files"),
        )
        .child(super::inspector::toggle_button(inspector, p).disabled(blocked))
        .child(when(stacked, || view().flex_1()))
        .child(export(state, tab, p, i18n));
    studio::surface(p)
        .test_id("rton-editor-toolbar")
        .flex_shrink_0()
        .gap(move || px(if moving() { 7.0 * identity.get() } else { 7.0 }))
        .p(px(10.0))
        .style_when(short, |s| s.p(px(4.0)).gap(px(3.0)))
        .style_when(
            move || !stacked(),
            |s| s.flex_row().items_center().justify_between(),
        )
        .child(when(
            move || identity.get() > 0.0,
            move || {
                dynamic(move || {
                    let name = tab
                        .name
                        .with(|path| rton_tool::file_paths::leaf_display_name(path));
                    studio::identity(
                        p,
                        ToolKind::Rton,
                        "rton-document-name",
                        name,
                        if text() {
                            state.inspector_output(tab, i18n)
                        } else {
                            format!("{} · RTON", state.inspector_input(tab, i18n))
                        },
                    )
                    .flex_1()
                    .max_w(px(415.0))
                    .style_with(move |s| {
                        let t = identity.get();
                        if t >= 1.0 {
                            return s;
                        }
                        // The title icon is 46px tall and the actions are 40px.
                        s.flex_grow(t)
                            .h(px(40.0 + (6.0 * t).round()))
                            .opacity(t)
                            .overflow_hidden()
                    })
                })
            },
        ))
        .child(formats.style_when(
            move || short() && !stacked() && fit_formats(),
            |s| s.flex_1().mr(px(6.0)),
        ))
        .child(controls)
}

fn export(state: RtonWorkspace, tab: RtonTab, p: Palette, i18n: I18n) -> impl IntoElement {
    let open = signal(false);
    let blocked = move || state.busy.get() || tab.opening_mode().is_some();
    let trigger = dynamic(move || {
        let title = nsh_core::t!("studio-export-as");
        let caption = nsh_core::t!("desk-export");
        let short_bytes = short_window() && tab.surface.with(|s| s.mode().text_format().is_none());
        let compact = window().width.0 < 400.0 || (short_bytes && window().width.0 < 740.0);
        let hint = if compact {
            title.clone()
        } else {
            caption.clone()
        };
        let trigger = crate::ui::button(title, || {})
            .tooltip(crate::ui::tooltip(hint).disabled(move || open.get()));
        let button = if compact {
            studio::icon_action_style(p, trigger, commands::DOWNLOAD)
                .size(px(40.0))
                .bg(rgb(p.accent_soft))
        } else {
            studio::action_style(p, trigger, caption.into(), commands::DOWNLOAD, false)
                .px(px(11.0))
                .child(expressive::arrow(p.ink, move || open.get()))
        };
        Edge::Single
            .shape(button, 40.0)
            .test_id("rton-export-menu")
            .disabled(blocked)
    });
    let text = output::section(p, nsh_core::t!("studio-export-text"), workspace::CODE).child(
        output::formats(
            p,
            "rton-download-",
            super::FORMATS.map(|format| (format.label(), format)),
            blocked,
            move |format| {
                open.set(false);
                state.save(
                    Some(crate::workspaces::rton::workspace::text_mode(format)),
                    i18n,
                );
            },
        ),
    );
    let binary = output::section(p, "RTON", workspace::FILE)
        .child(
            view()
                .gap(px(2.0))
                .child(
                    expressive::switch_row(
                        p,
                        i18n.t("toolbar-indexed"),
                        expressive::SwitchSize::Regular,
                        move || state.indexed.get(),
                    )
                    .test_id("rton-download-indexed")
                    .on_change(move |_: &bool| state.toggle_indexed(i18n))
                    .disabled(blocked),
                )
                .child(
                    expressive::switch_row(
                        p,
                        i18n.t("toolbar-encrypted"),
                        expressive::SwitchSize::Regular,
                        move || state.encrypted.get(),
                    )
                    .test_id("rton-download-encrypted")
                    .on_change(move |value: &bool| state.encrypted.set(*value))
                    .disabled(blocked),
                ),
        )
        .child(
            Edge::Single
                .shape(
                    studio::action(
                        p,
                        format!("{} RTON", nsh_core::t!("desk-export")),
                        commands::DOWNLOAD,
                        true,
                        move || {
                            open.set(false);
                            state.save(Some(WorkerEditorMode::RtonHex), i18n);
                        },
                    ),
                    40.0,
                )
                .test_id("rton-download-binary")
                .disabled(blocked),
        );
    output::panel(p, "rton-export-options", open, trigger, text, binary)
}

pub(super) fn status(state: RtonWorkspace, tab: Option<RtonTab>, p: Palette, i18n: I18n) -> View {
    let (message, error) = state
        .status
        .get()
        .unwrap_or_else(|| (i18n.t("status-ready"), false));
    let ink = if error { p.error } else { p.accent_text };
    view()
        .test_id("rton-feedback")
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .flex_shrink_0()
        .min_h(px(34.0))
        .py(px(5.0))
        .px(px(12.0))
        .rounded(px(14.0))
        .bg(rgb(crate::ui::mix(p.tool_surface(), ink, 7)))
        .child(view().size(px(7.0)).rounded_full().bg(rgb(ink)))
        .child(
            label(message.clone(), 12.0, 540, ink)
                .flex_1()
                .min_w(px(0.0))
                .role(if error {
                    AccessibilityRole::Alert
                } else {
                    AccessibilityRole::Summary
                })
                .tooltip(crate::ui::tooltip(message))
                .line_height(px(17.0))
                .number_of_lines(if error { 3 } else { 1 }),
        )
        .child(tab.map(|tab| {
            when(
                move || tab.dirty.get() && !error,
                move || label(nsh_core::t!("studio-edited"), 12.0, 600, p.muted).flex_shrink_0(),
            )
        }))
        .child(tab.map(|tab| {
            dynamic(move || {
                let point = tab.selection.get()?.head;
                if error || !tab.surface.with(|s| s.mode().text_format().is_some()) {
                    return None;
                }
                Some(
                    label(
                        i18n.t_args(
                            "editor-caret-position",
                            &[
                                ("line", (point.line + 1).to_string()),
                                ("column", (point.column + 1).to_string()),
                            ],
                        ),
                        12.0,
                        580,
                        p.muted,
                    )
                    .test_id("rton-live-position")
                    .tabular_nums()
                    .truncate(),
                )
            })
        }))
}

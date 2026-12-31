//! Document actions remain in reach while inspecting or scrubbing a clip.
use crate::i18n::I18n;
use lawnforge_handoff::ToolKind;
use nsh_core::prelude::*;
use pam_editor_core::ExportKind;
use pam_tool::model::EditorTab;

use super::{IMAGES, PLUS, PamWorkspace, REDO, UNDO, editor_command, hit_target};
use crate::ui::{
    Palette, commands as bar,
    expressive::{self, Edge},
    label, output, panels, studio,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Layout {
    narrow: bool,
    compact: bool,
    captions: bool,
    save_text: bool,
}

impl Layout {
    pub(super) fn new(width: f32, usable: f32) -> Self {
        Self {
            narrow: width < 520.0,
            compact: width < 380.0,
            captions: usable >= 872.0,
            save_text: usable >= 335.0,
        }
    }
}

pub(super) fn bar(
    state: PamWorkspace,
    p: Palette,
    locale: I18n,
    layout: Layout,
    overlay: bool,
    scenes: Memo<bool>,
) -> View {
    let Layout {
        narrow,
        compact,
        captions,
        save_text,
    } = layout;
    let size = if narrow { 34.0 } else { 38.0 };
    let disabled = move || state.busy.get();
    let command = move |title, path: &'static str, run: fn(PamWorkspace)| {
        editor_command(p, title, path, false, true, move || run(state))
            .size(px(size))
            .min_w(px(0.0))
    };
    studio::surface(p)
        .test_id("pam-editor-toolbar")
        .flex_row()
        .flex_shrink_0()
        .h(px(if narrow { 50.0 } else { 62.0 }))
        .gap(px(if compact { 3.0 } else { 6.0 }))
        .px(px(if narrow { 8.0 } else { 12.0 }))
        .items_center()
        .justify_between()
        .child(when(
            move || captions,
            move || {
                dynamic(move || {
                    let tab = state.active.get()?;
                    let (name, pam, fps) = tab.model.with(|model| {
                        (
                            model.display_name(),
                            model.document.pam.size,
                            model.document.pam.frame_rate,
                        )
                    });
                    Some(
                        studio::identity(
                            p,
                            ToolKind::Pam,
                            "pam-document-name",
                            name,
                            format!("{} × {} · {fps} FPS", pam[0], pam[1]),
                        )
                        .flex_1(),
                    )
                })
            },
        ))
        .child(
            view()
                .test_id("pam-editor-identity")
                .style_when(move || !captions, |s| s.flex_1())
                .min_w(px(0.0))
                .child(dynamic(move || {
                    let tab = state.active.get()?;
                    let dirty = tab.model.with(EditorTab::is_dirty);
                    let ink = match (dirty, p.dark) {
                        (true, true) => 0xd9a441,
                        (true, false) => 0xa56900,
                        (false, true) => 0x5bd29a,
                        (false, false) => 0x16794f,
                    };
                    let caption = locale.pam(if dirty { "unsaved" } else { "saved" });
                    Some(
                        view()
                            .test_id("pam-save-state")
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .role(AccessibilityRole::Summary)
                            .label(caption.clone())
                            .tooltip(crate::ui::tooltip(caption.clone()))
                            .child(
                                view()
                                    .test_id("pam-save-state-dot")
                                    .size(px(7.0))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(rgb(ink)),
                            )
                            .child(
                                label(caption, 12.0, 570, if dirty { ink } else { p.muted })
                                    .test_id("pam-save-state-text")
                                    .truncate()
                                    .style_when(move || !save_text, |s| s.hidden()),
                            ),
                    )
                })),
        )
        .child(
            view()
                .test_id("pam-editor-command-group")
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap(px(if compact {
                    2.0
                } else if narrow {
                    3.0
                } else {
                    6.0
                }))
                .child(hit_target(
                    command(nsh_core::t!("studio-pam-new"), PLUS, |s| s.new_document())
                        .test_id("pam-new")
                        .disabled(disabled),
                ))
                .child(
                    view()
                        .test_id("pam-editor-divider")
                        .accessibility_elements_hidden(true)
                        .w(px(1.0))
                        .h(px(20.0))
                        .mx(px(if narrow { 1.0 } else { 4.0 }))
                        .bg(rgb(p.border)),
                )
                .child(
                    expressive::connected()
                        .flex_shrink_0()
                        .child(hit_target(
                            Edge::First.shape(
                                command(locale.pam("undo"), UNDO, |s| s.edit(EditorTab::undo))
                                    .test_id("pam-undo")
                                    .disabled(move || {
                                        disabled()
                                            || state.active.get().is_none_or(|t| {
                                                t.model.with(|m| m.undo_stack.is_empty())
                                            })
                                    }),
                                size,
                            ),
                        ))
                        .child(hit_target(
                            Edge::Last.shape(
                                command(locale.pam("redo"), REDO, |s| s.edit(EditorTab::redo))
                                    .test_id("pam-redo")
                                    .disabled(move || {
                                        disabled()
                                            || state.active.get().is_none_or(|t| {
                                                t.model.with(|m| m.redo_stack.is_empty())
                                            })
                                    }),
                                size,
                            ),
                        )),
                )
                .child(resources(state, p, locale, size, scenes, captions))
                .child(
                    panels::toggle(
                        p,
                        "pam-properties-toggle",
                        locale.pam("properties"),
                        panels::DETAILS,
                        if overlay {
                            state.properties
                        } else {
                            state.show_details
                        },
                    )
                    .size(px(size)),
                ),
        )
}

fn resources(
    state: PamWorkspace,
    p: Palette,
    locale: I18n,
    size: f32,
    scenes: Memo<bool>,
    captions: bool,
) -> View {
    use crate::workspaces::pam::workspace::ResourceKind;
    expressive::connected()
        .test_id("pam-resource-switches")
        .flex_shrink_0()
        .child(when(
            move || scenes.get(),
            move || {
                let active = move || state.resource_dock.get().is_none() && state.show_scenes.get();
                Edge::First.shape(
                    studio::toggle(
                        p,
                        nsh_core::t!("studio-pam-selection"),
                        bar::LIST,
                        active,
                        move || state.toggle_scenes(),
                    )
                    .size(px(size))
                    .test_id("pam-toggle-scenes")
                    .when(captions, |s| {
                        s.min_w(px(106.0)).gap(px(6.0)).child(
                            label(nsh_core::t!("studio-pam-sprite"), 13.0, 620, p.muted)
                                .text_color(move || rgb(if active() { p.on_soft } else { p.ink }))
                                .number_of_lines(1),
                        )
                    }),
                    size,
                )
            },
        ))
        .children([ResourceKind::Images, ResourceKind::Sprites].map(|kind| {
            let trigger = element_ref();
            let title = locale.pam(kind.title());
            let active = move || state.resource(scenes.get()).get() == Some(kind);
            dynamic(move || {
                let docked = scenes.get();
                let (edge, id) = match kind {
                    ResourceKind::Images => (
                        if docked { Edge::Middle } else { Edge::First },
                        "pam-quick-images",
                    ),
                    ResourceKind::Sprites => (Edge::Last, "pam-quick-sprites"),
                };
                let control = studio::toggle(p, title.clone(), kind.glyph(), active, move || {
                    state.toggle_resource(kind, trigger, docked)
                })
                .size(px(size))
                .test_id(id)
                .element_ref(&trigger)
                .when(!docked, |s| {
                    s.accessibility_state(move || AccessibilityState {
                        expanded: Some(active()),
                        has_popup: true,
                        ..Default::default()
                    })
                })
                .when(captions, |s| {
                    s.min_w(px(92.0)).gap(px(6.0)).child(
                        label(title.clone(), 13.0, 620, p.muted)
                            .text_color(move || rgb(if active() { p.on_soft } else { p.ink }))
                            .number_of_lines(1),
                    )
                });
                edge.shape(control, size)
            })
        }))
}

pub(super) fn file_actions(
    state: PamWorkspace,
    p: Palette,
    locale: I18n,
    width: Memo<f32>,
) -> impl IntoElement {
    bar::group(state.active, move |tab, row| {
        let save = locale.pam("save_pam");
        row.child(
            bar::command_in(
                move || width.get(),
                p,
                "pam-sprites-export",
                nsh_core::t!("studio-pam-art"),
                IMAGES,
                bar::Action::First,
                move || state.save(true, locale),
            )
            .label(locale.pam("export_all_sprites"))
            .tooltip(crate::ui::tooltip(locale.pam("export_all_sprites_hint")))
            .disabled(move || state.busy.get() || tab.model.with(|m| m.loaded_images == 0)),
        )
        .child(exports(state, p, locale, width))
        .child(
            bar::command_in(
                move || width.get(),
                p,
                "pam-save",
                save.clone(),
                bar::SAVE,
                bar::Action::Primary,
                move || state.save(false, locale),
            )
            .tooltip(crate::ui::tooltip(save))
            .disabled(move || state.busy.get()),
        )
    })
}

fn exports(state: PamWorkspace, p: Palette, locale: I18n, width: Memo<f32>) -> impl IntoElement {
    let open = signal(false);
    let title = nsh_core::t!("desk-export");
    let trigger = bar::command_in(
        move || width.get(),
        p,
        "pam-render-menu",
        title.clone(),
        bar::DOWNLOAD,
        bar::Action::Middle,
        || {},
    )
    .tooltip(crate::ui::tooltip(title).disabled(move || open.get()))
    .disabled(move || state.busy.get())
    .child(when(
        || window().width.0 >= 940.0,
        move || expressive::arrow(p.on_soft, move || open.get()),
    ));
    let row = move |choices| {
        output::formats(
            p,
            "pam-render-",
            choices,
            move || state.busy.get(),
            move |format| {
                open.set(false);
                state.export_format(format, locale);
            },
        )
    };
    let frames = output::section(p, nsh_core::t!("studio-pam-renders"), IMAGES)
        .child(super::export::size_controls(state, p, locale))
        .child(row([
            ("PNG", ExportKind::Png),
            ("APNG", ExportKind::Apng),
            ("WebP", ExportKind::Webp),
        ]));
    let data = output::section(
        p,
        nsh_core::t!("studio-pam-data"),
        crate::ui::workspace::CODE,
    )
    .child(row([
        ("JSON", ExportKind::Json),
        ("YAML", ExportKind::Yaml),
        ("TOML", ExportKind::Toml),
    ]));
    output::panel(p, "pam-render-options", open, trigger, frames, data)
}

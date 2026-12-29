//! Resource drafts live on the tab. Resizing the dialog only rearranges
//! the controls, keeping text input and pending changes in place.
use nsh_core::{LiveRegion, prelude::*};
use rsb_tool::{
    resources::ResourceEntry,
    resources::edit::{ResourceDraft, ResourceEditMode as Mode},
};

use super::{
    page::{FILE, FOLDER},
    session::RsbTab,
};
use crate::ui::{
    Palette, button,
    dialog::{self, Action},
    expressive, form, icon, icons, label, studio,
};

const HEADER: f32 = 62.0;
const FOOTER: f32 = 60.0;
// Allow 16px above and below the dialog, plus the two 1px borders.
const CHROME: f32 = HEADER + FOOTER + 34.0;

fn editor_title(mode: Mode) -> String {
    nsh_core::t!(match mode {
        Mode::Edit => "manifest.edit-title",
        Mode::Add => "manifest.add-title",
        Mode::Replace => "manifest.replace-title",
        Mode::Delete => "manifest.delete-title",
    })
}

pub(super) fn editor(tab: RsbTab, palette: Palette, mode: Mode) -> Dialog {
    let context = computed(move || {
        tab.draft.with(|draft| {
            draft.as_ref().map_or_else(String::new, |d| {
                if d.entry.id.is_empty() {
                    d.entry.path.clone()
                } else {
                    d.entry.id.clone()
                }
            })
        })
    });
    dialog::workspace_modal()
        .animation(ModalAnimation::None)
        .label(editor_title(mode))
        .close_on_backdrop_press(false)
        .close_on_escape(move || !tab.busy())
        .on_cancel(move || tab.cancel_draft())
        .bg(rgba(0))
        .items_center()
        .justify_center()
        .child(
            view()
                .test_id("rsb-resource-editor-shade")
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None)
                .bg(dialog::scrim()),
        )
        .child(
            dialog::panel(palette)
                .test_id("rsb-resource-editor")
                .w(move || px((window().width.0 - 24.0).clamp(0.0, 700.0)))
                .overflow_hidden()
                .child(editor_header(tab, palette, mode, context))
                .child(
                    scroll()
                        .test_id("rsb-resource-editor-body")
                        .w_full()
                        .min_h(px(0.0))
                        .max_h(move || px((window().height.0 - CHROME).max(0.0)))
                        .child(editor_body(tab, palette, mode, context)),
                )
                .child(editor_footer(tab, palette, mode)),
        )
}

fn editor_header(tab: RsbTab, p: Palette, mode: Mode, context: Memo<String>) -> View {
    let title = label(editor_title(mode), 18.0, 640, p.ink)
        .role(AccessibilityRole::Header)
        .line_height(px(22.0));
    let subtitle = when(
        move || context.with(|value| !value.is_empty()),
        move || {
            text(move || SharedString::from(context.get()))
                .test_id("rsb-resource-editor-context")
                .text_size(px(12.0))
                .line_height(px(15.0))
                .text_color(rgb(p.muted))
                .number_of_lines(1)
                .min_w(px(0.0))
        },
    );
    view()
        .test_id("rsb-resource-editor-header")
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .h(px(HEADER))
        .px(px(18.0))
        .flex_shrink_0()
        .border_b_1()
        .border_color(rgb(p.border))
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(title)
                .child(subtitle),
        )
        .child(
            studio::icon_action(p, nsh_core::t!("manifest.close"), icons::CLOSE, move || {
                tab.cancel_draft()
            })
            .test_id("rsb-resource-editor-close")
            .size(px(40.0))
            .disabled(move || tab.busy()),
        )
}

fn editor_body(tab: RsbTab, p: Palette, mode: Mode, context: Memo<String>) -> View {
    let mut body = view().w_full().gap(px(14.0)).p(px(18.0));
    if matches!(mode, Mode::Edit | Mode::Add) {
        body = body
            .child(definition_fields(tab, p))
            .child(editor_copy(p, nsh_core::t!("manifest.edit-info")))
            .child(editor_source(tab, p));
    }
    if matches!(mode, Mode::Replace | Mode::Add) {
        let hint = if mode == Mode::Replace {
            nsh_core::t!("manifest.replace-info")
        } else {
            nsh_core::t!("manifest.add-info")
        };
        body = body
            .child(
                studio::action(
                    p,
                    nsh_core::t!("manifest.choose"),
                    FOLDER,
                    false,
                    move || tab.choose_replacement(),
                )
                .label(nsh_core::t!("manifest.choose-content"))
                .test_id("rsb-pick-replacement")
                .disabled(move || tab.busy()),
            )
            .child(dynamic(move || {
                tab.replacement.with(|file| {
                    file.as_ref().map(|file| {
                        let info = nsh_core::t!(
                            "manifest.selected",
                            name = file.name,
                            bytes = file.data.len()
                        );
                        label(info, 14.0, 520, p.ink).line_height(px(20.0))
                    })
                })
            }))
            .child(editor_copy(p, hint));
    }
    if mode == Mode::Delete {
        body = body
            .child(
                text(move || {
                    SharedString::from(nsh_core::t!("manifest.delete", name = context.get()))
                })
                .text_size(px(16.0))
                .text_color(rgb(p.ink))
                .line_height(px(22.0)),
            )
            .child(editor_copy(p, nsh_core::t!("manifest.delete-info")));
    }
    body.child(dynamic(move || {
        tab.draft_error
            .get()
            .map(|error| label(error, 12.0, 580, p.error).role(AccessibilityRole::Alert))
    }))
    .child(dynamic(move || {
        tab.operation.get().map(|title| {
            label(title, 11.0, 530, p.muted).accessibility_live_region(|| LiveRegion::Polite)
        })
    }))
}

fn editor_footer(tab: RsbTab, p: Palette, mode: Mode) -> View {
    let (submit, action, width) = if mode == Mode::Delete {
        (nsh_core::t!("manifest.confirm"), Action::Destructive, 106.0)
    } else {
        (nsh_core::t!("manifest.apply"), Action::Confirm, 82.0)
    };
    view()
        .test_id("rsb-resource-editor-footer")
        .flex_row()
        .items_center()
        .justify_end()
        .gap(px(8.0))
        .h(px(FOOTER))
        .px(px(18.0))
        .flex_shrink_0()
        .border_t_1()
        .border_color(rgb(p.border))
        .child(
            dialog::action(
                p,
                nsh_core::t!("studio-cancel"),
                Action::Cancel,
                move || tab.cancel_draft(),
            )
            .test_id("rsb-resource-editor-cancel")
            .min_w(px(76.0))
            .disabled(move || tab.busy()),
        )
        .child(
            dialog::action(p, submit, action, move || tab.apply_draft())
                .test_id("rsb-resource-editor-apply")
                .min_w(px(width))
                .disabled(move || tab.busy()),
        )
}

fn editor_copy(palette: Palette, caption: String) -> nsh_core::element::Text {
    label(caption, 13.0, 470, palette.muted)
        .line_height(px(19.0))
        .test_id("rsb-resource-editor-copy")
}

fn editor_source(tab: RsbTab, palette: Palette) -> View {
    let open = signal(false);
    view()
        .child(
            button(nsh_core::t!("manifest.destination"), move || {
                open.update(|expanded| *expanded = !*expanded)
            })
            .test_id("rsb-resource-editor-source")
            .focusable(true)
            .accessibility_state(move || AccessibilityState {
                expanded: Some(open.get()),
                ..Default::default()
            })
            .h(px(36.0))
            .rounded(px(12.0))
            .px(px(8.0))
            .justify_start()
            .hover(move |s| s.bg(rgb(palette.control_hover)))
            .child(
                icon(icons::CHEVRON, palette.accent_text, 16.0)
                    .rotate(move || deg(if open.get() { 90.0 } else { 0.0 }))
                    .transition_transform()
                    .duration(160.0)
                    .style_when(reduce_motion, |s| s.transition_none()),
            )
            .child(label(
                nsh_core::t!("manifest.destination"),
                13.0,
                600,
                palette.accent_text,
            )),
        )
        .child(when(
            move || open.get(),
            move || {
                text(move || {
                    tab.draft.with(|draft| {
                        draft.as_ref().map_or_else(SharedString::default, |draft| {
                            SharedString::from(draft.entry.source.clone())
                        })
                    })
                })
                .test_id("rsb-resource-editor-source-path")
                .font_family("monospace")
                .text_color(rgb(palette.ink))
                .text_size(px(11.0))
                .line_height(px(15.0))
                .my(px(11.0))
            },
        ))
}

type Field = (
    String,
    fn(&ResourceEntry) -> &String,
    fn(&mut ResourceEntry) -> &mut String,
);

fn definition_fields(tab: RsbTab, p: Palette) -> View {
    let field = |(title, get, set): Field| {
        draft_field(
            tab,
            p,
            title,
            false,
            move |d| get(&d.entry),
            move |d| set(&mut d.entry),
        )
    };
    let section =
        |glyph, title: String| view().gap(px(12.0)).child(studio::heading(p, glyph, title));
    let row = |columns| {
        view().grid().gap(px(12.0)).grid_template_columns(move || {
            if window().width.0 <= 540.0 {
                SharedString::from("minmax(0, 1fr)")
            } else {
                SharedString::from(format!("repeat({columns}, minmax(0, 1fr))"))
            }
        })
    };
    let atlas = move || {
        tab.draft
            .with(|draft| draft.as_ref().is_some_and(|d| d.entry.atlas))
    };
    let has_parent = move || {
        tab.draft
            .with(|draft| draft.as_ref().is_some_and(|d| !d.entry.parent.is_empty()))
    };
    view()
        .test_id("rsb-resource-editor-fields")
        .gap(px(20.0))
        .child(
            section(FILE, nsh_core::t!("studio-rsb-metadata"))
                .child(
                    row(2)
                        .child(field((
                            nsh_core::t!("common.resource-id"),
                            |e| &e.id,
                            |e| &mut e.id,
                        )))
                        .child(field((
                            nsh_core::t!("manifest.path"),
                            |e| &e.path,
                            |e| &mut e.path,
                        ))),
                )
                .child(
                    row(3)
                        .child(field((
                            nsh_core::t!("manifest.resource-type"),
                            |e| &e.kind,
                            |e| &mut e.kind,
                        )))
                        .child(field((
                            nsh_core::t!("manifest.resolution"),
                            |e| &e.resolution,
                            |e| &mut e.resolution,
                        )))
                        .child(field((
                            nsh_core::t!("manifest.language"),
                            |e| &e.language,
                            |e| &mut e.language,
                        ))),
                ),
        )
        .child(
            section(FOLDER, nsh_core::t!("studio-rsb-membership")).child(
                row(2)
                    .child(field((
                        nsh_core::t!("desk-groups"),
                        |e| &e.group,
                        |e| &mut e.group,
                    )))
                    .child(field((
                        nsh_core::t!("manifest.subgroup"),
                        |e| &e.subgroup,
                        |e| &mut e.subgroup,
                    ))),
            ),
        )
        .child(
            section(icons::STACK, nsh_core::t!("studio-rsb-atlas"))
                .child(
                    row(2)
                        .items_end()
                        .child(field((
                            nsh_core::t!("manifest.parent"),
                            |e| &e.parent,
                            |e| &mut e.parent,
                        )))
                        .child(
                            expressive::check_row(p, nsh_core::t!("manifest.is-atlas"), atlas)
                                .test_id("rsb-resource-editor-field")
                                .min_h(px(40.0))
                                .disabled(move || tab.busy())
                                .on_change(move |checked: &bool| {
                                    tab.draft.update(|draft| {
                                        if let Some(draft) = draft {
                                            draft.entry.atlas = *checked;
                                        }
                                    })
                                }),
                        ),
                )
                .child(when(has_parent, move || {
                    form::paired_fields()
                        .test_id("rsb-resource-editor-crop")
                        .children(
                            [
                                nsh_core::t!("manifest.crop-x"),
                                nsh_core::t!("manifest.crop-y"),
                                nsh_core::t!("manifest.crop-width"),
                                nsh_core::t!("manifest.crop-height"),
                            ]
                            .into_iter()
                            .enumerate()
                            .map(|(i, title)| {
                                draft_field(
                                    tab,
                                    p,
                                    title,
                                    true,
                                    move |d| &d.coordinates[i],
                                    move |d| &mut d.coordinates[i],
                                )
                            }),
                        )
                })),
        )
}

fn draft_field(
    tab: RsbTab,
    palette: Palette,
    title: String,
    numeric: bool,
    get: impl Fn(&ResourceDraft) -> &String + 'static,
    set: impl Fn(&mut ResourceDraft) -> &mut String + 'static,
) -> View {
    view()
        .min_w(px(0.0))
        .test_id("rsb-resource-editor-field")
        .gap(px(5.0))
        .child(form::field_label(palette, title.clone()))
        .child(
            form::property_input(palette)
                .label(title)
                .value(move || {
                    tab.draft
                        .with(|draft| draft.as_ref().map(&get).cloned().unwrap_or_default())
                })
                .on_change(move |text: &str| {
                    tab.draft.update(|draft| {
                        if let Some(draft) = draft {
                            *set(draft) = text.to_owned();
                        }
                    })
                })
                .w_full()
                .when(numeric, |field| field.keyboard_type(KeyboardType::Number))
                .disabled(move || tab.busy()),
        )
}

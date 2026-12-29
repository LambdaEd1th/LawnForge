use super::page::{TRASH, pane, pane_heading};
use super::workspace::{NumberField, ResourceNumber, Tab, Workspace, resource, subgroup};
use newton_manifest::{ResourceGroup, ResourceType, ValidationSeverity};
use newton_tool::model::{self, ManifestSelection};
use nsh_base::{SelectItem, SelectValue};
use nsh_core::prelude::*;

use crate::ui::{
    Palette, button, card, expressive, form, icon, label,
    select::{SelectAppearance, select_control, select_trigger},
    studio,
};

pub(super) fn panel(state: Workspace, palette: Palette) -> View {
    let fields = view()
        .gap(px(9.0))
        .p(px(10.0))
        .min_w(px(0.0))
        .child(dynamic(move || {
            // The form's lifetime follows selection/structure, not the document's
            // live revision. Updating a name or path must not remount the input.
            let tab = state.active.get()?;
            tab.structure.get();
            let group = tab.group.get();
            let selection = tab.selection.get();
            let exists = tab.read(|doc| {
                doc.groups.get(group).map(|group| match (group, selection) {
                    (ResourceGroup::Composite(group), ManifestSelection::Record(index))
                        if index < group.subgroups.len() =>
                    {
                        (true, Some(index))
                    }
                    (ResourceGroup::Simple(group), ManifestSelection::Record(index))
                        if index < group.resources.len() =>
                    {
                        (false, Some(index))
                    }
                    _ => (matches!(group, ResourceGroup::Composite(_)), None),
                })
            });
            exists.map(|(composite, index)| match (composite, index) {
                (true, Some(index)) => subgroup_fields(state, tab, palette, group, index),
                (false, Some(index)) => resource_fields(state, tab, palette, group, index),
                _ => group_fields(state, tab, palette, group, composite),
            })
        }))
        .child(dynamic(move || {
            let tab = state.active.get()?;
            tab.structure.get();
            Some(
                section(palette, nsh_core::t!("newton.manifest"))
                    .child(dynamic(move || {
                        let (groups, resources, links) = tab.observe(|doc| {
                            let (mut resources, mut links) = (0, 0);
                            for group in &doc.groups {
                                match group {
                                    ResourceGroup::Simple(g) => resources += g.resources.len(),
                                    ResourceGroup::Composite(g) => links += g.subgroups.len(),
                                }
                            }
                            (doc.groups.len(), resources, links)
                        });
                        label(
                            nsh_core::t!(
                                "newton.summary",
                                groups = groups,
                                resources = resources,
                                links = links
                            ),
                            12.0,
                            460,
                            palette.muted,
                        )
                        .number_of_lines(2)
                    }))
                    .child(numeric(
                        state,
                        tab,
                        palette,
                        NumberField::Slots,
                        nsh_core::t!("newton.slots"),
                        "0",
                    )),
            )
        }))
        .child(dynamic(move || {
            state.active.get().map(|tab| validation(tab, palette))
        }));
    pane(palette)
        .test_id("newton-inspector")
        .child(pane_heading(
            palette,
            crate::ui::icons::EDIT,
            nsh_core::t!("desk-details"),
            dynamic(move || {
                let dirty = state.active.get().is_some_and(|tab| tab.modified());
                view()
                    .test_id("newton-dirty")
                    .flex_shrink_0()
                    .rounded_full()
                    .px(px(8.0))
                    .py(px(5.0))
                    .bg(rgb(palette.accent_soft))
                    .child(
                        label(
                            if dirty {
                                nsh_core::t!("studio-edited")
                            } else {
                                nsh_core::t!("common.saved")
                            },
                            11.0,
                            600,
                            palette.accent_text,
                        )
                        .line_height(px(14.0)),
                    )
            }),
        ))
        .child(
            scroll()
                .test_id("newton-inspector-scroll")
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .child(fields),
        )
}

fn group_fields(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    index: usize,
    composite: bool,
) -> View {
    let (id, parent) = tab.read(|doc| {
        doc.groups
            .get(index)
            .map(|group| {
                (
                    group.id().to_owned(),
                    group.parent().unwrap_or_default().to_owned(),
                )
            })
            .unwrap_or_default()
    });
    section(palette, nsh_core::t!("desk-groups"))
        .child(
            view()
                .rounded(px(10.0))
                .px(px(9.0))
                .py(px(8.0))
                .bg(rgb(palette.accent_soft))
                .child(label(
                    if composite {
                        nsh_core::t!("newton.composite")
                    } else {
                        nsh_core::t!("newton.simple")
                    },
                    12.0,
                    620,
                    palette.accent_text,
                )),
        )
        .child(text_field(
            state,
            palette,
            "ID",
            nsh_core::t!("newton.group-id"),
            id,
            move |value| {
                tab.change_group(index, |group| match group {
                    ResourceGroup::Composite(group) => group.id = value,
                    ResourceGroup::Simple(group) => group.id = value,
                });
            },
        ))
        .child(numeric(
            state,
            tab,
            palette,
            NumberField::Group(index),
            nsh_core::t!("common.resolution"),
            nsh_core::t!("common.default"),
        ))
        .child(text_field(
            state,
            palette,
            nsh_core::t!("newton.parent"),
            nsh_core::t!("common.none"),
            parent,
            move |value| {
                let value = model::nonempty(value);
                tab.change_group(index, |group| match group {
                    ResourceGroup::Composite(group) => group.parent = value,
                    ResourceGroup::Simple(group) => group.parent = value,
                });
            },
        ))
        .child(delete(
            state,
            palette,
            nsh_core::t!("newton.delete-group"),
            move || state.delete_group(tab, index),
        ))
}

fn subgroup_fields(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    group: usize,
    index: usize,
) -> View {
    let id = tab.read(|doc| {
        subgroup(doc.groups.get(group), index)
            .map(|item| item.id.clone())
            .unwrap_or_default()
    });
    section(palette, nsh_core::t!("newton.subgroup"))
        .child(text_field(
            state,
            palette,
            "ID",
            nsh_core::t!("newton.subgroup-id"),
            id,
            move |value| {
                tab.change_subgroup(group, index, |subgroup| subgroup.id = value);
            },
        ))
        .child(numeric(
            state,
            tab,
            palette,
            NumberField::Subgroup(group, index),
            nsh_core::t!("common.resolution"),
            nsh_core::t!("common.default"),
        ))
        .child(dynamic(move || {
            let target = tab.observe(|doc| {
                let id = &subgroup(doc.groups.get(group), index)?.id;
                doc.groups
                    .iter()
                    .position(|g| matches!(g, ResourceGroup::Simple(_)) && g.id() == id)
            });
            target.map(|target| {
                studio::action(
                    palette,
                    nsh_core::t!("studio-goto-group"),
                    studio::NEXT,
                    false,
                    move || {
                        tab.reveal_group(target);
                        super::page::advance(state, crate::ui::sections::Pane::Content);
                    },
                )
                .test_id("newton-linked-group")
            })
        }))
        .child(delete(
            state,
            palette,
            nsh_core::t!("newton.delete-link"),
            move || state.delete_record(tab, group, index),
        ))
}

fn resource_fields(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    group: usize,
    index: usize,
) -> View {
    let Some(initial) = tab.read(|doc| resource(doc.groups.get(group), index).cloned()) else {
        return view();
    };
    let kind = computed(move || {
        tab.observe(|doc| {
            resource(doc.groups.get(group), index)
                .map_or(ResourceType::File, |item| item.resource_type)
        })
    });
    let atlas = computed(move || {
        tab.observe(|doc| resource(doc.groups.get(group), index).is_some_and(|item| item.atlas))
    });
    view()
        .gap(px(9.0))
        .min_w(px(0.0))
        .child(
            section(palette, nsh_core::t!("newton.resource"))
                .child(resource_type_field(palette, kind, state, tab, group, index))
                .child(numeric(
                    state,
                    tab,
                    palette,
                    NumberField::Resource(group, index, ResourceNumber::Slot),
                    "Slot",
                    "0",
                ))
                .child(text_field(
                    state,
                    palette,
                    "ID",
                    nsh_core::t!("common.resource-id"),
                    initial.id,
                    move |value| {
                        tab.change_resource(group, index, |item| item.id = value);
                    },
                ))
                .child(text_field(
                    state,
                    palette,
                    nsh_core::t!("common.path"),
                    nsh_core::t!("common.resource-path"),
                    initial.path,
                    move |value| {
                        tab.change_resource(group, index, |item| item.path = value);
                    },
                ))
                .child(text_field(
                    state,
                    palette,
                    nsh_core::t!("newton.atlas"),
                    nsh_core::t!("common.none"),
                    initial.parent.unwrap_or_default(),
                    move |value| {
                        tab.change_resource(group, index, |item| {
                            item.parent = model::nonempty(value)
                        });
                    },
                ))
                .child(atlas_switch(palette, state, atlas, move |next| {
                    tab.change_resource(group, index, |item| item.atlas = next);
                })),
        )
        .child(when(
            move || kind.get() == ResourceType::Image,
            move || geometry(state, tab, palette, group, index),
        ))
        .child(
            section(palette, nsh_core::t!("newton.actions")).child(delete(
                state,
                palette,
                nsh_core::t!("newton.delete-resource"),
                move || state.delete_record(tab, group, index),
            )),
        )
}

fn resource_type_field(
    palette: Palette,
    kind: Memo<ResourceType>,
    state: Workspace,
    tab: Tab,
    group: usize,
    index: usize,
) -> View {
    field(palette, nsh_core::t!("archive-type")).child(
        select_control(palette)
            .accessibility_label(nsh_core::t!("archive-type"))
            .items(
                model::resource_type_options()
                    .into_iter()
                    .map(|(value, title)| SelectItem::new(value, title))
                    .collect::<Vec<_>>(),
            )
            .value(move || SelectValue::from(model::resource_type_key(kind.get())))
            .disabled(move || state.io.busy.get())
            .trigger(select_trigger(palette, SelectAppearance::Form, move || {
                model::resource_type_label(kind.get()).into()
            }))
            .on_change(move |selected: &Option<SharedString>| {
                if !state.io.busy.get_untracked()
                    && let Some(value) = selected.as_deref().and_then(model::resource_type_from_key)
                {
                    tab.change_type(group, index, value);
                }
            }),
    )
}

fn geometry(state: Workspace, tab: Tab, palette: Palette, group: usize, index: usize) -> View {
    use ResourceNumber::*;
    section(palette, nsh_core::t!("newton.geometry")).children(
        [
            [(Width, "Width"), (Height, "Height")],
            [(X, "X"), (Y, "Y")],
            [(AtlasX, "Atlas X"), (AtlasY, "Atlas Y")],
            [(AtlasW, "Atlas W"), (AtlasH, "Atlas H")],
            [(Columns, "Columns"), (Rows, "Rows")],
        ]
        .map(|pair| {
            view()
                .flex_row()
                .gap(px(8.0))
                .children(pair.map(|(field, title)| {
                    numeric(
                        state,
                        tab,
                        palette,
                        NumberField::Resource(group, index, field),
                        title,
                        "—",
                    )
                    .flex_1()
                }))
        }),
    )
}

fn atlas_switch(
    palette: Palette,
    state: Workspace,
    atlas: Memo<bool>,
    change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    expressive::switch_row(
        palette,
        nsh_core::t!("newton.atlas-resource"),
        expressive::SwitchSize::Compact,
        move || atlas.get(),
    )
    .on_change(move |&checked: &bool| change(checked))
    .disabled(move || state.io.busy.get())
}

fn section(palette: Palette, title: impl Into<SharedString>) -> View {
    card(palette, 16.0)
        .test_id("newton-inspector-section")
        .bg(rgb(palette.tool_surface()))
        .p(px(11.0))
        .gap(px(8.0))
        .child(
            label(title, 14.0, 620, palette.ink)
                .line_height(px(19.0))
                .mb(px(1.0)),
        )
}

fn text_field(
    state: Workspace,
    palette: Palette,
    title: impl Into<SharedString>,
    placeholder: impl Into<String>,
    initial: String,
    changed: impl Fn(String) + 'static,
) -> View {
    let value = signal(initial);
    let title = title.into();
    field(palette, title.clone()).child(
        input_box(state, palette, title, placeholder, value).on_change(move |text: &str| {
            batch(|| {
                value.set(text.to_owned());
                changed(text.to_owned());
            });
        }),
    )
}

fn numeric(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    key: NumberField,
    title: impl Into<SharedString>,
    placeholder: impl Into<String>,
) -> View {
    let value = signal(tab.number_text(key));
    let invalid = move || tab.invalid.with(|fields| fields.contains_key(&key));
    let title = title.into();
    field(palette, title.clone())
        .child(
            input_box(state, palette, title, placeholder, value)
                .when(!key.signed(), |field| {
                    field.keyboard_type(KeyboardType::Number)
                })
                .accessibility_state(move || AccessibilityState {
                    invalid: invalid(),
                    ..Default::default()
                })
                .style_when(invalid, move |s| s.border_color(rgb(palette.error)))
                .on_change(move |text: &str| {
                    batch(|| {
                        value.set(text.to_owned());
                        tab.change_number(key, text);
                    })
                }),
        )
        .child(when(invalid, move || {
            label(
                if key.signed() {
                    nsh_core::t!("newton.integer")
                } else if key.required() {
                    nsh_core::t!("newton.unsigned")
                } else {
                    nsh_core::t!("newton.optional")
                },
                11.0,
                565,
                palette.error,
            )
        }))
}

fn field(palette: Palette, title: impl Into<SharedString>) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(5.0))
        .child(form::field_label(palette, title))
}

fn input_box(
    state: Workspace,
    palette: Palette,
    title: impl Into<SharedString>,
    placeholder: impl Into<String>,
    value: Signal<String>,
) -> Input {
    form::property_input(palette)
        .label(title.into())
        .test_id("newton-inspector-input")
        .placeholder(placeholder.into())
        .value(move || value.get())
        .disabled(move || state.io.busy.get())
        .w_full()
}

fn delete(
    state: Workspace,
    palette: Palette,
    title: impl Into<SharedString>,
    clicked: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), clicked)
        .test_id("newton-inspector-delete")
        .focusable(true)
        .h(px(40.0))
        .rounded(px(11.0))
        .border_1()
        .border_color(rgba(0))
        .bg(rgb(crate::ui::mix(
            palette.tool_surface(),
            palette.error,
            8,
        )))
        .hover(move |style| {
            style
                .border_color(rgb(palette.error).alpha(0.30))
                .bg(rgb(crate::ui::mix(
                    palette.tool_surface(),
                    palette.error,
                    14,
                )))
        })
        .disabled(move || state.io.busy.get())
        .child(icon(TRASH, palette.error, 17.0))
        .child(label(title, 13.0, 600, palette.error).line_height(px(15.0)))
}

fn validation(tab: Tab, palette: Palette) -> View {
    let report = tab.validation.get();
    let stale = tab.validation_stale.get();
    let invalid = tab.invalid.with(|fields| fields.len());
    let errors = report.errors().count();
    let warnings = report.warnings().count();
    let message = if invalid > 0 {
        nsh_core::t!("newton.invalid", invalid = invalid)
    } else if stale {
        nsh_core::t!("newton.changed")
    } else if errors + warnings == 0 {
        nsh_core::t!("newton.valid")
    } else {
        nsh_core::t!("newton.issues", errors = errors, warnings = warnings)
    };
    let dot = if invalid > 0 || errors > 0 {
        palette.error
    } else if stale || warnings > 0 {
        palette.warning
    } else {
        palette.accent
    };
    card(palette, 16.0)
        .test_id("newton-validation")
        .bg(rgb(palette.tool_surface()))
        .p(px(11.0))
        .gap(px(9.0))
        .child(
            view()
                .flex_row()
                .justify_between()
                .items_center()
                .gap(px(8.0))
                .child(
                    view()
                        .min_w(px(0.0))
                        .gap(px(9.0))
                        .child(
                            label(
                                nsh_core::t!("desk-validate"),
                                11.0,
                                650,
                                palette.accent_text,
                            )
                            .line_height(px(14.0))
                            .letter_spacing(px(0.96)),
                        )
                        .child(label(message, 11.0, 650, palette.ink).line_height(px(14.0))),
                )
                .child(
                    view()
                        .test_id("newton-validation-dot")
                        .size(px(8.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(rgb(dot)),
                ),
        )
        .child((!report.issues.is_empty()).then(|| {
            view()
                .gap(px(6.0))
                .children(report.issues.iter().take(8).map(|issue| {
                    let color = if issue.severity == ValidationSeverity::Error {
                        palette.error
                    } else {
                        palette.warning
                    };
                    view()
                        .test_id("newton-validation-issue")
                        .min_w(px(0.0))
                        .gap(px(2.0))
                        .px(px(8.0))
                        .py(px(7.0))
                        .rounded(px(8.0))
                        .border_l(px(2.0))
                        .border_color(rgb(color))
                        .bg(rgb(crate::ui::mix(palette.tool_surface(), color, 8)))
                        .child(
                            label(issue.path.clone(), 11.0, 650, palette.ink)
                                .line_height(px(14.0))
                                .selectable(true),
                        )
                        .child(
                            label(issue.message.clone(), 11.0, 400, palette.muted)
                                .line_height(px(14.0))
                                .selectable(true),
                        )
                }))
        }))
}

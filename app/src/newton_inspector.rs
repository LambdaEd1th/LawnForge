use newton_manifest::{ResourceGroup, ResourceType, ValidationSeverity};
use newton_tool::model::{self, ManifestSelection};
use nsh_base::{SelectItem, SelectValue, input, switch};
use nsh_core::prelude::*;

use crate::{
    newton_page::{TRASH, pane, pane_heading},
    newton_workspace::{NumberField, ResourceNumber, Tab, Workspace, resource, subgroup},
    ui::{
        Palette, button, card, icon, label,
        select::{SelectAppearance, select_control, select_trigger},
        studio,
    },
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
                section(palette, "清单")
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
                            format!("{groups} 个组 · {resources} 个资源 · {links} 个子组引用"),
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
                        "槽位总数",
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
                            if dirty { "已修改" } else { "已保存" },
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
    section(palette, "资源组")
        .child(
            view()
                .rounded(px(10.0))
                .px(px(9.0))
                .py(px(8.0))
                .bg(rgb(palette.accent_soft))
                .child(label(
                    if composite {
                        "复合资源组"
                    } else {
                        "简单资源组"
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
            "资源组 ID",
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
            "分辨率",
            "默认",
        ))
        .child(text_field(
            state,
            palette,
            "父组",
            "无",
            parent,
            move |value| {
                let value = model::nonempty(value);
                tab.change_group(index, |group| match group {
                    ResourceGroup::Composite(group) => group.parent = value,
                    ResourceGroup::Simple(group) => group.parent = value,
                });
            },
        ))
        .child(delete(state, palette, "删除资源组", move || {
            state.delete_group(tab, index)
        }))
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
    section(palette, "子组引用")
        .child(text_field(
            state,
            palette,
            "ID",
            "子组 ID",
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
            "分辨率",
            "默认",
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
                        crate::newton_page::advance(state, crate::ui::sections::Pane::Content);
                    },
                )
                .test_id("newton-linked-group")
            })
        }))
        .child(delete(state, palette, "删除子组引用", move || {
            state.delete_record(tab, group, index)
        }))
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
            section(palette, "资源")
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
                    "资源 ID",
                    initial.id,
                    move |value| {
                        tab.change_resource(group, index, |item| item.id = value);
                    },
                ))
                .child(text_field(
                    state,
                    palette,
                    "路径",
                    "资源路径",
                    initial.path,
                    move |value| {
                        tab.change_resource(group, index, |item| item.path = value);
                    },
                ))
                .child(text_field(
                    state,
                    palette,
                    "父图集",
                    "无",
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
        .child(section(palette, "记录操作").child(delete(
            state,
            palette,
            "删除资源",
            move || state.delete_record(tab, group, index),
        )))
}

fn resource_type_field(
    palette: Palette,
    kind: Memo<ResourceType>,
    state: Workspace,
    tab: Tab,
    group: usize,
    index: usize,
) -> View {
    field(palette, "类型").child(
        select_control(palette)
            .accessibility_label("类型")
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
    section(palette, "图像与图集几何").children(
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
    let track = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    switch()
        .accessibility_label("图集资源")
        .checked(move || atlas.get())
        .on_change(move |&checked: &bool| change(checked))
        .disabled(move || state.io.busy.get())
        .flex_row_reverse()
        .items_center()
        .cursor(Cursor::Pointer)
        .active(|style| style.opacity(0.75))
        .h(px(34.0))
        .gap(px(10.0))
        .justify_between()
        .track_class(format!(
            "bg-[#{track:06x}] checked:bg-[#{:06x}] border-[#{:06x}] checked:border-[#{:06x}73]",
            palette.accent, palette.border, palette.accent,
        ))
        .track_style(|style| style.w(px(34.0)).h(px(19.0)).rounded_full().border_1())
        .thumb_class(format!(
            "left-[3px] checked:left-[18px] bg-[#{:06x}] checked:bg-[#17181a]",
            palette.muted
        ))
        .thumb_style(|style| {
            style
                .absolute()
                .top(px(3.0))
                .w(px(11.0))
                .h(px(11.0))
                .rounded(px(6.0))
        })
        .child(label("图集资源", 11.0, 650, palette.muted))
}

fn section(palette: Palette, title: &'static str) -> View {
    card(palette, 16.0)
        .test_id("newton-inspector-section")
        .bg(rgb(palette.control))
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
    title: &'static str,
    placeholder: &'static str,
    initial: String,
    changed: impl Fn(String) + 'static,
) -> View {
    let value = signal(initial);
    field(palette, title).child(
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
    title: &'static str,
    placeholder: &'static str,
) -> View {
    let value = signal(tab.number_text(key));
    let invalid = move || tab.invalid.with(|fields| fields.contains_key(&key));
    field(palette, title)
        .child(
            input_box(state, palette, title, placeholder, value)
                .when(!key.signed(), |field| {
                    field.keyboard_type(KeyboardType::Number)
                })
                .border_color(move || {
                    rgb(if invalid() {
                        palette.error
                    } else {
                        palette.faint
                    })
                })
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
                    "请输入 32 位整数"
                } else if key.required() {
                    "请输入非负 32 位整数"
                } else {
                    "请输入非负 32 位整数，或留空"
                },
                9.0,
                565,
                palette.error,
            )
        }))
}

fn field(palette: Palette, title: &'static str) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(5.0))
        .child(label(title, 12.0, 560, palette.muted).line_height(px(16.0)))
}

fn input_box(
    state: Workspace,
    palette: Palette,
    title: &'static str,
    placeholder: &'static str,
    value: Signal<String>,
) -> Input {
    input()
        .label(title)
        .test_id("newton-inspector-input")
        .placeholder(placeholder)
        .value(move || value.get())
        .disabled(move || state.io.busy.get())
        .min_w(px(0.0))
        .w_full()
        .h(px(40.0))
        .px(px(9.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(rgb(palette.faint))
        .bg(rgb(palette.card))
        .text_color(rgb(palette.ink))
        .text_size(px(13.0))
        .font_weight(FontWeight(510))
        .focus_visible(move |style| {
            let ink = if palette.dark {
                palette.accent
            } else {
                palette.accent_text
            };
            style
                .outline(px(2.0))
                .outline_offset(px(1.0))
                .outline_color(rgb(ink))
        })
}

fn delete(
    state: Workspace,
    palette: Palette,
    title: &'static str,
    clicked: impl Fn() + 'static,
) -> View {
    button(title, clicked)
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
        format!("{invalid} 个数值字段需要修正")
    } else if stale {
        "内容已变化，需要重新校验".into()
    } else if errors + warnings == 0 {
        "清单符合规范".into()
    } else {
        format!("{errors} 个错误 · {warnings} 个警告")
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
        .bg(rgb(palette.control))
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
                            label("校验", 11.0, 650, palette.accent_text)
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

use newton_manifest::{ResourceGroup, ResourceType, ValidationSeverity};
use newton_tool::model::{self, ManifestSelection};
use nsh_base::{SelectItem, input};
use nsh_core::{Checked, prelude::*};

use crate::{
    archive_forms, converter as ui,
    newton_page::{TRASH, WARNING, chip, pane, pane_heading},
    newton_workspace::{NumberField, ResourceNumber, Tab, Workspace, resource, subgroup},
    ui::{Palette, button, card, icon, label},
};

pub(super) fn panel(state: Workspace, tab: Tab, palette: Palette, outer_scroll: bool) -> View {
    let fields = view()
        .gap(px(8.0))
        .p(px(9.0))
        .min_w(px(0.0))
        .child(dynamic(move || {
            tab.structure.get();
            section(palette, "清单").child(numeric(
                state,
                tab,
                palette,
                NumberField::Slots,
                "槽位总数",
                "0",
            ))
        }))
        .child(dynamic(move || {
            // The form's lifetime follows selection/structure, not the document's
            // live revision. Updating a name or path must not remount the input.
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
        .child(dynamic(move || validation(tab, palette)));
    pane(palette)
        .test_id("newton-inspector")
        .child(pane_heading(
            palette,
            "INSPECTOR",
            "属性",
            dynamic(move || {
                let dirty = tab.modified();
                chip(palette, if dirty { "已修改" } else { "已保存" }, dirty)
                    .test_id("newton-dirty")
            }),
        ))
        .child(if outer_scroll {
            fields.into_element()
        } else {
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .child(fields)
                .into_element()
        })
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
        .child(chip(
            palette,
            if composite {
                "复合资源组"
            } else {
                "简单资源组"
            },
            true,
        ))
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
    let types = model::resource_type_options()
        .into_iter()
        .map(|(value, title)| SelectItem::new(value, title))
        .collect();
    view()
        .gap(px(8.0))
        .min_w(px(0.0))
        .child(
            section(palette, "资源")
                .child(archive_forms::field(
                    palette,
                    "类型",
                    move || model::resource_type_key(kind.get()).into(),
                    types,
                    move |key| {
                        if !state.io.busy.get_untracked()
                            && let Some(value) = model::resource_type_from_key(&key)
                        {
                            tab.change_type(group, index, value);
                        }
                    },
                ))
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
                .child(atlas_switch(palette, state, atlas, move || {
                    let next = !atlas.get_untracked();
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
                .gap(px(7.0))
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
    toggle: impl Fn() + 'static,
) -> View {
    button("图集资源", toggle)
        .focusable(true)
        .role(AccessibilityRole::Switch)
        .disabled(move || state.io.busy.get())
        .h(px(34.0))
        .justify_between()
        .accessibility_state(move || AccessibilityState {
            checked: Some(if atlas.get() {
                Checked::True
            } else {
                Checked::False
            }),
            ..Default::default()
        })
        .child(label("图集资源", 11.0, 630, palette.muted))
        .child(
            view()
                .w(px(35.0))
                .h(px(20.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(move || {
                    rgb(if atlas.get() {
                        palette.accent
                    } else {
                        palette.control_hover
                    })
                })
                .child(
                    view()
                        .absolute()
                        .top(px(3.0))
                        .w(px(12.0))
                        .h(px(12.0))
                        .rounded(px(6.0))
                        .left(move || px(if atlas.get() { 18.0 } else { 3.0 }))
                        .bg(move || rgb(if atlas.get() { 0x07342f } else { palette.faint })),
                ),
        )
}

fn section(palette: Palette, title: &'static str) -> View {
    card(palette, 12.0)
        .min_w(px(0.0))
        .p(px(9.0))
        .gap(px(7.0))
        .child(ui::kicker(palette, title))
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
                        palette.border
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
        .gap(px(4.0))
        .child(label(title, 10.0, 630, palette.muted))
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
        .placeholder(placeholder)
        .value(move || value.get())
        .disabled(move || state.io.busy.get())
        .min_w(px(0.0))
        .w_full()
        .h(px(34.0))
        .px(px(8.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.surface))
        .text_color(rgb(palette.ink))
        .text_size(px(11.0))
}

fn delete(
    state: Workspace,
    palette: Palette,
    title: &'static str,
    clicked: impl Fn() + 'static,
) -> View {
    button(title, clicked)
        .focusable(true)
        .h(px(33.0))
        .rounded(px(9.0))
        .border_1()
        .border_color(rgba((palette.error << 8) | 0x5a))
        .bg(rgba((palette.error << 8) | 0x15))
        .hover(|style| style.opacity(0.84))
        .disabled(move || state.io.busy.get())
        .child(icon(TRASH, palette.error, 13.0))
        .child(label(title, 11.0, 620, palette.error))
}

fn validation(tab: Tab, palette: Palette) -> View {
    let report = tab.validation.get();
    let stale = tab.validation_stale.get();
    let invalid = tab.invalid.with(|fields| fields.len());
    let errors = report.errors().count();
    let warnings = report.warnings().count();
    let (message, tone) = if invalid > 0 {
        (format!("{invalid} 个数值字段需要修正"), palette.error)
    } else if stale {
        ("内容已变化，需要重新校验".into(), palette.warning)
    } else if errors + warnings == 0 {
        ("清单符合规范".into(), palette.accent_text)
    } else {
        (
            format!("{errors} 个错误 · {warnings} 个警告"),
            if errors > 0 {
                palette.error
            } else {
                palette.warning
            },
        )
    };
    section(palette, "校验")
        .test_id("newton-validation")
        .child(label(message, 11.0, 665, tone))
        .children(report.issues.iter().take(8).map(|issue| {
            let color = if issue.severity == ValidationSeverity::Error {
                palette.error
            } else {
                palette.warning
            };
            view()
                .flex_row()
                .gap(px(6.0))
                .p(px(6.0))
                .rounded(px(8.0))
                .bg(rgb(palette.surface))
                .child(icon(WARNING, color, 12.0).flex_shrink_0())
                .child(
                    view()
                        .min_w(px(0.0))
                        .flex_1()
                        .gap(px(3.0))
                        .child(label(issue.path.clone(), 10.0, 640, color))
                        .child(label(issue.message.clone(), 10.0, 530, palette.muted)),
                )
        }))
}

//! Edit the selected live instance at the current frame, not its whole lifetime.
use crate::i18n::I18n;
use nsh_base::{SelectItem, collapsible};
use nsh_core::prelude::*;
use pam_editor_core::{
    AddsInfo, FrameInfo, LayerSnapshot, MovesInfo, PamInfo, RemovesInfo, SpriteInfo, SpriteKey,
};
use pam_tool::model::active_sprite_mut;

use super::super::controls::{SelectKind, pam_select};
use super::{
    Palette, PamWorkspace, Property, button, command_style::hit_target, field_label,
    inspector_action, label, properties_section, property_field, property_input,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resource {
    Image(usize),
    Sprite(usize),
}

impl Resource {
    fn key(self) -> SharedString {
        match self {
            Self::Image(index) => format!("image:{index}").into(),
            Self::Sprite(index) => format!("sprite:{index}").into(),
        }
    }

    fn parse(key: &str) -> Option<Self> {
        let (kind, index) = key.split_once(':')?;
        let index = index.parse().ok()?;
        match kind {
            "image" => Some(Self::Image(index)),
            "sprite" => Some(Self::Sprite(index)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct InstanceAddress {
    tab: u64,
    sprite: SpriteKey,
    frame: usize,
    index: i32,
}

#[derive(Clone, Debug, PartialEq)]
struct SelectedInstance {
    address: InstanceAddress,
    layer: LayerSnapshot,
}

pub(super) fn section(
    state: PamWorkspace,
    palette: Palette,
    locale: I18n,
    inset: Memo<f32>,
) -> impl IntoElement {
    let layer_index = signal(None::<i32>);
    let layers = computed(move || {
        let Some(tab) = state.active.get() else {
            return Vec::new();
        };
        let frame = tab.frame.get();
        tab.model.with(|model| {
            model
                .document
                .compiled
                .timeline(model.active_sprite)
                .and_then(|frames| frames.get(frame))
                .cloned()
                .unwrap_or_default()
        })
    });
    let selected = computed(move || {
        let tab = state.active.get()?;
        let wanted = layer_index.get();
        let layer = layers.with(|layers| {
            layers
                .iter()
                .find(|layer| Some(layer.index) == wanted)
                .or_else(|| layers.first())
                .cloned()
        })?;
        Some(SelectedInstance {
            address: InstanceAddress {
                tab: tab.id,
                sprite: tab.model.with(|model| model.active_sprite),
                frame: tab.frame.get(),
                index: layer.index,
            },
            layer,
        })
    });
    let layer_items = computed(move || {
        let Some(tab) = state.active.get() else {
            return Vec::new();
        };
        tab.model.with(|model| {
            let pam = &model.document.pam;
            layers.with(|layers| {
                layers
                    .iter()
                    .map(|layer| {
                        let name = layer_name(pam, layer);
                        SelectItem::new(
                            layer.index.to_string(),
                            format!("#{} · {name}", layer.index),
                        )
                    })
                    .collect()
            })
        })
    });
    let layer_value = computed(move || {
        selected.with(|instance| {
            instance
                .as_ref()
                .map(|instance| SharedString::from(instance.address.index.to_string()))
        })
    });
    let title = locale.pam("instances");
    properties_section(
        palette,
        inset,
        locale.pam("instance_settings"),
        view()
            .child(field_label(palette, title.clone()).mb(px(5.0)))
            .child(pam_select(
                palette,
                title,
                SelectKind::Instance,
                layer_items,
                layer_value,
                move || layer_items.with(Vec::is_empty),
                move |key| layer_index.set(key.parse().ok()),
            ))
            .child(addition(state, palette, locale))
            .child(when(
                move || selected.with(Option::is_some),
                move || edits(state, palette, locale, selected),
            )),
    )
}

fn image_name(name: &str) -> &str {
    name.split_once('|').map_or(name, |(name, _)| name)
}

fn layer_name(pam: &PamInfo, layer: &LayerSnapshot) -> String {
    let name = if layer.is_sprite {
        pam.sprite
            .get(layer.resource)
            .and_then(|sprite| sprite.name.as_deref())
    } else {
        pam.image
            .get(layer.resource)
            .map(|image| image_name(&image.name))
    };
    name.map_or_else(|| layer.resource.to_string(), str::to_owned)
}

fn addition(state: PamWorkspace, palette: Palette, locale: I18n) -> impl IntoElement {
    let open = signal(false);
    let resource = signal(None::<SharedString>);
    let resources = computed(move || {
        let Some(tab) = state.active.get() else {
            return Vec::new();
        };
        let frame = tab.frame.get();
        tab.model.with(|model| {
            if model
                .active_sprite_info()
                .and_then(|sprite| sprite.frame.get(frame))
                .is_none()
            {
                return Vec::new();
            }
            let pam = &model.document.pam;
            pam.image
                .iter()
                .enumerate()
                .map(|(index, image)| {
                    SelectItem::new(
                        Resource::Image(index).key(),
                        image_name(&image.name).to_owned(),
                    )
                })
                .chain(
                    pam.sprite
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| model.active_sprite != SpriteKey::Sprite(*index))
                        .map(|(index, sprite)| {
                            SelectItem::new(
                                Resource::Sprite(index).key(),
                                format!(
                                    "Sprite #{index}: {}",
                                    sprite.name.as_deref().unwrap_or("")
                                ),
                            )
                        }),
                )
                .collect()
        })
    });
    let choice = computed(move || {
        let selected = resource.get();
        resources.with(|options| {
            options
                .iter()
                .find(|option| Some(&option.value) == selected.as_ref())
                .or_else(|| options.first())
                .map(|item| item.value.clone())
        })
    });
    let add = locale.pam("add_instance");
    let resource_name = locale.pam("resources");
    collapsible()
        .open(open)
        .mt(px(10.0))
        .child(
            button(add.clone(), move || open.update(|open| *open = !*open))
                .test_id("pam-instance-add-disclosure")
                .accessibility_state(move || AccessibilityState {
                    expanded: Some(open.get()),
                    ..Default::default()
                })
                .focusable(true)
                .h(px(34.0))
                .rounded_full()
                .px(px(11.0))
                .bg(rgb(palette.control))
                .justify_start()
                .gap(px(5.0))
                .child(
                    crate::ui::icon(crate::ui::icons::CHEVRON, palette.accent_text, 15.0)
                        .accessibility_elements_hidden(true)
                        .rotate(move || deg(if open.get() { 90.0 } else { 0.0 })),
                )
                .child(label(add.clone(), 12.0, 560, palette.accent_text).line_height(px(16.0))),
        )
        .content(
            view()
                .pt(px(10.0))
                .child(field_label(palette, resource_name.clone()).mb(px(5.0)))
                .child(pam_select(
                    palette,
                    resource_name,
                    SelectKind::Resource,
                    resources,
                    choice,
                    move || state.busy.get() || resources.with(Vec::is_empty),
                    move |key| resource.set(Some(SharedString::from(key.to_owned()))),
                ))
                .child(
                    hit_target(
                        inspector_action(palette, add, move || {
                            let Some(resource) =
                                choice.with(|key| key.as_deref().and_then(Resource::parse))
                            else {
                                return;
                            };
                            state.edit_pam(move |pam, sprite, frame| {
                                append_instance(pam, sprite, frame, resource);
                            });
                        })
                        .test_id("pam-add-instance")
                        .disabled(move || state.busy.get() || choice.with(Option::is_none))
                        .flex_1(),
                    )
                    .mt(px(10.0)),
                ),
        )
}

#[derive(Clone, Copy)]
enum Component {
    Matrix(usize),
    Color(usize),
}

impl Component {
    fn value(self, layer: &LayerSnapshot) -> f64 {
        match self {
            Self::Matrix(index) => layer.transform[index] as f64,
            Self::Color(index) => layer_color(layer)[index],
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Matrix(index) => [
                "pam-instance-transform-a",
                "pam-instance-transform-b",
                "pam-instance-transform-c",
                "pam-instance-transform-d",
                "pam-instance-transform-x",
                "pam-instance-transform-y",
            ][index],
            Self::Color(index) => [
                "pam-instance-red",
                "pam-instance-green",
                "pam-instance-blue",
                "pam-instance-alpha",
            ][index],
        }
    }

    fn accepts(self, value: f64) -> bool {
        value.is_finite() && (!matches!(self, Self::Color(_)) || (0.0..=1.0).contains(&value))
    }
}

fn edits(
    state: PamWorkspace,
    palette: Palette,
    locale: I18n,
    selected: Memo<Option<SelectedInstance>>,
) -> View {
    let field = |name, component| instance_field(state, palette, selected, name, component);
    let remove = locale.pam("remove_instance");
    view()
        .child(subheading(palette, locale.pam("transform")))
        .child(
            view().flex_row().gap(px(10.0)).mb(px(10.0)).children(
                ["A", "B", "C"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| field(name, Component::Matrix(i))),
            ),
        )
        .child(
            view().flex_row().gap(px(10.0)).children(
                ["D", "X", "Y"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| field(name, Component::Matrix(i + 3))),
            ),
        )
        .child(subheading(palette, locale.pam("color_multiplier")))
        .child(
            view().flex_row().gap(px(10.0)).children(
                ["R", "G", "B", "Alpha"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| field(name, Component::Color(i))),
            ),
        )
        .child(
            button(remove.clone(), move || {
                if let Some(selected) = selected.get_untracked() {
                    state.edit_pam(move |pam, key, frame| {
                        if frame == selected.address.frame
                            && key == selected.address.sprite
                            && let Some(sprite) = active_sprite_mut(pam, key)
                        {
                            remove_instance(sprite, frame, selected.address.index);
                        }
                    });
                }
            })
            .test_id("pam-remove-instance")
            .group_named("pam-remove-instance")
            .disabled(move || state.busy.get())
            .self_start()
            .mt(px(10.0))
            .mb(px(1.0))
            .h(px(34.0))
            .rounded_full()
            .px(px(11.0))
            .bg(rgb(palette.control))
            .justify_start()
            .active(|s| s.opacity(1.0))
            .child(
                label(remove, 12.0, 580, palette.error)
                    .line_height(px(16.0))
                    .group_hover_named("pam-remove-instance", |s| s.underline()),
            ),
        )
}

fn subheading(palette: Palette, text: String) -> View {
    view()
        .pt(px(15.0))
        .pb(px(9.0))
        .child(label(text, 12.0, 570, palette.muted).line_height(px(16.0)))
}

fn instance_field(
    state: PamWorkspace,
    palette: Palette,
    selected: Memo<Option<SelectedInstance>>,
    name: &'static str,
    component: Component,
) -> View {
    let focused = stored(None::<InstanceAddress>);
    property_field(
        palette,
        name,
        property_input(
            state,
            move || {
                selected.with(|item| {
                    item.as_ref().map(|item| Property::Instance {
                        frame: item.address.frame,
                        index: item.address.index,
                        component: component.id(),
                    })
                })
            },
            palette,
            name,
            move || {
                selected.with(|value| {
                    value.as_ref().map_or_else(String::new, |selected| {
                        field_number(component.value(&selected.layer))
                    })
                })
            },
            move |text| {
                let Ok(value) = text.parse::<f64>() else {
                    return;
                };
                if !component.accepts(value) {
                    return;
                }
                let Some(selected) = selected.get_untracked() else {
                    return;
                };
                if focused.get() != Some(selected.address)
                    || component.value(&selected.layer) == value
                {
                    return;
                }
                state.edit_pam(move |pam, key, frame| {
                    if frame == selected.address.frame
                        && key == selected.address.sprite
                        && let Some(frame) = active_sprite_mut(pam, key)
                            .and_then(|sprite| sprite.frame.get_mut(frame))
                    {
                        set_component(frame, &selected.layer, component, value);
                    }
                });
            },
        )
        .test_id(component.id())
        .w_full()
        .on_focus(move || {
            state.stop();
            focused.replace(
                selected.with_untracked(|value| value.as_ref().map(|selected| selected.address)),
            );
        })
        .disabled(move || state.busy.get()),
    )
}

fn field_number(value: f64) -> String {
    if value == 0.0 {
        "0".into()
    } else if value.abs() < 0.0001 || value.abs() >= 1_000_000.0 {
        format!("{value:.4e}")
    } else {
        format!("{value:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .into()
    }
}

fn append_instance(pam: &mut PamInfo, key: SpriteKey, frame_index: usize, resource: Resource) {
    let (is_sprite, index) = match resource {
        Resource::Image(index) if index < pam.image.len() => (false, index),
        Resource::Sprite(index) if index < pam.sprite.len() && key != SpriteKey::Sprite(index) => {
            (true, index)
        }
        _ => return,
    };
    let (Ok(resource), Some(sprite)) = (u32::try_from(index), active_sprite_mut(pam, key)) else {
        return;
    };
    let Some(index) = sprite
        .frame
        .iter()
        .flat_map(|frame| &frame.append)
        .map(|append| append.index)
        .max()
        .unwrap_or(-1)
        .checked_add(1)
    else {
        return;
    };
    if let Some(frame) = sprite.frame.get_mut(frame_index) {
        frame.append.push(AddsInfo {
            index,
            resource,
            sprite: is_sprite,
            additive: false,
            name: None,
            preload_frame: 0,
            time_scale: 1.0,
        });
    }
}

fn remove_instance(sprite: &mut SpriteInfo, frame_index: usize, index: i32) {
    for (offset, frame) in sprite.frame.iter_mut().skip(frame_index).enumerate() {
        // The same slot can be reused by an independent instance later.
        if offset > 0 && frame.append.iter().any(|append| append.index == index) {
            break;
        }
        frame.change.retain(|change| change.index != index);
        if offset == 0 {
            frame.append.retain(|append| append.index != index);
            if !frame.remove.iter().any(|remove| remove.index == index) {
                frame.remove.push(RemovesInfo { index });
            }
        }
    }
}

fn layer_color(layer: &LayerSnapshot) -> [f64; 4] {
    [layer.color.r, layer.color.g, layer.color.b, layer.color.a].map(f64::from)
}

fn instance_keyframe<'a>(frame: &'a mut FrameInfo, layer: &LayerSnapshot) -> &'a mut MovesInfo {
    let index = frame
        .change
        .iter()
        .rposition(|change| change.index == layer.index)
        .unwrap_or_else(|| {
            frame.change.push(MovesInfo {
                index: layer.index,
                transform: layer.transform.map(f64::from).to_vec(),
                color: None,
                source_rectangle: None,
                sprite_frame_number: None,
            });
            frame.change.len() - 1
        });
    &mut frame.change[index]
}

fn set_component(frame: &mut FrameInfo, layer: &LayerSnapshot, component: Component, value: f64) {
    let change = instance_keyframe(frame, layer);
    match component {
        Component::Matrix(index) => {
            if change.transform.len() != 6 {
                change.transform = pam_editor_core::transform_to_matrix(&change.transform)
                    .unwrap_or(layer.transform)
                    .map(f64::from)
                    .to_vec();
            }
            change.transform[index] = value;
        }
        Component::Color(index) => {
            change.color.get_or_insert_with(|| layer_color(layer))[index] = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use pam_editor_core::{Color, Rectangle};

    use super::*;

    fn layer() -> LayerSnapshot {
        LayerSnapshot {
            index: 7,
            resource: 0,
            is_sprite: false,
            additive: false,
            first_frame: 0,
            time_scale: 1.0,
            preload_frame: 0,
            transform: [1.0, 0.0, 0.0, 1.0, 25.0, -10.0],
            color: Color::WHITE,
            source_rectangle: None,
        }
    }

    #[test]
    fn compact_numbers_do_not_hide_nonzero_components() {
        assert_eq!(field_number(390.0), "390");
        assert_eq!(field_number(0.6509804129600525), "0.651");
        assert_eq!(field_number(-0.0), "0");
        assert_eq!(field_number(0.000001), "1.0000e-6");
    }

    #[test]
    fn held_layer_edit_inherits_transform_and_only_adds_one_change() {
        let mut frame = FrameInfo::default();
        let layer = layer();
        set_component(&mut frame, &layer, Component::Color(3), 0.5);
        set_component(&mut frame, &layer, Component::Matrix(4), 40.0);
        assert_eq!(frame.change.len(), 1);
        assert_eq!(
            frame.change[0].transform,
            vec![1.0, 0.0, 0.0, 1.0, 40.0, -10.0]
        );
        assert_eq!(frame.change[0].color.unwrap(), [1.0, 1.0, 1.0, 0.5]);
    }

    #[test]
    fn existing_change_keeps_unrelated_precision_crop_and_sprite_frame() {
        let crop = Rectangle {
            position: [2.0, 3.0],
            size: [10.0, 20.0],
        };
        let x = 1.000001;
        let mut frame = FrameInfo {
            change: vec![MovesInfo {
                index: 7,
                transform: vec![x, 0.0, 0.0, 1.0, 25.0, -10.0],
                color: None,
                source_rectangle: Some(crop),
                sprite_frame_number: Some(4),
            }],
            ..Default::default()
        };
        set_component(&mut frame, &layer(), Component::Matrix(4), 30.0);
        set_component(&mut frame, &layer(), Component::Color(2), 0.25);
        assert_eq!(frame.change[0].source_rectangle, Some(crop));
        assert_eq!(frame.change[0].sprite_frame_number, Some(4));
        assert_eq!(
            frame.change[0].transform,
            vec![x, 0.0, 0.0, 1.0, 30.0, -10.0]
        );
    }

    #[test]
    fn remove_stops_before_reused_slot_and_keeps_other_layer_edits() {
        let mut holder = FrameInfo::default();
        instance_keyframe(&mut holder, &layer());
        let mut other = holder.change[0].clone();
        other.index = 9;
        holder.change.push(other.clone());
        let mut replacement = holder.clone();
        replacement.append.push(AddsInfo {
            index: 7,
            resource: 1,
            sprite: false,
            additive: false,
            name: None,
            preload_frame: 0,
            time_scale: 1.0,
        });
        let mut sprite = SpriteInfo {
            frame: vec![
                holder.clone(),
                holder.clone(),
                holder.clone(),
                replacement.clone(),
            ],
            ..Default::default()
        };
        remove_instance(&mut sprite, 1, 7);
        assert_eq!(sprite.frame[0], holder);
        assert_eq!(sprite.frame[1].remove, vec![RemovesInfo { index: 7 }]);
        assert_eq!(sprite.frame[1].change, vec![other.clone()]);
        assert_eq!(sprite.frame[2].change, vec![other]);
        assert_eq!(sprite.frame[3], replacement);
    }
}

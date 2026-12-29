use crate::i18n::I18n;
use nsh_base::collapsible;
use nsh_core::prelude::*;

use crate::ui::{Palette, button, form::field_label, icon, label, studio};

use super::super::workspace::{Property, PropertyGroup as Group};
use super::{PLUS, PamTab, PamWorkspace, X, command_style, controls::property_input};

mod frame_source;
mod instance;
mod sprite;

pub(super) fn panel(
    state: PamWorkspace,
    palette: Palette,
    locale: I18n,
    overlay: bool,
    roomy: Memo<bool>,
) -> View {
    let inset = computed(move || if roomy.get() { 14.0 } else { 12.0 });
    let field = move |title: String, index: usize| {
        property_field(
            palette,
            title.clone(),
            property_input(
                state,
                move || Some(Property::Size(index)),
                palette,
                title,
                move || {
                    state.active.get().map_or_else(String::new, |tab| {
                        tab.model
                            .with(|tab| tab.document.pam.size[index])
                            .to_string()
                    })
                },
                move |value| {
                    if let Ok(value) = value.parse::<f64>()
                        && value > 0.0
                    {
                        state.edit_pam(move |pam, _, _| pam.size[index] = value);
                    }
                },
            )
            .w_full(),
        )
    };
    let document = properties_section(
        palette,
        inset,
        locale.pam("document_settings"),
        view()
            .flex_row()
            .gap(px(10.0))
            .child(field(locale.t("common.width"), 0))
            .child(field(locale.t("common.height"), 1))
            .child(property_field(
                palette,
                "FPS",
                property_input(
                    state,
                    || Some(Property::Fps),
                    palette,
                    "FPS",
                    move || {
                        state.active.get().map_or_else(String::new, |tab| {
                            tab.model
                                .with(|tab| tab.document.pam.frame_rate.to_string())
                        })
                    },
                    move |value| {
                        if let Ok(value) = value.parse::<f64>()
                            && (1.0..=255.0).contains(&value)
                        {
                            state.edit_pam(move |pam, _, _| pam.frame_rate = value.round() as i32);
                        }
                    },
                )
                .w_full()
                .test_id("pam-document-fps"),
            )),
    );
    let frame_target = move || {
        state.active.get_untracked().map(|tab| {
            (
                tab.id,
                tab.model.with_untracked(|tab| tab.active_sprite),
                tab.frame.get_untracked(),
            )
        })
    };
    let editing_frame = stored(None);
    let frame = computed(move || {
        state.active.get().and_then(|tab| {
            let frame = tab.frame.get();
            tab.model.with(|tab| {
                let data = tab.active_sprite_info()?.frame.get(frame)?;
                Some((frame, data.label.clone().unwrap_or_default(), data.stop))
            })
        })
    });
    let stop = move || frame.with(|frame| frame.as_ref().is_some_and(|value| value.2));
    let frame_section = properties_section_with_heading(
        palette,
        inset,
        locale.pam("frame_settings"),
        dynamic(move || {
            frame.with(|frame| {
                frame.as_ref().map(|(index, _, _)| {
                    badge(palette, (index + 1).to_string()).test_id("pam-properties-frame-number")
                })
            })
        }),
        view()
            .gap(px(10.0))
            .child(property_field(
                palette,
                locale.pam("label"),
                property_input(
                    state,
                    move || Some(Property::Label(state.active.get()?.frame.get())),
                    palette,
                    locale.pam("label"),
                    move || {
                        frame.with(|frame| {
                            frame
                                .as_ref()
                                .map_or_else(String::new, |value| value.1.clone())
                        })
                    },
                    move |name| {
                        if frame_target().is_some()
                            && editing_frame.with(|target| *target) == frame_target()
                        {
                            state.edit_pam(|pam, key, index| {
                                if let Some(frame) = pam_tool::model::active_sprite_mut(pam, key)
                                    .and_then(|sprite| sprite.frame.get_mut(index))
                                {
                                    frame.label = (!name.is_empty()).then(|| name.to_owned());
                                }
                            });
                        }
                    },
                )
                .placeholder(locale.pam("no_label"))
                .on_focus(move || {
                    state.stop();
                    editing_frame.replace(frame_target());
                })
                .test_id("pam-frame-label"),
            ))
            .child(
                crate::ui::expressive::check_row(palette, locale.pam("stop_frame"), stop)
                    .test_id("pam-frame-stop")
                    .on_change(move |&stopped: &bool| {
                        state.edit_pam(move |pam, key, index| {
                            if let Some(frame) = pam_tool::model::active_sprite_mut(pam, key)
                                .and_then(|sprite| sprite.frame.get_mut(index))
                            {
                                frame.stop = stopped;
                            }
                        });
                    }),
            ),
    );
    let group = move || {
        state
            .active
            .get()
            .map_or(Group::All, |tab| tab.property_group.get())
    };
    let content = element_ref();
    let filters = studio::rail(palette)
        .mx(move || px(inset.get()))
        .mb(px(8.0))
        .children(
            [
                (
                    Group::All,
                    nsh_core::t!("studio-pam-all").to_string(),
                    "pam-fields-all",
                ),
                (
                    Group::Instance,
                    locale.pam("instance_settings"),
                    "pam-fields-instance",
                ),
                (
                    Group::Frame,
                    locale.pam("frame_settings"),
                    "pam-fields-frame",
                ),
            ]
            .map(|(section, caption, id)| {
                studio::segment(
                    palette,
                    caption.clone(),
                    move || group() == section,
                    move || {
                        if let Some(tab) = state.active.get_untracked() {
                            tab.property_group.set(section);
                        }
                        content.scroll_to_offset(px(0.0), false);
                    },
                )
                .test_id(id)
                .label(format!("{} · {caption}", locale.pam("properties")))
                .flex_1()
                .px(px(4.0))
            }),
        );
    studio::surface(palette)
        .test_id("pam-properties-panel")
        .role(AccessibilityRole::Region)
        .label(locale.pam("properties"))
        .min_h(px(0.0))
        .overflow_hidden()
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .h(px(52.0))
                .px(px(14.0))
                .gap(px(8.0))
                .child(
                    studio::heading(palette, super::EDITOR_PROPERTIES, locale.pam("properties"))
                        .flex_1(),
                )
                .child(dynamic(move || {
                    state.active.get().map(|tab| {
                        let version = tab.model.with(|tab| tab.document.pam.version);
                        badge(palette, format!("PAM v{version}"))
                    })
                }))
                .child(overlay.then(|| {
                    command_style::hit_target(
                        command_style::surface(
                            button(locale.t("studio-close"), move || {
                                state.properties.set(false)
                            }),
                            palette,
                            false,
                        )
                        .test_id("pam-close-properties")
                        .size(px(36.0))
                        .rounded(px(14.0))
                        .child(command_style::glyph(X, palette, false, 16.0)),
                    )
                })),
        )
        .child(filters)
        .child(
            scroll()
                .test_id("pam-properties-scroll")
                .element_ref(&content)
                .flex_1()
                .min_h(px(0.0))
                // Keep the fields mounted. Switching to the current frame
                // must not discard a draft in the advanced editor.
                .child(
                    view()
                        .flex_shrink_0()
                        .style_when(move || group() != Group::All, |s| s.hidden())
                        .child(document)
                        .child(sprite::section(state, palette, locale, inset)),
                )
                .child(
                    view()
                        .flex_shrink_0()
                        .style_when(move || group() == Group::Frame, |s| s.hidden())
                        .child(instance::section(state, palette, locale, inset)),
                )
                .child(
                    view()
                        .flex_shrink_0()
                        .style_when(move || group() == Group::Instance, |s| s.hidden())
                        .child(frame_section)
                        .child(frame_source::section(state, palette, locale, inset)),
                ),
        )
}

fn badge(palette: Palette, value: String) -> View {
    studio::badge(palette, value)
}

fn inspector_action(palette: Palette, name: String, action: impl Fn() + 'static) -> View {
    command_style::surface(button(name.clone(), action), palette, false)
        .h(px(36.0))
        .px(px(10.0))
        .rounded(px(14.0))
        .child(
            label(name, 12.0, 630, palette.ink)
                .line_height(px(16.0))
                .group_hover_named(command_style::POINTER_GROUP, move |s| {
                    s.text_color(rgb(palette.accent_text))
                }),
        )
}

fn property_field(palette: Palette, name: impl Into<SharedString>, field: Input) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(5.0))
        .child(field_label(palette, name))
        .child(field)
}

fn properties_section(
    palette: Palette,
    inset: Memo<f32>,
    name: String,
    content: View,
) -> impl IntoElement {
    properties_section_with_heading(palette, inset, name, None::<View>, content)
}

fn properties_section_with_heading<M>(
    palette: Palette,
    inset: Memo<f32>,
    name: String,
    heading_suffix: impl nsh_core::element::IntoChild<M>,
    content: View,
) -> impl IntoElement {
    let open = signal(true);
    collapsible()
        .open(open)
        .px(move || px(inset.get()))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(section_heading(palette, name, open).child(heading_suffix))
        .content(content.pb(px(12.0)))
}

fn section_heading(palette: Palette, name: String, open: Signal<bool>) -> View {
    button(name.clone(), move || open.update(|open| *open = !*open))
        .group_named("pam-section")
        .focusable(true)
        .justify_start()
        .active(|s| s.opacity(1.0))
        .gap(px(7.0))
        .h(px(44.0))
        .accessibility_state(move || AccessibilityState {
            expanded: Some(open.get()),
            ..Default::default()
        })
        .child(
            view()
                .size(px(6.0))
                .flex_shrink_0()
                .border_r_1()
                .border_b_1()
                .border_color(rgb(palette.faint))
                .rotate(move || deg(if open.get() { 45.0 } else { -45.0 }))
                .translate_y(move || px(if open.get() { -1.0 } else { 0.0 }))
                .transition()
                .duration(120.0)
                .ease_bezier(0.25, 0.1, 0.25, 1.0)
                .style_when(reduce_motion, |s| s.transition_none()),
        )
        .child(
            label(name, 14.0, 650, palette.ink).group_hover_named("pam-section", move |s| {
                s.text_color(rgb(palette.accent_text))
            }),
        )
}

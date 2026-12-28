use nsh_base::{checkbox, collapsible};
use nsh_core::prelude::*;
use pam_tool::model::Locale;

use crate::{
    i18n::pam as tr,
    ui::{Palette, button, icon, label, studio},
};

use super::super::workspace::PropertyGroup as Group;
use super::{
    PLUS, PamTab, PamWorkspace, X, command_style,
    controls::{inspector_input, number_field},
};

mod frame_source;
mod instance;
mod sprite;

const CHECK: &str = "m5 12 4 4L19 6";
pub(super) fn panel(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    overlay: bool,
    roomy: bool,
) -> View {
    let inset = if roomy { 14.0 } else { 12.0 };
    let field = move |title: String, index: usize| {
        property_field(
            palette,
            title.clone(),
            number_field(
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
        tr(locale, "document_settings"),
        view()
            .flex_row()
            .gap(px(10.0))
            .child(field(tr(locale, "width"), 0))
            .child(field(tr(locale, "height"), 1))
            .child(property_field(
                palette,
                "FPS",
                number_field(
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
        tr(locale, "frame_settings"),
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
                tr(locale, "label"),
                inspector_input(
                    palette,
                    tr(locale, "label"),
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
                .placeholder(tr(locale, "no_label"))
                .on_focus(move || {
                    state.stop();
                    editing_frame.replace(frame_target());
                })
                .test_id("pam-frame-label"),
            ))
            .child(
                checkbox()
                    .test_id("pam-frame-stop")
                    .checked(stop)
                    .on_change(move |&stopped: &bool| {
                        state.edit_pam(move |pam, key, index| {
                            if let Some(frame) = pam_tool::model::active_sprite_mut(pam, key)
                                .and_then(|sprite| sprite.frame.get_mut(index))
                            {
                                frame.stop = stopped;
                            }
                        });
                    })
                    .accessibility_label(tr(locale, "stop_frame"))
                    .indicator_style(|style| {
                        style
                            .w(px(13.0))
                            .h(px(13.0))
                            .rounded(px(3.0))
                            .border_1()
                            .border_color(rgb(palette.border))
                            .bg(rgb(palette.control))
                            .items_center()
                            .justify_center()
                    })
                    .indicator(when(stop, move || icon(CHECK, palette.accent_text, 10.0)))
                    .flex_row()
                    .items_center()
                    .gap(px(7.0))
                    .child(field_label(palette, tr(locale, "stop_frame"))),
            ),
    );
    let group = move || {
        state
            .active
            .get()
            .map_or(Group::All, |tab| tab.property_group.get())
    };
    let content = element_ref();
    let filters = studio::rail(palette).mx(px(inset)).mb(px(8.0)).children(
        [
            (
                Group::All,
                nsh_core::t!("studio-pam-all").to_string(),
                "pam-fields-all",
            ),
            (
                Group::Instance,
                tr(locale, "instance_settings"),
                "pam-fields-instance",
            ),
            (
                Group::Frame,
                tr(locale, "frame_settings"),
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
            .label(format!("{} · {caption}", tr(locale, "properties")))
            .flex_1()
            .px(px(4.0))
        }),
    );
    studio::surface(palette)
        .test_id("pam-properties-panel")
        .role(AccessibilityRole::Region)
        .label(tr(locale, "properties"))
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
                    studio::heading(palette, super::EDITOR_PROPERTIES, tr(locale, "properties"))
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
                            button(tr(locale, "close_menu"), move || {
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

fn field_label(palette: Palette, name: impl Into<SharedString>) -> Text {
    label(name, 12.0, 490, palette.muted).line_height(px(16.0))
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
        .child(
            field
                .min_w(px(0.0))
                .h(px(40.0))
                .px(px(8.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.control))
                .focus_within(move |style| {
                    style
                        .outline(px(2.0))
                        .outline_offset(px(1.0))
                        .outline_color(rgb(palette.accent))
                }),
        )
}

fn properties_section(
    palette: Palette,
    inset: f32,
    name: String,
    content: View,
) -> impl IntoElement {
    properties_section_with_heading(palette, inset, name, None::<View>, content)
}

fn properties_section_with_heading<M>(
    palette: Palette,
    inset: f32,
    name: String,
    heading_suffix: impl nsh_core::element::IntoChild<M>,
    content: View,
) -> impl IntoElement {
    let open = signal(true);
    collapsible()
        .open(open)
        .px(px(inset))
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

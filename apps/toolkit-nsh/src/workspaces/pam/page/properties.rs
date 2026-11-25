use nsh_base::{checkbox, collapsible};
use nsh_core::prelude::*;
use pam_tool::model::Locale;

use crate::{
    i18n::pam as tr,
    ui::{Palette, button, card, icon, label},
};

use super::{
    CHEVRON_DOWN, PLUS, PamTab, PamWorkspace, X, action,
    controls::{inspector_input, number_field, pam_select, pam_select_field},
};

mod frame_source;
mod instance;
mod sprite;

const CHECK: &str = "m5 12 4 4L19 6";
const CHEVRON_RIGHT: &str = "m9 6 6 6-6 6";

pub(super) fn panel(state: PamWorkspace, palette: Palette, locale: Locale, overlay: bool) -> View {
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
        tr(locale, "frame_settings"),
        dynamic(move || {
            frame.with(|frame| {
                frame.as_ref().map(|(index, _, _)| {
                    card(palette, 5.0)
                        .px(px(6.0))
                        .py(px(2.0))
                        .test_id("pam-properties-frame-number")
                        .child(label((index + 1).to_string(), 9.0, 550, palette.muted))
                })
            })
        }),
        view()
            .gap(px(8.0))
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
                            .w(px(14.0))
                            .h(px(14.0))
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
                    .child(label(tr(locale, "stop_frame"), 11.0, 500, palette.muted)),
            ),
    );
    card(palette, 14.0)
        .test_id("pam-properties-panel")
        .role(AccessibilityRole::Region)
        .label(tr(locale, "properties"))
        .bg(rgb(palette.surface))
        .min_h(px(0.0))
        .overflow_hidden()
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .h(px(42.0))
                .px(px(14.0))
                .gap(px(8.0))
                .border_b_1()
                .border_color(rgb(palette.border))
                .child(label(tr(locale, "properties"), 12.0, 700, palette.ink).flex_1())
                .child(dynamic(move || {
                    state.active.get().map(|tab| {
                        let version = tab.model.with(|tab| tab.document.pam.version);
                        card(palette, 5.0).px(px(6.0)).py(px(2.0)).child(label(
                            format!("PAM v{version}"),
                            9.0,
                            500,
                            palette.muted,
                        ))
                    })
                }))
                .child(overlay.then(|| {
                    action(
                        palette,
                        tr(locale, "close_menu"),
                        X,
                        false,
                        true,
                        move || state.properties.set(false),
                    )
                    .test_id("pam-close-properties")
                })),
        )
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .child(document)
                .child(sprite::section(state, palette, locale))
                .child(instance::section(state, palette, locale))
                .child(frame_section)
                .child(frame_source::section(state, palette, locale)),
        )
}

fn property_field(palette: Palette, name: impl Into<SharedString>, field: Input) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(5.0))
        .child(label(name, 10.0, 500, palette.muted))
        // The legacy shell's text-field style overrode PAM's local compact
        // declarations. Apply it only here: export and transport fields
        // intentionally keep their own sizes, as does the instance Select.
        .child(
            field
                .min_w(px(0.0))
                .h(px(40.0))
                .px(px(8.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(rgb(palette.faint))
                .focus_within(move |style| {
                    style
                        .outline(px(2.0))
                        .outline_offset(px(1.0))
                        .outline_color(rgb(palette.accent))
                }),
        )
}

fn properties_section(palette: Palette, name: String, content: View) -> impl IntoElement {
    properties_section_with_heading(palette, name, None::<View>, content)
}

fn properties_section_with_heading<M>(
    palette: Palette,
    name: String,
    heading_suffix: impl nsh_core::element::IntoChild<M>,
    content: View,
) -> impl IntoElement {
    let open = signal(true);
    collapsible()
        .open(open)
        .px(px(14.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            button(name.clone(), move || open.update(|open| *open = !*open))
                .justify_start()
                .gap(px(6.0))
                .h(px(39.0))
                .accessibility_state(move || AccessibilityState {
                    expanded: Some(open.get()),
                    ..Default::default()
                })
                .child(dynamic(move || {
                    icon(
                        if open.get() {
                            CHEVRON_DOWN
                        } else {
                            CHEVRON_RIGHT
                        },
                        palette.muted,
                        10.0,
                    )
                }))
                .child(label(name, 11.0, 650, palette.ink))
                .child(heading_suffix),
        )
        .content(content.pb(px(12.0)))
}

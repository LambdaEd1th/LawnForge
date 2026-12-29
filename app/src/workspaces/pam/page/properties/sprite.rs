use crate::i18n::I18n;
use nsh_core::prelude::*;
use pam_editor_core::SpriteKey;

use super::{
    PLUS, Palette, PamTab, PamWorkspace, Property, button, icon, label, properties_section,
    property_field, property_input,
};

pub(super) fn section(
    state: PamWorkspace,
    palette: Palette,
    locale: I18n,
    inset: Memo<f32>,
) -> impl IntoElement {
    let target = computed(move || {
        state.active.get().and_then(|tab| {
            tab.model.with(|model| {
                model
                    .active_sprite_info()
                    .map(|_| (tab, model.active_sprite, model.document.pam.version >= 4))
            })
        })
    });
    when(
        move || target.with(Option::is_some),
        move || {
            let add = locale.pam("add_sprite");
            properties_section(
                palette,
                inset,
                locale.pam("sprite_settings"),
                view()
                    .child(dynamic(move || {
                        target.get().and_then(|(tab, key, named)| {
                            named.then(|| named_fields(state, palette, locale, tab, key))
                        })
                    }))
                    .child(
                        button(add.clone(), move || state.add_sprite())
                            .test_id("pam-add-sprite")
                            .group_named("pam-add-sprite")
                            .self_start()
                            .mt(px(10.0))
                            .mb(px(3.0))
                            .h(px(34.0))
                            .px(px(11.0))
                            .rounded_full()
                            .bg(rgb(palette.accent_soft))
                            .focusable(true)
                            .gap(px(5.0))
                            .justify_start()
                            .disabled(move || state.busy.get())
                            .active(|style| style.opacity(1.0))
                            .child(icon(PLUS, palette.on_soft, 16.0))
                            .child(
                                label(add, 12.0, 590, palette.on_soft)
                                    .line_height(px(16.0))
                                    .group_hover_named("pam-add-sprite", |s| s.underline()),
                            ),
                    ),
            )
        },
    )
}

fn named_fields(
    state: PamWorkspace,
    palette: Palette,
    locale: I18n,
    tab: PamTab,
    key: SpriteKey,
) -> View {
    let still_selected = move || {
        state.active.get_untracked() == Some(tab)
            && tab.model.with_untracked(|model| model.active_sprite == key)
    };
    let name = locale.pam("sprite_name");
    let fps = locale.pam("sprite_fps");
    view()
        .flex_row()
        .gap(px(10.0))
        .child(property_field(
            palette,
            name.clone(),
            property_input(
                state,
                || Some(Property::SpriteName),
                palette,
                name,
                move || {
                    tab.model.with(|model| {
                        model
                            .active_sprite_info()
                            .and_then(|sprite| sprite.name.clone())
                            .unwrap_or_default()
                    })
                },
                move |name| {
                    if still_selected() {
                        state.edit_pam(|pam, key, _| {
                            if let Some(sprite) = pam_tool::model::active_sprite_mut(pam, key) {
                                sprite.name = Some(name.to_owned());
                            }
                        });
                    }
                },
            )
            .auto_correct(false)
            .test_id("pam-sprite-name"),
        ))
        .child(
            property_field(
                palette,
                "FPS",
                property_input(
                    state,
                    || Some(Property::SpriteFps),
                    palette,
                    fps,
                    move || {
                        tab.model.with(|model| {
                            model
                                .active_sprite_info()
                                .and_then(|sprite| sprite.frame_rate)
                                .unwrap_or(30.0)
                                .to_string()
                        })
                    },
                    move |fps| {
                        // Sprite FPS is signed 16.16 fixed point on disk.
                        if still_selected()
                            && let Ok(fps) = fps.trim().parse::<f64>()
                            && (1.0 / 65536.0..=f64::from(i32::MAX) / 65536.0).contains(&fps)
                        {
                            state.edit_pam(|pam, key, _| {
                                if let Some(sprite) = pam_tool::model::active_sprite_mut(pam, key) {
                                    sprite.frame_rate = Some(fps);
                                }
                            });
                        }
                    },
                )
                .test_id("pam-sprite-fps"),
            )
            .max_w(px(64.0)),
        )
}

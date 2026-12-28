use std::sync::Arc;

use nsh_base::{checkbox, input};
use nsh_core::{AccessibilityCurrent, prelude::*};
use pam_editor_core::{ImageAsset, PamDocument, SpriteInfo, SpriteKey};
use pam_tool::model::{EditorTab, Locale};

use crate::{
    i18n::pam as tr,
    ui::{
        Palette, button,
        expressive::{self, Edge},
        icon, label,
    },
    workspaces::pam::workspace::{PamTab, PamWorkspace},
};

use super::{Panel, SHAPES, filter_regex, thumbnail::thumbnail};

use super::ROW_HEIGHT;
const CHECK: &str = "m5 12 4 4L19 6";
const RESET: &str = "M3 11a9 9 0 1 1 2.5 7.5M3 5v6h6";
const PLAY: &str = "M9 6v12l9-6Z";

#[derive(Clone)]
struct Source {
    tab: PamTab,
    document: Arc<PamDocument>,
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.tab == other.tab && Arc::ptr_eq(&self.document, &other.document)
    }
}

#[derive(PartialEq)]
struct Filtered {
    invalid: bool,
    rows: Vec<SpriteKey>,
}

pub(super) fn panel(state: PamWorkspace, palette: Palette, locale: Locale, compact: bool) -> Panel {
    // Stage settings update the model without changing the document. Keep
    // the list and its visible thumbnails mounted across those updates.
    let source = computed(move || {
        let tab = state.active.get()?;
        let document = tab.model.with(|model| model.document.clone());
        Some(Source { tab, document })
    });
    let query = computed(move || {
        state.active.get().map_or_else(String::new, |tab| {
            tab.model.with(|model| model.sprite_regex.clone())
        })
    });
    let filtered = computed(move || {
        let regex = filter_regex(&query.get());
        let rows = source.with(|source| {
            source.as_ref().map_or_else(Vec::new, |source| {
                let pam = &source.document.pam;
                pam.sprite
                    .iter()
                    .enumerate()
                    .filter_map(|(index, sprite)| {
                        regex
                            .matches(&sprite_name(sprite, index))
                            .then_some(SpriteKey::Sprite(index))
                    })
                    .chain(
                        (pam.main_sprite.is_some() && regex.matches("MainSprite"))
                            .then_some(SpriteKey::Main),
                    )
                    .collect()
            })
        });
        Filtered {
            invalid: regex.invalid(),
            rows,
        }
    });
    let invalid = move || filtered.with(|filter| filter.invalid);
    let accessible_filter = tr(locale, "regex");
    let composing = signal(false);
    let body = view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(10.0))
        .child(
            input()
                .test_id("pam-sprites-regex")
                .label(accessible_filter.clone())
                .placeholder(accessible_filter)
                .value(move || query.get())
                .on_composition_change(move |event: &Composition| composing.set(event.composing))
                .on_key_press(move |key: &str| {
                    if key == "Escape" && !composing.get_untracked() {
                        state.close_resource();
                    }
                })
                .on_change(move |text: &str| {
                    if let Some(tab) = state.active.get_untracked() {
                        tab.model
                            .update(|model| model.sprite_regex = text.to_owned());
                    }
                })
                .accessibility_state(move || AccessibilityState {
                    invalid: invalid(),
                    ..Default::default()
                })
                .w_full()
                .h(px(40.0))
                .flex_shrink_0()
                .px(px(12.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(move || {
                    rgb(if invalid() {
                        palette.error
                    } else {
                        palette.border
                    })
                })
                .bg(rgb(palette.card))
                .text_color(rgb(palette.ink))
                .text_size(px(11.0)),
        )
        .child(
            list(
                move || filtered.with(|filter| filter.rows.len()),
                move |position| {
                    let key = computed(move || {
                        filtered.with(|filter| filter.rows.get(position.index()).copied())
                    });
                    view().h(px(ROW_HEIGHT)).pr(px(3.0)).child(dynamic(move || {
                        let key = key.get()?;
                        source.with(|source| {
                            source
                                .as_ref()
                                .and_then(|source| row(state, palette, locale, source, key))
                        })
                    }))
                },
            )
            .keys(move || filtered.with(|filter| filter.rows.clone()))
            .estimated_item_size(px(ROW_HEIGHT))
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .test_id("pam-sprites-list"),
        );

    let apply = move |update: fn(&mut EditorTab)| {
        if let Some(tab) = state.active.get_untracked() {
            tab.model.update(update);
        }
    };
    let actions = expressive::connected()
        .flex_shrink_0()
        .child(
            expressive::bulk(
                palette,
                tr(locale, "select_all"),
                super::CHECK_ALL,
                Edge::First,
                compact,
                30.0,
                move || apply(|tab| tab.sprite_filter.fill(true)),
            )
            .test_id("pam-sprites-all"),
        )
        .child(
            expressive::bulk(
                palette,
                tr(locale, "select_none"),
                super::SQUARE,
                Edge::Middle,
                compact,
                30.0,
                move || apply(|tab| tab.sprite_filter.fill(false)),
            )
            .test_id("pam-sprites-none"),
        )
        .child(
            expressive::bulk(
                palette,
                tr(locale, "default"),
                RESET,
                Edge::Last,
                compact,
                30.0,
                move || apply(EditorTab::restore_default_sprite_visibility),
            )
            .test_id("pam-sprites-default"),
        );
    Panel {
        actions,
        body,
        visible_rows: computed(move || filtered.with(|filter| filter.rows.len())),
    }
}

fn row(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    source: &Source,
    key: SpriteKey,
) -> Option<View> {
    let (sprite, name, id, index) = match key {
        SpriteKey::Main => (
            source.document.pam.main_sprite.as_ref()?,
            "MainSprite".to_owned(),
            "main".to_owned(),
            None,
        ),
        SpriteKey::Sprite(index) => {
            let sprite = source.document.pam.sprite.get(index)?;
            (
                sprite,
                sprite_name(sprite, index),
                index.to_string(),
                Some(index),
            )
        }
    };
    let tab = source.tab;
    let document = source.document.clone();
    let still_current = move || {
        state.active.get_untracked() == Some(tab)
            && tab
                .model
                .with_untracked(|model| Arc::ptr_eq(&model.document, &document))
    };
    let activate_current = still_current.clone();
    let active = computed(move || tab.model.with(|model| model.active_sprite == key));
    let image = index.and_then(|_| sprite_thumbnail(&source.document, sprite));
    let activate_name = format!("{} {name}", tr(locale, "activate"));
    // Clicking a visibility control after typing a filter can blur the input
    // without focusing the checkbox. Keep keyboard actions in this row.
    let visibility = element_ref();
    Some(
        view()
            .tooltip(crate::ui::tooltip(name.clone()))
            .test_id(&format!("pam-sprite-row-{id}"))
            .h(px(ROW_HEIGHT))
            .flex_row()
            .items_center()
            .min_w(px(0.0))
            .px(px(6.0))
            .gap(px(8.0))
            .rounded(px(14.0))
            .border_1()
            .border_color(move || {
                if active.get() {
                    rgb(palette.border)
                } else {
                    rgba(0)
                }
            })
            .bg(move || {
                if active.get() {
                    rgb(palette.accent_soft)
                } else {
                    rgb(palette.control)
                }
            })
            .hover(move |style| {
                style
                    .bg(rgb(palette.accent_soft))
                    .border_color(rgb(palette.border))
            })
            .child(thumbnail(
                palette,
                image,
                SHAPES,
                format!("pam-sprite-thumb-{id}"),
            ))
            .child(
                label(name.clone(), 11.0, 700, palette.ink)
                    .flex_1()
                    .number_of_lines(1),
            )
            .child(
                label(format!("{}f", sprite.frame.len()), 9.0, 500, palette.faint)
                    .font_family("monospace")
                    .flex_shrink_0(),
            )
            .child(index.map(|index| {
                let checked = move || {
                    tab.model
                        .with(|model| model.sprite_filter.get(index).copied().unwrap_or(true))
                };
                checkbox()
                    .element_ref(&visibility)
                    .test_id(&format!("pam-sprite-visible-{id}"))
                    .accessibility_label(name)
                    .checked(checked)
                    .on_change(move |&visible: &bool| {
                        visibility.focus();
                        if still_current() {
                            tab.model.update(|model| {
                                if let Some(value) = model.sprite_filter.get_mut(index) {
                                    *value = visible;
                                }
                            });
                        }
                    })
                    .w(px(24.0))
                    .h(px(24.0))
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .indicator_style(move |style| {
                        style
                            .w(px(15.0))
                            .h(px(15.0))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(rgb(palette.border))
                            .bg(rgb(palette.control))
                            .items_center()
                            .justify_center()
                    })
                    .indicator(when(checked, move || {
                        icon(CHECK, palette.accent_text, 11.0)
                    }))
            }))
            .child(index.is_none().then(|| view().w(px(24.0)).flex_shrink_0()))
            .child(
                button(activate_name, move || {
                    if activate_current() {
                        state.select_sprite(key);
                    }
                })
                .test_id(&format!("pam-sprite-activate-{id}"))
                .focusable(true)
                .w(px(29.0))
                .h(px(29.0))
                .flex_shrink_0()
                .rounded(px(7.0))
                .accessibility_state(move || AccessibilityState {
                    current: active.get().then_some(AccessibilityCurrent::True),
                    ..Default::default()
                })
                .hover(move |style| style.bg(rgb(palette.control_hover)))
                .child(icon(PLAY, palette.accent_text, 15.0)),
            ),
    )
}

pub(in crate::workspaces::pam::page) fn sprite_name(sprite: &SpriteInfo, index: usize) -> String {
    sprite
        .name
        .clone()
        .unwrap_or_else(|| format!("sprite_{index}"))
}

pub(in crate::workspaces::pam::page) fn sprite_thumbnail(
    document: &PamDocument,
    sprite: &SpriteInfo,
) -> Option<ImageAsset> {
    if sprite.frame.len() != 1 {
        return None;
    }
    let image = sprite.frame[0]
        .append
        .iter()
        .find(|append| !append.sprite)?;
    document.images.get(image.resource as usize)?.clone()
}

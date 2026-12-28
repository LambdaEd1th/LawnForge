//! A searchable list of animation clips and their playable label ranges.
//! The same controls live in a popover when the stage needs the full width.
use std::sync::Arc;

use nsh_base::{PopoverEvent, SelectItem, input, popover};
use nsh_core::{
    element::{LinkedSignal, linked_signal},
    overlay::{Align, Placement},
    prelude::*,
};
use pam_editor_core::{PamDocument, SpecialLayerIndices, SpriteKey};
use pam_tool::model::{EditorTab, Locale, sprite_for_document};

use super::{
    PamTab, PamWorkspace, controls, manual_frame_range,
    resources::{
        sprites::{sprite_name, sprite_thumbnail},
        thumbnail::thumbnail,
    },
    tr,
};
use crate::ui::{
    Palette, button, checked,
    expressive::{self, Edge},
    icon, icons, label, studio,
};
use crate::workspaces::pam::workspace::ClipPane;

const CLIP: &str = "M3 5h18v14H3ZM10 9l5 3-5 3Z";
const ROW: f32 = 56.0;

// Ignore pan, zoom, transport and playhead changes in the list projection.
#[derive(Clone)]
struct Source {
    tab: PamTab,
    doc: Arc<PamDocument>,
}
impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.tab == other.tab && Arc::ptr_eq(&self.doc, &other.doc)
    }
}

fn title(doc: &PamDocument, key: SpriteKey, locale: Locale) -> String {
    match key {
        SpriteKey::Main => tr(locale, "main_timeline"),
        SpriteKey::Sprite(index) => doc
            .pam
            .sprite
            .get(index)
            .map_or_else(|| format!("sprite_{index}"), |s| sprite_name(s, index)),
    }
}

pub(super) fn chooser(state: PamWorkspace, p: Palette, locale: Locale) -> impl IntoElement {
    let open = linked_signal(move || {
        state.active.get();
        false
    });
    let active = computed(move || {
        state.active.get().map_or_else(String::new, |tab| {
            tab.model
                .with(|m| title(&m.document, m.active_sprite, locale))
        })
    });
    let hint = nsh_core::t!("studio-pam-tracks");
    popover()
        .placement(Placement::Bottom)
        .align(Align::Start)
        .offset(px(6.0))
        .margin(px(8.0))
        .open(move || Some(open.get()))
        .on_open_change(move |event: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, _) = event {
                open.set(*next)
            }
        })
        .trigger(
            button(hint.clone(), || {})
                .test_id("pam-choose-clip")
                .tooltip(crate::ui::tooltip(hint))
                .min_w(px(0.0))
                .h(px(36.0))
                .focusable(true)
                .bg(rgb(p.accent_soft))
                .rounded_full()
                .px(px(10.0))
                .gap(px(6.0))
                .hover(move |s| s.bg(rgb(p.control_hover)))
                .child(icon(CLIP, p.on_soft, 17.0))
                .child(
                    text(move || SharedString::from(active.get()))
                        .text_size(px(13.0))
                        .font_weight(FontWeight(620))
                        .min_w(px(0.0))
                        .max_w(|| {
                            px((window().width.0
                                - if window().height.0 < 540.0 {
                                    320.0
                                } else {
                                    278.0
                                })
                            .clamp(32.0, 206.0))
                        })
                        .text_color(rgb(p.on_soft))
                        .truncate(),
                )
                .child(expressive::arrow(p.on_soft, move || open.get())),
        )
        .child(
            panel(state, p, locale, Some(open))
                .w(|| px((window().width.0 - 24.0).clamp(0.0, 326.0)))
                .h(|| px((window().height.0 * 0.55).clamp(172.0, 422.0))),
        )
}

pub(super) fn panel(
    state: PamWorkspace,
    p: Palette,
    locale: Locale,
    popup: Option<LinkedSignal<bool>>,
) -> View {
    let source = computed(move || {
        let tab = state.active.get()?;
        Some(Source {
            tab,
            doc: tab.model.with(|m| m.document.clone()),
        })
    });
    let has_layers = computed(move || {
        state.active.get().is_some_and(|tab| {
            tab.model.with(|model| {
                let layers = &model.special_layers;
                !layers.plant_custom_layers.is_empty()
                    || !layers.zombie_state_layers.is_empty()
                    || !layers.ground_swatch_layers.is_empty()
            })
        })
    });
    let pane = move || match state.active.get().map(|tab| tab.clip_pane.get()) {
        Some(ClipPane::Layers) if has_layers.get() => ClipPane::Layers,
        Some(ClipPane::Labels) => ClipPane::Labels,
        _ => ClipPane::Sprites,
    };
    let segment = move |mode, edge, caption: SharedString, id: &'static str| {
        expressive::choice(
            p,
            caption,
            edge,
            move || pane() == mode,
            move || {
                if let Some(tab) = state.active.get_untracked() {
                    tab.clip_pane.set(mode);
                }
            },
        )
        .test_id(id)
        .flex_1()
        .px(px(5.0))
    };
    let switcher = expressive::connected()
        .child(segment(
            ClipPane::Sprites,
            Edge::First,
            nsh_core::t!("studio-pam-sprite").into(),
            "pam-clip-list",
        ))
        .child(dynamic(move || {
            segment(
                ClipPane::Labels,
                if has_layers.get() {
                    Edge::Middle
                } else {
                    Edge::Last
                },
                nsh_core::t!("studio-pam-ranges").into(),
                "pam-clip-labels",
            )
        }))
        .child(when(
            move || has_layers.get(),
            move || {
                segment(
                    ClipPane::Layers,
                    Edge::Last,
                    nsh_core::t!("desk-layers").into(),
                    "pam-clip-layers",
                )
            },
        ));
    studio::surface(p)
        .when(popup.is_some(), |s| {
            s.shadow(crate::ui::workspace::document_shadow(p.dark))
        })
        .test_id("pam-scenes")
        .flex_shrink_0()
        .p(px(12.0))
        .gap(px(10.0))
        .child(switcher)
        .child(when(
            move || pane() == ClipPane::Sprites,
            move || clips(state, p, locale, source, popup),
        ))
        .child(when(
            move || pane() == ClipPane::Labels,
            move || ranges(state, p, locale, popup),
        ))
        .child(when(
            move || pane() == ClipPane::Layers,
            move || layers(state, p, locale),
        ))
}

fn clips(
    state: PamWorkspace,
    p: Palette,
    locale: Locale,
    source: Memo<Option<Source>>,
    popup: Option<LinkedSignal<bool>>,
) -> View {
    let keys = computed(move || {
        source.with(|src| {
            let Some(src) = src else { return Vec::new() };
            let term = src.tab.clip_query.with(|s| s.trim().to_lowercase());
            let pam = &src.doc.pam;
            pam.main_sprite
                .as_ref()
                .map(|_| SpriteKey::Main)
                .into_iter()
                .chain((0..pam.sprite.len()).map(SpriteKey::Sprite))
                .filter(|key| {
                    term.is_empty()
                        || title(&src.doc, *key, locale).to_lowercase().contains(&term)
                        || (*key == SpriteKey::Main && "mainsprite".contains(&term))
                })
                .collect()
        })
    });
    let viewport = element_ref();
    let search = nsh_core::t!("studio-pam-search");
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .h(px(40.0))
                .px(px(11.0))
                .rounded(px(15.0))
                .bg(rgb(p.control))
                .child(icon(icons::SEARCH, p.muted, 17.0))
                .child(
                    input()
                        .label(search.clone())
                        .placeholder(search)
                        .test_id("pam-clip-query")
                        .when(
                            popup.is_some() && cfg!(target_os = "macos"),
                            controls::focus_panel,
                        )
                        .min_w(px(0.0))
                        .flex_1()
                        .h_full()
                        .text_size(px(13.0))
                        .text_color(rgb(p.ink))
                        .value(move || {
                            state
                                .active
                                .get()
                                .map_or_else(String::new, |tab| tab.clip_query.get())
                        })
                        .on_change(move |s: &str| {
                            if let Some(tab) = state.active.get_untracked() {
                                tab.clip_query.set(s.to_owned());
                            }
                            viewport.scroll_to_offset(px(0.0), false);
                        }),
                )
                .child(dynamic(move || {
                    label(keys.with(Vec::len).to_string(), 12.0, 600, p.muted)
                })),
        )
        .child(when(
            move || keys.with(Vec::is_empty),
            move || {
                label(nsh_core::t!("studio-pam-empty"), 13.0, 510, p.muted)
                    .py(px(16.0))
                    .text_center()
            },
        ))
        .child(
            list(
                move || keys.with(Vec::len),
                move |position| {
                    view()
                        .h(px(ROW))
                        .pb(px(4.0))
                        .pr(px(2.0))
                        .child(dynamic(move || {
                            let key = keys.with(|keys| keys.get(position.index()).copied())?;
                            source.with(|src| clip(state, p, locale, src.as_ref()?, key, popup))
                        }))
                },
            )
            .element_ref(&viewport)
            .keys(move || keys.get())
            .estimated_item_size(px(ROW))
            .test_id("pam-scene-list")
            .flex_1()
            .min_h(px(0.0))
            .w_full(),
        )
}

fn clip(
    state: PamWorkspace,
    p: Palette,
    locale: Locale,
    source: &Source,
    key: SpriteKey,
    popup: Option<LinkedSignal<bool>>,
) -> Option<View> {
    let sprite = sprite_for_document(&source.doc, key)?;
    let name = title(&source.doc, key, locale);
    let asset = sprite_thumbnail(&source.doc, sprite);
    let tab = source.tab;
    let selected = computed(move || tab.model.with(|m| m.active_sprite == key));
    let prefix = match key {
        SpriteKey::Main => "main".to_owned(),
        SpriteKey::Sprite(n) => n.to_string(),
    };
    let frames = sprite.frame.len();
    Some(
        button(name.clone(), move || {
            if state.active.get_untracked() == Some(tab)
                && tab
                    .model
                    .with_untracked(|m| sprite_for_document(&m.document, key).is_some())
            {
                state.select_sprite(key);
                if let Some(open) = popup {
                    open.set(false)
                }
            }
        })
        .test_id(&format!("pam-scene-{prefix}"))
        .tooltip(crate::ui::tooltip(name.clone()))
        .accessibility_state(move || AccessibilityState {
            pressed: Some(checked(selected.get())),
            ..Default::default()
        })
        .focusable(true)
        .min_w(px(0.0))
        .h_full()
        .justify_start()
        .gap(px(10.0))
        .px(px(7.0))
        .rounded(px(16.0))
        .bg(move || {
            rgb(if selected.get() {
                p.accent_soft
            } else {
                p.tool_surface()
            })
        })
        .hover(move |s| s.bg(rgb(p.control_hover)))
        .child(thumbnail(
            p,
            asset,
            CLIP,
            format!("pam-scene-thumb-{prefix}"),
        ))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(label(name, 13.0, 610, p.ink).truncate())
                .child(
                    label(
                        if locale == Locale::ZhCn {
                            format!("{frames} 帧")
                        } else if frames == 1 {
                            "1 frame".to_string()
                        } else {
                            format!("{frames} frames")
                        },
                        11.0,
                        490,
                        p.muted,
                    )
                    .truncate(),
                ),
        )
        .child(when(
            move || selected.get(),
            move || icon(icons::CHECK, p.on_soft, 17.0),
        )),
    )
}

fn ranges(
    state: PamWorkspace,
    p: Palette,
    locale: Locale,
    popup: Option<LinkedSignal<bool>>,
) -> View {
    let labels = computed(move || {
        state
            .active
            .get()
            .map_or_else(Vec::new, |tab| tab.model.with(EditorTab::labels))
    });
    let select = move |index: Option<usize>| {
        state.select_label(index);
        if let Some(open) = popup {
            open.set(false)
        }
    };
    let full = move || {
        state.active.get().is_some_and(|tab| {
            tab.model
                .with(|m| m.selected_label.is_none() && !manual_frame_range(m))
        })
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(8.0))
        .child(
            studio::segment(p, tr(locale, "all_frames"), full, move || select(None))
                .test_id("pam-scene-all"),
        )
        .child(when(
            move || labels.with(Vec::is_empty),
            move || {
                label(tr(locale, "no_label"), 13.0, 500, p.muted)
                    .py(px(12.0))
                    .text_center()
            },
        ))
        .child(
            list(
                move || labels.with(Vec::len),
                move |item| {
                    view().h(px(48.0)).pb(px(4.0)).child(dynamic(move || {
                        let index = item.index();
                        let entry = labels.with(|v| v.get(index).cloned())?;
                        let active = move || {
                            state.active.get().is_some_and(|tab| {
                                tab.model.with(|m| m.selected_label == Some(index))
                            })
                        };
                        Some(
                            button(entry.name.clone(), move || select(Some(index)))
                                .test_id(&format!("pam-scene-range-{index}"))
                                .focusable(true)
                                .rounded(px(14.0))
                                .h_full()
                                .px(px(11.0))
                                .gap(px(8.0))
                                .bg(move || rgb(if active() { p.accent_soft } else { p.control }))
                                .hover(move |s| s.bg(rgb(p.control_hover)))
                                .accessibility_state(move || AccessibilityState {
                                    pressed: Some(checked(active())),
                                    ..Default::default()
                                })
                                .child(label(entry.name, 13.0, 600, p.ink).flex_1().truncate())
                                .child(
                                    label(
                                        format!("{} – {}", entry.begin + 1, entry.end + 1),
                                        12.0,
                                        500,
                                        p.muted,
                                    )
                                    .tabular_nums(),
                                ),
                        )
                    }))
                },
            )
            .estimated_item_size(px(48.0))
            .flex_1()
            .min_h(px(0.0))
            .w_full(),
        )
        .child(
            label(nsh_core::t!("studio-pam-label-list"), 12.0, 460, p.muted)
                .line_height(px(17.0))
                .number_of_lines(2),
        )
}

fn layers(state: PamWorkspace, palette: Palette, locale: Locale) -> impl IntoElement {
    let ground = tr(locale, "ground_swatch");
    let swatch = computed(move || {
        state.active.get().map_or((false, false), |tab| {
            tab.model.with(|model| {
                let layers = &model.special_layers.ground_swatch_layers;
                (
                    !layers.is_empty(),
                    layers
                        .iter()
                        .any(|&index| model.sprite_filter.get(index) == Some(&true)),
                )
            })
        })
    });
    scroll().flex_1().min_h(px(0.0)).child(
        view()
            .gap(px(12.0))
            .px(px(2.0))
            .child(layer_select(
                state,
                palette,
                locale,
                "plant_layer",
                "pam-plant-layer-select",
                |layers| &layers.plant_custom_layers,
            ))
            .child(layer_select(
                state,
                palette,
                locale,
                "zombie_state",
                "pam-zombie-state-select",
                |layers| &layers.zombie_state_layers,
            ))
            .child(when(
                move || swatch.get().0,
                move || {
                    expressive::switch_row(palette, ground.clone())
                        .bg(rgb(palette.control))
                        .test_id("pam-ground-swatch")
                        .checked(move || swatch.get().1)
                        .on_change(move |&checked: &bool| state.set_ground_swatch(checked))
                },
            )),
    )
}

fn layer_select(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    name: &str,
    id: &'static str,
    indices: fn(&SpecialLayerIndices) -> &[usize],
) -> View {
    let items = computed(move || {
        let mut items = vec![SelectItem::new("none", tr(locale, "none"))];
        if let Some(tab) = state.active.get() {
            tab.model.with(|model| {
                items.extend(indices(&model.special_layers).iter().filter_map(|&index| {
                    model.document.pam.sprite.get(index).map(|sprite| {
                        SelectItem::new(
                            index.to_string(),
                            sprite
                                .name
                                .clone()
                                .unwrap_or_else(|| format!("sprite_{index}")),
                        )
                    })
                }));
            });
        }
        items
    });
    let selected = computed(move || {
        state.active.get().map(|tab| {
            tab.model.with(|model| {
                indices(&model.special_layers)
                    .iter()
                    .find(|&&index| model.sprite_filter.get(index) == Some(&true))
                    .map_or_else(
                        || SharedString::from("none"),
                        |index| SharedString::from(index.to_string()),
                    )
            })
        })
    });
    let title = tr(locale, name);
    view()
        .gap(px(7.0))
        .p(px(10.0))
        .rounded(px(16.0))
        .bg(rgb(palette.control))
        .style_when(move || items.with(|items| items.len() <= 1), |s| s.hidden())
        .child(label(title.clone(), 13.0, 620, palette.on_soft))
        .child(controls::pam_select(
            palette,
            title,
            controls::SelectKind::Layer(id),
            items,
            selected,
            move || state.busy.get(),
            move |key| state.select_special_layer(indices, key.parse().ok()),
        ))
}

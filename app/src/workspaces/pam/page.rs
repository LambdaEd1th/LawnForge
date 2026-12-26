use nsh_base::{SelectItem, switch};
use nsh_core::{Checked, prelude::*};
use pam_editor_core::{SpecialLayerIndices, SpriteKey};
use pam_tool::model::{EditorTab, Locale};

use crate::{
    i18n::pam as tr,
    ui::{Palette, button, card, icon, label},
};

use super::workspace::{PamTab, PamWorkspace};

mod close_confirmation;
mod command_style;
mod controls;
mod drawer;
mod export;
mod playback;
mod properties;
mod resources;
mod stage;
mod tabs;
mod timeline;

use command_style::hit_target;
use controls::drawer_select;
use timeline::timeline;

const PLUS: &str = "M12 5v14m-7-7h14";
const MINUS: &str = "M5 12h14";
const X: &str = "m6 6 12 12M18 6 6 18";
use crate::ui::workspace::STAGE_FOLDER as FOLDER;
const UNDO: &str = "M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11";
const REDO: &str = "m15 14 5-5-5-5M20 9H9.5a5.5 5.5 0 0 0 0 11H13";
const SAVE: &str = "M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2ZM17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7M7 3v4a1 1 0 0 0 1 1h7";
const IMAGES: &str = "M18 22H4a2 2 0 0 1-2-2V6m20 7-1.296-1.296a2.41 2.41 0 0 0-3.408 0L11 18M14 8a2 2 0 1 1-4 0 2 2 0 1 1 4 0ZM8 2h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2Z";
const EDITOR_PROPERTIES: &str = "M21 4h-7m-4 0H3m18 8h-9m-4 0H3m18 8h-5m-4 0H3M14 2v4m-6 4v4m8 4v4";
const ADJUST: &str = "M4 6h16m-16 6h16m-16 6h16M8 4v4m8 2v4m-6 2v4";

pub(crate) fn pam_page(state: PamWorkspace, palette: Palette, width: f32, language: &str) -> View {
    let locale = if language.starts_with("zh") {
        Locale::ZhCn
    } else {
        Locale::En
    };
    let size = signal([0.0, 0.0]);
    let loaded = computed(move || state.active.get().is_some());
    let viewport_width = untracked(window).width.0;
    let desktop_shell = viewport_width > 1200.0;
    // The legacy tool host is edge-to-edge on smaller screens. On desktop
    // it starts at the sidebar edge and keeps the right shell gutter.
    let layout_width = if desktop_shell {
        width + 12.0
    } else {
        viewport_width
    };
    let narrow = layout_width <= 720.0;
    let dock_properties = layout_width > 780.0;
    let roomy_properties = layout_width > 1050.0;
    let docking_gap = if roomy_properties { 10.0 } else { 8.0 };
    let inset = if narrow {
        6.0
    } else if desktop_shell {
        22.0
    } else {
        10.0
    };
    let compact_transport = layout_width <= 480.0;
    #[cfg(target_arch = "wasm32")]
    watch_drops(state);

    let page = view()
        .test_id("pam-workspace")
        .element_ref(&state.drawer.content_ref())
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .mx(px(crate::ui::workspace::drawer_margin(viewport_width)))
        .pl(move || state.drawer.content_padding(width, inset, 0.0))
        .pr(px(inset))
        .pt(px(if narrow { 2.0 } else { 4.0 }))
        .pb(px(if narrow { 6.0 } else { 10.0 }))
        .gap(px(8.0))
        .on_key_down(move |event: &KeyEvent| {
            if event.key.as_str() == "Escape"
                && state.pending_close.get_untracked().is_none()
                && state.export_progress().is_none()
            {
                if state.resource_sheet.get().is_some() {
                    state.close_resource_sheet();
                } else if state.drawer.open.get() {
                    state.drawer.dismiss();
                } else {
                    state.properties.set(false);
                }
            }
        })
        .child(tabs::strip(state, palette, locale, layout_width))
        .child(action_bar(
            state,
            palette,
            locale,
            layout_width,
            !dock_properties,
        ))
        .child(
            view()
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .gap(px(docking_gap))
                .flex_row()
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .min_w(px(0.0))
                        .gap(move || px(if narrow && !loaded.get() { 8.0 } else { 10.0 }))
                        .child(
                            card(palette, 16.0)
                                .test_id("pam-stage-card")
                                .shadow(crate::ui::workspace::document_shadow(palette.dark))
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_hidden()
                                .child(when(
                                    move || loaded.get(),
                                    move || stage::heading(state, palette, locale),
                                ))
                                .child(stage::surface(
                                    state,
                                    palette,
                                    locale,
                                    size,
                                    loaded,
                                    layout_width,
                                ))
                                .child(stage::status_bar(state, palette, locale, layout_width)),
                        )
                        .child(when(
                            move || loaded.get(),
                            move || {
                                timeline(state, palette, locale, compact_transport).child(
                                    playback::transport(state, palette, locale, layout_width, true),
                                )
                            },
                        ))
                        .child(when(
                            move || !loaded.get(),
                            move || {
                                playback::transport(state, palette, locale, layout_width, false)
                            },
                        )),
                )
                .child(when(
                    move || loaded.get() && (dock_properties || state.properties.get()),
                    move || {
                        let panel = properties::panel(
                            state,
                            palette,
                            locale,
                            !dock_properties,
                            roomy_properties,
                        );
                        if dock_properties {
                            panel
                                .w(px(if roomy_properties { 292.0 } else { 260.0 }))
                                .flex_shrink_0()
                        } else {
                            panel
                                .absolute()
                                .top_0()
                                .right_0()
                                .bottom_0()
                                .w(px(300.0))
                                .max_w(percentage(1.0))
                                .z_index(30)
                                .shadow([BoxShadow {
                                    offset_x: px(-12.0),
                                    blur: px(36.0),
                                    color: rgba(if palette.dark { 0x0000006b } else { 0x1118272e })
                                        .into(),
                                    ..Default::default()
                                }])
                        }
                    },
                )),
        )
        .child(state.drawer.overlay(palette, width, move || {
            drawer::content(state, palette, locale, size, layout_width)
        }))
        .child(resources::layer(state, palette, width, locale))
        .child(export::progress(
            state,
            palette,
            locale,
            layout_width <= 640.0,
        ))
        .child(dynamic(move || {
            state
                .pending_close
                .get()
                .map(|tab| close_confirmation::dialog(state, tab, palette, locale))
        }));

    #[cfg(not(target_arch = "wasm32"))]
    let page = page
        .on_file_drag_enter(move || state.drag_over.set(!state.busy.get()))
        .on_file_drag_leave(move || state.drag_over.set(false))
        .on_file_drop(move |event: &FileDropEvent| state.drop_native(event));
    page
}

#[cfg(target_arch = "wasm32")]
fn watch_drops(state: PamWorkspace) {
    use crate::browser_files::{FileDrag, drops};
    use futures_util::StreamExt;
    state.drag_over.set(false);
    if let Ok(mut incoming) = drops("[data-testid='pam-workspace']", true) {
        drop(spawn(async move {
            while let Some(event) = incoming.next().await {
                match event {
                    FileDrag::Hovered(value) => state.drag_over.set(value && !state.busy.get()),
                    FileDrag::Dropped(files) => state.drop_browser(files),
                }
            }
        }));
    }
}

fn action_bar(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    width: f32,
    overlay_properties: bool,
) -> View {
    let compact = width <= 480.0;
    let command_gap = if compact { 1.0 } else { 4.0 };
    view()
        .test_id("pam-editor-toolbar")
        .flex_row()
        .h(px(38.0))
        .gap(px(if compact { 5.0 } else { 10.0 }))
        .px(px(4.0))
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .child(
            view()
                .test_id("pam-editor-identity")
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(if compact { 7.0 } else { 12.0 }))
                .child(dynamic(move || {
                    state.active.get().map(|tab| {
                        let dirty = tab.model.with(EditorTab::is_dirty);
                        let (warning, ok) = if palette.dark {
                            (0xd9a441, 0x5bd29a)
                        } else {
                            (0xa56900, 0x16794f)
                        };
                        view()
                            .test_id("pam-save-state")
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                view()
                                    .test_id("pam-save-state-dot")
                                    .w(px(5.0))
                                    .h(px(5.0))
                                    .flex_shrink_0()
                                    .rounded_full()
                                    .bg(rgb(if dirty { warning } else { ok })),
                            )
                            .child(
                                label(
                                    tr(locale, if dirty { "unsaved" } else { "saved" }),
                                    if compact { 9.0 } else { 10.0 },
                                    400,
                                    if dirty { warning } else { palette.faint },
                                )
                                .test_id("pam-save-state-text")
                                .min_w(px(0.0))
                                .number_of_lines(1),
                            )
                    })
                })),
        )
        .child(
            view()
                .test_id("pam-editor-command-group")
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap(px(command_gap))
                .child(hit_target(
                    editor_command(
                        palette,
                        tr(locale, "new_animation"),
                        PLUS,
                        false,
                        true,
                        move || state.new_document(),
                    )
                    .test_id("pam-new"),
                ))
                .child(dynamic(move || {
                    state.active.get().map(|tab| {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(command_gap))
                            .child(
                                view()
                                    .test_id("pam-editor-divider")
                                    .accessibility_elements_hidden(true)
                                    .w(px(1.0))
                                    .h(px(18.0))
                                    .mx(px(if compact { 2.0 } else { 4.0 }))
                                    .bg(rgb(palette.border)),
                            )
                            .child(hit_target(
                                editor_command(
                                    palette,
                                    tr(locale, "undo"),
                                    UNDO,
                                    false,
                                    true,
                                    move || state.edit(EditorTab::undo),
                                )
                                .test_id("pam-undo")
                                .disabled(move || {
                                    state.busy.get()
                                        || tab.model.with(|model| model.undo_stack.is_empty())
                                }),
                            ))
                            .child(hit_target(
                                editor_command(
                                    palette,
                                    tr(locale, "redo"),
                                    REDO,
                                    false,
                                    true,
                                    move || state.edit(EditorTab::redo),
                                )
                                .test_id("pam-redo")
                                .disabled(move || {
                                    state.busy.get()
                                        || tab.model.with(|model| model.redo_stack.is_empty())
                                }),
                            ))
                            .child(overlay_properties.then(|| {
                                hit_target(
                                    editor_command(
                                        palette,
                                        tr(locale, "properties"),
                                        EDITOR_PROPERTIES,
                                        false,
                                        true,
                                        move || state.properties.update(|open| *open = !*open),
                                    )
                                    .test_id("pam-properties-toggle")
                                    .accessibility_state(
                                        move || AccessibilityState {
                                            pressed: Some(if state.properties.get() {
                                                Checked::True
                                            } else {
                                                Checked::False
                                            }),
                                            ..AccessibilityState::default()
                                        },
                                    ),
                                )
                            }))
                            .child(hit_target(
                                editor_command(
                                    palette,
                                    tr(locale, "export_all_sprites"),
                                    IMAGES,
                                    false,
                                    compact,
                                    move || state.save(true, locale),
                                )
                                .disabled(move || {
                                    state.busy.get() || tab.model.with(|tab| tab.loaded_images == 0)
                                })
                                .test_id("pam-sprites-export"),
                            ))
                            .child(
                                hit_target(
                                    editor_command(
                                        palette,
                                        tr(locale, "save_pam"),
                                        SAVE,
                                        true,
                                        width < 300.0,
                                        move || state.save(false, locale),
                                    )
                                    .disabled(move || state.busy.get())
                                    .test_id("pam-save"),
                                )
                                .ml(px(6.0)),
                            )
                    })
                })),
        )
}

fn editor_command(
    palette: Palette,
    title: impl Into<SharedString>,
    glyph: &str,
    primary: bool,
    icon_only: bool,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    let foreground = if primary { 0xffffff } else { palette.ink };
    command_style::surface(button(title.clone(), run), palette, primary)
        .h(px(30.0))
        .min_w(px(30.0))
        .gap(px(6.0))
        .px(px(if icon_only {
            0.0
        } else if primary {
            12.0
        } else {
            10.0
        }))
        .flex_shrink_0()
        .rounded(px(8.0))
        .child(command_style::glyph(glyph, palette, primary, 14.0))
        .child((!icon_only).then(|| {
            label(title, 11.0, 750, foreground)
                .number_of_lines(1)
                .when(!primary, |s| {
                    s.group_hover_named(command_style::POINTER_GROUP, move |s| {
                        s.text_color(rgb(palette.accent_text))
                    })
                })
        }))
}

// The timeline and inspector share the shell's strong surface, distinct from
// the muted stage frame and the recessed input fields.
fn editor_surface(palette: Palette) -> u32 {
    if palette.dark {
        palette.control
    } else {
        palette.card
    }
}

fn pam_animation_selects(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
    let sprites =
        computed(move || {
            state.active.get().map_or_else(Vec::new, |tab| {
                tab.model.with(|model| {
                    model
                        .document
                        .pam
                        .main_sprite
                        .as_ref()
                        .map(|_| SelectItem::new("main", "MainSprite"))
                        .into_iter()
                        .chain(model.document.pam.sprite.iter().enumerate().map(
                            |(index, sprite)| {
                                SelectItem::new(
                                    index.to_string(),
                                    sprite
                                        .name
                                        .clone()
                                        .unwrap_or_else(|| format!("sprite_{index}")),
                                )
                            },
                        ))
                        .collect::<Vec<_>>()
                })
            })
        });
    let sprite = computed(move || {
        state.active.get().map(|tab| {
            tab.model.with(|model| match model.active_sprite {
                SpriteKey::Main => SharedString::from("main"),
                SpriteKey::Sprite(index) => SharedString::from(index.to_string()),
            })
        })
    });
    let labels = computed(move || {
        state.active.get().map_or_else(Vec::new, |tab| {
            tab.model.with(|model| {
                std::iter::once(SelectItem::new("all", tr(locale, "all_frames")))
                    .chain(
                        manual_frame_range(model).then(|| {
                            SelectItem::new("custom", tr(locale, "custom")).disabled(true)
                        }),
                    )
                    .chain(
                        model
                            .labels()
                            .into_iter()
                            .enumerate()
                            .map(|(index, label)| SelectItem::new(index.to_string(), label.name)),
                    )
                    .collect::<Vec<_>>()
            })
        })
    });
    let frame_label = computed(move || {
        state.active.get().map(|tab| {
            tab.model.with(|model| {
                model.selected_label.map_or_else(
                    || {
                        SharedString::from(if manual_frame_range(model) {
                            "custom"
                        } else {
                            "all"
                        })
                    },
                    |index| SharedString::from(index.to_string()),
                )
            })
        })
    });
    let sprite_name = tr(locale, "sprite");
    let label_name = tr(locale, "label");
    view()
        .gap(px(6.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .child(drawer::field(
            palette,
            sprite_name.clone(),
            drawer_select(
                palette,
                sprite_name,
                "pam-sprite-select",
                sprites,
                sprite,
                move || sprites.with(Vec::is_empty),
                move |key| {
                    if key == "main" {
                        state.select_sprite(SpriteKey::Main);
                    } else if let Ok(index) = key.parse() {
                        state.select_sprite(SpriteKey::Sprite(index));
                    }
                },
            ),
        ))
        .child(drawer::field(
            palette,
            label_name.clone(),
            drawer_select(
                palette,
                label_name,
                "pam-label-select",
                labels,
                frame_label,
                move || labels.with(Vec::is_empty),
                move |key| state.select_label(key.parse().ok()),
            ),
        ))
}

fn manual_frame_range(model: &EditorTab) -> bool {
    model.selected_label.is_none()
        && (model.frame_range.begin > 0
            || model.frame_range.end != model.frame_count().saturating_sub(1))
}

fn pam_special_layer_controls(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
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
    view()
        .gap(px(6.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .child(pam_special_layer_select(
            state,
            palette,
            locale,
            "plant_layer",
            "pam-plant-layer-select",
            |layers| &layers.plant_custom_layers,
        ))
        .child(pam_special_layer_select(
            state,
            palette,
            locale,
            "zombie_state",
            "pam-zombie-state-select",
            |layers| &layers.zombie_state_layers,
        ))
        .child(
            switch()
                .test_id("pam-ground-swatch")
                .accessibility_label(ground.clone())
                .h(px(32.0))
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap(px(8.0))
                .cursor(Cursor::Pointer)
                .track_style(move |style| {
                    style
                        .w(px(34.0))
                        .h(px(20.0))
                        .rounded_full()
                        .p(px(3.0))
                        .flex_row()
                        .bg(move || {
                            if swatch.get().1 {
                                rgb(palette.accent).alpha(1.0)
                            } else if palette.dark {
                                rgb(0x94a3b8).alpha(0.24)
                            } else {
                                rgb(0x334f4c).alpha(0.20)
                            }
                        })
                })
                .thumb_class("checked:ml-[14px]")
                .thumb_style(|style| {
                    style
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded_full()
                        .bg(rgb(0xffffff))
                        .shadow([BoxShadow {
                            offset_y: px(2.0),
                            blur: px(6.0),
                            color: rgb(0).alpha(0.20).into(),
                            ..Default::default()
                        }])
                })
                .checked(move || swatch.get().1)
                .disabled(move || !swatch.get().0)
                .disabled_style(|style| style.cursor(Cursor::Default))
                .on_change(move |&checked: &bool| state.set_ground_swatch(checked))
                .child(
                    label(ground, 11.0, 650, palette.ink)
                        .line_height(px(11.0))
                        .number_of_lines(1),
                ),
        )
}

fn pam_special_layer_select(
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
    drawer::field(
        palette,
        title.clone(),
        drawer_select(
            palette,
            title,
            id,
            items,
            selected,
            move || items.with(|items| items.len() <= 1),
            move |key| state.select_special_layer(indices, key.parse().ok()),
        ),
    )
}

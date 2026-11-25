use nsh_base::SelectItem;
use nsh_core::{Checked, prelude::*};
use pam_editor_core::{SpecialLayerIndices, SpriteKey};
use pam_tool::model::{EditorTab, Locale};

use crate::{
    i18n::pam as tr,
    ui::{Palette, button, card, icon, label},
};

use super::workspace::{PamTab, PamWorkspace};

mod controls;
mod export;
mod playback;
mod properties;
mod resources;
mod stage;
mod tabs;
mod timeline;

use controls::{pam_select, pam_select_field, styled_switch};
use timeline::timeline;

const PLUS: &str = "M12 5v14m-7-7h14";
const MINUS: &str = "M5 12h14";
const X: &str = "m6 6 12 12M18 6 6 18";
const FOLDER: &str =
    "M3 19h15a2 2 0 0 0 2-1.5l2-7H7l-2 7M3 19V6a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v2";
const UNDO: &str = "M3 9h12a5 5 0 1 1 0 10h-2M7 5 3 9l4 4";
const REDO: &str = "M21 9H9a5 5 0 1 0 0 10h2m6-14 4 4-4 4";
const SAVE: &str = "M4 3h13l4 4v13H3V3h1Zm3 0v6h9V3M7 20v-6h10v6";
const IMAGES: &str = "M7 3h14v14H7Zm-4 4v14h14m-7-8 3-4 4 5 2-2 2 2";
const ADJUST: &str = "M4 6h16m-16 6h16m-16 6h16M8 4v4m8 2v4m-6 2v4";
const CHEVRON_DOWN: &str = "m6 9 6 6 6-6";

pub(crate) fn pam_page(state: PamWorkspace, palette: Palette, width: f32, language: &str) -> View {
    let locale = if language.starts_with("zh") {
        Locale::ZhCn
    } else {
        Locale::En
    };
    let size = signal([0.0, 0.0]);
    let loaded = computed(move || state.active.get().is_some());
    let narrow = width <= 720.0;
    // These are content-width breakpoints, including when navigation takes
    // part of a wide window. The overlay's state is independent of docking.
    let dock_properties = width > 780.0;
    let roomy_properties = width > 1050.0;
    let docking_gap = if roomy_properties { 10.0 } else { 8.0 };
    let inset = if narrow {
        6.0
    } else if roomy_properties {
        26.0
    } else {
        10.0
    };
    let compact_transport = width <= 480.0;
    #[cfg(target_arch = "wasm32")]
    watch_drops(state);

    let page = view()
        .test_id("pam-workspace")
        .element_ref(&state.drawer.content_ref())
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .mx(px(if narrow { 0.0 } else { -12.0 }))
        .pl(move || state.drawer.content_padding(width, inset, 0.0))
        .pr(px(inset))
        .pt(px(if narrow { 2.0 } else { 4.0 }))
        .pb(px(if narrow { 1.0 } else { 10.0 }))
        .gap(px(8.0))
        .on_key_down(move |event: &KeyEvent| {
            if event.key.as_str() == "Escape" {
                if state.pending_close.get().is_some() {
                    state.pending_close.set(None);
                } else if state.resource_sheet.get().is_some() {
                    state.close_resource_sheet();
                } else if state.drawer.open.get() {
                    state.drawer.dismiss();
                } else {
                    state.properties.set(false);
                }
            }
        })
        .child(tabs::strip(state, palette, locale, width))
        .child(action_bar(state, palette, locale, width, !dock_properties))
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
                        .gap(move || px(if loaded.get() { 10.0 } else { 8.0 }))
                        .child(
                            card(palette, 17.0)
                                .test_id("pam-stage-card")
                                .flex_1()
                                .min_h(px(0.0))
                                .overflow_hidden()
                                .child(when(
                                    move || loaded.get(),
                                    move || stage::heading(state, palette, locale),
                                ))
                                .child(stage::surface(state, palette, locale, size, loaded))
                                .child(stage::status_bar(state, palette, locale, width)),
                        )
                        .child(when(
                            move || loaded.get(),
                            move || {
                                timeline(state, palette, locale, compact_transport).child(
                                    playback::transport(
                                        state,
                                        palette,
                                        locale,
                                        compact_transport,
                                        true,
                                    ),
                                )
                            },
                        ))
                        .child(when(
                            move || !loaded.get(),
                            move || playback::transport(state, palette, locale, narrow, false),
                        )),
                )
                .child(when(
                    move || loaded.get() && (dock_properties || state.properties.get()),
                    move || {
                        let panel = properties::panel(state, palette, locale, !dock_properties);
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
                                .shadow_lg()
                        }
                    },
                )),
        )
        .child(state.drawer.overlay(palette, width, move || {
            drawer_content(state, palette, locale, size)
        }))
        .child(resources::layer(state, palette, width, locale))
        .child(dynamic(move || {
            state
                .pending_close
                .get()
                .map(|tab| confirm_close(state, tab, palette, locale))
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
        .gap(px(5.0))
        .px(px(4.0))
        .flex_shrink_0()
        .items_center()
        .child(view().flex_1().min_w(px(0.0)).child(dynamic(move || {
            state.active.get().map(|tab| {
                let dirty = tab.model.with(EditorTab::is_dirty);
                let foreground = if dirty {
                    palette.warning
                } else {
                    palette.muted
                };
                view()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        view()
                            .w(px(5.0))
                            .h(px(5.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgb(if dirty { foreground } else { palette.accent })),
                    )
                    .child(
                        label(
                            tr(locale, if dirty { "unsaved" } else { "saved" }),
                            if compact { 9.0 } else { 10.0 },
                            500,
                            foreground,
                        )
                        .min_w(px(0.0))
                        .number_of_lines(1),
                    )
            })
        })))
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap(px(command_gap))
                .child(
                    editor_command(
                        palette,
                        tr(locale, "new_animation"),
                        PLUS,
                        false,
                        true,
                        move || state.new_document(),
                    )
                    .test_id("pam-new"),
                )
                .child(dynamic(move || {
                    state.active.get().map(|tab| {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(command_gap))
                            .child(
                                view()
                                    .w(px(1.0))
                                    .h(px(18.0))
                                    .mx(px(if compact { 2.0 } else { 4.0 }))
                                    .bg(rgb(palette.border)),
                            )
                            .child(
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
                            )
                            .child(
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
                            )
                            .child(overlay_properties.then(|| {
                                editor_command(
                                    palette,
                                    tr(locale, "properties"),
                                    ADJUST,
                                    false,
                                    true,
                                    move || state.properties.update(|open| *open = !*open),
                                )
                                .test_id("pam-properties-toggle")
                                .accessibility_state(move || AccessibilityState {
                                    pressed: Some(if state.properties.get() {
                                        Checked::True
                                    } else {
                                        Checked::False
                                    }),
                                    ..AccessibilityState::default()
                                })
                            }))
                            .child(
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
                            )
                            .child(
                                editor_command(
                                    palette,
                                    tr(locale, "save_pam"),
                                    SAVE,
                                    true,
                                    width < 300.0,
                                    move || state.save(false, locale),
                                )
                                .ml(px(6.0))
                                .disabled(move || state.busy.get())
                                .test_id("pam-save"),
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
    let accent = if palette.dark { 0x4dd2c5 } else { 0x007e72 };
    let foreground = if primary { 0xffffff } else { palette.ink };
    button(title.clone(), run)
        .focusable(true)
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
        .border_1()
        .border_color(rgb(if primary { accent } else { palette.border }))
        .bg(rgb(if primary { accent } else { palette.control }))
        .hover(|style| style.opacity(0.87))
        .disabled_style(|style| style.opacity(0.42))
        .child(icon(glyph, foreground, 14.0))
        .child((!icon_only).then(|| label(title, 11.0, 750, foreground).number_of_lines(1)))
}

fn action(
    palette: Palette,
    title: impl Into<SharedString>,
    glyph: &str,
    primary: bool,
    icon_only: bool,
    f: impl Fn() + 'static,
) -> View {
    let foreground = if primary { 0x062d2a } else { palette.ink };
    let title = title.into();
    button(title.clone(), f)
        .focusable(true)
        .h(px(32.0))
        .min_w(px(32.0))
        .flex_shrink_0()
        .px(px(if icon_only { 6.0 } else { 12.0 }))
        .rounded(px(if primary { 9.0 } else { 8.0 }))
        .border_1()
        .border_color(rgb(if primary {
            palette.accent
        } else {
            palette.border
        }))
        .bg(rgb(if primary {
            palette.accent
        } else {
            palette.control
        }))
        .hover(|style| style.opacity(0.87))
        .child(icon(glyph, foreground, 14.0))
        .child((!icon_only).then(|| label(title, 12.0, 660, foreground).number_of_lines(1)))
}

fn drawer_content(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    size: Signal<[f32; 2]>,
) -> View {
    let files = if locale == Locale::ZhCn {
        "加载文件"
    } else {
        "Load files"
    };
    let folder = if locale == Locale::ZhCn {
        "加载文件夹"
    } else {
        "Load folder"
    };
    view()
        .gap(px(8.0))
        .child(label(tr(locale, "animations"), 13.0, 700, palette.ink))
        .child(resources::triggers(state, palette, locale))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .child(
                    action(palette, files, FOLDER, true, false, move || {
                        state.open(false)
                    })
                    .disabled(move || state.busy.get())
                    .test_id("pam-load-files"),
                )
                .child(
                    action(palette, folder, FOLDER, false, false, move || {
                        state.open(true)
                    })
                    .disabled(move || state.busy.get()),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap(px(6.0))
                .child(
                    action(
                        palette,
                        tr(locale, "reset_view"),
                        ADJUST,
                        false,
                        false,
                        move || state.reset_view(),
                    )
                    .test_id("pam-reset-view"),
                )
                .child(action(
                    palette,
                    if locale == Locale::ZhCn {
                        "缩小"
                    } else {
                        "Zoom out"
                    },
                    MINUS,
                    false,
                    true,
                    move || {
                        let size = size.get();
                        state.zoom(size, size.map(|side| side / 2.0), 0.8);
                    },
                ))
                .child(
                    action(
                        palette,
                        if locale == Locale::ZhCn {
                            "放大"
                        } else {
                            "Zoom in"
                        },
                        PLUS,
                        false,
                        true,
                        move || {
                            let size = size.get();
                            state.zoom(size, size.map(|side| side / 2.0), 1.25);
                        },
                    )
                    .test_id("pam-zoom-in"),
                ),
        )
        .child(pam_animation_selects(state, palette, locale))
        .child(when(
            move || state.active.get().is_some(),
            move || pam_special_layer_controls(state, palette, locale),
        ))
        .child(export::controls(state, palette, locale))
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
        .child(pam_select_field(
            palette,
            sprite_name.clone(),
            pam_select(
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
        .child(pam_select_field(
            palette,
            label_name.clone(),
            pam_select(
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
            styled_switch(palette, tr(locale, "ground_swatch"))
                .checked(move || swatch.get().1)
                .disabled(move || !swatch.get().0)
                .disabled_style(|style| style.opacity(0.45))
                .on_change(move |&checked: &bool| state.set_ground_swatch(checked)),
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
    pam_select_field(
        palette,
        title.clone(),
        pam_select(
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

fn confirm_close(state: PamWorkspace, tab: PamTab, palette: Palette, locale: Locale) -> View {
    view()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .px(px(14.0))
        .bg(rgba(0x00000066))
        .child(
            card(palette, 22.0)
                .max_w(px(420.0))
                .p(px(20.0))
                .gap(px(14.0))
                .child(label(
                    tr(locale, "discard_question"),
                    15.0,
                    650,
                    palette.ink,
                ))
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .justify_end()
                        .child(action(
                            palette,
                            tr(locale, "cancel"),
                            X,
                            false,
                            false,
                            move || state.pending_close.set(None),
                        ))
                        .child(action(
                            palette,
                            tr(locale, "discard"),
                            X,
                            true,
                            false,
                            move || state.close(tab),
                        )),
                ),
        )
}

use nsh_base::{
    SelectItem, SelectValue, SliderValue, SwitchElement, checkbox, collapsible, input, popover,
    select, slider, switch,
};
use nsh_core::{
    Checked,
    overlay::{Align, Placement},
    prelude::*,
};
use pam_editor_core::{SpecialLayerIndices, SpriteKey};
use pam_tool::model::{EditorTab, Locale};

use crate::{
    i18n::{I18n, pam as tr},
    pam_stage,
    pam_workspace::{PamTab, PamWorkspace},
    ui::{Palette, button, card, icon, label},
};

mod export;
mod frame_source;
mod instance;
mod resources;
mod sprite;
mod stage_gesture;
mod stage_interaction;
mod tabs;
mod timeline;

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
const PLAY: &str = "M8 5v14l11-7Z";
const PAUSE: &str = "M8 5v14M16 5v14";
const PREV: &str = "M7 5v14m11-14-8 7 8 7Z";
const NEXT: &str = "M17 5v14M6 5l8 7-8 7Z";
const ADJUST: &str = "M4 6h16m-16 6h16m-16 6h16M8 4v4m8 2v4m-6 2v4";
const CHECK: &str = "m5 12 4 4L19 6";
const CHEVRON_DOWN: &str = "m6 9 6 6 6-6";
const CHEVRON_RIGHT: &str = "m9 6 6 6-6 6";
const PLAYBACK_FACTORS: [(&str, &str, f64); 7] = [
    ("0.25", "0.25x", 0.25),
    ("0.5", "0.5x", 0.5),
    ("1", "1x", 1.0),
    ("1.5", "1.5x", 1.5),
    ("2", "2x", 2.0),
    ("3", "3x", 3.0),
    ("4", "4x", 4.0),
];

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

    let page =
        view()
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
                                        move || stage_heading(state, palette, locale),
                                    ))
                                    .child(stage(state, palette, locale, size, loaded))
                                    .child(status_bar(state, palette, locale, width)),
                            )
                            .child(when(
                                move || loaded.get(),
                                move || {
                                    timeline(state, palette, locale, compact_transport).child(
                                        playback(state, palette, locale, compact_transport, true),
                                    )
                                },
                            ))
                            .child(when(
                                move || !loaded.get(),
                                move || playback(state, palette, locale, narrow, false),
                            )),
                    )
                    .child(when(
                        move || loaded.get() && (dock_properties || state.properties.get()),
                        move || {
                            let panel = properties_panel(state, palette, locale, !dock_properties);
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

fn stage_heading(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
    view()
        .test_id("pam-stage-heading")
        .flex_row()
        .h(px(34.0))
        .flex_shrink_0()
        .px(px(12.0))
        .items_center()
        .justify_between()
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(label(tr(locale, "stage"), 11.0, 700, palette.ink))
        .child(dynamic(move || {
            state.active.get().map(|tab| {
                let (size, fps) = tab
                    .model
                    .with(|tab| (tab.document.pam.size, tab.document.pam.frame_rate));
                label(
                    format!("{} × {} · {fps} FPS", size[0], size[1]),
                    11.0,
                    500,
                    palette.muted,
                )
            })
        }))
}

fn stage(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    size: Signal<[f32; 2]>,
    loaded: Memo<bool>,
) -> View {
    let gpu_status = signal(pam_stage::Status::Starting);
    // List regexes, export settings and saved status live on the same tab
    // as the animation. Only changes that affect the stage reach WGPU.
    let scene = computed(move || state.scene(palette.dark));
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .test_id("pam-stage")
        .on_layout(move |bounds: &Bounds<Points>| {
            let next = [bounds.size.width.0, bounds.size.height.0];
            #[cfg(target_arch = "wasm32")]
            if next != size.get() {
                drop(request_animation_frame(move |_| size.set(next)));
            }
            #[cfg(not(target_arch = "wasm32"))]
            size.set(next);
        })
        .child(when(
            move || !loaded.get(),
            move || {
                view()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .gap(px(9.0))
                    .child(
                        canvas(move || checkerboard(palette, size.get()))
                            .absolute()
                            .inset_0()
                            .pointer_events(PointerEvents::None),
                    )
                    .child(
                        card(palette, 19.0)
                            .w(px(56.0))
                            .h(px(56.0))
                            .items_center()
                            .justify_center()
                            .bg(rgb(palette.accent_soft))
                            .child(icon(FOLDER, palette.accent_text, 22.0)),
                    )
                    .child(label(tr(locale, "drop_title"), 17.0, 720, palette.ink).text_center())
                    .child(
                        label(tr(locale, "drop_subtitle"), 12.0, 500, palette.muted).text_center(),
                    )
                    .child(view().flex_row().gap(px(5.0)).children(
                        ["PAM", "JSON", "YAML", "TOML"].map(|name| {
                            card(palette, 9.0)
                                .px(px(11.0))
                                .py(px(6.0))
                                .bg(rgb(palette.control))
                                .child(label(name, 11.0, 660, palette.muted))
                        }),
                    ))
                    .child(
                        button(tr(locale, "load"), move || state.open(true))
                            .h(px(42.0))
                            .w(px(88.0))
                            .mt(px(3.0))
                            .rounded(px(14.0))
                            .bg(rgb(if palette.dark {
                                0x4dd2c5
                            } else {
                                palette.accent_text
                            }))
                            .shadow_sm()
                            .focusable(true)
                            .disabled(move || state.busy.get())
                            .test_id("pam-load-folder")
                            .child(icon(FOLDER, 0xffffff, 15.0))
                            .child(label(tr(locale, "load"), 12.0, 660, 0xffffff)),
                    )
            },
        ))
        .child(when(
            move || loaded.get(),
            move || state.stage.surface(move |_| scene.get(), size, gpu_status),
        ))
        .child(when(
            move || loaded.get(),
            move || {
                stage_interaction::input(state, size)
                    .child(dynamic(move || match gpu_status.get() {
                        pam_stage::Status::Starting => {
                            Some(label("WGPU…", 12.0, 600, palette.muted))
                        }
                        pam_stage::Status::Ready => None,
                        pam_stage::Status::Failed(error) => {
                            Some(label(error, 12.0, 600, palette.error))
                        }
                    }))
                    .child(when(
                        move || gpu_status.get() == pam_stage::Status::Ready,
                        move || {
                            view()
                                .test_id("pam-gpu-ready")
                                .w(px(1.0))
                                .h(px(1.0))
                                .pointer_events(PointerEvents::None)
                        },
                    ))
            },
        ))
        .child(when(
            move || state.drag_over.get(),
            move || {
                view()
                    .absolute()
                    .inset_0()
                    .bg(rgba((palette.accent_soft << 8) | 0xee))
                    .pointer_events(PointerEvents::None)
                    .items_center()
                    .justify_center()
                    .child(label(
                        tr(locale, "drop_title"),
                        17.0,
                        720,
                        palette.accent_text,
                    ))
            },
        ))
}

fn checkerboard(palette: Palette, [width, height]: [f32; 2]) -> Painter {
    let (a, b) = if palette.dark {
        (0x17191d, 0x202328)
    } else {
        (0xf8fafc, 0xe9eef1)
    };
    let step = 10;
    let columns = (width as u32).div_ceil(step);
    let rows = (height as u32).div_ceil(step);
    let mut painter = Painter::new()
        .fill_color(rgb(a))
        .fill_rect(0.0, 0.0, width, height)
        .fill_color(rgb(b));
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            painter = painter.fill_rect((column * step) as f32, (row * step) as f32, 10.0, 10.0);
        }
    }
    painter
}

fn status_bar(state: PamWorkspace, palette: Palette, locale: Locale, width: f32) -> View {
    let i18n = I18n::new(if locale == Locale::ZhCn { "zh" } else { "en" });
    view()
        .h(px(29.0))
        .flex_shrink_0()
        .px(px(10.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .overflow_hidden()
        .border_t_1()
        .border_color(rgb(palette.border))
        .test_id("pam-status")
        .child(dynamic(move || {
            let (message, foreground) = match (state.exporting(), state.status.get()) {
                (Some(format), _) => (
                    format!("{} · {format}", tr(locale, "exporting")),
                    palette.muted,
                ),
                _ if state.busy.get() => (tr(locale, "loading"), palette.muted),
                (_, Some((message, error))) => {
                    (message, if error { palette.error } else { palette.muted })
                }
                (_, None) => state.active.get().map_or_else(
                    || (tr(locale, "status_hint"), palette.muted),
                    |tab| {
                        tab.model.with(|tab| {
                            let loaded = tab.loaded_images;
                            let count = tab.document.pam.image.len();
                            let message = i18n.t_args(
                                "pam.stage_summary",
                                &[
                                    ("name", tab.display_name()),
                                    ("loaded", loaded.to_string()),
                                    ("images", count.to_string()),
                                    ("sprites", tab.document.pam.sprite.len().to_string()),
                                ],
                            );
                            (
                                message,
                                if loaded == count {
                                    palette.accent_text
                                } else {
                                    palette.warning
                                },
                            )
                        })
                    },
                ),
            };
            label(message, 10.0, 450, foreground)
                .test_id("pam-stage-message")
                .number_of_lines(1)
        }))
        .child(export::cancel(state, palette, locale, "pam-export-cancel"))
        .child((width > 640.0).then(|| {
            dynamic(move || {
                let tab = state.active.get()?;
                Some(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .flex_shrink_0()
                        .child(dynamic(move || {
                            state.cursor_world.get().map(|[x, y]| {
                                status_chip(
                                    palette,
                                    format!("x {x:.1}  y {y:.1}"),
                                    "pam-stage-coordinate",
                                )
                            })
                        }))
                        .child(dynamic(move || {
                            let [width, height] = tab.model.with(|tab| tab.export_size);
                            status_chip(
                                palette,
                                format!("{width} x {height}"),
                                "pam-export-dimensions",
                            )
                        }))
                        .child(dynamic(move || {
                            let zoom = tab.model.with(|tab| tab.zoom);
                            status_chip(
                                palette,
                                format!("{:.0}%", zoom * 100.0),
                                "pam-zoom-percentage",
                            )
                        })),
                )
            })
        }))
}

fn status_chip(palette: Palette, value: String, id: &'static str) -> Text {
    label(value, 9.0, 400, palette.accent_text)
        .font_family("monospace")
        .number_of_lines(1)
        .flex_shrink_0()
        .px(px(7.0))
        .py(px(4.0))
        .rounded(px(999.0))
        .bg(rgb(palette.accent_soft))
        .border_1()
        .border_color(rgb(palette.border))
        .test_id(id)
}

fn playback(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    narrow: bool,
    editor: bool,
) -> View {
    let range = move || {
        state
            .active
            .get()
            .map(|tab| tab.model.with(|tab| tab.frame_range))
    };
    let frame = move || state.active.get().map_or(0, |tab| tab.frame.get());
    let no_tab = move || state.active.get().is_none();
    let transport_button = move |button: View| {
        button.when(editor, |view| view.h(px(28.0)).min_w(px(28.0)).px(px(0.0)))
    };
    let transport = view()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .flex_shrink_0()
        .child(
            transport_button(action(
                palette,
                tr(locale, "previous_frame"),
                PREV,
                false,
                true,
                move || state.advance(-1, true),
            ))
            .disabled(no_tab)
            .test_id("pam-previous-frame"),
        )
        .child(dynamic(move || {
            let playing = state.playing.get();
            transport_button(action(
                palette,
                tr(locale, "play_pause"),
                if playing { PAUSE } else { PLAY },
                true,
                true,
                move || state.toggle_play(),
            ))
            .when(editor, |view| {
                view.bg(rgb(if palette.dark { 0x4dd2c5 } else { 0x007e72 }))
            })
            .disabled(no_tab)
            .accessibility_state(AccessibilityState {
                pressed: Some(if playing {
                    Checked::True
                } else {
                    Checked::False
                }),
                ..Default::default()
            })
            .test_id("pam-play")
        }))
        .child(
            transport_button(action(
                palette,
                tr(locale, "next_frame"),
                NEXT,
                false,
                true,
                move || state.advance(1, true),
            ))
            .disabled(no_tab)
            .test_id("pam-next-frame"),
        )
        .child(dynamic(move || {
            let max = state
                .active
                .get()
                .map_or(0, |tab| tab.model.with(EditorTab::frame_count));
            label(
                format!("{}/{max}", if max > 0 { frame() + 1 } else { 0 }),
                10.0,
                500,
                palette.muted,
            )
            .min_w(px(44.0))
            .text_center()
            .test_id("pam-frame-number")
        }));
    let scrubber = view()
        .flex_row()
        .flex_1()
        .min_w(px(0.0))
        .items_center()
        .gap(px(4.0))
        .child(
            view().flex_1().min_w(px(34.0)).child(
                slider()
                    .value(move || Some(SliderValue::Single(frame() as f64)))
                    .min(move || range().map_or(0.0, |range| range.begin as f64))
                    .max(move || range().map_or(0.0, |range| range.end as f64))
                    .disabled(no_tab)
                    .test_id("pam-frame-scrubber")
                    .accessibility_label(Some(SharedString::from(tr(locale, "timeline"))))
                    .track_style(|style| style.h(px(32.0)).px(px(8.0)).justify_center())
                    .indicator_style(|style| {
                        style
                            .h(px(7.0))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(rgb(palette.border))
                            .bg(rgb(palette.control_hover))
                    })
                    .range_style(|style| style.rounded(px(4.0)).bg(rgb(palette.accent)))
                    .thumb_style(|style| {
                        style
                            .w(px(14.0))
                            .h(px(14.0))
                            .rounded(px(7.0))
                            .bg(rgb(palette.accent))
                    })
                    .on_change(move |value: &SliderValue| state.seek(value.start() as usize)),
            ),
        )
        .child(
            number_field(
                palette,
                if locale == Locale::ZhCn {
                    "起始帧"
                } else {
                    "First frame"
                },
                move || range().map_or(0, |r| r.begin).to_string(),
                move |value| {
                    if let Ok(value) = value.parse() {
                        state.set_range(true, value)
                    }
                },
            )
            .when(editor, |field| {
                field.w(px(54.0)).h(px(40.0)).rounded(px(13.0))
            })
            .disabled(no_tab)
            .test_id("pam-frame-range-begin"),
        )
        .child(label("–", 11.0, 500, palette.muted))
        .child(
            number_field(
                palette,
                if locale == Locale::ZhCn {
                    "结束帧"
                } else {
                    "Last frame"
                },
                move || range().map_or(0, |r| r.end).to_string(),
                move |value| {
                    if let Ok(value) = value.parse() {
                        state.set_range(false, value)
                    }
                },
            )
            .when(editor, |field| {
                field.w(px(54.0)).h(px(40.0)).rounded(px(13.0))
            })
            .disabled(no_tab)
            .test_id("pam-frame-range-end"),
        );
    let transport_and_range = view()
        .when(!narrow, |view| view.flex_row().items_center())
        .min_w(px(0.0))
        .flex_1()
        .gap(px(if editor && !narrow { 12.0 } else { 6.0 }))
        .child(transport)
        .child(scrubber);

    if editor {
        let title = tr(locale, "playback_settings");
        view()
            .test_id("pam-playback-dock")
            .flex_row()
            .when(narrow, |view| view.items_end())
            .when(!narrow, |view| view.items_center())
            // Match the measured editor dock; wrapped compact transport
            // gets two rows without changing the stage on popup open.
            .min_h(px(if narrow { 91.0 } else { 57.0 }))
            .flex_shrink_0()
            .gap(px(if narrow { 5.0 } else { 12.0 }))
            .px(px(10.0))
            .py(px(8.0))
            .border_t_1()
            .border_color(rgb(palette.border))
            .child(transport_and_range)
            .child(
                popover()
                    .placement(Placement::Top)
                    .align(Align::End)
                    .offset(px(12.0))
                    .margin(px(8.0))
                    .trigger(
                        button(title.clone(), || {})
                            .test_id("pam-playback-settings")
                            .focusable(true)
                            .flex_shrink_0()
                            .h(px(25.0))
                            .px(px(6.0))
                            .gap(px(5.0))
                            .rounded(px(6.0))
                            .hover(move |style| style.bg(rgb(palette.accent_soft)))
                            .child(icon(ADJUST, palette.muted, 13.0))
                            .child(label(title, 10.0, 500, palette.muted).number_of_lines(1)),
                    )
                    .child(dynamic(move || {
                        card(palette, 12.0)
                            .w(px(254.0))
                            .p(px(12.0))
                            .shadow_lg()
                            .test_id("pam-playback-options")
                            .child(playback_options(state, palette, locale, true))
                    })),
            )
    } else {
        card(palette, 19.0)
            .test_id("pam-playback-dock")
            .flex_shrink_0()
            .p(px(7.0))
            .gap(px(6.0))
            .bg(rgb(palette.surface))
            .when(!narrow, |view| view.flex_row().items_center())
            .child(transport_and_range)
            .child(
                scroll()
                    .horizontal()
                    .h(px(36.0))
                    .scrollbar(false)
                    .child(playback_options(state, palette, locale, false)),
            )
    }
}

fn playback_options(state: PamWorkspace, palette: Palette, locale: Locale, stacked: bool) -> View {
    let speed = view()
        .flex_row()
        .gap(px(6.0))
        .items_center()
        .child(label(tr(locale, "speed"), 11.0, 500, palette.muted))
        .child(
            number_field(
                palette,
                "FPS",
                move || {
                    state
                        .active
                        .get()
                        .map_or(30, |tab| tab.model.with(|model| model.speed_fps))
                        .to_string()
                },
                move |value| {
                    if let Ok(value) = value.parse() {
                        state.set_speed(value)
                    }
                },
            )
            .disabled(move || state.active.get().is_none())
            .test_id("pam-playback-fps"),
        )
        .child(label("FPS", 11.0, 500, palette.muted))
        .child(playback_speed_select(state, palette, locale));
    type Setter = fn(PamWorkspace, bool);
    let controls: [(&str, &str, Signal<bool>, Setter); 5] = [
        (
            "loop",
            "pam-loop-toggle",
            state.loop_playback,
            PamWorkspace::set_loop,
        ),
        (
            "reverse",
            "pam-reverse-toggle",
            state.reverse,
            PamWorkspace::set_reverse,
        ),
        (
            "autoplay",
            "pam-autoplay-toggle",
            state.autoplay,
            PamWorkspace::set_autoplay,
        ),
        (
            "keep_speed",
            "pam-keep-speed-toggle",
            state.keep_speed,
            PamWorkspace::set_keep_speed,
        ),
        (
            "boundary",
            "pam-stage-boundary-toggle",
            state.boundary,
            PamWorkspace::set_boundary,
        ),
    ];
    view()
        .gap(px(6.0))
        .when(!stacked, |view| view.flex_row().items_center())
        .child(speed)
        .child(
            view()
                .gap(px(6.0))
                .when(!stacked, |view| view.flex_row().items_center())
                .children(controls.into_iter().map(|(key, id, checked, setter)| {
                    styled_switch(palette, tr(locale, key))
                        .checked(checked)
                        .on_change(move |&checked: &bool| setter(state, checked))
                        .test_id(id)
                        .when(stacked, |control| control.w_full().justify_between())
                })),
        )
}

fn playback_speed_select(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
    let speed = computed(move || {
        state.active.get().map(|tab| {
            tab.model.with(|model| {
                let base = model
                    .active_sprite_info()
                    .and_then(|sprite| sprite.frame_rate)
                    .unwrap_or(f64::from(model.document.pam.frame_rate));
                (base, model.speed_fps)
            })
        })
    });
    let items = computed(move || {
        // Custom describes a manually entered FPS; it is not a preset.
        std::iter::once(SelectItem::new("custom", tr(locale, "custom")).disabled(true))
            .chain(PLAYBACK_FACTORS.map(|(key, title, _)| SelectItem::new(key, title)))
            .collect::<Vec<_>>()
    });
    let selected = computed(move || {
        speed.get().map(|(base, fps)| {
            SharedString::from(
                PLAYBACK_FACTORS
                    .iter()
                    .find(|(_, _, factor)| (base * factor).round() as u32 == fps)
                    .map_or("custom", |(key, _, _)| *key),
            )
        })
    });
    view().w(px(65.0)).flex_shrink_0().child(pam_select(
        palette,
        tr(locale, "speed"),
        "pam-speed-select",
        items,
        selected,
        move || speed.get().is_none(),
        move |key| {
            if let Some((base, _)) = speed.get()
                && let Some((_, _, factor)) = PLAYBACK_FACTORS.iter().find(|(id, _, _)| *id == key)
            {
                state.set_speed((base * factor).round().clamp(1.0, 120.0) as u32);
            }
        },
    ))
}

fn styled_switch(palette: Palette, title: String) -> SwitchElement {
    switch()
        .accessibility_label(title.clone())
        // Switch places the track before its content; the PAM controls show
        // the label first without moving the thumb's direction inside it.
        .flex_row_reverse()
        .items_center()
        .justify_center()
        .cursor(Cursor::Pointer)
        .active(|style| style.opacity(0.75))
        .h(px(28.0))
        .px(px(7.0))
        .gap(px(5.0))
        .rounded(px(20.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .track_class(format!(
            "bg-[#{:06x}] checked:bg-[#{:06x}]",
            palette.border, palette.accent
        ))
        .track_style(|style| {
            style
                .w(px(28.0))
                .h(px(16.0))
                .rounded(px(8.0))
                .p(px(2.0))
                .flex_row()
        })
        .thumb_class("checked:ml-[12px]")
        .thumb_style(|style| {
            style
                .w(px(12.0))
                .h(px(12.0))
                .rounded(px(6.0))
                .bg(rgb(0xffffff))
        })
        .child(label(title, 11.0, 550, palette.ink).number_of_lines(1))
}

fn number_field(
    palette: Palette,
    title: impl Into<SharedString>,
    value: impl Fn() -> String + 'static,
    commit: impl Fn(&str) + 'static,
) -> Input {
    input()
        .value(value)
        .label(title.into())
        .w(px(48.0))
        .h(px(32.0))
        .rounded(px(10.0))
        .px(px(6.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.card))
        .text_color(rgb(palette.ink))
        .text_size(px(11.0))
        .on_submit(commit)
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

fn pam_select_field(palette: Palette, title: String, control: impl IntoElement) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(3.0))
        .child(label(title, 11.0, 600, palette.muted))
        .child(control)
}

fn pam_select(
    palette: Palette,
    title: String,
    id: &'static str,
    items: Memo<Vec<SelectItem>>,
    selected: Memo<Option<SharedString>>,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    select()
        .accessibility_label(title)
        .items(move || items.get())
        .value(move || SelectValue::from(selected.get()))
        .disabled(disabled)
        .cover(false)
        .offset(Points(4.0))
        .popup_style(move |style| {
            style
                .min_w(px(180.0))
                .max_h(px(280.0))
                .rounded(px(13.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.card))
                .shadow_lg()
        })
        .list_style(|style| style.p(px(5.0)))
        .item_class(format!(
            "focus:bg-[#{:06x}] selected:bg-[#{:06x}] disabled:opacity-[0.45]",
            palette.control_hover, palette.accent_soft,
        ))
        .item_style(move |style| {
            style
                .min_h(px(34.0))
                .justify_center()
                .px(px(9.0))
                .rounded(px(9.0))
                .text_color(rgb(palette.ink))
                .text_size(px(11.0))
        })
        .trigger(
            card(palette, 8.0)
                .test_id(id)
                .h(px(32.0))
                .min_w(px(0.0))
                .px(px(8.0))
                .gap(px(4.0))
                .flex_row()
                .items_center()
                .justify_between()
                .cursor(Cursor::Pointer)
                .bg(rgb(palette.control))
                .hover(move |style| style.bg(rgb(palette.control_hover)))
                .disabled_style(|style| style.opacity(0.45))
                .child(dynamic(move || {
                    let value = selected.get();
                    let title = items.with(|items| {
                        items
                            .iter()
                            .find(|item| value.as_ref() == Some(&item.value))
                            .map_or_else(|| SharedString::from("—"), |item| item.title.clone())
                    });
                    label(title, 11.0, 600, palette.ink)
                        .min_w(px(0.0))
                        .number_of_lines(1)
                }))
                .child(icon(CHEVRON_DOWN, palette.muted, 12.0)),
        )
        .on_change(move |value: &Option<SharedString>| {
            if let Some(value) = value.as_deref() {
                change(value);
            }
        })
}

fn properties_panel(state: PamWorkspace, palette: Palette, locale: Locale, overlay: bool) -> View {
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

/// Keep local text while typing, but commit a single document edit on Enter
/// or leaving the field. History stays document-based instead of per-key.
fn inspector_input(
    palette: Palette,
    title: impl Into<SharedString>,
    value: impl Fn() -> String + 'static,
    commit: impl Fn(&str) + 'static,
) -> Input {
    let draft = signal(None::<String>);
    let commit = stored(commit);
    let finish = move || {
        if let Some(text) = draft.get_untracked() {
            batch(|| {
                draft.set(None);
                commit.with(|commit| commit(&text));
            });
        }
    };
    input()
        .label(title.into())
        .value(move || draft.get().unwrap_or_else(&value))
        .on_change(move |text: &str| draft.set(Some(text.to_owned())))
        .on_submit(move |_: &str| finish())
        .on_blur(finish)
        .min_w(px(0.0))
        .h(px(30.0))
        .px(px(6.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.card))
        .text_color(rgb(palette.ink))
        .text_size(px(11.0))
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

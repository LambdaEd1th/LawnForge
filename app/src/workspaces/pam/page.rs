use crate::i18n::I18n;
use lawnforge_handoff::ToolKind;
use nsh_core::{LiveRegion, prelude::*};
use pam_tool::model::EditorTab;

use crate::ui::{Palette, button, icon, label, panels, studio};

use super::workspace::{PamTab, PamWorkspace};

mod close_confirmation;
mod command_style;
mod commands;
mod controls;
mod export;
mod playback;
mod properties;
mod resources;
mod scenes;
mod stage;
mod tabs;
mod timeline;

use command_style::hit_target;
use timeline::timeline;

const PLUS: &str = "M12 5v14m-7-7h14";
const MINUS: &str = "M5 12h14";
const X: &str = "m6 6 12 12M18 6 6 18";
use crate::ui::workspace::OPEN_FOLDER as FOLDER;
const UNDO: &str = "M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11";
const REDO: &str = "m15 14 5-5-5-5M20 9H9.5a5.5 5.5 0 0 0 0 11H13";
const IMAGES: &str = "M18 22H4a2 2 0 0 1-2-2V6m20 7-1.296-1.296a2.41 2.41 0 0 0-3.408 0L11 18M14 8a2 2 0 1 1-4 0 2 2 0 1 1 4 0ZM8 2h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2Z";
const EDITOR_PROPERTIES: &str = "M21 4h-7m-4 0H3m18 8h-9m-4 0H3m18 8h-5m-4 0H3M14 2v4m-6 4v4m8 4v4";

pub(crate) fn pam_page(
    state: PamWorkspace,
    palette: Palette,
    width: Memo<f32>,
    height: Memo<f32>,
    locale: I18n,
) -> View {
    let size = signal([0.0, 0.0]);
    let loaded = state.loaded;
    let narrow = computed(move || width.get() <= 720.0);
    let dock_properties = computed(move || width.get() > 780.0);
    let roomy_properties = computed(move || width.get() > 1050.0);
    let inset = move || if narrow.get() { 6.0 } else { 10.0 };
    let usable = computed(move || width.get() - 2.0 * inset());
    let compact_transport = computed(move || width.get() <= 520.0);
    let condensed = state.condensed;
    // Put the frame rail in the transport before it crowds out the stage.
    let floating_timeline = computed(move || {
        height.get()
            < if compact_transport.get() {
                680.0
            } else {
                640.0
            }
    });
    // Give short, wide windows an immediately usable stage. The expand
    // control can still restore all tools without leaving the current tab.
    let focus = state.stage_focus;
    // Overlay the stage gutter only where it is deep enough for the controls.
    let overlay_header = computed(move || {
        let minimum = if focus.get() { 320.0 } else { 390.0 };
        condensed.get()
            && height.get() >= minimum + if compact_transport.get() { 45.0 } else { 0.0 }
    });
    let scenes = computed(move || usable.get() >= 1140.0 && !condensed.get() && !focus.get());
    // Promote an explicitly opened sheet to a panel when the window grows.
    effect(move || {
        if scenes.get()
            && let Some(kind) = state.resource_sheet.get_untracked()
        {
            state.resource_sheet.set(None);
            state.resource_dock.set(Some(kind));
        }
    });
    let nav = panels::Panel::new("panels/pam-resources-width", 246.0, 500.0);
    let info = panels::Panel::new("panels/pam-details-width", 276.0, 550.0);
    let panes = panels::Layout::new(
        move || usable.get(),
        428.0,
        move || {
            (scenes.get() && (state.show_scenes.get() || state.resource_dock.get().is_some()))
                .then(|| nav.request(260.0))
        },
        move || {
            (dock_properties.get() && state.show_details.get() && !focus.get())
                .then(|| info.request(if roomy_properties.get() { 318.0 } else { 276.0 }))
        },
    );
    let left = panes.left(nav);
    let right = panes.right(info);
    let transport_width = computed(move || usable.get() - right.space());
    #[cfg(target_arch = "wasm32")]
    watch_drops(state);

    let page = view()
        .test_id("pam-workspace")
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .px(move || px(inset()))
        .pt(move || px(if narrow.get() { 2.0 } else { 4.0 }))
        .pb(move || px(if narrow.get() { 6.0 } else { 10.0 }))
        .style_when(
            move || loaded.get() && condensed.get(),
            |s| s.pt(px(2.0)).pb(px(6.0)),
        )
        .style_when(move || !loaded.get(), crate::ui::launch::frame)
        .gap(px(8.0))
        .on_key_down(move |event: &KeyEvent| {
            if event.key.as_str() == "Escape"
                && state.pending_close.get_untracked().is_none()
                && state.export_progress().is_none()
            {
                if focus.get_untracked() {
                    focus.set(false);
                } else if state
                    .resource(scenes.get_untracked())
                    .get_untracked()
                    .is_some()
                {
                    state.close_resource();
                } else if state.properties.get_untracked() {
                    state.properties.set(false);
                }
            }
        })
        .child(when(
            move || loaded.get() && !focus.get(),
            move || {
                const INLINE_WIDTH: f32 = 300.0;
                let combined =
                    computed(move || condensed.get() && usable.get() >= INLINE_WIDTH + 300.0);
                view()
                    .min_w(px(0.0))
                    .gap(px(8.0))
                    .flex_shrink_0()
                    .style_when(move || combined.get(), |s| s.flex_row().items_center())
                    .child(dynamic(move || {
                        let inline = combined.get();
                        let span = if inline {
                            usable.get() - INLINE_WIDTH - 8.0
                        } else {
                            usable.get()
                        };
                        tabs::strip(state, palette, locale, span)
                            .when(inline, |s| s.flex_1().min_w(px(0.0)))
                    }))
                    .child(dynamic(move || {
                        if combined.get() {
                            commands::bar(
                                state,
                                palette,
                                locale,
                                INLINE_WIDTH,
                                INLINE_WIDTH,
                                !dock_properties.get(),
                                scenes,
                            )
                            .w(px(INLINE_WIDTH))
                            .h(px(42.0))
                        } else {
                            commands::bar(
                                state,
                                palette,
                                locale,
                                width.get(),
                                usable.get(),
                                !dock_properties.get(),
                                scenes,
                            )
                        }
                    }))
            },
        ))
        .child(when(
            move || !loaded.get(),
            move || empty(state, palette, locale),
        ))
        .child(when(
            move || loaded.get(),
            move || {
                view()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .min_w(px(0.0))
                    .flex_row()
                    .child(
                        view()
                            .flex_1()
                            .min_h(px(0.0))
                            .min_w(px(0.0))
                            .gap(move || px(if condensed.get() { 6.0 } else { 10.0 }))
                            .child(
                                view()
                                    .min_h(px(0.0))
                                    .min_w(px(0.0))
                                    .flex_1()
                                    .flex_row()
                                    .child(when(
                                        move || scenes.get(),
                                        move || {
                                            left.dock(dynamic(move || {
                                                match state.resource_dock.get() {
                                                    Some(kind) => resources::dock(
                                                        state, palette, locale, kind,
                                                    ),
                                                    None => {
                                                        scenes::panel(state, palette, locale, None)
                                                            .flex_1()
                                                    }
                                                }
                                            }))
                                        },
                                    ))
                                    .child(left.divider(palette, "pam-resources-splitter"))
                                    .child(
                                        studio::surface(palette)
                                            .test_id("pam-stage-card")
                                            .relative()
                                            .flex_1()
                                            .overflow_hidden()
                                            .child(
                                                stage::heading(
                                                    state, palette, locale, size, focus, scenes,
                                                )
                                                .style_when(
                                                    move || condensed.get(),
                                                    |s| s.h(px(40.0)),
                                                )
                                                .style_when(
                                                    move || overlay_header.get(),
                                                    move |s| {
                                                        s.absolute()
                                                            .top_0()
                                                            .left_0()
                                                            .right_0()
                                                            .z_index(4)
                                                            .bg(rgb(palette.tool_surface()))
                                                    },
                                                ),
                                            )
                                            .child(
                                                stage::surface(state, palette, locale, size)
                                                    .style_when(
                                                        move || overlay_header.get(),
                                                        // Leave the top boundary handle below the floating controls.
                                                        |s| s.mt(px(12.0)),
                                                    ),
                                            )
                                            .child(
                                                stage::status_bar(state, palette, locale, width)
                                                    .style_when(
                                                        move || focus.get() || condensed.get(),
                                                        |s| s.hidden(),
                                                    ),
                                            ),
                                    ),
                            )
                            .child(
                                studio::surface(palette)
                                    .test_id("pam-timeline-card")
                                    .flex_shrink_0()
                                    .child(when(
                                        move || !floating_timeline.get(),
                                        move || {
                                            dynamic(move || {
                                                timeline(
                                                    state,
                                                    palette,
                                                    locale,
                                                    compact_transport.get(),
                                                )
                                                .style_when(move || focus.get(), |s| s.hidden())
                                            })
                                        },
                                    ))
                                    .child(playback::transport(
                                        state,
                                        palette,
                                        locale,
                                        transport_width,
                                        floating_timeline,
                                    )),
                            ),
                    )
                    .child(right.divider(palette, "pam-inspector-splitter"))
                    .child(when(
                        move || dock_properties.get() || state.properties.get(),
                        move || {
                            dynamic(move || {
                                let panel = properties::panel(
                                    state,
                                    palette,
                                    locale,
                                    !dock_properties.get(),
                                    roomy_properties,
                                );
                                if dock_properties.get() {
                                    right.dock(panel.flex_1())
                                } else {
                                    panel
                                        .absolute()
                                        .top_0()
                                        .right_0()
                                        .bottom_0()
                                        .w(px(300.0))
                                        .max_w(percentage(1.0))
                                        .z_index(30)
                                        .shadow(crate::ui::workspace::document_shadow(palette.dark))
                                }
                            })
                        },
                    ))
            },
        ))
        .child(when(
            move || loaded.get() && !scenes.get() && !focus.get(),
            move || resources::layer(state, palette, width, locale),
        ))
        .child(export::progress(state, palette, locale, width))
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

fn empty(state: PamWorkspace, palette: Palette, locale: I18n) -> View {
    use crate::ui::{launch, workspace::FILE};
    let busy = move || state.busy.get();
    let actions = launch::actions()
        .test_id("pam-empty-actions")
        .child(
            launch::action(
                palette,
                nsh_core::t!("desk-folder"),
                Some(FOLDER),
                true,
                move || state.open(true),
            )
            .test_id("pam-load-folder")
            .disabled(busy),
        )
        .child(
            launch::action(
                palette,
                nsh_core::t!("desk-open"),
                Some(FILE),
                false,
                move || state.open(false),
            )
            .test_id("pam-start-open")
            .disabled(busy),
        )
        .child(
            launch::action(
                palette,
                nsh_core::t!("studio-pam-new"),
                Some(PLUS),
                false,
                move || state.new_document(),
            )
            .test_id("pam-new")
            .disabled(busy),
        );
    let content = view()
        .child(
            launch::title(palette, nsh_core::t!("studio-pam-launch"))
                .test_id("pam-empty-stage-title"),
        )
        .child(
            launch::description(palette, nsh_core::t!("studio-pam-intro"))
                .test_id("pam-empty-stage-subtitle"),
        )
        .child(actions)
        .child(
            launch::note(palette, nsh_core::t!("studio-pam-formats")).test_id("pam-empty-formats"),
        )
        .child(dynamic(move || {
            let (message, ink, role) = if busy() {
                (
                    locale.pam("loading"),
                    palette.muted,
                    AccessibilityRole::Summary,
                )
            } else {
                let (message, true) = state.status.get()? else {
                    return None;
                };
                (message, palette.error, AccessibilityRole::Alert)
            };
            Some(
                label(message, 13.0, 550, ink)
                    .test_id("pam-launch-feedback")
                    .w_full()
                    .role(role)
                    .accessibility_live_region(|| LiveRegion::Polite),
            )
        }));
    view()
        .test_id("pam-empty")
        .flex_1()
        .min_h(px(0.0))
        .relative()
        .child(launch::landing(
            palette,
            ToolKind::Pam,
            "pam-empty-stage-icon",
            content,
        ))
        .child(drop_overlay(state, palette, locale))
}

fn drop_overlay(state: PamWorkspace, palette: Palette, locale: I18n) -> impl IntoElement {
    when(
        move || state.drag_over.get(),
        move || crate::ui::workspace::drop_indicator(palette, locale.pam("drop_title")),
    )
}

#[cfg(target_arch = "wasm32")]
fn watch_drops(state: PamWorkspace) {
    use crate::platform::files::web::{FileDrag, drops};
    use futures_util::StreamExt;
    state.drag_over.set(false);
    if let Ok(mut incoming) = drops("pam-workspace", true) {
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

fn editor_command(
    palette: Palette,
    title: impl Into<SharedString>,
    glyph: &str,
    primary: bool,
    icon_only: bool,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    let foreground = if primary {
        Palette::ON_ACCENT
    } else {
        palette.ink
    };
    command_style::surface(button(title.clone(), run), palette, primary)
        .tooltip(crate::ui::tooltip(title.clone()))
        .h(px(38.0))
        .min_w(px(38.0))
        .gap(px(6.0))
        .px(px(if icon_only {
            0.0
        } else if primary {
            12.0
        } else {
            10.0
        }))
        .flex_shrink_0()
        .rounded_full()
        .child(command_style::glyph(glyph, palette, primary, 17.0))
        .child((!icon_only).then(|| {
            label(title, 13.0, 620, foreground)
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
fn manual_frame_range(model: &EditorTab) -> bool {
    model.selected_label.is_none()
        && (model.frame_range.begin > 0
            || model.frame_range.end != model.frame_count().saturating_sub(1))
}

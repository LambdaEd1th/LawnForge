//! Legacy RTON toolbar chrome, with NSH Select and Switch handling input.

use nsh_base::{
    EditorCommand, OpenChangeReason, SelectEntry, SelectEvent, SelectItem, SelectValue,
    SwitchElement, switch,
};
use nsh_core::prelude::*;
use rton_editor_core::{TextFormat, WorkerEditorMode};
use rton_tool::file_paths;

use super::{FORMATS, find::TextFind};
use crate::{
    i18n::RtonI18n as I18n,
    ui::{
        Palette, button, icon_with_stroke, label,
        select::{SelectAppearance, select_caret, select_control, select_trigger_frame},
    },
    workspaces::rton::workspace::{RtonWorkspace, mode_name, text_mode},
};

const MODES: [WorkerEditorMode; 4] = [
    WorkerEditorMode::RtonHex,
    WorkerEditorMode::Json,
    WorkerEditorMode::Yaml,
    WorkerEditorMode::Toml,
];
const FILE_LIST: &str = "M4 6h16M4 12h16M4 18h16";
const INSPECTOR: &str =
    "M3 5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2ZM15 3v18";
const OPEN: &str =
    "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Zm0 0v6h6M12 18v-7m-3 3 3-3 3 3";
const FOLDER: &str =
    "M3 19h15a2 2 0 0 0 2-1.5l2-7H7l-2 7M3 19V6a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v2";
const UNDO: &str = "M9 14 4 9l5-5M4 9h9a6 6 0 0 1 0 12";
const REDO: &str = "m15 14 5-5-5-5m5 5h-9a6 6 0 0 0 0 12";
const FILE_TEXT: &str =
    "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Zm0 0v6h6M8 13h8m-8 4h8";
const FILE_JSON: &str = "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Zm0 0v6h6M10 11H9v3l-1 1 1 1v3h1m4-8h1v3l1 1-1 1v3h-1";
const VALIDATE: &str = "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0ZM9 12l2 2 4-4";
const DOWNLOAD: &str = "M12 3v12m-5-5 5 5 5-5M4 16v4a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-4";
const SAVE: &str =
    "M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h12l4 4v12a2 2 0 0 1-2 2ZM7 3v6h10V3M7 21v-8h10v8";

pub(super) fn content(
    state: RtonWorkspace,
    palette: Palette,
    i18n: I18n,
    host_width: f32,
    text_find: TextFind,
) -> View {
    let no_tab = move || {
        state.busy.get()
            || state
                .active
                .get()
                .is_none_or(|tab| tab.opening_mode().is_some())
    };
    view()
        .gap(px(8.0))
        .child(lead(state, palette, i18n, host_width > 1040.0))
        .child(
            group(palette, "file", i18n.t("toolbar-group-file"))
                .child(
                    command(palette, i18n.t("toolbar-open"), OPEN, true, move || {
                        state.choose(false, i18n)
                    })
                    .test_id("rton-open")
                    .disabled(move || state.busy.get()),
                )
                .child(
                    command(
                        palette,
                        i18n.t("toolbar-folder"),
                        FOLDER,
                        false,
                        move || state.choose(true, i18n),
                    )
                    .disabled(move || state.busy.get()),
                )
                .child(dynamic(move || {
                    label(file_name(state, i18n), 13.0, 650, palette.ink)
                        .min_w(px(96.0))
                        .max_w(px(320.0))
                        .px(px(4.0))
                        .flex_grow(1.0)
                        .number_of_lines(1)
                })),
        )
        .child(
            group(palette, "edit", i18n.t("toolbar-group-edit"))
                .child(
                    command(palette, i18n.t("toolbar-undo"), UNDO, false, move || {
                        if let Some(tab) = state.active.get() {
                            tab.command(EditorCommand::Undo);
                        }
                    })
                    .test_id("rton-undo")
                    .disabled(move || state.active.get().is_none_or(|tab| !tab.undo.get())),
                )
                .child(
                    command(palette, i18n.t("toolbar-redo"), REDO, false, move || {
                        if let Some(tab) = state.active.get() {
                            tab.command(EditorCommand::Redo);
                        }
                    })
                    .test_id("rton-redo")
                    .disabled(move || state.active.get().is_none_or(|tab| !tab.redo.get())),
                ),
        )
        .child(
            group(palette, "text-export", i18n.t("toolbar-group-text-export")).children(
                FORMATS.map(|format| {
                    let glyph = if format == TextFormat::Json {
                        FILE_JSON
                    } else {
                        FILE_TEXT
                    };
                    command(palette, format.label(), glyph, false, move || {
                        state.save(Some(text_mode(format)), i18n);
                    })
                    .test_id(&format!("rton-export-{}", format.extension()))
                    .disabled(no_tab)
                }),
            ),
        )
        .child(
            group(palette, "rton-export", i18n.t("toolbar-group-rton-export"))
                .child(
                    setting(
                        palette,
                        i18n.t("toolbar-compact"),
                        move || state.compact.get(),
                        move |_| state.toggle_compact(i18n),
                    )
                    .test_id("rton-compact")
                    .disabled(no_tab),
                )
                .child(
                    setting(
                        palette,
                        i18n.t("toolbar-encrypted"),
                        move || state.encrypted.get(),
                        move |checked| state.encrypted.set(checked),
                    )
                    .test_id("rton-encrypted")
                    .disabled(no_tab),
                )
                .child(
                    command(
                        palette,
                        i18n.t("toolbar-validate"),
                        VALIDATE,
                        false,
                        move || state.validate(i18n),
                    )
                    .disabled(no_tab),
                )
                .child(
                    command(palette, "RTON", DOWNLOAD, true, move || {
                        state.save(Some(WorkerEditorMode::RtonHex), i18n)
                    })
                    .test_id("rton-export-binary")
                    .disabled(no_tab),
                ),
        )
        .child(
            group(palette, "preferences", i18n.t("toolbar-group-preferences"))
                .child(
                    setting(
                        palette,
                        i18n.t("toolbar-wrap"),
                        move || state.wrap.get(),
                        move |_| state.toggle_wrap(),
                    )
                    .test_id("rton-wrap"),
                )
                .child(
                    setting(
                        palette,
                        i18n.t("toolbar-search"),
                        move || state.search_open.get(),
                        move |checked| {
                            // Let the user reach the search field behind the
                            // drawer, even when its narrow host is modal.
                            batch(|| {
                                state.drawer.open.set(false);
                                if checked {
                                    text_find.show(state);
                                } else {
                                    text_find.close(state);
                                }
                            });
                        },
                    )
                    .test_id("rton-find")
                    .disabled(no_tab),
                ),
        )
        .child(footer(state, palette, i18n, no_tab))
}

fn file_name(state: RtonWorkspace, i18n: I18n) -> String {
    state.active.get().map_or_else(
        || i18n.t("common-no-file"),
        |tab| file_paths::leaf_display_name(&tab.name.get()),
    )
}

fn lead(state: RtonWorkspace, palette: Palette, i18n: I18n, show_name: bool) -> View {
    view()
        .test_id("rton-drawer-lead")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(8.0))
        .child(
            pill(
                palette,
                i18n.t("file-list-title"),
                FILE_LIST,
                Pill::Ghost,
                move || {
                    state.drawer.open.set(false);
                    state.files_open.set(true);
                },
            )
            .test_id("rton-drawer-files"),
        )
        .child(mode_select(state, palette, i18n))
        .child(show_name.then(|| {
            view()
                .h(px(34.0))
                .flex_row()
                .items_center()
                .max_w(px(240.0))
                .min_w(px(0.0))
                .px(px(11.0))
                .gap(px(8.0))
                .rounded_full()
                .border_1()
                .border_color(rgba((palette.accent << 8) | 0x3b))
                .bg(rgb(palette.accent_soft))
                .child(view().size(px(7.0)).rounded_full().bg(rgb(palette.accent)))
                .child(dynamic(move || {
                    label(file_name(state, i18n), 11.0, 700, palette.accent_text)
                        .min_w(px(0.0))
                        .number_of_lines(1)
                }))
        }))
        .child(
            pill(
                palette,
                i18n.t("panel-inspector-tabs"),
                INSPECTOR,
                Pill::Ghost,
                move || {
                    state.index_open.set(true);
                    state.drawer.open.set(false);
                },
            )
            .test_id("rton-inspector")
            .disabled(move || {
                state.busy.get()
                    || state
                        .active
                        .get()
                        .is_none_or(|tab| tab.opening_mode().is_some())
            }),
        )
}

fn group(palette: Palette, id: &'static str, title: String) -> View {
    view()
        .test_id(&format!("rton-drawer-group-{id}"))
        .role(AccessibilityRole::Group)
        .label(title)
        .min_h(px(58.0))
        .min_w(px(0.0))
        .flex_row()
        .flex_wrap()
        .items_center()
        .content_center()
        .gap_x(px(6.0))
        .gap_y(px(8.0))
        .p(px(10.0))
        .rounded(px(17.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgba((palette.control << 8) | 0xc7))
}

fn command(
    palette: Palette,
    title: impl Into<SharedString>,
    glyph: &'static str,
    primary: bool,
    run: impl Fn() + 'static,
) -> View {
    pill(
        palette,
        title,
        glyph,
        if primary {
            Pill::Primary
        } else {
            Pill::Secondary
        },
        run,
    )
}

#[derive(Clone, Copy)]
enum Pill {
    Primary,
    Secondary,
    Ghost,
}

fn pill(
    palette: Palette,
    title: impl Into<SharedString>,
    glyph: &'static str,
    kind: Pill,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    let primary = matches!(kind, Pill::Primary);
    let ghost = matches!(kind, Pill::Ghost);
    let ink = match kind {
        Pill::Primary => 0xffffff,
        Pill::Secondary => palette.ink,
        Pill::Ghost => palette.muted,
    };
    let action = button(title.clone(), run)
        .focusable(true)
        .h(px(if ghost { 36.0 } else { 34.0 }))
        .min_w(px(0.0))
        .flex_shrink_0()
        .px(px(if ghost { 10.0 } else { 11.0 }))
        .gap(px(6.0))
        .rounded_full()
        .border_1()
        .border_color(rgb(if primary { 0x51d4c6 } else { palette.border }))
        .bg(match kind {
            Pill::Primary => rgb(0x50d3c5),
            Pill::Secondary => rgb(palette.control),
            Pill::Ghost => rgba(0),
        })
        .hover(move |style| {
            style.bg(rgb(if primary {
                palette.accent
            } else {
                palette.control_hover
            }))
        })
        .focus_visible(move |style| {
            style
                .inset_ring(px(2.0))
                .inset_ring_color(rgb(palette.accent))
        })
        .disabled_style(|style| style.opacity(0.46).cursor(Cursor::Default))
        .child(
            view()
                .w(px(if ghost { 16.0 } else { 14.0 }))
                .h(px(16.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .child(icon_with_stroke(glyph, ink, 16.0, 2.0).flex_shrink_0()),
        )
        .child(label(title, 11.0, 650, ink).number_of_lines(1));
    if primary {
        action.shadow([BoxShadow {
            offset_y: px(8.0),
            blur: px(24.0),
            color: rgba((palette.accent << 8) | 0x47).into(),
            ..Default::default()
        }])
    } else {
        action
    }
}

fn setting(
    palette: Palette,
    title: String,
    checked: impl Fn() -> bool + Copy + 'static,
    change: impl Fn(bool) + 'static,
) -> SwitchElement {
    let off: u32 = if palette.dark { 0x94a3b83d } else { 0x334f4c33 };
    switch()
        .checked(checked)
        .on_change(move |checked: &bool| change(*checked))
        .accessibility_label(title.clone())
        // The stock switch emits its track first; visually place the label
        // first without reversing the thumb's travel inside the track.
        .flex_row_reverse()
        .items_center()
        .h(px(32.0))
        .gap(px(7.0))
        .flex_shrink_0()
        .cursor(Cursor::Pointer)
        .rounded(px(5.0))
        .focus_visible(move |style| {
            style
                .inset_ring(px(2.0))
                .inset_ring_color(rgb(palette.accent))
        })
        .disabled_style(|style| style.opacity(0.46).cursor(Cursor::Default))
        .track_class(format!(
            "bg-[#{off:08x}] checked:bg-[#{:06x}] transition-colors duration-[160ms]",
            palette.accent
        ))
        .track_style(|style| style.w(px(34.0)).h(px(20.0)).p(px(3.0)).rounded_full())
        .thumb_class("transition-transform duration-[180ms] checked:translate-x-[14px]")
        .thumb_style(|style| {
            style
                .size(px(14.0))
                .rounded_full()
                .bg(rgb(0xffffff))
                .shadow([BoxShadow {
                    offset_y: px(2.0),
                    blur: px(6.0),
                    color: rgba(0x00000033).into(),
                    ..Default::default()
                }])
        })
        .child(label(title, 11.0, 650, palette.ink).number_of_lines(1))
}

fn mode_badge(palette: Palette, title: &str) -> View {
    let mark = match title {
        "JSON" => "J",
        "YAML" => "Y",
        "TOML" => "T",
        _ => "R",
    };
    view()
        .size(px(20.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(7.0))
        .bg(rgb(palette.accent_soft))
        .accessibility_elements_hidden(true)
        .child(label(mark, 10.0, 850, palette.accent_text))
}

fn mode_select(state: RtonWorkspace, palette: Palette, i18n: I18n) -> impl IntoElement {
    let indicated = move || state.indicated_mode().unwrap_or(WorkerEditorMode::RtonHex);
    let changed = stored(false);
    let open = signal(false);
    let trigger_fill = move || {
        rgb(if open.get() {
            palette.accent_soft
        } else {
            palette.control
        })
    };
    let trigger_border = move || {
        if open.get() {
            rgba((palette.accent << 8) | 0x47)
        } else {
            rgb(palette.border)
        }
    };
    select_control(palette)
        .accessibility_label(i18n.t("toolbar-group-format"))
        .items(
            MODES
                .map(|mode| SelectItem::new(mode_name(mode), mode_name(mode)))
                .to_vec(),
        )
        .value(move || SelectValue::from(Some(SharedString::from(mode_name(indicated())))))
        .disabled(move || state.busy.get())
        .align(Align::Start)
        .offset(px(8.0))
        .popup_class("")
        .popup_style(move |style| {
            let (border, edge, middle, deep) = if palette.dark {
                (0xdddfe21f, 0xffffff14, 0x00000059, 0x00000073)
            } else {
                (0xdddfe2e6, 0x141a260f, 0x141a261a, 0x141a2638)
            };
            style
                .w(px(130.0))
                .min_w(px(130.0))
                .rounded(px(17.0))
                .border_1()
                .border_color(rgba(border))
                .bg(rgba((palette.card << 8) | 0xb1))
                .backdrop_blur(px(24.0))
                .backdrop_saturate(1.9)
                .shadow([
                    BoxShadow { spread: px(1.0), color: rgba(edge).into(), ..Default::default() },
                    BoxShadow { offset_y: px(4.0), blur: px(8.0), spread: px(-2.0), color: rgba(middle).into(), ..Default::default() },
                    BoxShadow { offset_y: px(16.0), blur: px(32.0), spread: px(-10.0), color: rgba(deep).into(), ..Default::default() },
                ])
                .transition()
                .duration(160.0)
                .ease_bezier(0.38, 1.21, 0.22, 1.0)
        })
        // Each virtual option is a 39px slot around the old 36px pill.
        // Stretch the SDK's render-item wrapper across the option's width.
        .list_style(|style| style.px(px(5.0)).py(px(3.5)).max_h(px(280.0)))
        .item_class("group")
        .item_style(|style| {
            style
                .h(px(39.0))
                .flex_col()
                .items_stretch()
                .pt(px(1.0))
                .cursor(Cursor::Pointer)
        })
        .render_item(move |entry: &SelectEntry| {
            view()
                .test_id("rton-mode-option-pill")
                .w_full()
                .h(px(36.0))
                .flex_row()
                .items_center()
                .px(px(9.0))
                .gap(px(9.0))
                .rounded_full()
                .app_class(format!(
                    "group-hover:bg-[#{0:06x}] group-focus:bg-[#{0:06x}] group-selected:bg-[#{0:06x}]",
                    palette.accent_soft
                ))
                .child(mode_badge(palette, entry.title.as_ref()))
                .child(
                    text(entry.title.clone())
                        .text_size(px(11.0))
                        .line_height(px(11.0))
                        .font_weight(FontWeight(650))
                        .app_class(format!(
                            "text-[#{:06x}] group-hover:text-[#{highlight:06x}] group-focus:text-[#{highlight:06x}] group-selected:text-[#{highlight:06x}]",
                            palette.ink,
                            highlight = palette.accent_text,
                        )),
                )
        })
        .popup_starting_style(|style| style.opacity(0.0).translate_y(px(-5.0)).scale(0.98))
        .popup_ending_style(|style| {
            style
                .opacity(0.0)
                .transition_opacity()
                .duration(150.0)
                .ease_bezier(0.25, 0.1, 0.25, 1.0)
        })
        .trigger(
            select_trigger_frame(palette, SelectAppearance::Form)
                .test_id("rton-mode-select")
                .w(px(110.0))
                .h(px(36.0))
                .rounded_full()
                .bg(trigger_fill)
                .border_color(trigger_border)
                .hover(move |style| style.bg(trigger_fill).border_color(trigger_border))
                .child(dynamic(move || {
                    let title = mode_name(indicated());
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .child(mode_badge(palette, title))
                        .child(label(title, 11.0, 800, palette.ink))
                }))
                .child(select_caret(palette)),
        )
        .on_change(move |selection: &Option<SharedString>| {
            if let Some(mode) = MODES
                .into_iter()
                .find(|mode| selection.as_deref() == Some(mode_name(*mode)))
            {
                changed.replace(true);
                state.switch(mode, i18n);
            }
        })
        .on_open_change(move |event: &SelectEvent| {
            let SelectEvent::OpenChange(next, reason) = event else {
                return;
            };
            open.set(*next);
            if *next {
                changed.replace(false);
            } else if *reason == OpenChangeReason::Select && !changed.replace(false) {
                // Selecting the current mode still saves the preference and
                // supersedes a pending mode-on-open conversion.
                state.switch(untracked(indicated), i18n);
            }
        })
}

fn footer(
    state: RtonWorkspace,
    palette: Palette,
    i18n: I18n,
    no_tab: impl Fn() -> bool + Copy + 'static,
) -> View {
    view()
        .pt(px(7.0))
        .gap(px(4.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(dynamic(move || {
                    let (message, error) = state
                        .status
                        .get()
                        .unwrap_or_else(|| (i18n.t("status-ready"), false));
                    label(
                        message,
                        11.0,
                        520,
                        if error { palette.error } else { palette.muted },
                    )
                    .test_id("rton-status")
                    .min_w(px(0.0))
                    .number_of_lines(1)
                }))
                .child(
                    command(
                        palette,
                        i18n.t("toolbar-save-source"),
                        SAVE,
                        false,
                        move || state.save(None, i18n),
                    )
                    .test_id("rton-save")
                    .h(px(30.0))
                    .disabled(no_tab),
                ),
        )
        .child(dynamic(move || {
            state
                .active
                .get()
                .and_then(|tab| tab.selection.get())
                .map(|selection| {
                    let point = selection.head;
                    label(
                        i18n.t_args(
                            "editor-caret-position",
                            &[
                                ("line", (point.line + 1).to_string()),
                                ("column", (point.column + 1).to_string()),
                            ],
                        ),
                        11.0,
                        520,
                        palette.muted,
                    )
                    .test_id("rton-caret")
                })
        }))
}

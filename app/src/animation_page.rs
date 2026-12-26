//! Shared frame and NSH editor mount for the two animation tools.
use nsh_base::editor;
use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    animation_workspace::{Model, Tab, Workspace},
    file_io::with_drop,
    ui::editor::editor_styles,
    ui::workspace as ui,
    ui::{Palette, button, card, dialog::dialog_layer, icon, label},
};

pub(super) const PLUS: &str = "M12 5v14M5 12h14";
pub(super) const TRASH: &str = "M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13M10 11v5M14 11v5";
pub(super) const IMAGE: &str = "M4 5h16v14H4zM8 10a2 2 0 1 0 0-4M4 16l5-5 4 4 2-2 5 5";
pub(super) const FORMAT: &str = "M5 4h14v16H5zM8 8h8M8 12h8M8 16h5";
pub(super) const CODE: &str = "M8 9l-4 3 4 3M16 9l4 3-4 3M14 5l-4 14";
pub(super) const DOWNLOAD: &str = "M12 3v12M7 10l5 5 5-5M5 20h14";
const CHECK: &str = "m4 12 5 5 11-11";
const WARNING: &str = "M12 4 3 20h18L12 4Zm0 6v4m0 3h.01";
pub(super) const NEXT: &str = "m9 6 6 6-6 6";
pub(super) const PREV: &str = "m15 6-6 6 6 6";
pub(super) const VERSIONS: [(&str, &str); 3] = [
    ("pc", "PC · 32-bit"),
    ("phone32", "Mobile · 32-bit"),
    ("phone64", "Mobile · 64-bit"),
];

pub(super) struct Page<D: Model, F> {
    pub test_id: &'static str,
    pub drop_hint: &'static str,
    pub status_id: &'static str,
    pub discard_id: &'static str,
    pub empty: fn(Workspace<D>, Palette) -> View,
    pub loaded: F,
}

/// The animation tools use the insets of the drawerless Dioxus workspaces.
pub(super) fn page_in_frame<
    D: Model,
    F: Fn(Workspace<D>, Tab<D>, Memo<bool>) -> View + Copy + 'static,
>(
    state: Workspace<D>,
    shown: Memo<bool>,
    width: Memo<f32>,
    spec: Page<D, F>,
) -> View {
    let Page {
        test_id,
        drop_hint,
        status_id,
        discard_id,
        empty,
        loaded,
    } = spec;
    let narrow = computed(move || width.get() <= 760.0);
    let panel = ui::workspace_card(Palette::current(), state.io, drop_hint)
        .test_id("animation-workspace-card")
        .rounded(px(24.0))
        .border_color(move || rgb(Palette::current().border))
        .bg(move || rgb(Palette::current().card))
        .child(when(
            move || state.active.get().is_none(),
            move || dynamic(move || empty(state, Palette::current())),
        ))
        .child(each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let tab = tab.get_untracked();
                // Keep the editor mounted both when changing tabs and when leaving the
                // tool; NSH owns the buffer, selection and undo history of that tab.
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .accessibility_elements_hidden(move || state.active.get() != Some(tab))
                    .style_with(move |style| {
                        if state.active.get() == Some(tab) {
                            style.flex().flex_col()
                        } else {
                            style.hidden()
                        }
                    })
                    .child(loaded(state, tab, narrow))
            },
        ))
        .child(
            view()
                .absolute()
                .left(px(6.0))
                .right(px(6.0))
                .bottom(px(9.0))
                .pointer_events(PointerEvents::None)
                .when(D::FORMAT == "XML", |v| v.items_end())
                .when(D::FORMAT == "JSON", |v| v.items_center())
                .z_index(6)
                .child(dynamic(move || {
                    ui::status(state.io, Palette::current()).test_id(status_id)
                })),
        );
    let page = ui::drawerless_frame()
        .overflow_hidden()
        .accessibility_elements_hidden(move || !shown.get())
        .style_with(move |style| {
            if shown.get() {
                style.flex().flex_col()
            } else {
                style.hidden()
            }
        })
        .capture_keys(KeyCapture::keys(
            ["cmd+o", "ctrl+o", "cmd+s", "ctrl+s"]
                .into_iter()
                .filter_map(|key| Keystroke::parse_with(key, false).ok()),
        ))
        .on_key_down(move |event: &KeyEvent| {
            if !shown.get()
                || state.discard.get_untracked().is_some()
                || !(event.modifiers.cmd || event.modifiers.ctrl)
                || event.modifiers.alt
            {
                return;
            }
            match event.key.as_str() {
                "o" | "O" => state.choose(),
                "s" | "S" => {
                    if let Some(tab) = state.active.get_untracked() {
                        state.export(tab, false);
                    }
                }
                _ => {}
            }
        })
        .child(when(
            move || !state.tabs.with(|tabs| tabs.is_empty()),
            move || dynamic(move || tabs(state, Palette::current(), width.get())),
        ))
        .child(panel)
        .child(dynamic(move || {
            if !shown.get() {
                return None;
            }
            state
                .discard
                .get()
                .map(|tab| discard(state, tab, Palette::current(), discard_id))
        }));
    with_drop(page, test_id, state.io, move |files| {
        if shown.get_untracked() {
            state.drop_files(files);
        }
    })
}

fn tabs<D: Model>(state: Workspace<D>, palette: Palette, width: f32) -> View {
    ui::tab_row(palette, |row| {
        row.child(each(
            state.tabs,
            |tab| tab.id,
            move |entry, _| {
                let tab = entry.get_untracked();
                let name = tab.name.with(|name| name.to_string());
                dynamic(move || {
                    ui::file_tab(
                        palette,
                        width,
                        name.clone(),
                        state.active.get() == Some(tab),
                        tab.unsaved().then_some(ui::TabChange::Pending),
                        move || state.activate(tab),
                        move || state.request_close(tab),
                    )
                })
            },
        ))
        .child(
            ui::add_tab(palette, move || state.choose())
                .label("打开文件")
                .test_id("animation-open-tab")
                .disabled(move || state.io.busy.get()),
        )
    })
}

fn discard<D: Model>(
    state: Workspace<D>,
    tab: Tab<D>,
    palette: Palette,
    id: &'static str,
) -> Dialog {
    dialog_layer("放弃未保存的更改？", move || {
        state.discard.set(None)
    })
    .child(
        card(palette, 17.0)
            .max_w(px(430.0))
            .w_full()
            .p(px(15.0))
            .gap(px(8.0))
            .test_id(id)
            .child(icon(WARNING, palette.warning, 22.0))
            .child(label("放弃未保存的更改？", 16.0, 720, palette.ink))
            .child(label(
                tab.name
                    .with(|name| format!("{name} 中的未保存内容将丢失。")),
                12.0,
                530,
                palette.muted,
            ))
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(ui::action(palette, "取消", None, false, move || {
                        state.discard.set(None)
                    }))
                    .child(ui::action(palette, "放弃修改", None, true, move || {
                        state.close(tab)
                    })),
            ),
    )
}

pub(super) struct Source {
    pub id: &'static str,
    pub label: &'static str,
    pub language: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    pub apply: &'static str,
    pub revert: bool,
}

pub(super) fn source<D: Model>(
    state: Workspace<D>,
    tab: Tab<D>,
    narrow: Memo<bool>,
    spec: Source,
) -> View {
    let Source {
        id,
        label: caption,
        language,
        title,
        hint,
        apply,
        revert,
    } = spec;
    let blocked = move || state.io.busy.get() || !tab.draft_changed();
    let particle = language == "xml";
    let inset = if particle { 13.0 } else { 12.0 };
    panel(Palette::current(), 15.0)
        .test_id(id)
        .bg(move || {
            let palette = Palette::current();
            if particle {
                rgb(palette.strong_surface()).alpha(0.68)
            } else {
                rgb(palette.tool_surface()).alpha(0.80)
            }
        })
        .when(!particle, |v| {
            v.h(move || px(if narrow.get() { 366.0 } else { 382.0 }))
        })
        .flex_shrink_0()
        .p(px(inset))
        .gap(px(if particle { 10.0 } else { 8.0 }))
        .child(dynamic(move || {
            let palette = Palette::current();
            let row = !narrow.get();
            view()
                .when(particle, |v| v.test_id("particle-source-heading"))
                .gap(px(if particle { 12.0 } else { 6.0 }))
                .flex_shrink_0()
                .when(row, |v| v.flex_row().items_center().justify_between())
                .child(
                    view()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .when(particle, |v| v.h(px(51.0)).justify_center())
                        .child(if particle {
                            particle_eyebrow(palette, "SOURCE")
                        } else {
                            ui::kicker(palette, "SOURCE")
                        })
                        .child(label(
                            title,
                            if particle { 12.0 } else { 14.0 },
                            if particle { 600 } else { 695 },
                            palette.ink,
                        ))
                        .child(label(
                            hint,
                            if particle { 9.0 } else { 10.0 },
                            if particle { 400 } else { 530 },
                            palette.muted,
                        )),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(if particle { 8.0 } else { 6.0 }))
                        .when(particle && !row, |v| v.w_full().justify_end())
                        .flex_wrap()
                        .child(tab.draft_changed().then(|| {
                            if particle {
                                view()
                                    .rounded_full()
                                    .bg(rgb(0xe5ad46).alpha(0.12))
                                    .px(px(7.0))
                                    .py(px(4.0))
                                    .child(label("未应用", 8.0, 800, 0xe5ad46))
                            } else {
                                view().child(label("未应用", 10.0, 620, palette.warning))
                            }
                        }))
                        .child(revert.then(|| {
                            ui::action(palette, "还原", None, false, move || state.revert(tab))
                                .disabled(blocked)
                        }))
                        .child(
                            (if particle {
                                particle_action(
                                    palette,
                                    apply,
                                    Some(CHECK),
                                    move || tab.draft_changed(),
                                    move || state.apply(tab),
                                )
                            } else {
                                ui::action(palette, apply, Some(CHECK), true, move || {
                                    state.apply(tab)
                                })
                            })
                            .disabled(blocked)
                            .test_id("animation-apply-source"),
                        ),
                )
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .rounded(px(if particle { 12.0 } else { 9.0 }))
                .overflow_hidden()
                .px(px(if particle { 15.0 } else { 8.0 }))
                .py(px(if particle { 13.0 } else { 5.0 }))
                .border_1()
                .border_color(move || {
                    rgb(if particle {
                        Palette::current().faint
                    } else {
                        Palette::current().border
                    })
                })
                .when(particle, |v| v.bg(move || rgb(Palette::current().card)))
                .test_id("animation-code")
                .focusable(false)
                .child(
                    editor()
                        .component_ref(&tab.editor)
                        .default_value(tab.draft.get_untracked())
                        .language(language)
                        .accessibility_label(caption)
                        .soft_wrap(true)
                        .line_numbers(false)
                        .folding(false)
                        .indent_guides(false)
                        .auto_close(false)
                        .auto_indent(false)
                        .highlighting(false)
                        .font_size(Points(if particle { 10.0 } else { 11.0 }))
                        .line_height(Points(if particle { 16.5 } else { 17.0 }))
                        .read_only(move || state.io.busy.get())
                        .styles(move || editor_styles(Palette::current()))
                        .on_change(move |value: &SharedString| tab.draft.set(value.clone()))
                        .size_full(),
                ),
        )
}

pub(super) fn particle_eyebrow(palette: Palette, title: &'static str) -> Text {
    label(title, 8.0, 850, palette.accent_text)
        .line_height(px(10.0))
        .letter_spacing(px(1.12))
}

pub(super) fn particle_action(
    palette: Palette,
    title: &'static str,
    path: Option<&'static str>,
    strong: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> View {
    let ink = move || {
        if strong() {
            palette.accent_text
        } else {
            palette.ink
        }
    };
    button(title, press)
        .focusable(true)
        .flex_shrink_0()
        .h(px(34.0))
        .px(px(14.0))
        .gap(px(7.0))
        .rounded(px(11.0))
        .border_1()
        .border_color(move || {
            if strong() {
                rgb(palette.accent).alpha(0.55)
            } else {
                rgb(palette.border)
            }
        })
        .bg(move || {
            if strong() {
                rgb(palette.accent_soft)
            } else {
                rgb(palette.strong_surface()).alpha(0.84)
            }
        })
        .hover(move |s| {
            s.bg(rgb(palette.accent_soft))
                .border_color(rgb(palette.accent).alpha(0.48))
        })
        .disabled_style(|s| s.opacity(0.42))
        .child(path.map(|path| dynamic(move || icon(path, ink(), 17.0))))
        .child(
            label(title, 9.0, 760, palette.ink)
                .text_color(move || rgb(ink()))
                .number_of_lines(1),
        )
}

pub(super) fn panel(palette: Palette, radius: f32) -> View {
    card(palette, radius)
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .border_color(move || rgb(Palette::current().border))
}

pub(super) fn symbol_button(
    palette: Palette,
    name: &'static str,
    glyph: &'static str,
    click: impl Fn() + 'static,
) -> View {
    button(name, click)
        .focusable(true)
        .w(px(29.0))
        .h(px(29.0))
        .rounded(px(8.0))
        .flex_shrink_0()
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .disabled_style(|style| style.opacity(0.38))
        .child(icon(glyph, palette.ink, 13.0))
}

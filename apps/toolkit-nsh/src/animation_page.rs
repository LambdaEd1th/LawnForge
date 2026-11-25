//! Shared frame and NSH editor mount for the two animation tools.
use nsh_base::{SelectItem, SelectValue, editor, select};
use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    animation_workspace::{Model, Tab, Workspace},
    file_io::with_drop,
    ui::editor::editor_styles,
    ui::workspace as ui,
    ui::{Palette, button, card, dialog::dialog_layer, icon, label},
};

pub(super) const PLUS: &str = "M12 5v14M5 12h14";
pub(super) const TRASH: &str = "M4 6h16m-13 0 1 14h8l1-14m-8 0V3h6v3";
pub(super) const IMAGE: &str = "M4 4h16v16H4V4Zm0 13 5-5 4 3 3-4 4 4M9 8h.01";
const CHECK: &str = "m4 12 5 5 11-11";
const WARNING: &str = "M12 4 3 20h18L12 4Zm0 6v4m0 3h.01";
pub(super) const NEXT: &str = "m9 6 6 6-6 6";
pub(super) const PREV: &str = "m15 6-6 6 6 6";
pub(super) const VERSIONS: [(&str, &str); 3] = [
    ("pc", "PC · 32-bit"),
    ("phone32", "Mobile · 32-bit"),
    ("phone64", "Mobile · 64-bit"),
];

pub(super) struct Page<D: Model> {
    pub test_id: &'static str,
    pub drop_hint: &'static str,
    pub status_id: &'static str,
    pub discard_id: &'static str,
    pub empty: fn(Workspace<D>, Palette) -> View,
    pub loaded: fn(Workspace<D>, Tab<D>, Memo<bool>) -> View,
}

pub(super) fn page<D: Model>(
    state: Workspace<D>,
    shown: Memo<bool>,
    width: Memo<f32>,
    spec: Page<D>,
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
                .left(px(12.0))
                .right(px(12.0))
                .bottom(px(7.0))
                .pointer_events(PointerEvents::None)
                .when(D::FORMAT == "XML", |v| v.items_end())
                .when(D::FORMAT == "JSON", |v| v.items_center())
                .z_index(6)
                .child(dynamic(move || {
                    ui::status(state.io, Palette::current()).test_id(status_id)
                })),
        );
    let page = view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .accessibility_elements_hidden(move || !shown.get())
        .gap(px(9.0))
        .py(px(10.0))
        .pl(move || px(if narrow.get() { 8.0 } else { 12.0 }))
        .pr(move || px(if narrow.get() { 8.0 } else { 12.0 }))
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
            move || dynamic(move || tabs(state, Palette::current(), narrow)),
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

fn tabs<D: Model>(state: Workspace<D>, palette: Palette, narrow: Memo<bool>) -> View {
    ui::tab_row(palette).child(
        scroll().horizontal().w_full().h_full().child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .child(each(
                    state.tabs,
                    |tab| tab.id,
                    move |entry, _| {
                        let tab = entry.get_untracked();
                        let name = tab.name.with(|name| name.to_string());
                        dynamic(move || {
                            ui::file_tab(
                                palette,
                                name.clone(),
                                state.active.get() == Some(tab),
                                tab.unsaved(),
                                move || state.activate(tab),
                                move || state.request_close(tab),
                            )
                            .w(move || px(if narrow.get() { 150.0 } else { 260.0 }))
                        })
                    },
                ))
                .child(
                    ui::add_tab(palette, move || state.choose())
                        .label("打开文件")
                        .test_id("animation-open-tab")
                        .disabled(move || state.io.busy.get()),
                ),
        ),
    )
}

fn discard<D: Model>(
    state: Workspace<D>,
    tab: Tab<D>,
    palette: Palette,
    id: &'static str,
) -> Modal {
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
    panel(Palette::current(), 15.0)
        .test_id(id)
        .h(move || {
            px(if narrow.get() {
                366.0
            } else if language == "xml" {
                (window().height.0 - 603.0).clamp(300.0, 600.0)
            } else {
                382.0
            })
        })
        .flex_shrink_0()
        .p(px(12.0))
        .gap(px(8.0))
        .child(dynamic(move || {
            let palette = Palette::current();
            view()
                .gap(px(6.0))
                .flex_shrink_0()
                .when(!narrow.get(), |v| {
                    v.flex_row().items_center().justify_between()
                })
                .child(
                    view()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(ui::kicker(palette, "SOURCE"))
                        .child(label(title, 14.0, 695, palette.ink))
                        .child(label(hint, 10.0, 530, palette.muted)),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .flex_wrap()
                        .child(
                            tab.draft_changed()
                                .then(|| label("未应用", 10.0, 620, palette.warning)),
                        )
                        .child(revert.then(|| {
                            ui::action(palette, "还原", None, false, move || state.revert(tab))
                                .disabled(blocked)
                        }))
                        .child(
                            ui::action(palette, apply, Some(CHECK), true, move || state.apply(tab))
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
                .rounded(px(9.0))
                .overflow_hidden()
                .px(px(8.0))
                .py(px(5.0))
                .border_1()
                .border_color(move || rgb(Palette::current().border))
                .test_id("animation-code")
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
                        .font_size(Points(11.0))
                        .line_height(Points(17.0))
                        .read_only(move || state.io.busy.get())
                        .styles(move || editor_styles(Palette::current()))
                        .on_change(move |value: &SharedString| tab.draft.set(value.clone()))
                        .size_full(),
                ),
        )
}

pub(super) fn panel(palette: Palette, radius: f32) -> View {
    card(palette, radius)
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .bg(move || rgb(Palette::current().surface))
        .border_color(move || rgb(Palette::current().border))
}

pub(super) fn metrics(
    palette: Palette,
    narrow: bool,
    values: [(&'static str, String, &'static str); 4],
) -> View {
    let row = |range: std::ops::Range<usize>| {
        view()
            .flex_row()
            .gap(px(8.0))
            .children(values[range].iter().map(|(title, value, glyph)| {
                ui::metric(palette, title, value.clone(), Some(glyph), false).h(px(51.0))
            }))
    };
    if narrow {
        view().gap(px(7.0)).child(row(0..2)).child(row(2..4))
    } else {
        row(0..4)
    }
}

pub(super) fn identity(
    palette: Palette,
    mark: &'static str,
    title: String,
    subtitle: String,
    narrow: bool,
) -> View {
    view()
        .flex_row()
        .min_w(px(0.0))
        .items_center()
        .gap(px(10.0))
        .child((!narrow || mark != "REANIM").then(|| {
            card(palette, 11.0)
                .min_h(px(if mark == "REANIM" { 34.0 } else { 42.0 }))
                .px(px(8.0))
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .border_color(rgba((palette.accent << 8) | 0x4a))
                .child(ui::kicker(palette, mark))
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(label(title, 15.0, 705, palette.ink).number_of_lines(1))
                .child(label(subtitle, 10.0, 535, palette.muted).number_of_lines(1)),
        )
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

pub(super) fn heading(
    palette: Palette,
    eyebrow: &'static str,
    title: impl Into<SharedString>,
    right: impl IntoElement,
) -> View {
    view()
        .flex_row()
        .gap(px(7.0))
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .p(px(10.0))
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(3.0))
                .child(ui::kicker(palette, eyebrow))
                .child(label(title, 13.0, 710, palette.ink).number_of_lines(1)),
        )
        .child(right)
}

pub(super) fn select_field(
    palette: Palette,
    name: &'static str,
    options: &'static [(&'static str, &'static str)],
    value: impl Fn() -> &'static str + Copy + 'static,
    disabled: impl Fn() -> bool + Copy + 'static,
    change: impl Fn(&str) + 'static,
) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(4.0))
        .child(label(name, 10.0, 620, palette.muted))
        .child(
            select()
                .accessibility_label(name)
                .disabled(disabled)
                .items(
                    options
                        .iter()
                        .map(|(key, title)| SelectItem::new(*key, *title))
                        .collect::<Vec<_>>(),
                )
                .value(move || SelectValue::from(value()))
                .trigger(
                    card(palette, 8.0)
                        .h(px(33.0))
                        .px(px(8.0))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .min_w(px(0.0))
                        .bg(rgb(palette.card))
                        .child(dynamic(move || {
                            let key = value();
                            let title = options
                                .iter()
                                .find(|(value, _)| *value == key)
                                .map_or(key, |(_, title)| *title);
                            label(title, 11.0, 630, palette.ink).number_of_lines(1)
                        }))
                        .child(label("⌄", 12.0, 650, palette.muted)),
                )
                .on_change(move |value: &Option<SharedString>| {
                    if let Some(value) = value {
                        change(value.as_ref());
                    }
                }),
        )
}

pub(super) fn empty_mark(palette: Palette, glyph: &'static str) -> View {
    ui::badge(palette, glyph, 84.0)
}

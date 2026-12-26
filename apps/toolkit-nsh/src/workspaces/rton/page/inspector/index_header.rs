//! The title and persistent NSH query field in the legacy Index card.

use nsh_base::input;
use nsh_core::prelude::*;
use rton_editor_core::INSPECTOR_QUERY_LIMIT;

use super::{I18n, LIST_TREE, Palette, RtonTab, button, card, header_card, icon, label};

const SEARCH: &str = "M21 21l-4.3-4.3M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0Z";

pub(super) fn header(tab: Option<RtonTab>, palette: Palette, i18n: I18n) -> View {
    header_card(palette)
        .test_id("rton-index-header")
        .h(px(109.5))
        .gap(px(10.0))
        .child(
            view()
                .h(px(35.5))
                .gap(px(3.0))
                .child(
                    view()
                        .h(px(16.0))
                        .flex_row()
                        .items_center()
                        .gap(px(9.0))
                        .child(icon(LIST_TREE, palette.accent_text, 16.0))
                        .child(
                            label(i18n.t("panel-inspector"), 15.0, 650, palette.ink)
                                .line_height(px(15.0))
                                .letter_spacing(px(-0.3))
                                .truncate(),
                        ),
                )
                .child(label("RtonValue", 11.0, 400, palette.muted).line_height(px(16.5))),
        )
        .child(search_box(tab, palette, i18n))
}

fn search_box(tab: Option<RtonTab>, palette: Palette, i18n: I18n) -> View {
    let hint = i18n.t("inspector-search-placeholder");
    let composing = signal(false);
    let focused = signal(false);
    let focus_ink = if palette.dark {
        palette.accent
    } else {
        palette.accent_text
    };
    let frame = element_ref();
    frame.on_focus_in(move || focused.set(true));
    frame.on_focus_out(move || focused.set(false));
    card(palette, 14.0)
        .element_ref(&frame)
        .test_id("rton-index-search-field")
        .relative()
        .bg(rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        }))
        .border_color(move || {
            rgb(if focused.get() {
                focus_ink
            } else {
                palette.border
            })
        })
        .style_when(
            move || focused.get(),
            move |style| {
                style.shadow([BoxShadow {
                    spread: px(1.0),
                    color: rgb(focus_ink).into(),
                    ..Default::default()
                }])
            },
        )
        .flex_row()
        .items_center()
        .h(px(38.0))
        .w(px(176.0))
        .max_w(percentage(1.0))
        .gap(px(8.0))
        .px(px(10.0))
        .flex_shrink_0()
        .child(icon(SEARCH, palette.faint, 16.0))
        // Keep this input mounted across worker replies and branch updates.
        .child(
            input()
                .test_id("rton-index-search")
                .placeholder(hint.clone())
                .label(hint)
                .value(move || tab.map_or_else(String::new, |tab| tab.inspector.query.get()))
                .on_change(move |value: &str| {
                    if let Some(tab) = tab {
                        tab.search_inspector(value.to_owned());
                    }
                })
                .on_composition_change(move |event: &Composition| composing.set(event.composing))
                .on_key_press(move |key: &str| {
                    if key == "Escape"
                        && !composing.get_untracked()
                        && let Some(tab) = tab
                    {
                        tab.search_inspector(String::new());
                    }
                })
                .max_length(INSPECTOR_QUERY_LIMIT as u32)
                .disabled(move || tab.is_none_or(|tab| tab.index.with(Option::is_none)))
                .flex_1()
                .min_w(px(0.0))
                .h(px(32.0))
                .pl(px(6.0))
                .pr(px(30.0))
                .bg(rgba(0))
                .text_color(rgb(palette.ink))
                .text_size(px(13.0)),
        )
        .child(tab.map(|tab| {
            when(
                move || tab.inspector.query.with(|query| !query.is_empty()),
                move || {
                    button(i18n.t("inspector-clear-search"), move || {
                        tab.search_inspector(String::new())
                    })
                    .test_id("rton-index-clear")
                    .absolute()
                    .right(px(5.0))
                    .top(px(4.0))
                    .focusable(true)
                    .size(px(26.0))
                    .rounded(px(8.0))
                    .group()
                    .hover(move |style| style.bg(rgb(palette.accent_soft)))
                    .child(
                        label("×", 13.0, 400, palette.muted)
                            .group_hover(move |style| style.text_color(rgb(palette.accent_text))),
                    )
                },
            )
        }))
}

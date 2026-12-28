//! Persistent structural search field for the active document.

use nsh_base::input;
use nsh_core::prelude::*;
use rton_editor_core::INSPECTOR_QUERY_LIMIT;

use super::{CLOSE, I18n, Palette, RtonTab, button, icon};

const SEARCH: &str = "M21 21l-4.3-4.3M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0Z";

pub(super) fn header(tab: RtonTab, palette: Palette, i18n: I18n) -> View {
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
    view()
        .element_ref(&frame)
        .test_id("rton-index-search-field")
        .relative()
        .rounded_full()
        .bg(rgb(palette.control))
        .style_when(
            move || focused.get(),
            move |style| style.inset_ring(px(2.0)).inset_ring_color(rgb(focus_ink)),
        )
        .flex_row()
        .items_center()
        .h(px(42.0))
        .w_full()
        .gap(px(8.0))
        .px(px(14.0))
        .flex_shrink_0()
        .child(icon(SEARCH, palette.muted, 18.0))
        // Keep this input mounted across worker replies and branch updates.
        .child(
            input()
                .test_id("rton-index-search")
                .placeholder(hint.clone())
                .placeholder_color(rgb(palette.muted))
                .label(hint)
                .value(move || tab.inspector.query.get())
                .on_change(move |value: &str| {
                    tab.search_inspector(value.to_owned());
                })
                .on_composition_change(move |event: &Composition| composing.set(event.composing))
                .on_key_press(move |key: &str| {
                    if key == "Escape" && !composing.get_untracked() {
                        tab.search_inspector(String::new());
                    }
                })
                .max_length(INSPECTOR_QUERY_LIMIT as u32)
                .disabled(move || tab.index.with(Option::is_none))
                .flex_1()
                .min_w(px(0.0))
                .h(px(32.0))
                .pl(px(2.0))
                .pr(move || {
                    px(if tab.inspector.query.with(String::is_empty) {
                        0.0
                    } else {
                        30.0
                    })
                })
                .bg(rgba(0))
                .text_color(rgb(palette.ink))
                .text_size(px(13.0)),
        )
        .child(when(
            move || tab.inspector.query.with(|query| !query.is_empty()),
            move || {
                button(i18n.t("inspector-clear-search"), move || {
                    tab.search_inspector(String::new())
                })
                .test_id("rton-index-clear")
                .absolute()
                .right(px(5.0))
                .top(px(5.0))
                .focusable(true)
                .size(px(32.0))
                .rounded_full()
                .hover(move |style| style.bg(rgb(palette.accent_soft)))
                .child(icon(CLOSE, palette.muted, 16.0))
            },
        ))
}

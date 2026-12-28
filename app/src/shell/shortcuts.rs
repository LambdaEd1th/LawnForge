//! Keyboard help for the shell. Keep key labels in sync with the app bar.
use nsh_core::{
    keymap::{Keystroke, When},
    prelude::*,
};

use super::{Shell, topbar::Popup};
use crate::{
    i18n::I18n,
    ui::{
        Palette, button,
        dialog::{FILES_SHORTCUT, HELP_SHORTCUTS, OPEN_SHORTCUT, SEARCH_SHORTCUT, shortcut_label},
        icon, icons, label,
        workspace::document_shadow,
    },
};

pub(super) fn available() -> bool {
    window().width.0 >= 768.0
}

pub(super) fn bind(shell: Shell) {
    for binding in HELP_SHORTCUTS {
        on_key_with(
            binding,
            KeyOptions {
                when: When::NotEditing,
                ..Default::default()
            },
            move |_| {
                if available() {
                    shell.shortcuts.show(shell, false);
                }
            },
        );
    }
}

fn keycap(p: Palette, key: &str) -> View {
    view()
        .min_w(px(26.0))
        .h(px(24.0))
        .px(px(6.0))
        .items_center()
        .justify_center()
        .rounded(px(6.0))
        .border_1()
        .border_color(rgb(p.border))
        .child(label(key.to_owned(), 12.0, 560, p.muted))
}

fn row(p: Palette, title: String, keys: &str, separator: &str) -> View {
    let mut caps = view()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(px(5.0));
    for (index, key) in keys.split_whitespace().enumerate() {
        if index > 0 {
            caps = caps.child(label(separator.to_owned(), 12.0, 450, p.muted));
        }
        caps = caps.child(keycap(p, key));
    }
    view()
        .flex_row()
        .items_center()
        .min_h(px(40.0))
        .gap(px(12.0))
        .child(label(title, 14.0, 450, p.ink).flex_1().min_w(px(0.0)))
        .child(caps)
}

fn group(p: Palette, heading: String, rows: impl IntoIterator<Item = View>) -> View {
    let mut section = view().flex_shrink_0().child(
        label(heading, 14.0, 650, p.accent_text)
            .role(AccessibilityRole::Header)
            .mb(px(4.0)),
    );
    for (index, row) in rows.into_iter().enumerate() {
        section =
            section.child(row.when(index > 0, |s| s.border_t_1().border_color(rgb(p.border))));
    }
    section
}

pub(super) fn panel(help: Popup, p: Palette, lang: I18n) -> Dialog {
    let title = lang.t("shortcuts-title");
    let or = lang.t("shortcuts-or");
    let close = element_ref();
    after_answer(move || close.focus());
    let body = view()
        .px(px(24.0))
        .pb(px(18.0))
        .gap(px(16.0))
        .child(group(
            p,
            lang.t("shortcuts-navigation"),
            [
                ("tools-search", SEARCH_SHORTCUT),
                ("desk-switch", FILES_SHORTCUT),
                ("desk-open", OPEN_SHORTCUT),
            ]
            .map(|(name, binding)| row(p, lang.t(name), &shortcut_label(binding), "+")),
        ))
        .child(group(
            p,
            lang.t("shortcuts-search"),
            [
                row(p, lang.t("shortcuts-select"), "↑ ↓", &or),
                row(p, lang.t("shortcuts-open-result"), "Enter", ""),
            ],
        ))
        .child(group(
            p,
            lang.t("shortcuts-other"),
            [
                row(p, lang.t("shortcuts-help"), "/ ?", &or),
                row(p, lang.t("shortcuts-dismiss"), "Esc", ""),
            ],
        ))
        .child(
            view()
                .border_t_1()
                .border_color(rgb(p.border))
                .pt(px(12.0))
                .child(label(lang.t("shortcuts-note"), 12.0, 450, p.muted).text_center()),
        );
    help.dialog(title.clone()).py(px(16.0)).child(
        view()
            .test_id("lawnforge-shortcuts")
            .w_full()
            .max_w(px(512.0))
            .max_h_full()
            .rounded(px(28.0))
            .bg(rgb(p.tool_surface()))
            .shadow(document_shadow(p.dark))
            .overflow_hidden()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .flex_shrink_0()
                    .pl(px(24.0))
                    .pr(px(16.0))
                    .pt(px(16.0))
                    .pb(px(12.0))
                    .gap(px(8.0))
                    .child(
                        label(title, 21.0, 650, p.ink)
                            .role(AccessibilityRole::Header)
                            .flex_1(),
                    )
                    .child(
                        button(lang.t("studio-close"), move || help.dismiss())
                            .test_id("lawnforge-shortcuts-close")
                            .element_ref(&close)
                            .focusable(true)
                            .capture_keys(KeyCapture::keys(["tab", "shift+tab"].map(|key| {
                                Keystroke::parse_with(key, false).expect("valid Tab binding")
                            })))
                            .size(px(40.0))
                            .rounded_full()
                            .hover(move |s| s.bg(rgb(p.control_hover)))
                            .focus_visible(move |s| s.outline(px(0.0)).bg(rgb(p.control_hover)))
                            .child(icon(icons::CLOSE, p.muted, 20.0)),
                    ),
            )
            .child(
                scroll()
                    .test_id("lawnforge-shortcuts-list")
                    .min_h(px(0.0))
                    .flex_shrink_1()
                    .child(body),
            ),
    )
}

#[cfg(target_arch = "wasm32")]
pub(crate) mod web_focus;

use nsh_core::prelude::*;

use super::{Palette, button, card, expressive::Edge, label, mix, workspace::document_shadow};

/// A scrim dims the content without changing its color or blurring the
/// controls in front of it. The dialog itself is always opaque.
pub(crate) fn scrim() -> Rgba {
    rgba(0x00000052)
}

pub(crate) fn panel(p: Palette) -> View {
    card(p, 28.0).shadow(document_shadow(p.dark))
}

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Cancel,
    Confirm,
    Destructive,
}

pub(crate) fn action(
    p: Palette,
    title: impl Into<SharedString>,
    role: Action,
    press: impl Fn() + 'static,
) -> View {
    let title = title.into();
    let (fill, ink) = match role {
        Action::Cancel => (p.control, p.ink),
        Action::Confirm => (p.accent, Palette::ON_ACCENT),
        Action::Destructive => (p.error, p.background),
    };
    let control = button(title.clone(), press)
        .focusable(true)
        .h(px(40.0))
        .px(px(16.0))
        .min_w(px(0.0))
        .bg(rgb(fill))
        .hover(move |s| s.bg(rgb(mix(fill, ink, 8))))
        .focus_visible(move |s| {
            s.outline(px(2.0))
                .outline_offset(px(2.0))
                .outline_color(rgb(p.accent_text))
        })
        .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
        .child(label(title, 13.0, 620, ink).truncate());
    Edge::Single.shape(control, 40.0)
}

/// Document editors with simple discard prompts share one layout. Editors
/// with their own focus handling reuse the same panel and action controls.
pub(crate) fn discard(
    p: Palette,
    id: &'static str,
    title: impl Into<SharedString>,
    message: String,
    confirm: impl Into<SharedString>,
    cancel: impl Fn() + Copy + 'static,
    accept: impl Fn() + 'static,
) -> Dialog {
    let title = title.into();
    dialog_layer(title.clone(), cancel).child(
        panel(p)
            .test_id(id)
            .w_full()
            .max_w(px(420.0))
            .p(px(24.0))
            .gap(px(16.0))
            .child(
                label(title, 20.0, 600, p.ink)
                    .role(AccessibilityRole::Header)
                    .line_height(px(26.0)),
            )
            .child(
                label(message, 14.0, 400, p.muted)
                    .line_height(px(20.0))
                    .number_of_lines(4),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(action(
                        p,
                        nsh_core::t!("studio-cancel"),
                        Action::Cancel,
                        cancel,
                    ))
                    .child(action(p, confirm, Action::Destructive, accept)),
            ),
    )
}

pub(crate) const HELP_SHORTCUTS: [&str; 2] = ["/", "shift+/"];
pub(crate) const SEARCH_SHORTCUT: &str = "mod+k";
pub(crate) const OPEN_SHORTCUT: &str = "mod+o";
pub(crate) const FILES_SHORTCUT: &str = "mod+shift+p";

pub(crate) fn shortcut_label(binding: &str) -> String {
    let apple = nsh_core::element::apple_keys();
    binding
        .split('+')
        .map(|part| match part {
            "mod" => if apple { "⌘" } else { "Ctrl" }.into(),
            "shift" => if apple { "⇧" } else { "Shift" }.into(),
            key => key.to_ascii_uppercase(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Keep global actions out of a workspace's modal focus scope. NSH gives
/// the newest binding priority and removes it with the dialog's owner.
pub(crate) fn workspace_modal() -> Dialog {
    for key in HELP_SHORTCUTS {
        on_key(key, |_| {});
    }
    on_key(SEARCH_SHORTCUT, |_| {});
    on_key(OPEN_SHORTCUT, |_| {});
    on_key(FILES_SHORTCUT, |_| {});
    nsh_core::element::modal()
}

pub(crate) fn dialog_layer(
    caption: impl IntoReactive<SharedString>,
    cancel: impl Fn() + 'static,
) -> Dialog {
    workspace_modal()
        .animation(ModalAnimation::None)
        .close_on_escape(true)
        .on_cancel(cancel)
        .bg(scrim())
        .items_center()
        .justify_center()
        .px(px(12.0))
        .label(caption)
}

/// Workspace dialogs that leave the app bar visible dim only the area
/// below it. The modal still owns input across the entire window.
pub(crate) fn workspace_scrim() -> View {
    view()
        .absolute()
        .inset_0()
        .top(|| px(crate::shell::topbar_bottom(window().width.0)))
        .pointer_events(PointerEvents::None)
        .bg(scrim())
}

/// Continue the workspace scrim into the margins around the rounded app bar.
pub(crate) fn toolbar_shade() -> View {
    view()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(move || px(crate::shell::topbar_bottom(window().width.0)))
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .child(
            view()
                .absolute()
                .top(px(12.0))
                .left(px(12.0))
                .right(px(12.0))
                .bottom_0()
                .rounded(move || px(crate::shell::topbar_radius(window().width.0 <= 720.0)))
                .shadow([BoxShadow {
                    spread: px(80.0),
                    color: scrim().into(),
                    ..Default::default()
                }]),
        )
}

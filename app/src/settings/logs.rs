use super::*;

pub(super) fn log_page(state: Settings, palette: Palette, i18n: I18n) -> View {
    let reader_focused = signal(false);
    effect(move || {
        if reader_focused.get() {
            // NSH Editor binds indent/outdent even in read-only mode.
            // This log is a viewer: keep its selection and copy keys, but
            // let the platform traverse the modal's controls with Tab.
            for binding in ["tab", "shift+tab"] {
                on_key_with(
                    binding,
                    KeyOptions {
                        when: When::Always,
                        over_focused: nsh_core::keymap::OverFocused::Always,
                        pass_through: true,
                        ..Default::default()
                    },
                    |_| {},
                );
            }
        }
    });
    let disabled = move || state.logs.with(Vec::is_empty);
    let title = i18n.t("logs-title");
    // Match a flex text label's min-content size: shrink to a whole word,
    // not part of one. Unspaced CJK text may still wrap between characters.
    let title_min = if title.contains(' ') {
        title
            .split_whitespace()
            .map(|word| measure_text("700 13px system-ui", word).0.ceil())
            .fold(0.0_f32, f32::max)
    } else {
        0.0
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .role(AccessibilityRole::Group)
        .test_id("lawnforge-log-page")
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap(px(8.0))
                .child(
                    label(title, 13.0, 700, palette.ink)
                        .test_id("lawnforge-log-title")
                        .line_height(px(16.0))
                        .min_w(px(title_min))
                        .flex_shrink(1.0),
                )
                .child(
                    text(move || {
                        SharedString::from(i18n.t_args(
                            "logs-summary",
                            &[("count", state.logs.with(Vec::len).to_string())],
                        ))
                    })
                    .text_size(px(11.0))
                    .text_color(rgb(palette.faint))
                    .line_height(px(13.0))
                    .flex_shrink(1.0)
                    .min_w(px(0.0))
                    .test_id("lawnforge-log-summary"),
                ),
        )
        .child(
            card(palette, 12.0)
                .bg(rgb(palette.background))
                .overflow_hidden()
                .focus_within(move |s| s.border_color(rgb(palette.accent_text)))
                .min_w(px(0.0))
                .min_h(px(0.0))
                .flex_1()
                .p(px(12.0))
                .test_id("lawnforge-log-viewer")
                .focusable(false)
                .child(
                    editor()
                        .accessibility_label(i18n.t("logs-title"))
                        .value(move || Some(state.logs.with(|lines| lines.join("\n")).into()))
                        .placeholder(i18n.t("logs-empty"))
                        .read_only(true)
                        .on_focus(move || reader_focused.set(true))
                        .on_blur(move || reader_focused.set(false))
                        .line_numbers(false)
                        .folding(false)
                        .soft_wrap(true)
                        .highlighting(false)
                        .active_line(false)
                        .indent_guides(false)
                        .tab_size(2)
                        .scroll_beyond_last_line(false)
                        .styles(move || {
                            let palette = Palette::current();
                            let mut styles = editor_styles(palette);
                            let background = StyleRefinement::default().bg(rgb(palette.background));
                            styles.content = Some(
                                Style::from(background.text_color(rgb(palette.ink)).pl(px(0.0)))
                                    .into(),
                            );
                            styles.placeholder = Some(
                                Style::from(
                                    StyleRefinement::default().text_color(rgb(palette.faint)),
                                )
                                .into(),
                            );
                            styles
                        })
                        .font_family(
                            "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace",
                        )
                        .font_size(Points(11.0))
                        .line_height(Points(17.05))
                        .size_full(),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .flex_wrap()
                .gap(px(5.0))
                .justify_end()
                .pt(px(10.0))
                .border_t_1()
                .border_color(rgb(palette.border))
                .child(
                    state.last_tab_stop(
                        action(palette, i18n.t("logs-refresh"), false, move || {
                            state.refresh_logs()
                        })
                        .test_id("lawnforge-logs-refresh"),
                        FocusTail::RefreshLogs,
                    ),
                )
                .child(dynamic(move || {
                    let key = if state.copied.get() {
                        "logs-copied"
                    } else {
                        "logs-copy"
                    };
                    action(palette, i18n.t(key), false, move || {
                        let write = set_clipboard_text(state.logs.with(|lines| lines.join("\n")));
                        drop(spawn(async move {
                            state.copied.set(write.await != ClipboardWrite::Failed);
                        }));
                    })
                    .disabled(disabled)
                    .test_id("lawnforge-logs-copy")
                }))
                .child(
                    state.last_tab_stop(
                        action(palette, i18n.t("logs-clear"), true, move || {
                            clear_application_logs();
                            state.refresh_logs();
                        })
                        .disabled(disabled)
                        .test_id("lawnforge-logs-clear"),
                        FocusTail::ClearLogs,
                    ),
                ),
        )
}

fn action(palette: Palette, name: String, warning: bool, click: impl Fn() + 'static) -> View {
    button(name.clone(), click)
        .focusable(true)
        .gap(px(4.0))
        .min_h(px(36.0))
        .px(px(14.0))
        .rounded_full()
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .hover(move |s| {
            s.bg(rgb(palette.control_hover))
                .border_color(rgb(if warning {
                    palette.error
                } else {
                    palette.accent_text
                }))
        })
        .disabled_style(|s| s.opacity(0.42))
        .child(label(
            name,
            13.0,
            600,
            if warning {
                palette.error
            } else {
                palette.muted
            },
        ))
}

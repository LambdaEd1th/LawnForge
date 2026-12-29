use super::*;
use nsh_base::editor;

pub(super) fn editor_card(state: Workspace, tab: TextTab) -> View {
    let wrap = signal(true);
    let numbers = signal(true);
    let focused = signal(false);
    studio::panel(Palette::current())
        .test_id("compiled-editor-card")
        .bg(|| rgb(Palette::current().tool_surface()))
        .child(dynamic(move || {
            let p = Palette::current();
            studio::heading(p, EXPORT_TEXT, nsh_core::t!("converter.text"))
                .mb(px(12.0))
                .child(view().flex_1())
                .child(when(
                    move || tab.initial.with(Option::is_some),
                    move || {
                        view()
                            .flex_row()
                            .gap(px(5.0))
                            .child(
                                studio::toggle(
                                    p,
                                    nsh_core::t!("studio-numbers"),
                                    studio::LINES,
                                    move || numbers.get(),
                                    move || numbers.update(|v| *v = !*v),
                                )
                                .test_id("compiled-lines"),
                            )
                            .child(
                                studio::toggle(
                                    p,
                                    nsh_core::t!("studio-wrap"),
                                    studio::WRAP,
                                    move || wrap.get(),
                                    move || wrap.update(|v| *v = !*v),
                                )
                                .test_id("compiled-wrap"),
                            )
                    },
                ))
        }))
        .child(dynamic(move || match tab.initial.get() {
            Some(initial) => view()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .test_id(&format!("compiled-editor-{}", tab.id))
                .relative()
                .p(px(12.0))
                .cursor(Cursor::Text)
                .focusable(false)
                // Draw the chrome behind the editor, outside its focus path.
                // Otherwise NSH insets the halo when the stacked page scrolls.
                .child(
                    view()
                        .test_id("compiled-text-frame")
                        .absolute()
                        .inset_0()
                        .pointer_events(PointerEvents::None)
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(|| rgb(Palette::current().border))
                        .bg(|| rgb(Palette::current().tool_surface()))
                        .style_when(
                            move || focused.get(),
                            |style| {
                                style
                                    .ring(px(3.0))
                                    .ring_color(|| rgb(Palette::current().accent_soft))
                                    .outline(px(2.0))
                                    .outline_offset(px(1.0))
                                    .outline_color(|| {
                                        let palette = Palette::current();
                                        rgb(if palette.dark {
                                            palette.accent
                                        } else {
                                            palette.accent_text
                                        })
                                    })
                            },
                        ),
                )
                .child(
                    editor()
                        .default_value(initial)
                        .language("text")
                        .accessibility_label(nsh_core::t!("converter.text"))
                        .soft_wrap(move || wrap.get())
                        .line_numbers(move || numbers.get())
                        .auto_indent(false)
                        .auto_close(false)
                        .folding(false)
                        .indent_guides(false)
                        .highlighting(false)
                        .font_size(Points(14.0))
                        .line_height(Points(23.0))
                        .read_only(move || state.io.busy.get())
                        .on_focus(move || focused.set(true))
                        .on_blur(move || focused.set(false))
                        .styles(move || compiled_editor_styles(Palette::current()))
                        .on_change(move |text: &SharedString| tab.edit(text))
                        .size_full(),
                ),
            None => locked_message(),
        }))
        .child(when(
            move || tab.initial.with(Option::is_some),
            move || {
                dynamic(move || {
                    let palette = Palette::current();
                    let (count, lines) = tab.text.with(|text| {
                        (
                            text.chars().count(),
                            text.as_bytes().iter().filter(|b| **b == b'\n').count() + 1,
                        )
                    });
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(13.0))
                        .mt(px(10.0))
                        .child(label(
                            nsh_core::t!("converter.characters", count = count),
                            12.0,
                            490,
                            palette.muted,
                        ))
                        .child(label(
                            nsh_core::t!("converter.lines", lines = lines),
                            12.0,
                            490,
                            palette.muted,
                        ))
                        .child(tab.model.with(|model| model.invalid_utf8).then(|| {
                            label(nsh_core::t!("converter.utf8"), 11.0, 650, palette.warning)
                        }))
                })
            },
        ))
}

fn compiled_editor_styles(palette: Palette) -> nsh_base::EditorStyles {
    let mut styles = editor_styles(palette);
    styles.content = Some(
        nsh_core::element::Style::from(
            nsh_core::element::StyleRefinement::default()
                .bg(rgba(0))
                .text_color(rgb(palette.ink)),
        )
        .into(),
    );
    styles.active_line = Some(
        nsh_core::element::Style::from(nsh_core::element::StyleRefinement::default().bg(rgba(0)))
            .into(),
    );
    styles
}

fn locked_message() -> View {
    let palette = Palette::current();
    card(palette, 13.0)
        .flex_1()
        .min_h(px(120.0))
        .border_dashed()
        .justify_center()
        .items_center()
        .p(px(15.0))
        .bg(rgb(palette.strong_surface()))
        .child(icon(LOCK, palette.accent_text, 30.0))
        .child(label(nsh_core::t!("converter.locked"), 13.0, 700, palette.ink).mt(px(13.0)))
        .child(
            label(nsh_core::t!("converter.unlock"), 11.0, 400, palette.muted)
                .max_w(px(390.0))
                .mt(px(7.0))
                .line_height(px(16.5))
                .text_center(),
        )
}

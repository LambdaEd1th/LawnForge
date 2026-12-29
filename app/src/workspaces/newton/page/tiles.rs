use super::*;

pub(super) fn manifest_tile(
    palette: Palette,
    row: ManifestRow,
    composite: bool,
    press: impl Fn() + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
) -> View {
    let (type_fill, type_ink) = if composite {
        let ink = if palette.dark { 0x6dbeff } else { 0x0075b1 };
        (rgb(ink).alpha(0.14), ink)
    } else {
        (rgb(palette.accent_soft), palette.accent_text)
    };
    let selection_border = mix(palette.border, palette.accent, 27);
    let group = row.meta.is_none();
    let inset = if group { 8.0 } else { 9.0 };
    view().px(px(inset)).py(px(2.0)).h_full().child(
        row_trigger(row.name.clone(), &row.detail, !group && !composite, press)
            .test_id(if group {
                "newton-group-row"
            } else {
                "newton-record-row"
            })
            .h_full()
            .focusable(true)
            .group()
            .min_w(px(0.0))
            .justify_start()
            .gap(px(inset + 1.0))
            .px(px(inset))
            .rounded(px(13.0))
            .border_1()
            .border_color(move || {
                if selected() {
                    rgb(selection_border)
                } else {
                    rgba(0)
                }
            })
            .bg(move || {
                if selected() {
                    rgb(palette.accent_soft)
                } else {
                    rgba(0)
                }
            })
            .hover(move |style| style.bg(rgb(palette.control)))
            .focus_visible(move |style| {
                style
                    .outline(px(2.0))
                    .outline_offset(px(-2.0))
                    .outline_color(rgb(palette.faint))
            })
            .accessibility_state(move || AccessibilityState {
                selected: selected(),
                ..Default::default()
            })
            .child(
                view()
                    .w(px(if group { 34.0 } else { 46.0 }))
                    .h(px(36.0))
                    .flex_shrink_0()
                    .rounded(px(12.0))
                    .bg(type_fill)
                    .items_center()
                    .justify_center()
                    .child(if group {
                        icon(
                            if composite { COMPOSITE } else { MANIFEST_GROUP },
                            type_ink,
                            19.0,
                        )
                        .into_element()
                    } else {
                        label(row.kind, 12.0, 650, type_ink)
                            .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                            .into_element()
                    }),
            )
            .child(
                view()
                    .min_w(px(0.0))
                    .flex_1()
                    .gap(px(3.0))
                    .child(
                        label(row.name, 13.0, 620, palette.ink)
                            .text_color(move || {
                                rgb(if selected() {
                                    palette.ink
                                } else {
                                    palette.muted
                                })
                            })
                            .group_hover(move |style| style.text_color(rgb(palette.ink)))
                            .number_of_lines(1),
                    )
                    .child(label(row.detail, 12.0, 420, palette.muted).number_of_lines(1)),
            )
            .child(
                row.meta
                    .map(|meta| label(meta, 12.0, 580, palette.muted).flex_shrink_0()),
            )
            .child(icon(NEXT, palette.faint, 13.0)),
    )
}

fn row_trigger(
    name: String,
    detail: &str,
    expose_path: bool,
    selected: impl Fn() + 'static,
) -> View {
    let mut trigger = button(name, selected);
    if expose_path && !detail.is_empty() {
        // NSH 0.11 no longer dismisses a focused tooltip on Escape. Leave
        // focus with the row and only bind Escape while its hint is visible.
        let shown = signal(false);
        effect(move || {
            if shown.get() {
                on_key("escape", move |_| shown.set(false));
            }
        });
        // Keep the path on the existing row's keyboard stop rather than
        // adding another focus target to the truncated text.
        trigger = trigger
            .accessibility_description(detail.to_owned())
            .tooltip(
                tooltip()
                    .open(move || Some(shown.get()))
                    .on_open_change(move |event: &nsh_base::TooltipEvent| {
                        if let nsh_base::TooltipEvent::OpenChange(next, _) = event {
                            shown.set(*next);
                        }
                    })
                    .child(
                        crate::ui::tooltip_bubble(text(detail.to_owned()))
                            .test_id("newton-resource-path-tooltip"),
                    ),
            );
    }
    trigger
}

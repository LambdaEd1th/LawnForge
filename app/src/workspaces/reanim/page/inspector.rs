use super::*;

pub(super) fn inspector(
    state: ReanimWorkspace,
    tab: ReanimTab,
    palette: Palette,
    layout: Memo<ReanimLayout>,
) -> View {
    const NUMBERS: [(&str, Numeric); 8] = [
        ("X", Numeric::X),
        ("Y", Numeric::Y),
        ("Skew X", Numeric::Kx),
        ("Skew Y", Numeric::Ky),
        ("Scale X", Numeric::Sx),
        ("Scale Y", Numeric::Sy),
        ("Frame", Numeric::Frame),
        ("Alpha", Numeric::Alpha),
    ];
    const CONTENT: [(&str, Text); 6] = [
        ("Image / Symbol", Text::Image),
        ("Resource", Text::Resource),
        ("Image 2", Text::Image2),
        ("Resource 2", Text::Resource2),
        ("Font", Text::Font),
        ("Text", Text::Label),
    ];
    let blocked = move || state.blocked(tab);
    detail_panel(palette)
        .test_id("reanim-inspector")
        .child(dynamic(move || {
            let selected = tab.selection.get();
            tab.form_epoch.get();
            let frame = tab.doc.with_untracked(|doc| {
                doc.animation
                    .tracks
                    .get(selected.main)
                    .and_then(|track| track.transforms.get(selected.frame))
                    .cloned()
            });
            view()
                .flex_1()
                .min_h(px(0.0))
                .child(panel_heading(
                    palette,
                    crate::ui::icons::EDIT,
                    nsh_core::t!("animation.properties"),
                    view().child(
                        frame
                            .as_ref()
                            .map(|_| studio::badge(palette, format!("#{}", selected.frame))),
                    ),
                ))
                .child(if let Some(frame) = frame {
                    view().flex_1().min_h(px(0.0)).child(
                        scroll()
                            .test_id("reanim-inspector-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .child(
                                view()
                                    .p(px(12.0))
                                    .gap(px(16.0))
                                    .child(
                                        view()
                                            .gap(px(10.0))
                                            .child(section_heading(
                                                nsh_core::t!("animation.transform"),
                                                palette,
                                            ))
                                            .child(
                                                view()
                                                    .test_id("reanim-transform-fields")
                                                    .grid()
                                                    .grid_cols(move || layout.get().fields())
                                                    .gap(px(9.0))
                                                    .children(NUMBERS.into_iter().map(
                                                        |(name, number)| {
                                                            let value = number
                                                                .get(&frame)
                                                                .map(|value| value.to_string())
                                                                .unwrap_or_default();
                                                            field(
                                                                palette,
                                                                name,
                                                                "unset",
                                                                value,
                                                                blocked,
                                                                move |value| {
                                                                    state.set_number(
                                                                        tab, name, number, value,
                                                                    );
                                                                },
                                                            )
                                                        },
                                                    )),
                                            ),
                                    )
                                    .child(
                                        view()
                                            .pt(px(14.0))
                                            .gap(px(10.0))
                                            .border_t_1()
                                            .border_color(rgb(palette.border))
                                            .child(section_heading(
                                                nsh_core::t!("animation.image-text"),
                                                palette,
                                            ))
                                            .child(view().gap(px(9.0)).children(
                                                CONTENT.into_iter().map(|(name, item)| {
                                                    let value = item
                                                        .get(&frame)
                                                        .unwrap_or_default()
                                                        .to_owned();
                                                    field(
                                                        palette,
                                                        name,
                                                        "unset",
                                                        value,
                                                        blocked,
                                                        move |value| {
                                                            let value = (!value.is_empty())
                                                                .then(|| value.to_owned());
                                                            state.change(
                                                                tab,
                                                                Change::Content(item, value),
                                                            );
                                                        },
                                                    )
                                                }),
                                            )),
                                    ),
                            ),
                    )
                } else {
                    placeholder(palette, nsh_core::t!("animation.choose-frame"), true)
                })
        }))
}

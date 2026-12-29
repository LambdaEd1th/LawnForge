use super::*;

pub(super) fn settings(
    state: ReanimWorkspace,
    tab: ReanimTab,
    palette: Palette,
    layout: Memo<ReanimLayout>,
) -> View {
    let blocked = move || state.blocked(tab);
    studio::surface(palette)
        .test_id("reanim-settings")
        .grid()
        .grid_template_columns(move || SharedString::from(layout.get().setting_columns()))
        .p(px(12.0))
        .gap(px(10.0))
        .child(view().gap(px(4.0)).child(dynamic(move || {
            tab.form_epoch.get();
            let fps = tab.doc.with_untracked(|doc| doc.animation.fps.to_string());
            field(
                palette,
                nsh_core::t!("animation.fps"),
                "",
                fps,
                blocked,
                move |value| state.set_fps(tab, value),
            )
        })))
        .child(setting_select(
            palette,
            "DoScale",
            [
                ("none", nsh_core::t!("animation.unset")),
                ("0", nsh_core::t!("animation.off")),
                ("1", nsh_core::t!("animation.on")),
            ],
            move || {
                tab.doc
                    .with(|doc| model::do_scale_code(doc.animation.do_scale))
            },
            blocked,
            move |value| state.change(tab, Change::Scale(value.parse().ok())),
        ))
        .child(
            setting_select(
                palette,
                nsh_core::t!("animation.layout"),
                VERSIONS.map(|(key, title)| (key, title.to_string())),
                move || tab.doc.with(|doc| model::version_code(doc.version)),
                blocked,
                move |value| state.change(tab, Change::Version(model::parse_version(value))),
            )
            .col_span(move || if layout.get().stacked() { 2u16 } else { 1 }),
        )
}

fn setting_select<const N: usize>(
    palette: Palette,
    title: impl Into<SharedString>,
    options: [(&'static str, String); N],
    value: impl Fn() -> &'static str + Copy + 'static,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(&str) + 'static,
) -> View {
    let title = title.into();
    view()
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(
            label(title.clone(), 11.0, 650, palette.muted)
                .line_height(px(14.0))
                .letter_spacing(px(0.32))
                .number_of_lines(1),
        )
        .child(
            select_control(palette)
                .accessibility_label(title)
                .items(
                    options
                        .iter()
                        .map(|(key, caption)| SelectItem::new(*key, caption.clone()))
                        .collect::<Vec<_>>(),
                )
                .value(move || SelectValue::from(value()))
                .disabled(disabled)
                .trigger(select_trigger(palette, SelectAppearance::Form, move || {
                    let current = value();
                    options.iter().find(|(key, _)| *key == current).map_or_else(
                        || SharedString::from(current),
                        |(_, caption)| SharedString::from(caption.clone()),
                    )
                }))
                .on_change(move |selected: &Option<SharedString>| {
                    if let Some(selected) = selected {
                        change(selected.as_ref());
                    }
                }),
        )
}

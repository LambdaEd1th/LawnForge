use super::*;

fn segmented(palette: Palette) -> View {
    view()
        .rounded_full()
        .flex_row()
        .flex_shrink_0()
        .p(px(4.0))
        .bg(rgb(palette.control))
}

fn swatches(state: Settings, palette: Palette, i18n: I18n) -> View {
    let title = i18n.t("settings-accent");
    view()
        .flex_row()
        .justify_between()
        .role(AccessibilityRole::Group)
        .label(title)
        .children(Accent::ALL.into_iter().enumerate().map(|(i, accent)| {
            let name = i18n.t(&format!("accent-{}", accent.key()));
            let selected = accent.fill() == palette.accent;
            let target = state.swatches[i];
            button(name, move || {
                if !selected {
                    accent.select();
                    state.focus_after_commit(true, target);
                }
            })
            .test_id(&format!("lawnforge-accent-{}", accent.key()))
            .element_ref(&target)
            .accessibility_state(AccessibilityState {
                pressed: Some(checked(selected)),
                ..Default::default()
            })
            .focusable(true)
            .rounded_full()
            .size(px(40.0))
            .border(px(2.0))
            .border_color(if selected {
                rgb(palette.accent_text)
            } else {
                rgba(0)
            })
            .hover(move |s| s.bg(rgb(palette.control_hover)))
            .focus_visible(move |s| settings_focus(s, palette.accent_text))
            .child(
                view()
                    .size(px(30.0))
                    .rounded_full()
                    .items_center()
                    .justify_center()
                    .bg(rgb(accent.fill()))
                    .child(selected.then(|| icon(icons::CHECK, Palette::ON_ACCENT, 19.0))),
            )
        }))
}

fn setting_field(palette: Palette, title: String, wide: bool, control: View) -> View {
    if !wide {
        return section(palette, title).child(control);
    }
    view()
        .flex_row()
        .min_h(px(74.0))
        .items_center()
        .gap(px(COLUMN_GAP))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(label(title, 14.0, 600, palette.ink).w(px(LABEL_WIDTH)))
        .child(control.flex_1().min_w(px(0.0)))
}

pub(super) fn general(
    state: Settings,
    palette: Palette,
    i18n: I18n,
    locale: Signal<&'static str>,
    appearance: Signal<Appearance>,
    wide: bool,
) -> View {
    view()
        .gap(px(if wide { 0.0 } else { 16.0 }))
        .role(AccessibilityRole::Group)
        .child(setting_field(
            palette,
            i18n.t("settings-language"),
            wide,
            language_select(palette, i18n, locale),
        ))
        .child(setting_field(
            palette,
            i18n.t("settings-accent"),
            wide,
            swatches(state, palette, i18n),
        ))
        .child(setting_field(
            palette,
            i18n.t("settings-appearance"),
            wide,
            segmented(palette)
                .test_id("lawnforge-settings-appearance")
                .role(AccessibilityRole::Group)
                .label(i18n.t("appearance-mode"))
                .children(
                    [
                        (
                            Appearance::System,
                            "appearance-system",
                            "lawnforge-appearance-system",
                        ),
                        (
                            Appearance::Light,
                            "appearance-light",
                            "lawnforge-appearance-light",
                        ),
                        (
                            Appearance::Dark,
                            "appearance-dark",
                            "lawnforge-appearance-dark",
                        ),
                    ]
                    .map(|(mode, key, id)| {
                        let name = i18n.t(key);
                        // Keep independent tab stops: Dark is the focus
                        // wrap target while the update button is disabled.
                        let control = toggle()
                            .pressed(move || appearance.get() == mode)
                            .pressed_style(move |style| style.bg(rgb(palette.accent)))
                            .accessibility_label(name.clone())
                            .on_change(move |_: &bool| {
                                appearance.set(mode);
                                set_color_scheme(mode);
                                preferences::save_appearance(mode);
                            })
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .cursor(Cursor::Pointer)
                            .active(|style| style.opacity(0.75))
                            .flex_1()
                            .min_w(px(0.0))
                            .min_h(px(36.0))
                            .px(px(4.0))
                            .rounded_full()
                            .focus_visible(move |s| settings_focus(s, settings_primary(palette)))
                            .child(dynamic(move || {
                                label(
                                    name.clone(),
                                    13.0,
                                    600,
                                    if appearance.get() == mode {
                                        Palette::ON_ACCENT
                                    } else {
                                        palette.muted
                                    },
                                )
                                .text_center()
                            }))
                            .test_id(id);
                        // Each flex column has the same basis, including
                        // the one that listens for Tab around Dark.
                        let column = view().flex_1().min_w(px(0.0));
                        if mode == Appearance::Dark {
                            let tail = FocusTail::DarkAppearance;
                            state.wrap_tail_tab(
                                column
                                    .child(control.element_ref(&state.tail_buttons[tail as usize])),
                                tail,
                            )
                        } else {
                            column.child(control)
                        }
                    }),
                ),
        ))
        .child(app_info(state, palette, i18n, wide))
}

fn language_select(palette: Palette, i18n: I18n, locale: Signal<&'static str>) -> View {
    let mut languages = LANGUAGES;
    languages.sort_unstable_by_key(|(code, _)| *code);
    view().test_id("lawnforge-settings-language").child(
        field_select(palette, 42.0, move || {
            let code = locale.get();
            i18n::language(code).map_or(code, |(_, title)| title).into()
        })
        .accessibility_label(i18n.t("settings-language"))
        .items(
            languages
                .map(|(code, title)| SelectItem::new(code, title))
                .to_vec(),
        )
        .value(move || SelectValue::from(locale.get()))
        .on_change(move |value: &Option<SharedString>| {
            if let Some((code, _)) = value.as_deref().and_then(i18n::language) {
                preferences::save(Preference::Locale, code);
                i18n::set(code);
                locale.set(code);
            }
        }),
    )
}

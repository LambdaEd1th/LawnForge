use super::*;

pub(super) fn app_info(state: Settings, palette: Palette, i18n: I18n, wide: bool) -> View {
    let row_height = px(if wide { 60.0 } else { 40.0 });
    section(palette, i18n.t("settings-app-info"))
        .test_id("lawnforge-settings-info")
        .when(wide, |info| info.pt(px(24.0)))
        .when(!wide, |info| {
            info.pt(px(16.0))
                .border_t_1()
                .border_color(rgb(palette.border))
        })
        .child(
            card(palette, 12.0)
                .overflow_hidden()
                .bg(rgb(palette.surface))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .content_center()
                        .min_h(row_height)
                        .items_center()
                        .justify_between()
                        .px(px(12.0))
                        .py(px(7.0))
                        .gap(px(8.0))
                        .child(label(i18n.t("settings-version"), 12.0, 400, palette.muted))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(dynamic(move || {
                                    let update = state.update.get();
                                    let label = match &update {
                                        Update::Idle => i18n.t("settings-check-updates"),
                                        Update::Checking => i18n.t("settings-checking-updates"),
                                        Update::Current => i18n.t("settings-up-to-date"),
                                        Update::Available(version) => i18n.t_args(
                                            "settings-update-available",
                                            &[("version", version.clone())],
                                        ),
                                        Update::Failed => i18n.t("settings-update-failed"),
                                    };
                                    update_badge(state, palette, &update, label)
                                }))
                                .child(label(VERSION, 11.0, 700, palette.ink)),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .min_h(row_height)
                        .px(px(12.0))
                        .border_t_1()
                        .border_color(rgb(palette.border))
                        .child(label(i18n.t("settings-license"), 12.0, 400, palette.muted))
                        .child(label("AGPL-3.0-or-later", 11.0, 700, palette.ink)),
                ),
        )
}

fn update_badge(state: Settings, palette: Palette, update: &Update, name: String) -> View {
    let checking = *update == Update::Checking;
    let available = matches!(update, Update::Available(_));
    let (color, background, border) = match update {
        Update::Current | Update::Available(_) => (
            palette.accent_text,
            palette.accent_soft,
            mix(palette.border, palette.accent, 28),
        ),
        Update::Failed => (
            palette.error,
            if palette.dark { 0x4c3332 } else { 0xf5dfdf },
            if palette.dark { 0x683d3b } else { 0xd4a5a4 },
        ),
        _ => (palette.muted, palette.control, palette.border),
    };
    button(name.clone(), move || state.check())
        .focusable(true)
        .test_id("lawnforge-settings-update")
        .gap(px(5.0))
        .min_h(px(26.0))
        .px(px(9.0))
        .rounded_full()
        .border_1()
        .border_color(rgb(border))
        .bg(rgb(background))
        .hover(move |s| s.bg(rgb(palette.control_hover)))
        .disabled(checking)
        .disabled_style(|s| s.opacity(0.72))
        .when(available, |v| v.role(AccessibilityRole::Link))
        .when(!checking, |v| state.last_tab_stop(v, FocusTail::Update))
        .child(checking.then(|| {
            let ring = view()
                .w(px(9.0))
                .h(px(9.0))
                .flex_shrink_0()
                .rounded_full()
                .border(px(1.5))
                .border_color(rgba((color << 8) | 0x40))
                .border_t_color(rgb(color));
            if reduce_motion() {
                ring
            } else {
                ring.animation(KeyframeAnimation::new(Keyframes::Spin).duration(700.0))
            }
        }))
        .child(label(name, 10.5, 750, color))
        .child(available.then(|| icon("M6 18 18 6M10 6h8v8", color, 11.0)))
}

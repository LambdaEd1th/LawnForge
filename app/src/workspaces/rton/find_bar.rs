//! One responsive Find and Replace panel for the text and byte editors.
//! Each surface supplies its own NSH inputs, search results and commands.

use nsh_base::{checkbox, input};
use nsh_core::prelude::*;

use crate::{
    i18n::RtonI18n as I18n,
    ui::{self, Palette, expressive, file_menu, icons, studio},
};

const REPLACE_ALL: &str = "M3 6h17l-3-3m3 3-3 3M3 12h11M3 18h17l-3-3m3 3-3 3";

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Text,
    Hex,
}

#[derive(Clone, Copy)]
pub(super) struct FindBar {
    pub kind: Kind,
    pub palette: Palette,
    pub i18n: I18n,
}

impl FindBar {
    fn id(self, part: &str) -> String {
        let prefix = match self.kind {
            Kind::Text => "rton-find",
            Kind::Hex => "rton-hex-find",
        };
        format!("{prefix}-{part}")
    }

    fn title(self, text: &str, hex: &str) -> String {
        self.i18n.t(match self.kind {
            Kind::Text => text,
            Kind::Hex => hex,
        })
    }

    pub fn case_toggle(
        self,
        match_case: Signal<bool>,
        enabled: impl Fn() -> bool + Copy + 'static,
    ) -> View {
        let p = self.palette;
        let checked = move || enabled() && match_case.get();
        let case = self.title("editor-case", "hex-case-sensitive");
        view().tooltip(ui::tooltip(case.clone())).child(
            checkbox()
                .test_id(&self.id("case"))
                .accessibility_label(case)
                .checked(checked)
                .disabled(move || !enabled())
                .on_change(move |v: &bool| match_case.set(*v))
                .size(px(36.0))
                .rounded(px(12.0))
                .items_center()
                .justify_center()
                .cursor(Cursor::Pointer)
                .bg(move || rgb(if checked() { p.accent_soft } else { p.control }))
                .hover(move |s| {
                    s.bg(move || {
                        rgb(if checked() {
                            ui::mix(p.accent_soft, p.accent, 16)
                        } else {
                            p.control_hover
                        })
                    })
                })
                .focus_visible(move |s| s.outline(px(2.0)).outline_color(rgb(p.accent_text)))
                .disabled_style(|s| s.opacity(0.42).cursor(Cursor::Default))
                .indicator_style(|s| s.size(px(0.0)))
                .child(
                    ui::label("Aa", 14.0, 650, p.ink)
                        .text_color(move || rgb(if checked() { p.on_soft } else { p.ink })),
                ),
        )
    }

    pub fn field(
        self,
        hint: impl Fn() -> String + Copy + 'static,
        value: Signal<String>,
        invalid: impl Fn() -> bool + Copy + 'static,
    ) -> Input {
        let p = self.palette;
        input()
            .label(move || SharedString::from(hint()))
            .placeholder(hint)
            .submit_behavior(SubmitBehavior::Submit)
            .value(move || value.get())
            .on_change(move |text: &str| value.set(text.to_owned()))
            .text_color(rgb(p.ink))
            .text_size(px(13.0))
            .line_height(px(26.0))
            .h(px(40.0))
            // During a desktop-to-phone resize the dock can still occupy
            // the previous frame. NSH blurs a field with zero content width.
            .min_w(px(40.0))
            .max_w_full()
            .flex_1()
            .px(px(13.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(rgba(0))
            .bg(rgb(p.control))
            .placeholder_color(rgb(p.muted))
            .focus(move |s| {
                s.border_color(move || rgb(if invalid() { p.error } else { p.accent_text }))
                    .bg(rgb(p.tool_surface()))
            })
            .style_when(invalid, move |s| s.border_color(rgb(p.error)))
    }

    pub fn search(
        self,
        field: Input,
        available: impl Fn() -> bool + Copy + 'static,
        navigate: impl Fn(bool) + Copy + 'static,
    ) -> View {
        let step = |title: String, glyph: &'static str, forward| {
            studio::icon_action(self.palette, title, glyph, move || navigate(forward))
                .size(px(40.0))
                .disabled(move || !available())
        };
        let actions = expressive::pair(
            step(
                self.title("editor-previous", "hex-previous"),
                studio::PREV,
                false,
            )
            .test_id(&self.id("previous")),
            step(self.title("editor-next", "hex-next"), studio::NEXT, true)
                .test_id(&self.id("next")),
            40.0,
        );
        group(field, actions)
    }

    pub fn replacements(
        self,
        field: Input,
        available: impl Fn(bool) -> bool + Copy + 'static,
        replace: impl Fn(bool) + Copy + 'static,
    ) -> View {
        let p = self.palette;
        let room = signal(0.0_f32);
        let one = self.title("editor-replace", "hex-replace");
        let all = self.title("editor-replace-all", "hex-replace-all");
        // The group has a fixed share of the row. Measuring that share rather
        // than the buttons avoids oscillating between labels and icons.
        let width = |title: &str| measure_text("620 13px sans-serif", title).0;
        let buttons = width(&one) + width(&all) + 2.0 * 24.0 + 2.0;
        let hint = match self.kind {
            Kind::Text => width(&self.i18n.t("editor-replace-placeholder")),
            Kind::Hex => {
                width(&self.i18n.t("hex-replace-ascii")).max(width(&self.i18n.t("hex-replace-hex")))
            }
        };
        let compact = move || room.get() < buttons + (hint + 28.0).max(136.0) + 6.0;
        let action = |title: String, glyph: &'static str, all| {
            let (fill, ink) = if all {
                (p.accent_soft, p.on_soft)
            } else {
                (p.accent, Palette::ON_ACCENT)
            };
            ui::button(title.clone(), move || replace(all))
                .focusable(true)
                .tooltip(ui::tooltip(title.clone()))
                .h(px(40.0))
                .px(px(12.0))
                .flex_shrink_0()
                .bg(rgb(fill))
                .hover(move |s| s.bg(rgb(ui::mix(fill, ink, 8))))
                .disabled(move || !available(all))
                .disabled_style(|s| s.opacity(0.40).cursor(Cursor::Default))
                .child(dynamic(move || {
                    if compact() {
                        ui::icon(glyph, ink, 17.0).into_element()
                    } else {
                        ui::label(title.clone(), 13.0, 620, ink)
                            .number_of_lines(1)
                            .into_element()
                    }
                }))
        };
        let actions = expressive::pair(
            action(one, file_menu::REPLACE, false).test_id(&self.id("replace")),
            action(all, REPLACE_ALL, true).test_id(&self.id("replace-all")),
            40.0,
        );
        group(field, actions).on_layout(move |bounds: &Bounds<Points>| {
            super::remember_width(room, bounds.size.width.0)
        })
    }

    pub fn panel(
        self,
        width: Memo<f32>,
        modes: View,
        search: View,
        replacement: View,
        status: impl Fn() -> (String, bool) + 'static,
        close: impl Fn() + Copy + 'static,
    ) -> View {
        let p = self.palette;
        let stacked = move || width.get() < 1024.0;
        let narrow = move || width.get() < super::INLINE_WIDTH;
        let status = computed(status);
        let trailing = move || {
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .min_w(px(0.0))
                .style_when(stacked, |s| s.flex_1())
                .style_when(move || !stacked(), |s| s.w(px(180.0)).flex_shrink_0())
                .child(
                    view()
                        .test_id(&self.id("count"))
                        .min_w(px(0.0))
                        .flex_1()
                        .justify_center()
                        .items_center()
                        .tooltip(ui::tooltip(move || SharedString::from(status.get().0)))
                        .child(
                            text(move || SharedString::from(status.get().0))
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font_weight(FontWeight(580))
                                .text_color(move || {
                                    rgb(if status.get().1 { p.error } else { p.muted })
                                })
                                .text_center()
                                .number_of_lines(2),
                        ),
                )
                .child(
                    studio::icon_action(
                        p,
                        self.title("editor-close-search", "hex-close-search"),
                        icons::CLOSE,
                        close,
                    )
                    .bg(rgba(0))
                    .test_id(&self.id("close")),
                )
        };
        // Move only the status and close action at the breakpoint. Both
        // native inputs stay mounted with their selection and focus.
        view()
            .test_id(&self.id("bar"))
            .flex_shrink_0()
            .min_w(px(0.0))
            .mt(|| px(if super::short_window() { 4.0 } else { 8.0 }))
            .rounded(px(22.0))
            .bg(rgb(p.tool_surface()))
            .p(px(10.0))
            .gap(px(8.0))
            .style_when(super::short_window, |s| s.py(px(5.0)).gap(px(4.0)))
            .style_when(move || !stacked(), |s| s.flex_row().items_center())
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .flex_shrink_0()
                    .child(modes)
                    .child(when(stacked, trailing)),
            )
            .child(
                view()
                    .gap(px(8.0))
                    .min_w(px(0.0))
                    .style_when(move || !stacked(), |s| s.flex_1())
                    .style_when(move || !narrow(), |s| s.flex_row())
                    .child(search.style_when(move || !narrow(), |s| s.flex_1()))
                    .child(replacement.style_when(move || !narrow(), |s| s.flex_1())),
            )
            .child(when(move || !stacked(), trailing))
    }
}

fn group(field: Input, actions: View) -> View {
    view()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(field)
        .child(actions.flex_shrink_0())
}

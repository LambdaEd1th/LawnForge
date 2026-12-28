//! Application preferences, the session log and the manual release check.
use std::{
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
    time::Duration,
};

use nsh_base::{SelectItem, SelectValue, editor, tab, tabs, toggle};
use nsh_core::{
    EventKind, EventPayload,
    animation::Easing,
    element::{ElementRef, Listener, Style, StyleRefinement, after_answer, element_ref, modal},
    keymap::{Keystroke, When},
    platform::HttpRequest,
    prelude::*,
};

use crate::{
    app_logs::{application_log_lines, clear_application_logs, push_application_log},
    i18n::{self, I18n, LANGUAGES},
    preferences::{self, Preference},
    ui::editor::editor_styles,
    ui::select::field_select,
    ui::{
        Palette, button, card, checked, icon, icon_with_stroke, icons, label, mix, theme::Accent,
    },
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/LambdaEd1th/LawnForge/releases/latest";
const RELEASE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
pub(crate) const GEAR: &str = "M10.325 4.317c.426-1.756 2.924-1.756 3.35 0a1.724 1.724 0 0 0 2.573 1.066c1.543-.94 3.31.826 2.37 2.37a1.724 1.724 0 0 0 1.065 2.572c1.756.426 1.756 2.924 0 3.35a1.724 1.724 0 0 0-1.066 2.573c.94 1.543-.826 3.31-2.37 2.37a1.724 1.724 0 0 0-2.572 1.065c-.426 1.756-2.924 1.756-3.35 0a1.724 1.724 0 0 0-2.573-1.066c-1.543.94-3.31-.826-2.37-2.37a1.724 1.724 0 0 0-1.065-2.572c-1.756-.426-1.756-2.924 0-3.35a1.724 1.724 0 0 0 1.066-2.573c-.94-1.543.826-3.31 2.37-2.37.996.608 2.296.07 2.572-1.065Z M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z";
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Logs,
}

impl Page {
    fn index(self) -> usize {
        match self {
            Self::General => 0,
            Self::Logs => 1,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Update {
    Idle,
    Checking,
    Current,
    Available(String),
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FocusTail {
    DarkAppearance,
    Update,
    RefreshLogs,
    ClearLogs,
}

#[derive(Clone, Copy)]
pub(crate) struct Settings {
    pub visible: Signal<bool>,
    pub trigger: ElementRef,
    page: Signal<Page>,
    logs: Signal<Vec<String>>,
    copied: Signal<bool>,
    update: Signal<Update>,
    close_button: ElementRef,
    tab_buttons: [ElementRef; 2],
    swatches: [ElementRef; Accent::ALL.len()],
    focused_tab: Signal<Option<Page>>,
    pointer_tab_focus: Signal<Option<Page>>,
    tail_buttons: [ElementRef; 4],
    panel_progress: AnimatedValue,
    backdrop_opacity: AnimatedValue,
    owner: Owner,
}

impl Settings {
    pub(crate) fn new() -> Self {
        Self {
            visible: signal(false),
            trigger: element_ref(),
            page: signal(Page::General),
            logs: signal(Vec::new()),
            copied: signal(false),
            update: signal(Update::Idle),
            close_button: element_ref(),
            tab_buttons: std::array::from_fn(|_| element_ref()),
            swatches: std::array::from_fn(|_| element_ref()),
            focused_tab: signal(None),
            pointer_tab_focus: signal(None),
            tail_buttons: std::array::from_fn(|_| element_ref()),
            panel_progress: animated_value(1.0),
            backdrop_opacity: animated_value(1.0),
            owner: Owner::current(),
        }
    }

    pub(crate) fn toggle(self) {
        if self.visible.get_untracked() {
            self.dismiss();
            return;
        }
        if self.page.get_untracked() == Page::Logs {
            self.refresh_logs();
        }
        if reduce_motion() {
            self.panel_progress.set(1.0);
            self.backdrop_opacity.set(1.0);
        } else {
            // These values belong to Settings rather than its view. A
            // language or palette change while open must not replay entry.
            self.panel_progress.set(0.0);
            self.backdrop_opacity.set(0.0);
            drop(
                self.panel_progress
                    .timing(1.0, 200.0, Easing::Bezier(0.16, 1.0, 0.3, 1.0)),
            );
            drop(self.backdrop_opacity.timing(1.0, 150.0, Easing::EASE));
        }
        self.visible.set(true);
        self.focus_after_commit(true, self.close_button);
    }

    fn dismiss(self) {
        self.panel_progress.stop();
        self.backdrop_opacity.stop();
        self.focused_tab.set(None);
        self.pointer_tab_focus.set(None);
        self.visible.set(false);
        self.focus_after_commit(false, self.trigger);
    }

    fn focus_after_commit(self, visible: bool, target: ElementRef) {
        self.owner.run(|| {
            after_answer(move || {
                if self.visible.get_untracked() == visible {
                    target.focus();
                }
            });
        });
    }

    fn current_tail(self) -> FocusTail {
        match self.page.get() {
            Page::General if self.update.with(|update| *update == Update::Checking) => {
                FocusTail::DarkAppearance
            }
            Page::General => FocusTail::Update,
            Page::Logs if self.logs.with(Vec::is_empty) => FocusTail::RefreshLogs,
            Page::Logs => FocusTail::ClearLogs,
        }
    }

    // Preserve the platform's usual Tab order; only wrap at the two edges.
    fn last_tab_stop(self, view: View, tail: FocusTail) -> View {
        self.wrap_tail_tab(view.element_ref(&self.tail_buttons[tail as usize]), tail)
    }

    fn wrap_tail_tab(self, view: View, tail: FocusTail) -> View {
        view.capture_keys(move || {
            if self.current_tail() == tail {
                capture_tab("tab")
            } else {
                KeyCapture::None
            }
        })
        .on_key_down(move |event: &KeyEvent| {
            if event.key.as_str() == "Tab" && event.default_prevented && !event.modifiers.shift {
                self.close_button.focus();
            }
        })
    }

    fn change_page(self, page: Page) {
        batch(|| {
            self.copied.set(false);
            if page == Page::Logs {
                self.refresh_logs();
            }
            self.page.set(page);
        });
    }

    fn focus_clicked_tab(self, page: Page) {
        self.pointer_tab_focus.set(Some(page));
        if let Some(previous) = self.focused_tab.get_untracked().filter(|p| *p != page) {
            // NSH keeps the focused member as the roving stop until its
            // blur arrives. Let the stock tab release that stop first.
            self.tab_buttons[previous.index()].blur();
        } else {
            self.finish_clicked_tab_focus();
        }
    }

    fn tab_blurred(self, page: Page) {
        if self.focused_tab.get_untracked() == Some(page) {
            self.focused_tab.set(None);
        }
        self.finish_clicked_tab_focus();
    }

    fn finish_clicked_tab_focus(self) {
        if let Some(page) = self.pointer_tab_focus.get_untracked() {
            after_answer(move || {
                if self.pointer_tab_focus.get_untracked() == Some(page) {
                    self.pointer_tab_focus.set(None);
                    if self.visible.get_untracked() && self.page.get_untracked() == page {
                        self.tab_buttons[page.index()].focus();
                    }
                }
            });
        }
    }

    fn refresh_logs(self) {
        batch(|| {
            self.logs.set(application_log_lines());
            self.copied.set(false);
        });
    }

    fn check(self) {
        match self.update.get_untracked() {
            Update::Available(_) => {
                drop(open_url(RELEASE));
                return;
            }
            Update::Checking => return,
            _ => {}
        }
        self.update.set(Update::Checking);
        self.owner.run(|| {
            drop(spawn(async move {
                let state = match check_latest().await {
                    Ok(Update::Available(version)) => {
                        push_application_log(
                            "LAWNFORGE",
                            "INFO",
                            "UPDATE",
                            format!("Version {version} is available"),
                        );
                        Update::Available(version)
                    }
                    Ok(_) => {
                        push_application_log(
                            "LAWNFORGE",
                            "INFO",
                            "UPDATE",
                            format!("Version {VERSION} is up to date"),
                        );
                        Update::Current
                    }
                    Err(error) => {
                        push_application_log(
                            "LAWNFORGE",
                            "ERROR",
                            "UPDATE",
                            format!("Update check failed: {error}"),
                        );
                        Update::Failed
                    }
                };
                batch(|| {
                    self.update.set(state);
                    if self.page.get_untracked() == Page::Logs {
                        self.refresh_logs();
                    }
                });
            }));
        });
    }
}

fn capture_tab(binding: &str) -> KeyCapture {
    KeyCapture::keys([Keystroke::parse_with(binding, false).expect("valid Tab binding")])
}

fn settings_focus(style: StyleRefinement, color: u32) -> StyleRefinement {
    style
        .outline(px(2.0))
        .outline_color(rgb(color))
        .outline_offset(px(2.0))
}

pub(crate) fn panel(
    state: Settings,
    palette: Palette,
    i18n: I18n,
    locale: Signal<&'static str>,
    appearance: Signal<Appearance>,
    narrow: bool,
) -> Dialog {
    let title = i18n.t("settings-title");
    let wide = computed(|| window().width.0 >= 840.0 && window().height.0 >= 670.0);
    modal()
        .animation(ModalAnimation::None)
        .label(title.clone())
        .close_on_escape(true)
        .close_on_backdrop_press(true)
        .on_cancel(move || state.dismiss())
        .items_center()
        .justify_center()
        .p(px(if narrow { 12.0 } else { 16.0 }))
        .child(
            view()
                .test_id("lawnforge-settings-backdrop")
                .absolute()
                .inset_0()
                .bg(crate::ui::dialog::scrim())
                .bind_opacity(&state.backdrop_opacity)
                .focusable(false)
                .accessibility_elements_hidden(true)
                .on_press(move || state.dismiss()),
        )
        .child(
            crate::ui::dialog::panel(palette)
                .when(narrow, |panel| panel.rounded(px(24.0)))
                .bind_opacity(&state.panel_progress)
                .bind_translate_y(&state.panel_progress.mul(-10.0).add(10.0))
                .bind_scale(&state.panel_progress.mul(0.05).add(0.95))
                .w_full()
                .max_w(move || px(if wide.get() { 760.0 } else { 448.0 }))
                .h(move || {
                    let available = window().height.0;
                    let height = (available - 32.0).clamp(0.0, 560.0);
                    px(if narrow || wide.get() {
                        height
                    } else {
                        height.min(0.8 * available)
                    })
                })
                .overflow_hidden()
                .test_id("lawnforge-settings")
                .child(
                    view()
                        .flex_row()
                        .flex_shrink_0()
                        .items_center()
                        .justify_between()
                        .pl(px(20.0))
                        .pr(px(14.0))
                        .pt(px(18.0))
                        .pb(px(2.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(9.0))
                                .child(
                                    view()
                                        .rounded(px(14.0))
                                        .size(px(40.0))
                                        .bg(rgb(palette.accent_soft))
                                        .items_center()
                                        .justify_center()
                                        .child(icon_with_stroke(GEAR, palette.on_soft, 22.0, 1.8)),
                                )
                                .child(label(title, 21.0, 650, palette.ink).line_height(px(24.0))),
                        )
                        .child(
                            button(i18n.t("settings-close"), move || state.dismiss())
                                .element_ref(&state.close_button)
                                .capture_keys(capture_tab("shift+tab"))
                                .on_key_down(move |event: &KeyEvent| {
                                    if event.key.as_str() == "Tab"
                                        && event.default_prevented
                                        && event.modifiers.shift
                                    {
                                        state.tail_buttons[state.current_tail() as usize].focus();
                                    }
                                })
                                .test_id("lawnforge-settings-close")
                                .focusable(true)
                                .size(px(38.0))
                                .rounded(px(12.0))
                                .hover(move |s| s.bg(rgb(palette.control_hover)))
                                .focus_visible(move |s| {
                                    s.outline(px(0.0)).bg(rgb(palette.control_hover))
                                })
                                .child(icon(icons::CLOSE, palette.muted, 20.0)),
                        ),
                )
                .child(
                    tabs()
                        .flex_row()
                        .flex_shrink_0()
                        .min_w(px(0.0))
                        .rounded_full()
                        .p(px(4.0))
                        .bg(rgb(palette.control))
                        .gap(px(4.0))
                        .mx(px(20.0))
                        .mt(px(14.0))
                        .test_id("lawnforge-settings-tabs")
                        .accessibility_label(i18n.t("settings-pages"))
                        .child(settings_tab(
                            state,
                            palette,
                            i18n.t("settings-general"),
                            Page::General,
                            "lawnforge-settings-general",
                        ))
                        .child(settings_tab(
                            state,
                            palette,
                            i18n.t("settings-logs"),
                            Page::Logs,
                            "lawnforge-settings-logs",
                        )),
                )
                .child(dynamic(move || match state.page.get() {
                    Page::General => scroll()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(
                            general(state, palette, i18n, locale, appearance, wide.get())
                                .p(px(20.0)),
                        )
                        .into_element(),
                    Page::Logs => log_page(state, palette, i18n).p(px(20.0)).into_element(),
                })),
        )
}

const LABEL_WIDTH: f32 = 292.0;
const COLUMN_GAP: f32 = 20.0;

fn settings_tab(
    state: Settings,
    palette: Palette,
    name: String,
    page: Page,
    id: &'static str,
) -> impl IntoElement {
    tab()
        .selected(move || state.page.get() == page)
        .selected_style(move |style| style.bg(rgb(palette.accent)))
        .accessibility_label(name.clone())
        .on_press(move || state.change_page(page))
        .element_ref(&state.tab_buttons[page.index()])
        // Listen to the stock tab's host to distinguish a real pointer
        // press from its typed activation event (also sent by arrow keys).
        .__listen(
            EventKind::Press,
            Listener::from(move |event: &EventPayload| {
                if matches!(event, EventPayload::Press(press) if press.clicks > 0) {
                    state.focus_clicked_tab(page);
                }
            }),
        )
        .__listen(
            EventKind::Focus,
            Listener::from(move |_: &EventPayload| state.focused_tab.set(Some(page))),
        )
        .__listen(
            EventKind::Blur,
            Listener::from(move |_: &EventPayload| state.tab_blurred(page)),
        )
        .test_id(id)
        .flex_row()
        .items_center()
        .justify_center()
        .cursor(Cursor::Pointer)
        .active(|style| style.opacity(0.75))
        .flex_1()
        .min_w(px(0.0))
        .h(px(36.0))
        .px(px(12.0))
        .rounded_full()
        .focus_visible(move |s| settings_focus(s, settings_primary(palette)))
        .child(dynamic(move || {
            label(
                name.clone(),
                14.0,
                600,
                if state.page.get() == page {
                    Palette::ON_ACCENT
                } else {
                    palette.muted
                },
            )
        }))
}

fn settings_primary(palette: Palette) -> u32 {
    if palette.dark {
        palette.accent
    } else {
        palette.accent_text
    }
}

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

fn general(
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

fn app_info(state: Settings, palette: Palette, i18n: I18n, wide: bool) -> View {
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

fn language_select(palette: Palette, i18n: I18n, locale: Signal<&'static str>) -> View {
    let mut languages = LANGUAGES;
    languages.sort_unstable_by_key(|(code, _)| *code);
    view().test_id("lawnforge-settings-language").child(
        field_select(palette, 42.0, move || {
            let code = locale.get();
            LANGUAGES
                .iter()
                .find(|(value, _)| *value == code)
                .map_or(code, |(_, title)| *title)
                .into()
        })
        .accessibility_label(i18n.t("settings-language"))
        .items(
            languages
                .map(|(code, title)| SelectItem::new(code, title))
                .to_vec(),
        )
        .value(move || SelectValue::from(locale.get()))
        .on_change(move |value: &Option<SharedString>| {
            let Some(value) = value.as_deref() else {
                return;
            };
            if let Some((code, _)) = LANGUAGES.iter().find(|(code, _)| *code == value) {
                preferences::save(Preference::Locale, code);
                i18n::set(code);
                locale.set(code);
            }
        }),
    )
}

fn log_page(state: Settings, palette: Palette, i18n: I18n) -> View {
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

fn section(palette: Palette, title: String) -> View {
    view()
        .gap(px(8.0))
        .child(label(title, 14.0, 600, palette.ink).line_height(px(20.0)))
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

async fn check_latest() -> Result<Update, String> {
    let mut request = HttpRequest::get(API).header("Accept", "application/vnd.github+json");
    request.follow_redirects = false;
    #[cfg(not(target_arch = "wasm32"))]
    let request = request.header("User-Agent", crate::APP_NAME);
    let mut response = pin!(fetch(request));
    let mut deadline = pin!(timer(Duration::from_secs(10)));
    let response = poll_fn(|cx| {
        if let Poll::Ready(response) = response.as_mut().poll(cx) {
            Poll::Ready(response)
        } else if deadline.as_mut().poll(cx).is_ready() {
            Poll::Ready(Err("The update request timed out".into()))
        } else {
            Poll::Pending
        }
    })
    .await?;
    release_status(response.status(), &response.body, VERSION)
}

fn release_status(code: u16, body: &[u8], current: &str) -> Result<Update, String> {
    if !(200..300).contains(&code) {
        return Err(format!("GitHub returned HTTP {code}"));
    }
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let release: Release = serde_json::from_slice(body)
        .map_err(|error| format!("Invalid release response: {error}"))?;
    let latest = semver::Version::parse(release.tag_name.trim().trim_start_matches(['v', 'V']))
        .map_err(|error| format!("Invalid latest release version: {error}"))?;
    let current = semver::Version::parse(current).map_err(|error| error.to_string())?;
    Ok(if latest > current {
        Update::Available(latest.to_string())
    } else {
        Update::Current
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packaged_identity_and_update_permission_match_the_rust_app() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../nsh.json")).unwrap();
        assert_eq!(manifest["name"], crate::APP_NAME);
        assert_eq!(manifest["id"], crate::APP_ID);
        assert_eq!(env!("CARGO_PKG_NAME"), crate::APP_NAME.to_ascii_lowercase());
        let repo = crate::REPOSITORY
            .strip_prefix("https://github.com/")
            .unwrap();
        let path = format!("/repos/{repo}/releases/latest");
        assert_eq!(API, format!("https://api.github.com{path}"));
        let rules = manifest["capabilities"]["network"]["http"]
            .as_array()
            .unwrap();
        assert!(rules.iter().any(|rule| {
            rule["host"] == "api.github.com"
                && rule["methods"] == serde_json::json!(["GET"])
                && rule["paths"] == serde_json::json!([path])
        }));
    }

    #[test]
    fn update_compares_release_versions_and_rejects_invalid_responses() {
        assert!(
            matches!(release_status(200, br#"{"tag_name":"v1.0.10"}"#, "1.0.9"), Ok(Update::Available(v)) if v=="1.0.10")
        );
        assert!(matches!(
            release_status(200, br#"{"tag_name":"v1.0.0"}"#, "1.0.1"),
            Ok(Update::Current)
        ));
        assert!(release_status(503, b"", VERSION).is_err());
        assert!(release_status(200, br#"{"tag_name":"banana"}"#, VERSION).is_err());
        assert!(release_status(200, b"{}", VERSION).is_err());
    }
}

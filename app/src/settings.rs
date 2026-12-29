//! Application preferences, the session log and the manual release check.
mod general;
mod info;
mod logs;
mod updates;

use general::general;
use info::app_info;
use logs::log_page;
use updates::check_latest;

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

fn section(palette: Palette, title: String) -> View {
    view()
        .gap(px(8.0))
        .child(label(title, 14.0, 600, palette.ink).line_height(px(20.0)))
}

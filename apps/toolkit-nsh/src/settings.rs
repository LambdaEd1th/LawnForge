//! Application preferences, the session log and the manual release check.
use std::{
    future::{Future, poll_fn},
    pin::pin,
    task::Poll,
    time::Duration,
};

use nsh_base::{SelectItem, SelectValue, editor, select};
use nsh_core::{
    element::{ElementRef, after_answer, element_ref, modal},
    keymap::Keystroke,
    platform::HttpRequest,
    prelude::*,
};
use toolkit_ui::{application_log_lines, clear_application_logs, push_application_log};

use crate::{
    i18n::{self, I18n, LANGUAGES},
    preferences::{self, Preference},
    rton_page::editor_styles,
    ui::{Palette, button, card, label},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/LambdaEd1th/ed1ths-pvz-toolkit/releases/latest";
const RELEASE: &str = "https://github.com/LambdaEd1th/ed1ths-pvz-toolkit/releases/latest";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Logs,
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
    tail_buttons: [ElementRef; 4],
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
            tail_buttons: std::array::from_fn(|_| element_ref()),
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
        self.visible.set(true);
        self.focus_after_commit(true, self.close_button);
    }

    fn dismiss(self) {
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
        view.element_ref(&self.tail_buttons[tail as usize])
            .capture_keys(move || {
                if self.current_tail() == tail {
                    capture_tab("tab")
                } else {
                    KeyCapture::None
                }
            })
            .on_key_down(move |event: &KeyEvent| {
                if event.key.as_str() == "Tab" && event.default_prevented && !event.modifiers.shift
                {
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
                            "TOOLKIT",
                            "INFO",
                            "UPDATE",
                            format!("Version {version} is available"),
                        );
                        Update::Available(version)
                    }
                    Ok(_) => {
                        push_application_log(
                            "TOOLKIT",
                            "INFO",
                            "UPDATE",
                            format!("Version {VERSION} is up to date"),
                        );
                        Update::Current
                    }
                    Err(error) => {
                        push_application_log(
                            "TOOLKIT",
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

pub(crate) fn panel(
    state: Settings,
    palette: Palette,
    i18n: I18n,
    locale: Signal<&'static str>,
    appearance: Signal<Appearance>,
) -> Modal {
    let title = i18n.t("settings-title");
    modal()
        .animation(ModalAnimation::None)
        .label(title.clone())
        .close_on_escape(true)
        .close_on_backdrop_press(true)
        .on_cancel(move || state.dismiss())
        .bg(rgba(0x00000066))
        .items_center()
        .justify_center()
        .px(px(12.0))
        .py(px(12.0))
        .child(
            card(palette, 26.0)
                .w_full()
                .max_w(px(520.0))
                .max_h(move || px((window().height.0 - 24.0).max(200.0)))
                .gap(px(13.0))
                .p(px(18.0))
                .overflow_hidden()
                .shadow_sm()
                .test_id("toolkit-settings")
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(label(title, 19.0, 750, palette.ink))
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
                                .test_id("toolkit-settings-close")
                                .focusable(true)
                                .w(px(32.0))
                                .h(px(32.0))
                                .rounded(px(10.0))
                                .hover(move |s| s.bg(rgb(palette.control_hover)))
                                .child(label("×", 21.0, 600, palette.muted)),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(5.0))
                        .role(AccessibilityRole::Tablist)
                        .label(i18n.t("settings-pages"))
                        .child(tab(
                            state,
                            palette,
                            i18n.t("settings-general"),
                            Page::General,
                            "toolkit-settings-general",
                        ))
                        .child(tab(
                            state,
                            palette,
                            i18n.t("settings-logs"),
                            Page::Logs,
                            "toolkit-settings-logs",
                        )),
                )
                .child(scroll().min_h(px(0.0)).w_full().child(dynamic(
                    move || match state.page.get() {
                        Page::General => general(state, palette, i18n, locale, appearance),
                        Page::Logs => log_page(state, palette, i18n),
                    },
                ))),
        )
}

fn tab(state: Settings, palette: Palette, name: String, page: Page, id: &'static str) -> View {
    button(name.clone(), move || state.change_page(page))
        .focusable(true)
        .role(AccessibilityRole::Tab)
        .accessibility_state(move || AccessibilityState {
            selected: state.page.get() == page,
            ..Default::default()
        })
        .test_id(id)
        .h(px(34.0))
        .px(px(13.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(move || {
            rgb(if state.page.get() == page {
                palette.accent_soft
            } else {
                palette.control
            })
        })
        .child(label(name, 12.0, 680, palette.ink))
}

fn general(
    state: Settings,
    palette: Palette,
    i18n: I18n,
    locale: Signal<&'static str>,
    appearance: Signal<Appearance>,
) -> View {
    view()
        .gap(px(12.0))
        .role(AccessibilityRole::Group)
        .child(
            section(palette, i18n.t("settings-language"))
                .child(language_select(palette, i18n, locale)),
        )
        .child(
            section(palette, i18n.t("settings-appearance")).child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(5.0))
                    .label(i18n.t("appearance-mode"))
                    .children(
                        [
                            (
                                Appearance::System,
                                "appearance-system",
                                "toolkit-appearance-system",
                            ),
                            (
                                Appearance::Light,
                                "appearance-light",
                                "toolkit-appearance-light",
                            ),
                            (
                                Appearance::Dark,
                                "appearance-dark",
                                "toolkit-appearance-dark",
                            ),
                        ]
                        .map(|(mode, key, id)| {
                            action(palette, i18n.t(key), false, move || {
                                appearance.set(mode);
                                set_color_scheme(mode);
                                preferences::save_appearance(mode);
                            })
                            .bg(move || {
                                rgb(if appearance.get() == mode {
                                    palette.accent_soft
                                } else {
                                    palette.control
                                })
                            })
                            .test_id(id)
                            .when(mode == Appearance::Dark, |view| {
                                state.last_tab_stop(view, FocusTail::DarkAppearance)
                            })
                        }),
                    ),
            ),
        )
        .child(
            section(palette, i18n.t("settings-app-info")).child(
                card(palette, 13.0)
                    .p(px(10.0))
                    .gap(px(8.0))
                    .bg(rgb(palette.surface))
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .child(label(i18n.t("settings-version"), 12.0, 530, palette.muted))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(7.0))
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
                                        action(
                                            palette,
                                            label,
                                            update == Update::Failed,
                                            move || state.check(),
                                        )
                                        .disabled(update == Update::Checking)
                                        .when(matches!(update, Update::Available(_)), |v| {
                                            v.role(AccessibilityRole::Link)
                                        })
                                        .test_id("toolkit-settings-update")
                                        .when(update != Update::Checking, |view| {
                                            state.last_tab_stop(view, FocusTail::Update)
                                        })
                                    }))
                                    .child(label(VERSION, 12.0, 720, palette.ink)),
                            ),
                    )
                    .child(view().h(px(1.0)).bg(rgb(palette.border)))
                    .child(
                        view()
                            .flex_row()
                            .justify_between()
                            .gap(px(5.0))
                            .child(label(i18n.t("settings-license"), 12.0, 530, palette.muted))
                            .child(label("AGPL-3.0-or-later", 12.0, 710, palette.ink)),
                    ),
            ),
        )
}

fn language_select(palette: Palette, i18n: I18n, locale: Signal<&'static str>) -> View {
    view().test_id("toolkit-settings-language").child(
        select()
            .accessibility_label(i18n.t("settings-language"))
            .items(
                LANGUAGES
                    .map(|(code, title)| SelectItem::new(code, title))
                    .to_vec(),
            )
            .value(move || SelectValue::from(locale.get()))
            .trigger(
                card(palette, 12.0)
                    .h(px(37.0))
                    .px(px(10.0))
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .bg(rgb(palette.surface))
                    .child(dynamic(move || {
                        let code = locale.get();
                        let title = LANGUAGES
                            .iter()
                            .find(|(value, _)| *value == code)
                            .map_or(code, |(_, title)| *title);
                        label(title, 12.0, 650, palette.ink)
                    }))
                    .child(label("⌄", 13.0, 650, palette.muted)),
            )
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
    let disabled = move || state.logs.with(Vec::is_empty);
    view()
        .gap(px(9.0))
        .role(AccessibilityRole::Group)
        .test_id("toolkit-log-page")
        .child(
            view()
                .gap(px(4.0))
                .child(label(i18n.t("logs-title"), 13.0, 750, palette.ink))
                .child(dynamic(move || {
                    label(
                        i18n.t_args(
                            "logs-summary",
                            &[("count", state.logs.with(Vec::len).to_string())],
                        ),
                        11.0,
                        530,
                        palette.muted,
                    )
                })),
        )
        .child(
            card(palette, 11.0)
                .bg(rgb(palette.surface))
                .overflow_hidden()
                .min_w(px(0.0))
                .h(move || px((window().height.0 - 310.0).clamp(104.0, 282.0)))
                .test_id("toolkit-log-viewer")
                .child(dynamic(move || {
                    let log = state.logs.with(|lines| lines.join("\n"));
                    if log.is_empty() {
                        return label(i18n.t("logs-empty"), 11.0, 530, palette.faint)
                            .m(px(9.0))
                            .into_element();
                    }
                    editor()
                        .accessibility_label(i18n.t("logs-title"))
                        .default_value(log)
                        .read_only(true)
                        .line_numbers(false)
                        .folding(false)
                        .soft_wrap(true)
                        .highlighting(false)
                        .styles(move || editor_styles(Palette::current()))
                        .font_size(Points(11.0))
                        .line_height(Points(17.0))
                        .size_full()
                        .into_element()
                })),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
                .justify_end()
                .child(
                    state.last_tab_stop(
                        action(palette, i18n.t("logs-refresh"), false, move || {
                            state.refresh_logs()
                        })
                        .test_id("toolkit-logs-refresh"),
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
                        set_clipboard(state.logs.with(|lines| lines.join("\n")));
                        state.copied.set(true);
                    })
                    .disabled(disabled)
                    .test_id("toolkit-logs-copy")
                }))
                .child(
                    state.last_tab_stop(
                        action(palette, i18n.t("logs-clear"), true, move || {
                            clear_application_logs();
                            state.refresh_logs();
                        })
                        .disabled(disabled)
                        .test_id("toolkit-logs-clear"),
                        FocusTail::ClearLogs,
                    ),
                ),
        )
}

fn section(palette: Palette, title: String) -> View {
    view()
        .gap(px(6.0))
        .child(label(title, 11.0, 680, palette.muted))
}

fn action(palette: Palette, name: String, warning: bool, click: impl Fn() + 'static) -> View {
    button(name.clone(), click)
        .focusable(true)
        .gap(px(4.0))
        .min_h(px(31.0))
        .px(px(10.0))
        .rounded(px(9.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .hover(move |s| s.bg(rgb(palette.control_hover)))
        .disabled_style(|s| s.opacity(0.45))
        .child(label(
            name,
            11.0,
            660,
            if warning { palette.error } else { palette.ink },
        ))
}

async fn check_latest() -> Result<Update, String> {
    let mut request = HttpRequest::get(API).header("Accept", "application/vnd.github+json");
    request.follow_redirects = false;
    #[cfg(not(target_arch = "wasm32"))]
    let request = request.header("User-Agent", "Ed1ths-PvZ-Toolkit");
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

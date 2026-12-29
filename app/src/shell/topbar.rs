//! The app bar keeps navigation, document actions, search and preferences
//! independent of a tool's own toolbar and keyboard bindings.
use lawnforge_handoff::ToolKind;
use nsh_core::{
    element::{StyleRefinement, modal},
    prelude::*,
};

use super::{Shell, desk, route_label, shortcuts, sidebar, topbar_height};
use crate::{
    i18n::I18n,
    navigation::AppRoute,
    settings,
    ui::{
        Palette, appearance_motion, button,
        dialog::{FILES_SHORTCUT, SEARCH_SHORTCUT, shortcut_label},
        floating_surface, icon, icons, label,
    },
};

mod breadcrumbs;

// On macOS the tooltip panel can extend above the window at the top edge.
fn bar_tooltip(caption: impl IntoReactive<SharedString>) -> nsh_base::TooltipElement {
    crate::ui::tooltip(caption).placement(Placement::Bottom)
}

/// Search and shortcut help both restore focus to the opener after a click.
/// NSH handles focus restoration when the popup came from the keyboard.
#[derive(Clone, Copy)]
pub(super) struct Popup {
    pub(super) visible: Signal<bool>,
    pub(super) trigger: ElementRef,
    from_button: Stored<bool>,
    owner: Owner,
}

impl Popup {
    pub(super) fn new() -> Self {
        Self {
            visible: signal(false),
            trigger: element_ref(),
            from_button: stored(false),
            owner: Owner::current(),
        }
    }

    pub(super) fn show(self, shell: Shell, from_button: bool) {
        if shell.ready() {
            if window().width.0 <= 1200.0 {
                shell.sidebar.set(false);
            }
            self.from_button.replace(from_button);
            self.visible.set(true);
        }
    }

    pub(super) fn dialog(self, title: String) -> Dialog {
        modal()
            .animation(ModalAnimation::None)
            .label(title)
            .close_on_escape(true)
            .close_on_backdrop_press(true)
            .on_cancel(move || self.dismiss())
            .items_center()
            .justify_center()
            .p(px(12.0))
            .child(
                view()
                    .absolute()
                    .inset_0()
                    .bg(crate::ui::dialog::scrim())
                    .focusable(false)
                    .accessibility_elements_hidden(true)
                    .on_press(move || self.dismiss()),
            )
    }

    pub(super) fn dismiss(self) {
        self.visible.set(false);
        // A keyboard shortcut leaves NSH to restore the original input.
        // Pointer presses can leave the trigger unfocused on desktop.
        if !self.from_button.get() {
            return;
        }
        self.owner.run(|| {
            after_answer(move || {
                if !self.visible.get_untracked() {
                    self.trigger.focus();
                }
            })
        });
    }
}

/// On phones the title sits between two fixed tap targets. Keep the format
/// name intact, falling back to its navigation icon on the smallest screens.
fn mobile_title(route: AppRoute, lang: I18n, files: bool) -> Option<String> {
    let width = window().width.0;
    // Allow for chrome, the compact file switcher and the menu caret.
    let room = width - if width < 360.0 { 222.0 } else { 252.0 } - if files { 52.0 } else { 0.0 };
    let title = route_label(route, &lang);
    let fits = |name: &str| measure_text("700 14px system-ui, sans-serif", name).0 <= room;
    if fits(&title) {
        return Some(title);
    }
    let short = match route {
        AppRoute::Home | AppRoute::Libraries | AppRoute::About => return None,
        AppRoute::Tool(ToolKind::RsbPatch) => "RSBP",
        AppRoute::Tool(ToolKind::CompiledText) => "Text",
        AppRoute::Tool(ToolKind::CryptData) => "Crypt",
        _ => title
            .split_once(' ')
            .map_or(title.as_str(), |(name, _)| name),
    };
    fits(short).then(|| short.to_owned())
}

fn topbar_focus(style: StyleRefinement) -> StyleRefinement {
    style
        .outline(px(2.0))
        .outline_color(|| rgb(Palette::current().focus()))
        .outline_offset(px(2.0))
}

/// Recent workspaces are useful when the navigation drawer is collapsed.
/// Use live tab counts, never file names, in the persistent app bar.
fn recent_tools(shell: Shell, open: Memo<bool>) -> impl IntoElement {
    dynamic(move || {
        let width = window().width.0;
        if open.get() || width < 1220.0 {
            return None;
        }
        let current = shell.route.get();
        let limit = if width < 1340.0 {
            2
        } else if width < 1490.0 {
            3
        } else {
            4
        };
        let targets = shell.dashboard.recent.with(|tools| {
            // Home already has a labeled action for the last workspace.
            tools
                .iter()
                .skip(usize::from(current == AppRoute::Home))
                .copied()
                .filter(|tool| tool.route() != current && shell.tab_count(tool.route()) > 0)
                .take(limit)
                .collect::<Vec<_>>()
        });
        if targets.is_empty() {
            return None;
        }
        let lang = I18n::new(shell.locale.get());
        let p = Palette::current();
        Some(
            view()
                .test_id("lawnforge-recent-tools")
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap(px(4.0))
                .children(targets.into_iter().map(move |tool| {
                    let caption = lang.with_tool("home-resume", tool.label);
                    button(caption.clone(), move || shell.open(tool.route()))
                        .test_id(&format!("lawnforge-recent-{}", tool.slug))
                        .tooltip(bar_tooltip(caption))
                        .focusable(true)
                        .size(px(42.0))
                        .rounded_full()
                        .hover(move |s| s.bg(rgb(p.control_hover)))
                        .child(crate::home::tool_badge(p, tool, 34.0))
                })),
        )
    })
}

fn file_commands(shell: Shell, total: Memo<usize>, theme_ready: Memo<bool>) -> impl IntoElement {
    let tool = move || shell.route.get().kind().is_some();
    let lang = move || I18n::new(shell.locale.get());
    when(
        move || tool() || total.get() > 0,
        move || {
            let action = move |id: &'static str,
                               key: &'static str,
                               path: &'static str,
                               run: Box<dyn Fn()>| {
                button("", run)
                    .test_id(id)
                    .label(move || SharedString::from(lang().t(key)))
                    .focusable(true)
                    .focus_visible(topbar_focus)
                    .h(px(40.0))
                    .min_w(px(40.0))
                    .px(|| {
                        px(if window().width.0 >= 1280.0 {
                            12.0
                        } else {
                            7.0
                        })
                    })
                    .rounded_full()
                    .hover(|s| s.bg(|| rgb(Palette::current().control)))
                    .child(dynamic(move || icon(path, Palette::current().ink, 19.0)))
                    .child(when(
                        || window().width.0 >= 1280.0,
                        move || {
                            text(move || SharedString::from(lang().t(key)))
                                .text_size(px(13.0))
                                .font_weight(FontWeight(600))
                                .text_color(|| rgb(Palette::current().ink))
                        },
                    ))
            };
            appearance_motion::colors(
                floating_surface(),
                appearance_motion::CHROME_MS,
                theme_ready,
            )
            .test_id("lawnforge-workspace-commands")
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .rounded_full()
            .h(|| {
                px(if window().width.0 <= 720.0 {
                    50.0
                } else {
                    54.0
                })
            })
            .px(|| px(if window().width.0 < 360.0 { 2.0 } else { 5.0 }))
            .gap(px(2.0))
            .child(when(
                move || tool() && window().width.0 > 800.0,
                move || {
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(1.0))
                        .child(action(
                            "lawnforge-quick-open",
                            "desk-open",
                            crate::ui::workspace::OPEN_FOLDER,
                            Box::new(move || shell.browse()),
                        ))
                        .child(action(
                            "lawnforge-quick-new",
                            "desk-new",
                            icons::PLUS,
                            Box::new(move || shell.show_sheet(desk::Sheet::New)),
                        ))
                },
            ))
            .child(
                button("", move || shell.show_sheet(desk::Sheet::Documents))
                    .test_id("lawnforge-switch-files")
                    .tooltip(bar_tooltip(move || {
                        let shortcut = shortcut_label(FILES_SHORTCUT);
                        SharedString::from(format!("{}   {shortcut}", lang().t("desk-documents")))
                    }))
                    .label(move || SharedString::from(lang().t("desk-documents")))
                    .accessibility_state(move || AccessibilityState {
                        has_popup: true,
                        expanded: Some(shell.desk.sheet.get() == Some(desk::Sheet::Documents)),
                        ..Default::default()
                    })
                    .focusable(true)
                    .h(px(40.0))
                    .min_w(px(40.0))
                    .rounded_full()
                    .px(|| px(if window().width.0 <= 540.0 { 6.0 } else { 11.0 }))
                    .gap(px(6.0))
                    .bg(|| rgb(Palette::current().accent_soft))
                    .hover(|s| {
                        s.bg(|| {
                            rgb(crate::ui::mix(
                                Palette::current().accent_soft,
                                Palette::current().accent,
                                18,
                            ))
                        })
                    })
                    .child(dynamic(|| {
                        icon(icons::STACK, Palette::current().on_soft, 20.0)
                    }))
                    .child(when(
                        || window().width.0 > 540.0,
                        move || {
                            text(move || SharedString::from(total.get().to_string()))
                                .font_weight(FontWeight(700))
                                .text_size(px(13.0))
                                .text_color(|| rgb(Palette::current().on_soft))
                        },
                    ))
                    .child(when(
                        move || window().width.0 <= 540.0 && total.get() > 0,
                        || {
                            view()
                                .absolute()
                                .right(px(4.0))
                                .top(px(4.0))
                                .size(px(7.0))
                                .rounded_full()
                                .bg(|| rgb(Palette::current().accent_text))
                        },
                    )),
            )
        },
    )
}

pub(super) fn bar(
    shell: Shell,
    open: Memo<bool>,
    compact: Memo<bool>,
    narrow: Memo<bool>,
    theme_ready: Memo<bool>,
) -> View {
    let focus = shell.nav_focus;
    let keys = sidebar::overlay_keys();
    let icon_search = || window().width.0 < 940.0;
    let tiny = || window().width.0 < 360.0;
    let total = computed(move || shell.document_count());
    let files = computed(move || shell.route.get().kind().is_some() || total.get() > 0);
    let lang = move || I18n::new(shell.locale.get());
    let capsule = move || {
        appearance_motion::colors(
            floating_surface(),
            appearance_motion::CHROME_MS,
            theme_ready,
        )
        .h(move || px(if narrow.get() { 50.0 } else { 54.0 }))
        .rounded_full()
        .flex_row()
        .items_center()
        .px(move || px(if tiny() { 2.0 } else { 5.0 }))
    };
    let action = |act: Box<dyn Fn()>| {
        button("", act)
            .size(px(40.0))
            .flex_shrink_0()
            .focusable(true)
            .rounded_full()
            .focus_visible(topbar_focus)
            .transition_colors()
            .duration(160.0)
            .style_when(reduce_motion, |s| s.transition_none())
            .hover(|s| s.bg(|| rgb(Palette::current().control_hover)))
    };
    view()
        .test_id("lawnforge-topbar")
        .capture_keys(move || {
            if open.get() && compact.get() && !shell.overlay_open() {
                keys.clone()
            } else {
                KeyCapture::None
            }
        })
        .on_key_down(move |event: &KeyEvent| focus.key(shell, None, event))
        .h(move || px(topbar_height(narrow.get())))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(move || {
            px(if window().width.0 < 360.0 {
                4.0
            } else if narrow.get() {
                6.0
            } else {
                12.0
            })
        })
        .child(
            capsule()
                .test_id("lawnforge-brand-bar")
                .flex_shrink_0()
                .min_w(px(0.0))
                .pr(move || px(if tiny() { 2.0 } else { 6.0 }))
                .gap(|| px(if window().width.0 < 360.0 { 1.0 } else { 6.0 }))
                .child(
                    action(Box::new(move || {
                        focus.toggle(shell, open.get_untracked(), compact.get_untracked())
                    }))
                    .label(move || SharedString::from(lang().t("topbar-toggle-navigation")))
                    .test_id("lawnforge-nav-toggle")
                    .element_ref(&focus.trigger)
                    .accessibility_controls(Some(focus.sidebar))
                    .accessibility_state(move || AccessibilityState {
                        expanded: Some(open.get()),
                        ..Default::default()
                    })
                    .child(dynamic(|| icon(icons::MENU, Palette::current().ink, 22.0))),
                )
                .child(
                    button("", move || shell.open(AppRoute::Home))
                        .label(move || SharedString::from(lang().t("app-name")))
                        .test_id("lawnforge-home")
                        .focusable(true)
                        .focus_visible(topbar_focus)
                        .min_w(px(32.0))
                        .h(px(40.0))
                        .rounded_full()
                        .gap(px(7.0))
                        .child(when(
                            move || !narrow.get(),
                            || dynamic(|| icons::brand(Palette::current(), 27.0)),
                        ))
                        .child(dynamic(move || {
                            let route = shell.route.get();
                            let name = if narrow.get() {
                                mobile_title(route, lang(), files.get())
                            } else if files.get() && window().width.0 < 1100.0 {
                                return None;
                            } else {
                                Some(lang().t("app-name"))
                            };
                            Some(match name {
                                Some(name) => appearance_motion::colors(
                                    text(name)
                                        .text_size(px(if narrow.get() { 14.0 } else { 17.0 }))
                                        .line_height(px(22.0))
                                        .letter_spacing(px(-0.35))
                                        .font_weight(FontWeight(700))
                                        .text_color(|| rgb(Palette::current().ink))
                                        .flex_shrink_1()
                                        .min_w(px(0.0))
                                        .truncate(),
                                    appearance_motion::CHROME_MS,
                                    theme_ready,
                                )
                                .into_element(),
                                None => icon(icons::route(route), Palette::current().ink, 22.0)
                                    .into_element(),
                            })
                        })),
                )
                .child(breadcrumbs::path(shell, narrow)),
        )
        .child(recent_tools(shell, open))
        .child(view().flex_1().min_w(px(0.0)))
        .child(file_commands(shell, total, theme_ready))
        // Keep both path segments readable when recent files and translated
        // commands share the bar. Yield the search field's extra space first.
        .child(
            capsule()
                .flex_shrink_1()
                .min_w(move || px(if icon_search() { 42.0 } else { 172.0 }))
                .px(move || px(if icon_search() { 0.0 } else { 5.0 }))
                .child(
                    button("", move || shell.search.show(shell, true))
                        .label(move || SharedString::from(lang().t("tools-search")))
                        .test_id("lawnforge-search-open")
                        .min_w(px(0.0))
                        .flex_shrink_1()
                        .element_ref(&shell.search.trigger)
                        .accessibility_state(move || AccessibilityState {
                            expanded: Some(shell.search.visible.get()),
                            has_popup: true,
                            ..Default::default()
                        })
                        .focusable(true)
                        .rounded_full()
                        .focus_visible(topbar_focus)
                        .hover(|s| s.bg(|| rgb(Palette::current().control)))
                        .w(move || {
                            px(if tiny() {
                                40.0
                            } else if icon_search() {
                                48.0
                            } else {
                                (window().width.0 * 0.22).clamp(184.0, 310.0)
                            })
                        })
                        .h(move || px(if icon_search() { 48.0 } else { 42.0 }))
                        .px(move || px(if icon_search() { 0.0 } else { 12.0 }))
                        .child(dynamic(|| {
                            icon(icons::SEARCH, Palette::current().muted, 21.0)
                        }))
                        .child(when(
                            move || !icon_search(),
                            move || {
                                view()
                                    .flex_row()
                                    .items_center()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(
                                        text(move || SharedString::from(lang().t("tools-search")))
                                            .text_size(px(14.0))
                                            .text_color(|| rgb(Palette::current().muted))
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .truncate(),
                                    )
                                    .child(
                                        view()
                                            .rounded(px(8.0))
                                            .px(px(7.0))
                                            .py(px(4.0))
                                            .bg(|| rgb(Palette::current().control))
                                            .child(
                                                label(
                                                    shortcut_label(SEARCH_SHORTCUT),
                                                    12.0,
                                                    550,
                                                    0,
                                                )
                                                .text_color(|| rgb(Palette::current().muted)),
                                            ),
                                    )
                            },
                        )),
                ),
        )
        .child(
            capsule()
                .flex_shrink_0()
                .gap(px(2.0))
                .child(when(shortcuts::available, move || {
                    let help = shell.shortcuts;
                    action(Box::new(move || help.show(shell, true)))
                        .test_id("lawnforge-shortcuts-open")
                        .label(move || SharedString::from(lang().t("shortcuts-help")))
                        .tooltip(bar_tooltip(move || {
                            SharedString::from(format!("{} (/)", lang().t("shortcuts-help")))
                        }))
                        .element_ref(&help.trigger)
                        .accessibility_state(move || AccessibilityState {
                            expanded: Some(help.visible.get()),
                            has_popup: true,
                            ..Default::default()
                        })
                        .child(dynamic(|| {
                            icon(icons::KEYBOARD, Palette::current().ink, 22.0)
                        }))
                }))
                .child(
                    action(Box::new(move || shell.settings.toggle()))
                        .test_id("lawnforge-settings-open")
                        .label(move || SharedString::from(lang().t("topbar-open-settings")))
                        .element_ref(&shell.settings.trigger)
                        .accessibility_state(move || AccessibilityState {
                            expanded: Some(shell.settings.visible.get()),
                            has_popup: true,
                            ..Default::default()
                        })
                        .bg(move || {
                            if shell.settings.visible.get() {
                                rgb(Palette::current().accent_soft)
                            } else {
                                rgba(0)
                            }
                        })
                        .child(dynamic(move || {
                            let p = Palette::current();
                            icon(
                                settings::GEAR,
                                if shell.settings.visible.get() {
                                    p.on_soft
                                } else {
                                    p.ink
                                },
                                21.0,
                            )
                        })),
                ),
        )
}

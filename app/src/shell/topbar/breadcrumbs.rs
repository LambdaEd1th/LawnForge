//! One path through the shell. NSH cascades the groups on desktop and
//! replaces one level at a time in a phone sheet.
use lawnforge_handoff::ToolKind;
use nsh_base::{MenuElement, MenuEvent, menu, menu_item, submenu};
use nsh_core::{element::linked_signal, prelude::*};

use super::{Shell, bar_tooltip, route_label, topbar_focus};
use crate::{
    home::family_colors,
    i18n::I18n,
    navigation::{AppRoute, NavGroup},
    tool_registry::Family,
    ui::{
        Palette, button, dialog, expressive, file_menu, icon, icons, label, mix,
        workspace::document_shadow,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Directory,
    Siblings,
}

#[derive(Clone, Copy)]
struct Path {
    shell: Shell,
    lang: I18n,
    p: Palette,
    narrow: bool,
}

pub(super) fn path(shell: Shell, narrow: Memo<bool>) -> impl IntoElement {
    dynamic(move || {
        let path = Path {
            shell,
            lang: I18n::new(shell.locale.get()),
            p: Palette::current(),
            narrow: narrow.get(),
        };
        path.render()
    })
}

impl Path {
    fn render(self) -> View {
        let Self {
            shell,
            lang,
            p,
            narrow,
        } = self;
        let group = computed(move || shell.route.get().group());
        let trail = view()
            .test_id("lawnforge-breadcrumbs")
            .flex_row()
            .items_center()
            .min_w(px(0.0));
        if narrow {
            // The compact home link already carries the current page title.
            return trail.flex_shrink_0().child(self.menu(Level::Directory));
        }
        // Keep menu triggers mounted across navigation. NSH can then restore
        // keyboard focus to the same control after the user chooses a page.
        let trail = trail.child(divider(p)).child(dynamic(move || {
            let NavGroup::Tools(family) = group.get()? else {
                return None;
            };
            let name = lang.t(family.key());
            let title = lang.t_args("topbar-browse-group", &[("group", name.clone())]);
            Some(
                button(title.clone(), move || {
                    shell.dashboard.browse_family(family);
                    shell.open(AppRoute::Home);
                })
                .test_id("lawnforge-breadcrumb-parent")
                .tooltip(bar_tooltip(title))
                .h(px(38.0))
                .px(px(6.0))
                .rounded_full()
                .focusable(true)
                .focus_visible(topbar_focus)
                .hover(move |s| s.bg(rgb(p.control_hover)))
                .child(label(name, 13.0, 550, p.muted)),
            )
        }));
        trail.child(self.menu(Level::Directory)).child(when(
            move || group.get().is_some(),
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .min_w(px(0.0))
                    .child(divider(p))
                    .child(self.menu(Level::Siblings))
            },
        ))
    }

    fn menu(self, level: Level) -> MenuElement {
        let Self {
            p,
            shell,
            lang,
            narrow,
        } = self;
        // Keyboard shortcuts and file handoffs can leave this page without
        // selecting a menu item. Don't reopen the old menu after a dialog.
        let expanded = linked_signal(move || {
            shell.route.get();
            shell.overlay_open();
            false
        });
        // A dialog opened from the keyboard outlives the focused menu item.
        // Return to its button on dismissal, unless the dialog navigated away.
        let origin = element_ref();
        let was_open = stored(false);
        let interrupted = stored(None);
        effect(move || {
            let previous = was_open.replace(expanded.get());
            if shell.overlay_open() {
                if previous {
                    interrupted.replace(Some(shell.route.get_untracked()));
                }
            } else if interrupted.replace(None) == Some(shell.route.get_untracked()) {
                after_answer(move || origin.focus());
            }
        });
        let directory = level == Level::Directory;
        let trigger = button("", || {})
            .element_ref(&origin)
            .test_id(if directory {
                "lawnforge-breadcrumb-groups"
            } else {
                "lawnforge-breadcrumb-pages"
            })
            .label(move || {
                SharedString::from(if directory && !narrow {
                    lang.t("topbar-browse")
                } else {
                    lang.t_args(
                        "topbar-switch-page",
                        &[("page", route_label(shell.route.get(), &lang))],
                    )
                })
            })
            .focusable(true)
            .focus_visible(topbar_focus)
            .h(px(38.0))
            .min_w(px(if narrow { 38.0 } else { 36.0 }))
            .px(px(8.0))
            .gap(px(4.0))
            .rounded_full()
            .hover(move |s| s.bg(rgb(p.control_hover)))
            .style_when(move || expanded.get(), move |s| s.bg(rgb(p.accent_soft)))
            .child(dynamic(move || {
                if narrow {
                    return None;
                }
                let route = shell.route.get();
                let caption = match (level, route.group()) {
                    (Level::Siblings, _) => route_label(route, &lang),
                    (Level::Directory, Some(NavGroup::Tools(_))) => return None,
                    (Level::Directory, group) => lang.t(group.map_or("nav-home", NavGroup::key)),
                };
                Some(label(caption, 14.0, 600, p.ink).flex_shrink_1().truncate())
            }))
            .child(expressive::arrow(p.muted, move || expanded.get()));
        menu()
            .min_w(px(0.0))
            .flex_shrink_1()
            .trigger(trigger)
            .open(move || Some(expanded.get()))
            .on_open_change(move |event: &MenuEvent| {
                if let MenuEvent::OpenChange(open, _) = *event {
                    if open && window().width.0 <= 1200.0 {
                        shell.sidebar.set(false);
                    }
                    expanded.set(open);
                }
            })
            .offset(px(12.0))
            .margin(px(8.0))
            .backdrop_style(|s| s.bg(dialog::scrim()))
            .popup_style(move |s| {
                let s = if is_desktop() { s.w(px(248.0)) } else { s };
                s.p(px(7.0))
                    .rounded(px(21.0))
                    .bg(rgb(p.strong_surface()))
                    .shadow(document_shadow(p.dark))
            })
            .child(dynamic(move || {
                let route = shell.route.get();
                let items = view();
                if directory {
                    items
                        .child(self.page(AppRoute::Home))
                        .child(file_menu::divider(p))
                        .children(NavGroup::all().map(|group| self.section(group)))
                } else if let Some(group) = route.group() {
                    items.children(group.routes().map(|item| self.page(item)))
                } else {
                    items
                }
            }))
    }

    fn section(self, group: NavGroup) -> impl IntoElement {
        let Self {
            p,
            lang,
            shell,
            narrow,
        } = self;
        let title = lang.t(group.key());
        let current = shell.route.get().group() == Some(group);
        let (ink, fill) = match group {
            NavGroup::Tools(family) => family_colors(family, p),
            NavGroup::Developer => (p.muted, p.control),
        };
        // Two popups cannot fit beside one another in a narrow desktop
        // window. A single scrollable menu keeps typeahead and arrow keys.
        if narrow && is_desktop() {
            return view()
                .child(
                    label(title, 12.0, 650, ink)
                        .role(AccessibilityRole::Header)
                        .mx(px(12.0))
                        .mt(px(12.0))
                        .mb(px(4.0)),
                )
                .children(group.routes().map(|item| self.page(item)))
                .into_element();
        }
        let symbol = match group {
            NavGroup::Tools(Family::Archives) => AppRoute::Tool(ToolKind::Pak),
            NavGroup::Tools(Family::Data) => AppRoute::Tool(ToolKind::Rton),
            NavGroup::Tools(Family::Motion) => AppRoute::Tool(ToolKind::Pam),
            NavGroup::Tools(Family::Audio) => AppRoute::Tool(ToolKind::Wem),
            NavGroup::Developer => AppRoute::Libraries,
        };
        let row = view()
            .h(px(46.0))
            .px(px(12.0))
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .rounded(px(14.0))
            .cursor(Cursor::Pointer)
            .hover(move |s| s.bg(rgb(p.control_hover)))
            .focus(move |s| s.bg(rgb(p.control_hover)));
        submenu()
            .offset(px(4.0))
            .trigger(
                row.clone()
                    .test_id(&format!("lawnforge-go-{}", group.key()))
                    .label(title.clone())
                    .when(current, |s| s.bg(rgb(p.accent_soft)))
                    .child(
                        view()
                            .size(px(26.0))
                            .rounded(px(9.0))
                            .bg(rgb(fill))
                            .items_center()
                            .justify_center()
                            .child(icon(icons::route(symbol), ink, 17.0)),
                    )
                    .child(
                        label(
                            title.clone(),
                            14.0,
                            600,
                            if current { p.on_soft } else { p.ink },
                        )
                        .flex_1(),
                    )
                    .child(icon(icons::CHEVRON, p.muted, 16.0)),
            )
            .back(
                row.test_id("lawnforge-breadcrumb-back")
                    .role(AccessibilityRole::Button)
                    .label(lang.t("topbar-back"))
                    .child(icon(icons::ARROW, p.accent_text, 20.0).rotate(deg(180.0)))
                    .child(label(title, 15.0, 650, p.accent_text)),
            )
            .children(group.routes().map(move |item| self.page(item)))
            .into_element()
    }

    fn page(self, route: AppRoute) -> impl IntoElement {
        let Self { shell, lang, p, .. } = self;
        let active = shell.route.get() == route;
        let title = route_label(route, &lang);
        let ink = if active { p.on_soft } else { p.ink };
        let hover = if active {
            mix(p.accent_soft, p.accent, 12)
        } else {
            p.control_hover
        };
        menu_item()
            .test_id(&format!("lawnforge-go-{}", route.slug()))
            .accessibility_label(title.clone())
            .role(AccessibilityRole::MenuItemRadio)
            .checked(Some(active))
            .on_select(move || {
                if !active {
                    shell.open(route);
                }
            })
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .h(px(46.0))
            .px(px(12.0))
            .rounded(px(14.0))
            .cursor(Cursor::Pointer)
            .when(active, |s| s.bg(rgb(p.accent_soft)))
            .hover(move |s| s.bg(rgb(hover)))
            .focus(move |s| s.bg(rgb(hover)))
            .child(icon(
                icons::route(route),
                if active { ink } else { p.muted },
                20.0,
            ))
            .child(
                label(title, 14.0, if active { 650 } else { 520 }, ink)
                    .flex_1()
                    .truncate(),
            )
            .child(active.then(|| icon(icons::CHECK, ink, 18.0)))
    }
}

fn divider(p: Palette) -> impl IntoElement {
    label("/", 15.0, 450, p.faint)
        .mx(px(4.0))
        .accessibility_elements_hidden(true)
}

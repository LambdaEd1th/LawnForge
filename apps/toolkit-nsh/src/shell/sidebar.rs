//! The docked navigation and compact overlay share a mounted, scrollable list.
use nsh_core::{AccessibilityCurrent, keymap::Keystroke, prelude::*};

use super::{Shell, available, route_label};
use crate::{i18n::I18n, navigation::AppRoute, settings, tool_registry::TOOLS, ui::Palette};

pub(super) const DOCKED_WIDTH: f32 = 256.0;
const LIBRARIES: usize = TOOLS.len() + 1;
const ABOUT: usize = LIBRARIES + 1;
const ENTRIES: usize = ABOUT + 1;

fn route_at(index: usize) -> AppRoute {
    match index {
        0 => AppRoute::Home,
        LIBRARIES => AppRoute::Libraries,
        ABOUT => AppRoute::About,
        _ => TOOLS[index - 1].route,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Focus {
    pub(super) trigger: ElementRef,
    pub(super) sidebar: ElementRef,
    rows: [ElementRef; ENTRIES],
    scroll: ElementRef,
    offset: Signal<f32>,
    owner: Owner,
}

impl Focus {
    pub(super) fn new() -> Self {
        Self {
            trigger: element_ref(),
            sidebar: element_ref(),
            rows: std::array::from_fn(|_| element_ref()),
            scroll: element_ref(),
            offset: signal(0.0),
            owner: Owner::current(),
        }
    }

    pub(super) fn toggle(self, shell: Shell, open: bool, compact: bool) {
        if open && compact {
            self.dismiss(shell);
            return;
        }
        shell.sidebar.set(Some(!open));
        if !open && compact {
            let offset = self.offset.get_untracked();
            self.owner.run(|| {
                after_answer(move || {
                    if shell.sidebar.get_untracked() == Some(true) {
                        self.rows[0].focus();
                        // Web/native focusing a pressable can scroll it into view,
                        // but opening the list keeps the user's previous scroll.
                        if offset > 0.0 {
                            self.scroll.scroll_to(point(px(0.0), px(offset)), false);
                        }
                    }
                });
            });
        }
    }

    pub(super) fn dismiss(self, shell: Shell) {
        shell.sidebar.set(Some(false));
        self.restore(shell);
    }

    fn restore(self, shell: Shell) {
        self.owner.run(|| {
            after_answer(move || {
                if shell.sidebar.get_untracked() == Some(false) {
                    self.trigger.focus();
                }
            });
        });
    }

    pub(super) fn key(self, shell: Shell, index: Option<usize>, event: &KeyEvent) {
        if !event.default_prevented || shell.settings.visible.get_untracked() {
            return;
        }
        match event.key.as_str() {
            "Escape" => self.dismiss(shell),
            "Tab" => {
                let increment = if event.modifiers.shift {
                    ENTRIES - 1
                } else {
                    1
                };
                let start = index.unwrap_or(if event.modifiers.shift {
                    0
                } else {
                    ENTRIES - 1
                });
                if let Some(next) = (1..=ENTRIES)
                    .map(|distance| (start + distance * increment) % ENTRIES)
                    .find(|&next| available(route_at(next)))
                {
                    self.rows[next].focus();
                }
            }
            _ => {}
        }
    }
}

pub(super) fn overlay_keys() -> KeyCapture {
    KeyCapture::keys(["tab", "shift+tab", "escape"].map(|binding| {
        Keystroke::parse_with(binding, false).expect("valid navigation key binding")
    }))
}

pub(super) fn backdrop(shell: Shell, top: f32) -> View {
    let focus = shell.nav_focus;
    view()
        .test_id("toolkit-nav-backdrop")
        .absolute()
        .z_index(1)
        .top(px(top))
        .bottom_0()
        .left_0()
        .right_0()
        .bg(rgba(0x0d161443))
        .backdrop_blur(px(3.0))
        .role(AccessibilityRole::Button)
        .label(move || {
            SharedString::from(I18n::new(shell.locale.get()).t("sidebar-close-navigation"))
        })
        .focusable(false)
        .on_press(move || focus.dismiss(shell))
}

pub(super) fn panel(shell: Shell, open: Memo<bool>, compact: Memo<bool>, width: Memo<f32>) -> View {
    let focus = shell.nav_focus;
    let keys = overlay_keys();
    view()
        .test_id("toolkit-sidebar")
        .element_ref(&focus.sidebar)
        .role(AccessibilityRole::Navigation)
        .label(move || SharedString::from(I18n::new(shell.locale.get()).t("sidebar-navigation")))
        .accessibility_elements_hidden(move || !open.get())
        .style_with(move |style| if open.get() { style } else { style.invisible() })
        .absolute()
        .z_index(2)
        .top(px(88.0))
        .bottom(px(12.0))
        .left(px(12.0))
        .w(move || {
            px(if compact.get() {
                (width.get() - 34.0).clamp(0.0, 280.0)
            } else {
                DOCKED_WIDTH
            })
        })
        .min_h(px(0.0))
        .overflow_hidden()
        .rounded(px(28.0))
        .px(px(10.0))
        .pt(px(14.0))
        .pb(px(11.0))
        .border_1()
        .border_color(|| rgb(Palette::current().border))
        .bg(|| rgba((Palette::current().card << 8) | 0xc2))
        .backdrop_blur(px(20.0))
        .backdrop_saturate(1.7)
        .shadow_sm()
        .capture_keys(move || {
            if open.get() && compact.get() && !shell.settings.visible.get() {
                keys.clone()
            } else {
                KeyCapture::None
            }
        })
        .child(
            scroll()
                .test_id("toolkit-sidebar-scroll")
                .element_ref(&focus.scroll)
                .flex_1()
                .min_h(px(0.0))
                // The Web host's persistent native bar is much brighter than
                // the legacy overlay indicator. Wheel, touch and key scrolling stay enabled.
                .scrollbar(cfg!(not(target_arch = "wasm32")))
                .on_scroll(move |event: &ScrollEvent| {
                    let offset = event.offset.y.0;
                    if offset.is_finite() && open.get_untracked() {
                        focus.offset.set(offset.max(0.0));
                    }
                })
                .child(
                    view()
                        .gap(px(20.0))
                        .child(group(shell, "nav-overview").child(row(shell, compact, 0)))
                        .child(
                            group(shell, "nav-workspaces").children(
                                (1..=TOOLS.len()).map(|index| row(shell, compact, index)),
                            ),
                        )
                        .child(
                            group(shell, "nav-developer").children(
                                [LIBRARIES, ABOUT].map(|index| row(shell, compact, index)),
                            ),
                        ),
                ),
        )
}

fn group(shell: Shell, key: &'static str) -> View {
    view().gap(px(4.0)).child(
        chrome_text(
            move || SharedString::from(I18n::new(shell.locale.get()).t(key).to_uppercase()),
            11.0,
            700,
            || rgb(Palette::current().faint),
        )
        .line_height(px(16.5))
        .letter_spacing(px(1.32))
        .px(px(12.0))
        .pb(px(6.0)),
    )
}

fn row(shell: Shell, compact: Memo<bool>, index: usize) -> View {
    let route = route_at(index);
    let (slug, glyph, glyph_size, experimental) = match index {
        0 => ("home", "⌂", 13.0, false),
        LIBRARIES => ("libraries", "◇", 13.0, false),
        ABOUT => ("about", "i", 13.0, false),
        _ => {
            let tool = TOOLS[index - 1];
            let size = match route {
                AppRoute::Pam | AppRoute::Rton => 11.0,
                AppRoute::CompiledText => 13.0,
                _ => 12.0,
            };
            (tool.slug, tool.nav_glyph, size, tool.experimental)
        }
    };
    let focus = shell.nav_focus;
    let active = move || shell.route.get() == route;
    let color = move || {
        let palette = Palette::current();
        rgb(if active() {
            settings::selected_tab_ink(palette)
        } else {
            palette.muted
        })
    };
    let background = move || {
        if active() {
            rgb(Palette::current().accent_soft)
        } else {
            rgba(0)
        }
    };
    let title = move || SharedString::from(route_label(route, &I18n::new(shell.locale.get())));
    view()
        .test_id(&format!("toolkit-nav-{slug}"))
        .element_ref(&focus.rows[index])
        .role(AccessibilityRole::Button)
        .label(title)
        .accessibility_state(move || AccessibilityState {
            current: active().then_some(AccessibilityCurrent::Page),
            ..Default::default()
        })
        .focusable(true)
        .disabled(!available(route))
        .on_press(move || {
            shell.open(route);
            if compact.get_untracked() {
                focus.restore(shell);
            }
        })
        .on_key_down(move |event: &KeyEvent| focus.key(shell, Some(index), event))
        .cursor(Cursor::Pointer)
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .h(px(42.0))
        .flex_shrink_0()
        .rounded(px(12.0))
        .px(px(10.0))
        .bg(background)
        .hover(move |style| {
            style.bg(move || {
                if active() {
                    background()
                } else {
                    rgba(0x72918c14)
                }
            })
        })
        .focus_visible(|style| {
            style
                .outline(px(2.0))
                .outline_color(|| rgb(Palette::current().accent))
                .outline_offset(px(-2.0))
        })
        .active(|style| style.opacity(0.85))
        .child(
            chrome_text(glyph, glyph_size, 700, color)
                .font_family("monospace")
                .w(px(28.0))
                .flex_shrink_0()
                .text_center()
                .accessibility_elements_hidden(true),
        )
        .child(
            chrome_text(title, 12.0, 600, color)
                .flex_1()
                .number_of_lines(1),
        )
        .child(experimental.then(exp_badge))
}

fn chrome_text<C>(value: C, size: f32, weight: u16, color: impl IntoReactive<AdaptiveColor>) -> Text
where
    C: IntoReactive<SharedString>,
{
    text(value)
        .text_color(color)
        .text_size(px(size))
        .line_height(px(size * 1.35))
        .font_weight(FontWeight(weight))
        .min_w(px(0.0))
}

fn exp_badge() -> View {
    view()
        .test_id("toolkit-nav-experimental")
        .rounded_full()
        .border_1()
        .border_color(|| rgba((Palette::current().warning << 8) | 0x50))
        .bg(|| rgba((Palette::current().warning << 8) | 0x14))
        .px(px(5.0))
        .py(px(3.0))
        .flex_shrink_0()
        .child(
            chrome_text("EXP", 7.0, 850, || rgb(Palette::current().warning))
                .letter_spacing(px(0.42)),
        )
}

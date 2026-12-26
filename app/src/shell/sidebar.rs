//! The docked navigation and compact overlay share a mounted, scrollable list.
use nsh_core::{
    AccessibilityCurrent, LayoutCurve, LayoutTransition, animation::Easing, keymap::Keystroke,
    prelude::*,
};

use super::{Shell, available, route_label};
use crate::{
    i18n::I18n,
    navigation::AppRoute,
    settings,
    tool_registry::TOOLS,
    ui::{Palette, animated_presence, appearance_motion, island},
};

pub(super) const DOCKED_WIDTH: f32 = 256.0;
const SLIDE_MS: f32 = 420.0;
const SLIDE_CURVE: [f32; 4] = [0.38, 1.21, 0.22, 1.0];
const FADE_MS: f32 = 240.0;
const BACKDROP_MS: f32 = 220.0;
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
    pub(super) content: ElementRef,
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
            content: element_ref(),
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
        shell.sidebar.set(!open);
        if !open && compact {
            let offset = self.offset.get_untracked();
            self.owner.run(|| {
                after_answer(move || {
                    if shell.sidebar.get_untracked() {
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
        shell.sidebar.set(false);
        self.restore(shell);
    }

    pub(super) fn animate_content_inset(self) {
        // Move the workspace frame with the dock without rebuilding the
        // workspace at each intermediate width.
        self.content.animate_layout(LayoutTransition::new(
            LayoutCurve::Bezier(SLIDE_CURVE),
            SLIDE_MS,
        ));
    }

    fn restore(self, shell: Shell) {
        self.owner.run(|| {
            after_answer(move || {
                if !shell.sidebar.get_untracked() {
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

pub(super) fn backdrop(
    shell: Shell,
    open: Memo<bool>,
    compact: Memo<bool>,
    narrow: Memo<bool>,
) -> View {
    let focus = shell.nav_focus;
    let active = computed(move || open.get() && compact.get());
    let visible = animated_presence(move || active.get(), || true);
    let opacity = animated_value(if active.get_untracked() { 1.0 } else { 0.0 });
    let previous = stored(active.get_untracked());
    effect(move || {
        let show = active.get();
        let changed = previous.replace(show) != show;
        if reduce_motion() {
            opacity.set(if show { 1.0 } else { 0.0 });
        } else if changed {
            let end = opacity.timing(if show { 1.0 } else { 0.0 }, BACKDROP_MS, Easing::EASE);
            if !show {
                drop(spawn(async move {
                    if end.await && !active.get_untracked() {
                        visible.set(false);
                    }
                }));
            }
        }
    });

    view()
        .test_id("lawnforge-nav-backdrop")
        .absolute()
        .z_index(1)
        .top(move || px(24.0 + super::topbar_height(narrow.get())))
        .bottom_0()
        .left_0()
        .right_0()
        .bind_opacity(&opacity)
        .style_with(move |style| {
            if visible.get() {
                style
            } else {
                style.invisible()
            }
        })
        .pointer_events(move || pointer_events(active.get()))
        .accessibility_elements_hidden(move || !active.get())
        .bg(rgba(0x0d161443))
        .backdrop_blur(px(3.0))
        .role(AccessibilityRole::Button)
        .label(move || {
            SharedString::from(I18n::new(shell.locale.get()).t("sidebar-close-navigation"))
        })
        .focusable(false)
        .on_press(move || {
            if active.get_untracked() {
                focus.dismiss(shell);
            }
        })
}

fn pointer_events(enabled: bool) -> PointerEvents {
    if enabled {
        PointerEvents::Auto
    } else {
        PointerEvents::None
    }
}

pub(super) fn panel(
    shell: Shell,
    open: Memo<bool>,
    compact: Memo<bool>,
    width: Memo<f32>,
    theme_ready: Memo<bool>,
) -> View {
    let focus = shell.nav_focus;
    let keys = overlay_keys();
    let rail_width = computed(move || {
        if compact.get() {
            (width.get() - 34.0).clamp(0.0, 280.0)
        } else {
            DOCKED_WIDTH
        }
    });
    let shown = open.get_untracked();
    let visible = animated_presence(move || open.get(), || true);
    let previous = stored(shown);
    let slide = animated_value(if shown { 0.0 } else { 1.0 });
    let opacity = animated_value(if shown { 1.0 } else { 0.0 });
    let distance = animated_value(-rail_width.get_untracked() - 12.0);
    // Let a breakpoint resize change the travel, not restart the animation.
    effect(move || distance.set(-rail_width.get() - 12.0));
    effect(move || {
        let show = open.get();
        let changed = previous.replace(show) != show;
        let x = if show { 0.0 } else { 1.0 };
        let alpha = if show { 1.0 } else { 0.0 };
        if reduce_motion() {
            slide.set(x);
            opacity.set(alpha);
        } else if changed {
            let [x1, y1, x2, y2] = SLIDE_CURVE;
            let end = slide.timing(x, SLIDE_MS, Easing::Bezier(x1, y1, x2, y2));
            drop(opacity.timing(alpha, FADE_MS, Easing::EASE));
            if !show {
                drop(spawn(async move {
                    if end.await && !open.get_untracked() {
                        visible.set(false);
                    }
                }));
            }
        }
    });
    let panel = island()
        .test_id("lawnforge-sidebar")
        .element_ref(&focus.sidebar)
        .role(AccessibilityRole::Navigation)
        .label(move || SharedString::from(I18n::new(shell.locale.get()).t("sidebar-navigation")))
        .accessibility_elements_hidden(move || !open.get())
        // The closing rail may remain painted but never takes clicks or Tab.
        .style_with(move |style| {
            if visible.get() {
                style
            } else {
                style.invisible()
            }
        })
        .pointer_events(move || pointer_events(open.get()))
        .bind_translate_x(&slide.mul(&distance))
        .bind_opacity(&opacity)
        .absolute()
        .z_index(2)
        .top(px(88.0))
        .bottom(px(12.0))
        .left(px(12.0))
        .w(move || px(rail_width.get()))
        .min_h(px(0.0))
        .overflow_hidden()
        .px(px(10.0))
        .pt(px(14.0))
        .pb(px(11.0))
        .capture_keys(move || {
            if open.get() && compact.get() && !shell.settings.visible.get() {
                keys.clone()
            } else {
                KeyCapture::None
            }
        })
        .child(
            scroll()
                .test_id("lawnforge-sidebar-scroll")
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
                        .child(group(shell, "nav-overview").child(row(shell, open, compact, 0)))
                        .child(group(shell, "nav-workspaces").children(
                            (1..=TOOLS.len()).map(|index| row(shell, open, compact, index)),
                        ))
                        .child(group(shell, "nav-developer").children(
                            [LIBRARIES, ABOUT].map(|index| row(shell, open, compact, index)),
                        )),
                ),
        );
    appearance_motion::colors(panel, appearance_motion::CHROME_MS, theme_ready)
}

fn group(shell: Shell, key: &'static str) -> View {
    view().gap(px(4.0)).child(
        chrome_text(
            move || SharedString::from(I18n::new(shell.locale.get()).t(key).to_uppercase()),
            11.0,
            700,
            || rgb(Palette::current().faint),
        )
        .line_height(px(13.0))
        .letter_spacing(px(1.32))
        .px(px(12.0))
        .pb(px(6.0)),
    )
}

fn row(shell: Shell, open: Memo<bool>, compact: Memo<bool>, index: usize) -> View {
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
        .test_id(&format!("lawnforge-nav-{slug}"))
        .group_named("nav-row")
        .element_ref(&focus.rows[index])
        .role(AccessibilityRole::Button)
        .label(title)
        .accessibility_state(move || AccessibilityState {
            current: active().then_some(AccessibilityCurrent::Page),
            ..Default::default()
        })
        .focusable(move || open.get())
        .disabled(!available(route))
        .on_press(move || {
            if !open.get_untracked() {
                return;
            }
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
        .transition()
        .duration(160.0)
        .ease_bezier(0.25, 0.1, 0.25, 1.0)
        .style_when(reduce_motion, |s| s.transition_none())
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
        .active(|style| style.scale(0.985))
        .child(
            chrome_text(glyph, glyph_size, 700, color)
                .font_family(if route == AppRoute::Rton {
                    "monospace"
                } else {
                    "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace"
                })
                .w(px(28.0))
                .flex_shrink_0()
                .text_center()
                .accessibility_elements_hidden(true),
        )
        .child(
            chrome_text(title, 12.0, 600, color)
                .transition_colors()
                .duration(160.0)
                .ease_bezier(0.25, 0.1, 0.25, 1.0)
                .style_when(reduce_motion, |s| s.transition_none())
                .group_hover_named("nav-row", move |s| {
                    s.text_color(move || {
                        if active() {
                            color()
                        } else {
                            rgb(Palette::current().ink)
                        }
                    })
                })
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
        .test_id("lawnforge-nav-experimental")
        .rounded_full()
        .border_1()
        .border_color(|| rgb(if dark() { 0x6d5c30 } else { 0xc1b69e }))
        .bg(|| rgba((Palette::current().warning << 8) | 0x14))
        .px(px(5.0))
        .py(px(3.0))
        .flex_shrink_0()
        .child(
            chrome_text("EXP", 7.0, 850, || rgb(Palette::current().warning))
                .line_height(px(8.0))
                .letter_spacing(px(0.42)),
        )
}

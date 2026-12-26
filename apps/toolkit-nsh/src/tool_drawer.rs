//! The floating tool panel shared by tool workspaces.
use nsh_core::{
    LayoutCurve, LayoutTransition, animation::Easing, element::LinkedSignal, keymap::Keystroke,
    prelude::*,
};

use crate::{
    preferences,
    ui::{Palette, animated_presence, button, card, icon_with_stroke, label},
};

// The circles are the three hollow knobs of the legacy toolbar glyph.
const SLIDERS: &str = concat!(
    "M4 6h10 M18 6h2 M4 12h2 M10 12h10 M4 18h7 M15 18h5 ",
    "M14 6a2 2 0 1 0 4 0a2 2 0 1 0-4 0z ",
    "M6 12a2 2 0 1 0 4 0a2 2 0 1 0-4 0z ",
    "M11 18a2 2 0 1 0 4 0a2 2 0 1 0-4 0z",
);
const NEXT: &str = "m9 5 7 7-7 7";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";
const DOCK_BREAKPOINT: f32 = 1024.0;
const DOCK_INSET: f32 = 346.0;
const DOCK_WIDTH: f32 = 320.0;
const GUTTER: f32 = 12.0;
const SLIDE_PAST_EDGE: f32 = 18.0;
const SLIDE_MS: f32 = 420.0;
const FADE_MS: f32 = 240.0;
const DRAWER_CURVE: Easing = Easing::Bezier(0.38, 1.21, 0.22, 1.0);
const HANDLE_TOP: f32 = 76.0;
const HANDLE_MIN_HEIGHT: f32 = 120.0;
const HANDLE_PADDING: f32 = 13.0;
const HANDLE_GAP: f32 = 7.0;
const HANDLE_ICON: f32 = 15.0;
const HANDLE_CHEVRON: f32 = 13.0;
const HANDLE_FONT_SIZE: f32 = 11.0;
const HANDLE_FONT_WEIGHT: u16 = 650;
// NSH normalizes a lone "system-ui" to its default stack in measure_text,
// but Text renders the explicit CSS family. Keep both on the same stack.
const HANDLE_FONT_FAMILY: &str = "system-ui, sans-serif";
const HANDLE_TRACKING: f32 = 1.32;
const EDGE_INSET: f32 = 12.0;
const DRAG_THRESHOLD: f32 = 4.0;

#[derive(Clone, PartialEq)]
struct HandleCaption {
    text: String,
    upright: bool,
    length: f32,
}

impl HandleCaption {
    fn localized() -> Self {
        let text = nsh_core::t!("toolbar-label");
        let upright = text
            .chars()
            .all(|ch| ('\u{4e00}'..='\u{9fff}').contains(&ch));
        let count = text.chars().count() as f32;
        let length = if upright {
            (HANDLE_FONT_SIZE + HANDLE_TRACKING) * count
        } else {
            let font = format!("{HANDLE_FONT_WEIGHT} {HANDLE_FONT_SIZE}px {HANDLE_FONT_FAMILY}");
            measure_text(&font, &text).0 + HANDLE_TRACKING * count
        };
        Self {
            text,
            upright,
            length,
        }
    }

    fn handle_height(&self) -> f32 {
        HANDLE_MIN_HEIGHT.max(
            self.length + HANDLE_ICON + HANDLE_CHEVRON + 2.0 * (HANDLE_GAP + HANDLE_PADDING + 1.0),
        )
    }

    fn view(&self, color: u32) -> View {
        let caption = view()
            .w(px(HANDLE_FONT_SIZE))
            .h(px(self.length))
            .flex_shrink_0()
            .items_center()
            .test_id("tool-drawer-handle-label");
        if self.upright {
            // CJK is upright in vertical-rl. Leave the final tracking space
            // after the last glyph as the original vertical inline layout does.
            caption
                .gap(px(HANDLE_TRACKING))
                .children(self.text.chars().map(|ch| {
                    label(ch.to_string(), HANDLE_FONT_SIZE, HANDLE_FONT_WEIGHT, color)
                        .line_height(px(HANDLE_FONT_SIZE))
                }))
        } else {
            // The stock Text lays out horizontally, so give its rotated box
            // the same measured height that vertical writing would occupy.
            caption.child(
                label(
                    self.text.clone(),
                    HANDLE_FONT_SIZE,
                    HANDLE_FONT_WEIGHT,
                    color,
                )
                .font_family(HANDLE_FONT_FAMILY)
                .line_height(px(HANDLE_FONT_SIZE))
                .letter_spacing(px(HANDLE_TRACKING))
                .absolute()
                .left(px((HANDLE_FONT_SIZE - self.length) / 2.0))
                .top(px((self.length - HANDLE_FONT_SIZE) / 2.0))
                .w(px(self.length))
                .h(px(HANDLE_FONT_SIZE))
                .text_center()
                // The handle already grows with the label. A one-line clamp
                // can ellipsize a fitting word after native pixel rounding.
                .whitespace_nowrap()
                .rotate(deg(90.0)),
            )
        }
    }
}

fn drawer_shadow(dark: bool) -> [BoxShadow; 3] {
    let layer = |y, blur, spread, color| BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color: rgba(color).into(),
        ..Default::default()
    };
    if dark {
        [
            layer(0.0, 0.0, 1.0, 0xffffff14),
            layer(4.0, 8.0, -2.0, 0x00000059),
            layer(16.0, 32.0, -10.0, 0x00000073),
        ]
    } else {
        [
            layer(0.0, 0.0, 1.0, 0x141a260f),
            layer(4.0, 8.0, -2.0, 0x141a261a),
            layer(16.0, 32.0, -10.0, 0x141a2638),
        ]
    }
}

#[derive(Clone, Copy)]
struct DrawerLayout {
    left: f32,
    right: f32,
    top: f32,
    content_width: f32,
}

impl DrawerLayout {
    fn new(viewport_width: f32, workspace_width: f32) -> Self {
        let [left, top] = crate::shell::drawer_workspace_origin(viewport_width, workspace_width);
        // The original container extends to the window edges through 1200px.
        // Above that it keeps the right shell gutter and starts at the handle.
        let right = if viewport_width <= 1200.0 {
            0.0
        } else {
            GUTTER
        };
        Self {
            left,
            right,
            top,
            content_width: (viewport_width - left - right).max(0.0),
        }
    }

    fn docked(self) -> bool {
        self.content_width >= DOCK_BREAKPOINT
    }

    fn narrow(self) -> bool {
        self.content_width <= 720.0
    }

    fn modal_width(self) -> f32 {
        if self.narrow() {
            (self.content_width - 2.0 * GUTTER).max(0.0)
        } else {
            DOCK_WIDTH
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum DrawerSurface {
    Glass,
    DenseGlass,
    Opaque,
}

impl DrawerSurface {
    fn alpha(self) -> u32 {
        match self {
            Self::Glass => 0xe0,
            Self::DenseGlass => 0xf5,
            Self::Opaque => 0xff,
        }
    }
}

fn legacy_backdrop_filters() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        // The shipped Dioxus stylesheet retains the prefixed filter only.
        // Match the Safari glass and the unblurred Chromium surface.
        web_sys::css::supports_with_value("-webkit-backdrop-filter", "blur(1px)").unwrap_or(false)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

#[derive(Clone, Copy)]
struct HandlePosition(Signal<Option<f32>>);

impl HandlePosition {
    fn new() -> Self {
        Self(signal(preferences::drawer_handle_ratio()))
    }

    fn persist(self) {
        if let Some(ratio) = self.0.get_untracked() {
            preferences::save_drawer_handle_ratio(ratio);
        }
    }
}

/// The handle moves between tools, but each tool keeps its own open state.
pub(crate) fn provide_handle_position() {
    provide_context(HandlePosition::new());
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct HandleRail {
    min: f32,
    max: f32,
}

impl HandleRail {
    fn new(height: f32, handle_height: f32, narrow: bool, dock_open: bool) -> Self {
        let last = (height - handle_height).max(0.0);
        let root_min = EDGE_INSET.min(last);
        let root_max = (last - EDGE_INSET).max(root_min);
        // Keep the handle on the straight edge, clear of rounded corners.
        let corner = if narrow && !dock_open { 22.0 } else { 28.0 };
        let dock_gap = if dock_open { EDGE_INSET } else { 0.0 };
        let min = root_min.max(corner);
        let max = root_max.min(last - corner - dock_gap);
        if min <= max {
            Self { min, max }
        } else {
            let center = ((last - dock_gap) / 2.0).clamp(root_min, root_max);
            Self {
                min: center,
                max: center,
            }
        }
    }

    fn top(self, ratio: Option<f32>) -> f32 {
        ratio.map_or_else(
            || HANDLE_TOP.clamp(self.min, self.max),
            |ratio| self.min + (self.max - self.min) * ratio,
        )
    }

    fn ratio(self, top: f32) -> Option<f32> {
        (self.max > self.min).then(|| ((top - self.min) / (self.max - self.min)).clamp(0.0, 1.0))
    }
}

#[derive(Clone, Copy, PartialEq)]
struct HandleDrag {
    top: f32,
    pointer_y: f32,
}

#[derive(Clone, Copy)]
struct DrawerMotion {
    present: LinkedSignal<bool>,
    slide: AnimatedValue,
    opacity: AnimatedValue,
}

impl DrawerMotion {
    fn new(drawer: ToolDrawer, docked: bool) -> Self {
        let opened = drawer.open.get_untracked();
        let value = if opened { 1.0 } else { 0.0 };
        let motion = Self {
            present: animated_presence(
                move || drawer.open.get(),
                move || drawer.dismiss_requested.get(),
            ),
            slide: animated_value(value),
            opacity: animated_value(value),
        };
        let previous = stored((opened, untracked(reduce_motion)));
        let sequence = stored(0_u64);
        effect(move || {
            let opened = drawer.open.get();
            let reduced = reduce_motion();
            let (was_open, was_reduced) = previous.replace((opened, reduced));
            if (opened, reduced) == (was_open, was_reduced) {
                return;
            }
            let turn = sequence.with(|sequence| {
                *sequence = sequence.wrapping_add(1);
                *sequence
            });
            // File pickers and workspace actions close the drawer by changing
            // `open` directly. Don't leave a retiring modal over their new UI.
            let exiting = !opened && drawer.dismiss_requested.get();
            if docked && opened != was_open && !reduced && (opened || exiting) {
                drawer.content.animate_layout(LayoutTransition::new(
                    LayoutCurve::bezier(0.38, 1.21, 0.22, 1.0),
                    SLIDE_MS,
                ));
            }
            let target = if opened { 1.0 } else { 0.0 };
            if opened {
                drawer.dismiss_requested.replace(false);
            }
            if reduced || (!opened && !exiting) {
                motion.slide.set(target);
                motion.opacity.set(target);
                if exiting {
                    drawer.finish_dismiss();
                }
                return;
            }
            let finished = Animation::parallel([
                Animation::timing(&motion.slide, target, Timing::new(SLIDE_MS, DRAWER_CURVE)),
                Animation::timing(&motion.opacity, target, Timing::new(FADE_MS, Easing::EASE)),
            ])
            .start();
            if exiting {
                drop(spawn(async move {
                    if finished.await && sequence.get() == turn && !drawer.open.get_untracked() {
                        motion.present.set(false);
                        drawer.finish_dismiss();
                    }
                }));
            }
        });
        motion
    }

    fn panel(self, panel: View, width: f32) -> View {
        let distance = width + SLIDE_PAST_EDGE;
        panel
            .bind_translate_x(&self.slide.mul(distance).sub(distance))
            .bind_opacity(&self.opacity)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ToolDrawer {
    pub open: Signal<bool>,
    dismiss_requested: Stored<bool>,
    position: HandlePosition,
    handle: ElementRef,
    content: ElementRef,
    owner: Owner,
}

impl ToolDrawer {
    pub(crate) fn new() -> Self {
        Self {
            open: signal(false),
            dismiss_requested: stored(false),
            position: use_context::<HandlePosition>()
                .unwrap_or_else(|| HandlePosition(signal(None))),
            handle: element_ref(),
            content: element_ref(),
            owner: Owner::current(),
        }
    }

    pub(crate) fn content_padding(self, width: f32, resting: f32, drawer_origin: f32) -> Points {
        let layout = DrawerLayout::new(untracked(window).width.0, width);
        px(if layout.docked() && self.open.get() {
            DOCK_INSET + drawer_origin
        } else {
            resting
        })
    }

    pub(crate) fn content_ref(self) -> ElementRef {
        self.content
    }

    fn toggle(self) {
        if self.open.get_untracked() {
            self.dismiss();
        } else {
            self.handle.focus();
            self.open.set(true);
        }
    }

    pub(crate) fn dismiss(self) {
        if !self.open.get_untracked() {
            return;
        }
        self.dismiss_requested.replace(true);
        self.open.set(false);
    }

    fn finish_dismiss(self) {
        self.dismiss_requested.replace(false);
        self.owner.run(|| {
            after_answer(move || {
                if !self.open.get_untracked() {
                    self.handle.focus();
                }
            });
        });
    }

    fn panel(
        self,
        palette: Palette,
        narrow: bool,
        surface: impl Fn() -> DrawerSurface + Copy + 'static,
        actions: impl IntoElement,
    ) -> View {
        let glass = legacy_backdrop_filters();
        card(palette, if narrow { 16.0 } else { 28.0 })
            .test_id("tool-drawer-panel")
            .bg(move || rgba((palette.card << 8) | surface().alpha()))
            .shadow(drawer_shadow(palette.dark))
            .style_with(move |style| {
                if glass && surface() != DrawerSurface::Opaque {
                    style.backdrop_blur(px(20.0)).backdrop_saturate(1.7)
                } else {
                    style
                }
            })
            .min_h(px(0.0))
            .accessibility_elements_hidden(move || !self.open.get())
            .pointer_events(move || {
                if self.open.get() {
                    PointerEvents::Auto
                } else {
                    PointerEvents::None
                }
            })
            .capture_keys(KeyCapture::keys(
                Keystroke::parse_with("escape", false).ok(),
            ))
            .on_key_down(move |event: &KeyEvent| {
                if event.key.as_str() == "Escape" {
                    self.dismiss();
                }
            })
            .child(
                view()
                    .test_id("tool-drawer-header")
                    .flex_row()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .pl(px(16.0))
                    .pr(px(12.0))
                    .pt(px(11.0))
                    .pb(px(10.0))
                    .border_b_1()
                    .border_color(rgb(palette.border))
                    .child(dynamic(move || {
                        label(
                            nsh_core::t!("toolbar-label").to_uppercase(),
                            12.0,
                            650,
                            palette.muted,
                        )
                        .test_id("tool-drawer-title")
                        .letter_spacing(px(0.96))
                        .number_of_lines(1)
                    }))
                    .child(
                        button("", move || self.dismiss())
                            .label(move || SharedString::from(nsh_core::t!("toolbar-collapse")))
                            // First tab stop: NSH focuses it on presentation.
                            // A delayed on_open focus would undo a quick Tab
                            // or a nested dialog's focus restoration.
                            .test_id("tool-drawer-close")
                            .focusable(true)
                            .flex_shrink_0()
                            .w(px(30.0))
                            .h(px(30.0))
                            .rounded_full()
                            .hover(move |style| style.bg(rgb(palette.control_hover)))
                            .focus(move |style| {
                                style
                                    .outline(px(2.0))
                                    .outline_offset(px(2.0))
                                    .outline_color(rgba((palette.accent << 8) | 0x9e))
                            })
                            .child(icon_with_stroke(CLOSE, palette.muted, 15.0, 2.0)),
                    ),
            )
            .child(
                scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .child(view().w_full().p(px(16.0)).child(actions)),
            )
    }

    fn modal(
        self,
        palette: Palette,
        layout: DrawerLayout,
        motion: DrawerMotion,
        surface: impl Fn() -> DrawerSurface + Copy + 'static,
        actions: impl IntoElement,
    ) -> Dialog {
        #[cfg(target_arch = "wasm32")]
        let _tab_scope = {
            let (notify, escape) = futures_channel::oneshot::channel();
            // A raw DOM callback runs outside NSH's reactive runtime.
            drop(spawn(async move {
                if escape.await.is_ok() {
                    self.dismiss();
                }
            }));
            let notify = std::cell::RefCell::new(Some(notify));
            stored(crate::web_modal_focus::install_with_dismiss(
                "[data-testid='tool-drawer-panel']",
                move || {
                    if let Some(notify) = notify.borrow_mut().take() {
                        let _ = notify.send(());
                    }
                },
            ))
        };
        let narrow = layout.narrow();
        let pane_width = layout.modal_width();
        let glass = legacy_backdrop_filters();
        nsh_core::element::modal()
            .animation(ModalAnimation::None)
            // Although presented in its own layer, NSH inherits pointer
            // behavior from the source, whose inline overlay passes clicks through.
            .pointer_events(PointerEvents::Auto)
            .label(move || SharedString::from(nsh_core::t!("toolbar-label")))
            // Keep the stock modal and its focus scope until its surface has
            // finished sliding out. Its panel handles Escape during that time.
            .close_on_escape(false)
            .on_cancel(move || self.dismiss())
            .child(when(
                move || self.open.get(),
                move || {
                    view()
                        .absolute()
                        .left(px(layout.left))
                        .right(px(layout.right))
                        .top(px(layout.top))
                        .bottom(px(if narrow { 7.0 } else { 12.0 }))
                        .rounded(px(if narrow { 22.0 } else { 28.0 }))
                        .bg(rgba(0x00000059))
                        .when(glass, |style| style.backdrop_blur(px(8.0)))
                        .focusable(false)
                        .test_id("tool-drawer-backdrop")
                        .on_press(move || self.dismiss())
                },
            ))
            .child(
                view()
                    .absolute()
                    .left(px(layout.left))
                    .right(px(layout.right))
                    .top(px(layout.top))
                    .bottom_0()
                    .overflow_hidden()
                    .pointer_events(PointerEvents::None)
                    .child(
                        motion.panel(
                            self.panel(palette, narrow, surface, actions)
                                .absolute()
                                .left(px(GUTTER))
                                .top(px(48.0))
                                .bottom(px(if narrow { 17.0 } else { 24.0 }))
                                .w(px(pane_width)),
                            pane_width,
                        ),
                    ),
            )
    }

    pub(crate) fn overlay<E: IntoElement + 'static>(
        self,
        palette: Palette,
        width: f32,
        actions: impl Fn() -> E + 'static,
    ) -> impl IntoElement {
        self.overlay_with_surface(palette, width, || DrawerSurface::Glass, actions)
    }

    pub(crate) fn overlay_with_surface<E: IntoElement + 'static>(
        self,
        palette: Palette,
        width: f32,
        surface: impl Fn() -> DrawerSurface + Copy + 'static,
        actions: impl Fn() -> E + 'static,
    ) -> impl IntoElement {
        // `width` follows the shell's frame-deferred Web viewport. An
        // immediate subscription would rebuild during WebKit's ResizeObserver.
        let viewport = untracked(window);
        let layout = DrawerLayout::new(viewport.width.0, width);
        let docked = layout.docked();
        let motion = DrawerMotion::new(self, docked);
        let handle_x = motion
            .slide
            .mul(if docked { GUTTER + DOCK_WIDTH } else { 0.0 });
        let viewport_narrow = viewport.width.0 <= 720.0;
        let height = signal((viewport.height.0 - layout.top - EDGE_INSET).max(0.0));
        let caption = computed(HandleCaption::localized);
        let handle_height = computed(move || caption.with(HandleCaption::handle_height));
        let rail = move |height| {
            HandleRail::new(
                height,
                handle_height.get(),
                viewport_narrow,
                docked && self.open.get(),
            )
        };
        let glyph_color = if palette.dark {
            palette.accent
        } else {
            palette.accent_text
        };
        let drag = signal(None::<HandleDrag>);
        let move_handle = move |event: &ResponderEvent| {
            if let Some(start) = drag.get_untracked()
                && let Some(ratio) = untracked(|| {
                    rail(height.get()).ratio(start.top + event.page.y.0 - start.pointer_y)
                })
            {
                self.position.0.set(Some(ratio));
            }
        };
        let finish_drag = move || {
            if drag.get_untracked().is_some() {
                drag.set(None);
                self.position.persist();
            }
        };
        // These are siblings, not a fullscreen hit target around the
        // collapsed handle. Canvas and timeline remain directly interactive.
        view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::None)
            .on_layout(move |bounds: &Bounds<Points>| {
                let measured = bounds.size.height.0;
                if measured != height.get_untracked() {
                    height.set(measured);
                }
                // Choose the same fresh offset as the original CSS, then
                // keep its normalized position on resize. Don't store a
                // preference until the user actually adjusts the handle.
                if self.position.0.get_untracked().is_none()
                    && !self.open.get_untracked()
                    && let Some(ratio) = rail(measured).ratio(HANDLE_TOP)
                {
                    self.position.0.set(Some(ratio));
                }
            })
            .child(when(
                move || motion.present.get(),
                move || {
                    if docked {
                        view()
                            .absolute()
                            .inset_0()
                            .pointer_events(PointerEvents::None)
                            .overflow_hidden()
                            .child(
                                motion.panel(
                                    self.panel(palette, false, surface, actions())
                                        .absolute()
                                        .left(px(GUTTER))
                                        .top_0()
                                        .bottom(px(12.0))
                                        .w(px(DOCK_WIDTH)),
                                    DOCK_WIDTH,
                                ),
                            )
                            .into_element()
                    } else {
                        self.modal(palette, layout, motion, surface, actions())
                            .into_element()
                    }
                },
            ))
            .child(
                view()
                    .role(AccessibilityRole::Button)
                    .on_press(move || self.toggle())
                    .element_ref(&self.handle)
                    .label(move || {
                        SharedString::from(nsh_core::t!(if self.open.get() {
                            "toolbar-collapse"
                        } else {
                            "toolbar-expand"
                        }))
                    })
                    .accessibility_state(move || AccessibilityState {
                        expanded: Some(self.open.get()),
                        ..Default::default()
                    })
                    .style_with(move |style| {
                        if !docked && motion.present.get() {
                            style.hidden()
                        } else {
                            style
                        }
                    })
                    .absolute()
                    .left_0()
                    .bind_translate_x(&handle_x)
                    .top(move || px(rail(height.get()).top(self.position.0.get())))
                    .w(px(44.0))
                    .h(move || px(handle_height.get()))
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(HANDLE_GAP))
                    .py(px(HANDLE_PADDING))
                    .px(px(7.0))
                    .pointer_events(PointerEvents::Auto)
                    .test_id("tool-drawer-handle")
                    .rounded_r(px(18.0))
                    .border_1()
                    .border_l(px(0.0))
                    .border_color(rgba(if palette.dark { 0xdddfe21f } else { 0xdddfe2e6 }))
                    .bg(rgb(palette.card))
                    .shadow(drawer_shadow(palette.dark))
                    .group()
                    .hover(move |s| s.bg(rgb(palette.control_hover)))
                    .transition_colors()
                    .duration(160.0)
                    .select_none()
                    .cursor(Cursor::RowResize)
                    .focusable(true)
                    .focus_visible(move |s| {
                        s.outline(px(2.0))
                            .outline_offset(px(2.0))
                            .outline_color(rgba(palette.accent << 8 | 0x9e))
                    })
                    .style_when(
                        move || drag.get().is_some(),
                        |style| style.cursor(Cursor::Grabbing),
                    )
                    .capture_keys(KeyCapture::keys(
                        [
                            "up",
                            "down",
                            "shift+up",
                            "shift+down",
                            "home",
                            "end",
                            "shift+home",
                            "shift+end",
                        ]
                        .into_iter()
                        .filter_map(|key| Keystroke::parse_with(key, false).ok()),
                    ))
                    .on_key_down(move |event: &KeyEvent| {
                        let key = event.key.as_str();
                        if key == "Escape" {
                            self.dismiss();
                            return;
                        }
                        if event.modifiers.ctrl || event.modifiers.cmd || event.modifiers.alt {
                            return;
                        }
                        let rail = untracked(|| rail(height.get()));
                        let top = rail.top(self.position.0.get_untracked());
                        let step = if event.modifiers.shift { 40.0 } else { 16.0 };
                        let next = match key {
                            "ArrowUp" => top - step,
                            "ArrowDown" => top + step,
                            "Home" => rail.min,
                            "End" => rail.max,
                            _ => return,
                        };
                        if let Some(ratio) = rail.ratio(next) {
                            self.position.0.set(Some(ratio));
                            self.position.persist();
                        }
                    })
                    .claim_touches(
                        TouchClaim::on_pan(PanActivation {
                            active_offset_y: Some(px(DRAG_THRESHOLD)),
                            ..Default::default()
                        })
                        .ask(move |request: &ClaimRequest| {
                            let rail = untracked(|| rail(height.get()));
                            if rail.max > rail.min && request.event.gesture.active_touches == 1 {
                                drag.set(Some(HandleDrag {
                                    top: rail.top(self.position.0.get_untracked()),
                                    pointer_y: request.event.gesture.origin.y.0,
                                }));
                                request.claim();
                            }
                        }),
                    )
                    .on_responder_move(move_handle)
                    .on_responder_release(move |event: &ResponderEvent| {
                        move_handle(event);
                        finish_drag();
                    })
                    .on_responder_terminate(move |_: &ResponderEvent| finish_drag())
                    .child(
                        icon_with_stroke(SLIDERS, glyph_color, HANDLE_ICON, 2.0)
                            .test_id("tool-drawer-handle-icon")
                            .group_hover(|s| s.scale(1.08))
                            .transition_transform()
                            .duration(160.0),
                    )
                    .child(dynamic(move || {
                        caption.with(|caption| caption.view(palette.muted))
                    }))
                    .child(
                        icon_with_stroke(NEXT, glyph_color, HANDLE_CHEVRON, 2.0)
                            .test_id("tool-drawer-handle-chevron")
                            .rotate(move || deg(if self.open.get() { 180.0 } else { 0.0 }))
                            .transition_transform()
                            .duration(160.0),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_uses_the_legacy_container_width_not_the_inner_workspace() {
        let phone = DrawerLayout::new(720.0, 720.0);
        assert!(phone.narrow());
        assert_eq!(phone.modal_width(), 696.0);
        let tablet = DrawerLayout::new(721.0, 697.0);
        assert!(!tablet.narrow());
        assert_eq!(tablet.modal_width(), DOCK_WIDTH);
        assert!(!DrawerLayout::new(1023.0, 999.0).docked());
        assert!(DrawerLayout::new(1024.0, 1000.0).docked());
        assert!(!DrawerLayout::new(1303.0, 1011.0).docked());
        let desktop = DrawerLayout::new(1304.0, 1012.0);
        assert!(desktop.docked());
        assert_eq!(
            (desktop.left, desktop.right, desktop.top),
            (268.0, 12.0, 88.0)
        );
    }

    #[test]
    fn measured_rail_keeps_the_legacy_default_and_maps_a_ratio_across_layouts() {
        let wide = HandleRail::new(860.0, HANDLE_MIN_HEIGHT, false, false);
        let dock = HandleRail::new(860.0, HANDLE_MIN_HEIGHT, false, true);
        let compact = HandleRail::new(750.0, HANDLE_MIN_HEIGHT, true, false);
        assert_eq!(wide.top(None), 76.0);
        assert_eq!(compact.top(None), 76.0);
        let ratio = wide.ratio(216.0);
        assert_eq!(wide.top(ratio), 216.0);
        assert!(compact.top(ratio) < wide.top(ratio));
        assert!(dock.top(ratio) < wide.top(ratio));
        assert_eq!(wide.ratio(-20.0), Some(0.0));
        assert_eq!(wide.ratio(1000.0), Some(1.0));
        assert!(dock.top(Some(1.0)) + HANDLE_MIN_HEIGHT <= 860.0 - EDGE_INSET);
    }

    #[test]
    fn long_caption_expands_handle_and_keeps_it_on_the_rail() {
        let caption = HandleCaption {
            text: "Herramientas".into(),
            upright: false,
            length: 91.0,
        };
        assert_eq!(caption.handle_height(), 161.0);
        let rail = HandleRail::new(750.0, caption.handle_height(), true, false);
        assert_eq!(rail.top(Some(1.0)) + caption.handle_height(), 750.0 - 22.0);
    }

    #[test]
    fn rails_too_short_to_move_collapse_without_overwriting_a_ratio() {
        let short = HandleRail::new(145.0, HANDLE_MIN_HEIGHT, true, false);
        assert_eq!(short.top(Some(0.0)), short.top(Some(1.0)));
        assert_eq!(short.ratio(12.0), None);
        assert!(short.top(None) + HANDLE_MIN_HEIGHT <= 145.0);
        let shorter = HandleRail::new(90.0, HANDLE_MIN_HEIGHT, false, true);
        assert_eq!(shorter.top(None), 0.0);
    }
}

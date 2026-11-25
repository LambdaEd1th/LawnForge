use nsh_core::{element::modal, keymap::Keystroke, prelude::*};

use crate::{
    sheet_motion::{Edge, SheetMotion},
    workspaces::pam::workspace::ResourceSheet,
};

use super::{Locale, Palette, PamWorkspace, X, action, button, icon, label, tr};

mod images;
mod sprites;
mod thumbnail;

use pam_tool::model::filter_regex;

const IMAGE: &str = "M4 4h16v16H4ZM4 16l5-5 4 4 3-3 4 4M15 8h.01";
const SHAPES: &str =
    "M2 10.5 7 3l5 7.5H2Zm12-6h7v7h-7ZM9 18.5a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0Z";

pub(super) struct Panel {
    pub actions: View,
    pub body: View,
    pub visible_rows: Memo<usize>,
}

impl ResourceSheet {
    fn title(self) -> &'static str {
        match self {
            Self::Images => "images",
            Self::Sprites => "sprites",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Images => IMAGE,
            Self::Sprites => SHAPES,
        }
    }

    fn trigger_id(self) -> &'static str {
        match self {
            Self::Images => "pam-images-open",
            Self::Sprites => "pam-sprites-open",
        }
    }

    fn sheet_id(self) -> &'static str {
        match self {
            Self::Images => "pam-images-sheet",
            Self::Sprites => "pam-sprites-sheet",
        }
    }

    fn close_id(self) -> &'static str {
        match self {
            Self::Images => "pam-images-close",
            Self::Sprites => "pam-sprites-close",
        }
    }
}

pub(super) fn triggers(state: PamWorkspace, palette: Palette, locale: Locale) -> View {
    view().flex_row().flex_shrink_0().gap(px(5.0)).children(
        [ResourceSheet::Images, ResourceSheet::Sprites].map(|kind| {
            action(
                palette,
                tr(locale, kind.title()),
                kind.glyph(),
                false,
                true,
                move || state.open_resource_sheet(kind),
            )
            .element_ref(&state.resource_triggers[kind.index()])
            .test_id(kind.trigger_id())
            .accessibility_state(move || AccessibilityState {
                expanded: Some(state.resource_sheet.get() == Some(kind)),
                has_popup: true,
                ..Default::default()
            })
        }),
    )
}

pub(super) fn layer(
    state: PamWorkspace,
    palette: Palette,
    width: f32,
    locale: Locale,
) -> impl IntoElement {
    let loaded = computed(move || state.active.get().is_some());
    dynamic(move || {
        let kind = state.resource_sheet.get()?;
        let motion = SheetMotion::open(if untracked(window).width.0 <= 720.0 {
            Edge::Bottom
        } else if kind == ResourceSheet::Images {
            Edge::Left
        } else {
            Edge::Right
        });
        Some(dynamic(move || {
            sheet(state, palette, width, locale, kind, loaded.get(), motion)
        }))
    })
}

fn sheet(
    state: PamWorkspace,
    palette: Palette,
    width: f32,
    locale: Locale,
    kind: ResourceSheet,
    loaded: bool,
    motion: SheetMotion,
) -> Modal {
    #[cfg(target_arch = "wasm32")]
    let _focus_scope = {
        let (notify, keys) = futures_channel::oneshot::channel();
        // The DOM key listener is outside the NSH reactive runtime.
        // Let this sheet's scoped task perform the actual dismissal.
        drop(spawn(async move {
            if keys.await.is_ok() && state.resource_sheet.get_untracked() == Some(kind) {
                state.close_resource_sheet();
            }
        }));
        let notify = std::cell::RefCell::new(Some(notify));
        stored(crate::web_modal_focus::install_with_dismiss(
            match kind {
                ResourceSheet::Images => "[data-testid='pam-images-sheet']",
                ResourceSheet::Sprites => "[data-testid='pam-sprites-sheet']",
            },
            move || {
                if let Some(notify) = notify.borrow_mut().take() {
                    let _ = notify.send(());
                }
            },
        ))
    };
    let viewport_width = untracked(window).width.0;
    let compact = viewport_width <= 720.0;
    let [left, top] = crate::shell::drawer_workspace_origin(viewport_width, width);
    let title = tr(locale, kind.title());
    let close = element_ref();
    let dismiss = move || state.close_resource_sheet();
    let Panel {
        actions,
        body,
        visible_rows,
    } = match (loaded, kind) {
        (true, ResourceSheet::Images) => images::panel(state, palette, locale, compact),
        (true, ResourceSheet::Sprites) => sprites::panel(state, palette, locale, compact),
        (false, _) => Panel {
            actions: view(),
            body: view(),
            visible_rows: computed(|| 0),
        },
    };
    let pane = view()
        .bind_motion(&motion.panel)
        .absolute()
        .bottom_0()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .test_id(kind.sheet_id())
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgba((palette.card << 8) | 0xf0))
        .backdrop_blur(px(30.0))
        .backdrop_saturate(1.45)
        .shadow_lg()
        .when(compact, |pane| {
            pane.left_0()
                .right_0()
                .h(move || {
                    let available = (window().height.0 - top - 7.0).max(0.0);
                    let height = if loaded {
                        141.0 + visible_rows.get().min(12) as f32 * 48.0
                    } else {
                        79.0
                    };
                    px(height.min(available * 0.78))
                })
                .max_h(px(640.0))
                .rounded_tl(px(28.0))
                .rounded_tr(px(28.0))
        })
        .when(!compact, |pane| {
            pane.top_0()
                .w(px((width - 44.0).clamp(1.0, 390.0)))
                .when(kind == ResourceSheet::Images, |pane| {
                    pane.left_0().rounded_tr(px(28.0)).rounded_br(px(28.0))
                })
                .when(kind == ResourceSheet::Sprites, |pane| {
                    pane.right_0().rounded_tl(px(28.0)).rounded_bl(px(28.0))
                })
        })
        .child(compact.then(|| {
            view()
                .h(px(4.0))
                .w(px(38.0))
                .flex_shrink_0()
                .self_center()
                .mt(px(9.0))
                .bg(rgb(palette.border))
                .rounded(px(2.0))
        }))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .gap(px(10.0))
                .p(px(17.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .flex_shrink_0()
                        .child(icon(kind.glyph(), palette.accent_text, 17.0))
                        .child(
                            label(title.clone(), 15.0, 690, palette.ink)
                                .flex_1()
                                .number_of_lines(1),
                        )
                        .child(actions)
                        .child(
                            button(tr(locale, "close_menu"), dismiss)
                                .focusable(true)
                                .element_ref(&close)
                                .test_id(kind.close_id())
                                .w(px(25.0))
                                .h(px(28.0))
                                .flex_shrink_0()
                                .rounded(px(8.0))
                                .hover(move |style| style.bg(rgb(palette.control_hover)))
                                .child(icon(X, palette.muted, 15.0)),
                        ),
                )
                .child(body),
        );
    modal()
        .animation(ModalAnimation::None)
        .pointer_events(PointerEvents::Auto)
        .role(AccessibilityRole::Dialog)
        .label(title)
        .capture_keys(KeyCapture::keys(
            Keystroke::parse_with("escape", false).ok(),
        ))
        .close_on_escape(true)
        .on_cancel(dismiss)
        .on_open(move || close.focus())
        .child(
            view()
                .absolute()
                .left(px(left))
                .right(px(if compact { 0.0 } else { 12.0 }))
                .top(px(top))
                .bottom(px(if compact { 7.0 } else { 12.0 }))
                .child(
                    view()
                        .bind_motion(&motion.backdrop)
                        .absolute()
                        .inset_0()
                        .test_id("pam-resource-backdrop")
                        .bg(rgba(0x0c1a1738))
                        .backdrop_blur(px(5.0))
                        .focusable(false)
                        .on_press(dismiss),
                )
                .child(pane),
        )
}

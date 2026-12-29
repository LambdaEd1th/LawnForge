use nsh_core::{keymap::Keystroke, prelude::*};

use crate::{
    file_io::Tone,
    sheet_motion::{Edge, SheetMotion},
    ui::{self, form, workspace::notice_mark},
    workspaces::pam::workspace::ResourceKind,
};

use super::{I18n, Palette, PamWorkspace, button, icon, label};

mod images;
pub(super) mod sprites;
pub(super) mod thumbnail;

use pam_tool::model::filter_regex;

const ROW_HEIGHT: f32 = 48.0;

const CHECK_ALL: &str = "m3 12 4 4 8-8m-3 7 2 2 7-8";
const SQUARE: &str = "M5 5h14v14H5Z";
const IMAGE: &str = "M4 4h16v16H4ZM4 16l5-5 4 4 3-3 4 4M15 8h.01";
const SHAPES: &str =
    "M2 10.5 7 3l5 7.5H2Zm12-6h7v7h-7ZM9 18.5a3.5 3.5 0 1 0 7 0 3.5 3.5 0 1 0-7 0Z";

pub(super) struct Panel {
    pub actions: View,
    pub body: View,
    pub visible_rows: Memo<usize>,
}

impl ResourceKind {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Images => "images",
            Self::Sprites => "sprites",
        }
    }

    pub(super) fn glyph(self) -> &'static str {
        match self {
            Self::Images => IMAGE,
            Self::Sprites => SHAPES,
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

fn filter_field(
    state: PamWorkspace,
    palette: Palette,
    locale: I18n,
    kind: ResourceKind,
    query: Memo<String>,
    invalid: impl Fn() -> bool + Copy + 'static,
) -> View {
    let caption = locale.pam("regex");
    let composing = signal(false);
    let field = form::text_input(palette)
        .test_id(match kind {
            ResourceKind::Images => "pam-images-filter",
            ResourceKind::Sprites => "pam-sprites-regex",
        })
        .label(caption.clone())
        .placeholder(caption)
        .value(move || query.get())
        .on_composition_change(move |event: &Composition| composing.set(event.composing))
        .on_key_press(move |key: &str| {
            if key == "Escape" && !composing.get_untracked() {
                state.close_resource();
            }
        })
        .on_change(move |text: &str| {
            if let Some(tab) = state.active.get_untracked() {
                tab.model.update(|model| match kind {
                    ResourceKind::Images => model.image_regex = text.to_owned(),
                    ResourceKind::Sprites => model.sprite_regex = text.to_owned(),
                });
            }
        })
        .accessibility_state(move || AccessibilityState {
            invalid: invalid(),
            ..Default::default()
        });
    form::search_box(palette, element_ref(), field)
        .w_full()
        .flex_shrink_0()
        .style_when(invalid, move |s| {
            s.outline(px(2.0)).outline_color(rgb(palette.error))
        })
        .child(when(invalid, move || {
            let hint = nsh_core::t!("studio-pam-invalid-regex");
            view()
                .role(AccessibilityRole::Alert)
                .label(hint.clone())
                .tooltip(ui::tooltip(hint))
                .pr(px(10.0))
                .child(notice_mark(palette.error, Tone::Error, false))
        }))
}

fn content(
    state: PamWorkspace,
    p: Palette,
    locale: I18n,
    kind: ResourceKind,
    compact: bool,
) -> Panel {
    match kind {
        ResourceKind::Images => images::panel(state, p, locale, compact),
        ResourceKind::Sprites => sprites::panel(state, p, locale, compact),
    }
}

pub(super) fn dock(state: PamWorkspace, p: Palette, locale: I18n, kind: ResourceKind) -> View {
    use crate::ui::studio;
    let Panel { actions, body, .. } = content(state, p, locale, kind, true);
    let title = locale.pam(kind.title());
    studio::surface(p)
        .test_id(match kind {
            ResourceKind::Images => "pam-images-dock",
            ResourceKind::Sprites => "pam-sprites-dock",
        })
        .role(AccessibilityRole::Region)
        .label(title.clone())
        .focusable(true)
        .element_ref(&state.resource_focus)
        .capture_keys(KeyCapture::keys(
            Keystroke::parse_with("escape", false).ok(),
        ))
        .flex_1()
        .p(px(12.0))
        .gap(px(10.0))
        .overflow_hidden()
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap(px(6.0))
                .child(studio::heading(p, kind.glyph(), title).flex_1())
                .child(actions)
                .child(
                    studio::icon_action(p, locale.t("studio-close"), super::X, move || {
                        state.close_resource()
                    })
                    .size(px(32.0))
                    .test_id(kind.close_id()),
                ),
        )
        .child(body)
}

pub(super) fn layer(
    state: PamWorkspace,
    palette: Palette,
    width: Memo<f32>,
    locale: I18n,
) -> impl IntoElement {
    let breakpoint = computed(move || {
        (
            width.get() <= 640.0,
            width.get() <= 720.0,
            window().width.0 > 1200.0,
        )
    });
    dynamic(move || {
        let kind = state.resource_sheet.get()?;
        breakpoint.get();
        let motion = SheetMotion::open(if untracked(window).width.0 <= 720.0 {
            Edge::Bottom
        } else if kind == ResourceKind::Images {
            Edge::Left
        } else {
            Edge::Right
        });
        Some(sheet(state, palette, width, locale, kind, motion))
    })
}

fn sheet(
    state: PamWorkspace,
    palette: Palette,
    width: Memo<f32>,
    locale: I18n,
    kind: ResourceKind,
    motion: SheetMotion,
) -> Dialog {
    #[cfg(target_arch = "wasm32")]
    crate::ui::dialog::web_focus::scoped_dismiss(
        match kind {
            ResourceKind::Images => "[data-testid='pam-images-sheet']",
            ResourceKind::Sprites => "[data-testid='pam-sprites-sheet']",
        },
        move || {
            if state.resource_sheet.get_untracked() == Some(kind) {
                state.close_resource();
            }
        },
    );
    let viewport_width = untracked(window).width.0;
    let compact = viewport_width <= 720.0;
    let [_, top] = crate::shell::workspace_origin(viewport_width, width.get_untracked());
    let title = locale.pam(kind.title());
    let dismiss = move || state.close_resource();
    let Panel {
        actions,
        body,
        visible_rows,
    } = content(state, palette, locale, kind, width.get_untracked() <= 640.0);
    let pane = crate::ui::expressive::sheet(palette)
        .bind_motion(&motion.panel)
        .absolute()
        .bottom_0()
        .test_id(kind.sheet_id())
        .focusable(true)
        .when(compact, |pane| {
            pane.left_0()
                .right_0()
                .h(move || {
                    let available = (window().height.0 - top - 7.0).max(0.0);
                    let height = 141.0 + visible_rows.get().min(12) as f32 * ROW_HEIGHT;
                    px(height.min(available * 0.78))
                })
                .max_h(px(640.0))
                .rounded_tl(px(28.0))
                .rounded_tr(px(28.0))
        })
        .when(!compact, |pane| {
            pane.top_0()
                .w(move || px((width.get() - 44.0).clamp(1.0, 390.0)))
                .when(kind == ResourceKind::Images, |pane| {
                    pane.left_0().rounded_tr(px(28.0)).rounded_br(px(28.0))
                })
                .when(kind == ResourceKind::Sprites, |pane| {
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
                .mb(px(2.0))
                .bg(rgb(palette.faint))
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
                        .gap(px(9.0))
                        .flex_shrink_0()
                        .child(icon(kind.glyph(), palette.accent_text, 20.0))
                        .child(
                            label(title.clone(), 18.0, 650, palette.ink)
                                .role(AccessibilityRole::Header)
                                .flex_1()
                                .truncate(),
                        )
                        .child(actions),
                )
                .child(body),
        );
    crate::ui::dialog::workspace_modal()
        .animation(ModalAnimation::None)
        .pointer_events(PointerEvents::Auto)
        .role(AccessibilityRole::Dialog)
        .label(title)
        .capture_keys(KeyCapture::keys(
            Keystroke::parse_with("escape", false).ok(),
        ))
        .close_on_escape(true)
        .on_cancel(dismiss)
        .child(
            view()
                .absolute()
                .left(move || px(crate::shell::workspace_origin(window().width.0, width.get())[0]))
                // Below the shell's docked-sidebar breakpoint, the legacy
                // tool slot extends to the right edge even for side sheets.
                .right(px(if viewport_width > 1200.0 { 12.0 } else { 0.0 }))
                .top(px(top))
                .bottom(px(if compact { 7.0 } else { 12.0 }))
                .child(
                    view()
                        .bind_motion(&motion.backdrop)
                        .absolute()
                        .inset_0()
                        .test_id("pam-resource-backdrop")
                        .bg(crate::ui::dialog::scrim())
                        .focusable(false)
                        .child(
                            button(locale.t("studio-close"), dismiss)
                                .test_id(kind.close_id())
                                // Keep NSH's first focus and Tab order inside the sheet.
                                .focusable(false)
                                .absolute()
                                .inset_0(),
                        ),
                )
                .child(pane),
        )
}

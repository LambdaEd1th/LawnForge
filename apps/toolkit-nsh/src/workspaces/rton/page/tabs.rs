//! RTON tab gestures act on stable document IDs, not editor instances.
use nsh_base::{OpenChangeReason, SelectEvent, SelectItem, SelectValue, select};
use nsh_core::prelude::*;
use rton_editor_core::WorkerEditorMode;
use rton_tool::file_paths;

use super::EDITOR_MODES;
use crate::{
    i18n::RtonI18n as I18n,
    tab_order::{self, Insertion, TabOrder},
    ui::{Palette, button, card, icon, icon_with_stroke, label},
    workspaces::rton::workspace::{RtonTab, RtonWorkspace, mode_name},
};

const GAP: f32 = 1.0;
const TAB_HEIGHT: f32 = 33.0;
const PLUS: &str = "M12 5v14m-7-7h14";
const CHEVRON: &str = "m6 9 6 6 6-6";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";

pub(super) fn strip(state: RtonWorkspace, palette: Palette, i18n: I18n, width: f32) -> View {
    let tab_width = (width * 0.22).clamp(150.0, 260.0);
    let reorder = TabOrder::new(state.tabs, |tab| tab.id, tab_width, GAP);
    let insertion = reorder.insertion();
    view()
        .h(px(TAB_HEIGHT + 1.0))
        .flex_shrink_0()
        .flex_row()
        .items_end()
        // Keep the inset outside the Scroll so tab drag hit testing still
        // starts at the first tab, even when the list has scrolled.
        .px(px(8.0))
        .gap(px(6.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .test_id("rton-tab-strip")
        .child(
            reorder
                .viewport(
                    scroll()
                        .horizontal()
                        .h(px(TAB_HEIGHT))
                        .flex_1()
                        .min_w(px(0.0))
                        .scrollbar(false)
                        .role(AccessibilityRole::Tablist)
                        .label(i18n.t("tabs-open-files")),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(GAP))
                        .child(each(
                            state.tabs,
                            |tab| tab.id,
                            move |tab, _| {
                                header(
                                    state,
                                    tab.get_untracked(),
                                    reorder,
                                    insertion,
                                    tab_width,
                                    palette,
                                    i18n,
                                )
                            },
                        ))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .flex_shrink_0()
                                .child(
                                    button("", move || state.new_default_document(i18n))
                                        .label(move || {
                                            SharedString::from(
                                                i18n.t_args(
                                                    "tabs-new-file",
                                                    &[(
                                                        "format",
                                                        mode_name(
                                                            state.indicated_mode().unwrap_or(
                                                                WorkerEditorMode::RtonHex,
                                                            ),
                                                        )
                                                        .to_owned(),
                                                    )],
                                                ),
                                            )
                                        })
                                        .test_id("rton-new")
                                        .w(px(30.0))
                                        .h(px(30.0))
                                        .ml(px(2.0))
                                        .mb(px(1.0))
                                        .rounded(px(10.0))
                                        .bg(rgba((palette.control << 8) | 0x94))
                                        .hover(move |style| style.bg(rgb(palette.accent_soft)))
                                        .focus_visible(move |style| {
                                            style.bg(rgb(palette.accent_soft))
                                        })
                                        .focusable(true)
                                        .disabled(move || state.busy.get())
                                        .child(icon_with_stroke(PLUS, palette.muted, 16.0, 2.0)),
                                )
                                .child(super::new_menu(state, palette, i18n, CHEVRON)),
                        ),
                ),
        )
        .child(mode_select(state, palette, i18n))
}

fn mode_select(state: RtonWorkspace, palette: Palette, i18n: I18n) -> View {
    let default_title = mode_name(WorkerEditorMode::RtonHex);
    let changed = stored(false);
    view().flex_shrink_0().child(
        select()
            .accessibility_label(i18n.t("toolbar-group-format"))
            .items(
                EDITOR_MODES
                    .map(|mode| SelectItem::new(mode_name(mode), mode_name(mode)))
                    .to_vec(),
            )
            .value(move || {
                SelectValue::from(
                    state
                        .indicated_mode()
                        .map(mode_name)
                        .map(SharedString::from),
                )
            })
            .placeholder(default_title)
            .disabled(move || state.busy.get())
            .cover(false)
            .align(Align::End)
            .offset(px(5.0))
            .popup_style(move |style| {
                style
                    .min_w(px(108.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.card))
                    .shadow_lg()
                    .transition()
                    .duration(160.0)
                    .ease_bezier(0.38, 1.21, 0.22, 1.0)
            })
            .popup_starting_style(|style| style.opacity(0.0).translate_y(px(-5.0)).scale(0.98))
            .popup_ending_style(|style| {
                style
                    .opacity(0.0)
                    .transition_opacity()
                    .duration(150.0)
                    .ease_bezier(0.25, 0.1, 0.25, 1.0)
            })
            .trigger(
                card(palette, 9.0)
                    .test_id("rton-mode-select")
                    .w(px(86.0))
                    .h(px(32.0))
                    .px(px(9.0))
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(5.0))
                    .bg(rgb(palette.control))
                    .hover(move |style| style.bg(rgb(palette.control_hover)))
                    .disabled_style(|style| style.opacity(0.55))
                    .child(dynamic(move || {
                        label(
                            state.indicated_mode().map_or(default_title, mode_name),
                            11.5,
                            700,
                            palette.ink,
                        )
                    }))
                    .child(icon(CHEVRON, palette.muted, 12.0)),
            )
            .on_change(move |selection: &Option<SharedString>| {
                if let Some(mode) = EDITOR_MODES
                    .into_iter()
                    .find(|mode| selection.as_deref() == Some(mode_name(*mode)))
                {
                    changed.replace(true);
                    state.switch(mode, i18n);
                }
            })
            .on_open_change(move |event: &SelectEvent| match event {
                SelectEvent::OpenChange(true, _) => {
                    changed.replace(false);
                }
                // NSH reports a value change before the selection closes.
                // Choosing the already visible mode still sets the user's
                // preference or cancels a background conversion to another mode.
                SelectEvent::OpenChange(false, OpenChangeReason::Select)
                    if !changed.replace(false) =>
                {
                    if let Some(mode) = untracked(|| state.indicated_mode()) {
                        state.switch(mode, i18n);
                    }
                }
                _ => {}
            }),
    )
}

fn header(
    state: RtonWorkspace,
    tab: RtonTab,
    reorder: TabOrder<RtonTab>,
    insertion: Memo<Option<Insertion>>,
    width: f32,
    palette: Palette,
    i18n: I18n,
) -> View {
    let activate = move || state.active.get() == Some(tab);
    let lit_dot = move || activate() || tab.dirty.get();
    let name = file_paths::leaf_display_name(&tab.name.get_untracked());
    let select_tab = button(name.clone(), move || {
        if reorder.allows_press(tab.id) {
            state.activate(tab);
        }
    })
    .role(AccessibilityRole::Tab)
    .test_id(&format!("rton-tab-{}", tab.id))
    .focusable(activate)
    .accessibility_state(move || AccessibilityState {
        selected: activate(),
        ..Default::default()
    })
    .flex_1()
    .min_w(px(0.0))
    .justify_start()
    .h_full()
    .pl(px(13.0))
    .pr(px(5.0))
    .focus_visible(move |style| {
        style
            .rounded_tl(px(10.0))
            .rounded_tr(px(8.0))
            .inset_ring(px(2.0))
            .inset_ring_color(rgba((palette.accent << 8) | 0x8a))
    })
    .child(
        view()
            .test_id("rton-tab-dot")
            .w(px(6.0))
            .h(px(6.0))
            .rounded(px(3.0))
            .flex_shrink_0()
            .bg(move || {
                if lit_dot() {
                    rgb(palette.accent)
                } else {
                    rgba((palette.muted << 8) | 0x6b)
                }
            })
            .style_when(lit_dot, move |style| {
                style.shadow([BoxShadow {
                    blur: px(8.0),
                    color: rgba((palette.accent << 8) | 0x6b).into(),
                    ..Default::default()
                }])
            }),
    )
    .child(
        label(name.clone(), 11.0, 700, palette.muted)
            .flex_1()
            .truncate()
            .text_color(move || {
                rgb(if activate() {
                    palette.ink
                } else {
                    palette.muted
                })
            })
            .group_hover(move |style| style.text_color(rgb(palette.ink))),
    );
    view()
        .test_id("rton-tab-frame")
        .group()
        .relative()
        .min_w(px(0.0))
        .w(px(width))
        .h(px(TAB_HEIGHT))
        .rounded_tl(px(8.0))
        .rounded_tr(px(8.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .transition()
        .duration(150.0)
        .style_when(move || reorder.dragging(tab.id), |style| style.opacity(0.5))
        .bg(move || {
            if activate() {
                rgb(palette.control_hover)
            } else {
                rgba(0)
            }
        })
        .hover(move |style| {
            style.bg(move || {
                rgb(if activate() {
                    palette.control_hover
                } else {
                    palette.control
                })
            })
        })
        .child(reorder.handle(select_tab, tab.id))
        .child(
            button(format!("{} {name}", i18n.t("title-close-tab")), move || {
                state.request_close(tab)
            })
            .w(px(28.0))
            .h(px(28.0))
            .mr(px(3.0))
            .flex_shrink_0()
            .focusable(true)
            .rounded(px(9.0))
            .opacity(move || if activate() { 1.0_f32 } else { 0.0 })
            .transition()
            .duration(140.0)
            .group_hover(|style| style.opacity(1.0))
            .hover(move |style| style.bg(rgba((palette.control << 8) | 0xcc)))
            .focus_visible(move |style| {
                style
                    .opacity(1.0)
                    .inset_ring(px(2.0))
                    .inset_ring_color(rgb(palette.accent))
            })
            .child(icon_with_stroke(CLOSE, palette.faint, 13.0, 2.0)),
        )
        .child(
            view()
                .test_id("rton-tab-accent")
                .absolute()
                .left(px(10.0))
                .right(px(10.0))
                .bottom(px(-1.0))
                .h(px(3.0))
                .rounded_tl(px(3.0))
                .rounded_tr(px(3.0))
                .bg(rgb(if palette.dark {
                    palette.accent
                } else {
                    palette.accent_text
                }))
                .opacity(move || if activate() { 1.0_f32 } else { 0.0 })
                .transition_opacity()
                .duration(150.0)
                .pointer_events(PointerEvents::None),
        )
        .child(tab_order::marker(
            insertion,
            tab.id,
            palette,
            "rton-tab-insertion-marker",
        ))
}

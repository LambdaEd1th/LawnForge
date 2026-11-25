//! RTON tab gestures act on stable document IDs, not editor instances.
use nsh_base::{OpenChangeReason, SelectEvent, SelectItem, SelectValue, select};
use nsh_core::prelude::*;
use rton_editor_core::WorkerEditorMode;
use rton_tool::file_paths;

use super::EDITOR_MODES;
use crate::{
    i18n::RtonI18n as I18n,
    tab_order::{self, Insertion, TabOrder},
    ui::{Palette, card, document_tabs, icon, label},
    workspaces::rton::workspace::{RtonTab, RtonWorkspace, mode_name},
};

const CHEVRON: &str = "m6 9 6 6 6-6";

pub(super) fn strip(state: RtonWorkspace, palette: Palette, i18n: I18n, width: f32) -> View {
    let tab_width = document_tabs::width(width);
    let reorder = TabOrder::new(state.tabs, |tab| tab.id, tab_width, document_tabs::GAP);
    let insertion = reorder.insertion();
    document_tabs::strip(palette)
        .test_id("rton-tab-strip")
        .child(
            reorder
                .viewport(document_tabs::scroll(i18n.t("tabs-open-files")))
                .child(
                    document_tabs::list()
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
                                    document_tabs::add_button(
                                        palette,
                                        move || {
                                            let format = mode_name(
                                                state
                                                    .indicated_mode()
                                                    .unwrap_or(WorkerEditorMode::RtonHex),
                                            );
                                            SharedString::from(i18n.t_args(
                                                "tabs-new-file",
                                                &[("format", format.to_owned())],
                                            ))
                                        },
                                        move || state.new_default_document(i18n),
                                    )
                                    .test_id("rton-new")
                                    .disabled(move || state.busy.get()),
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
    let selected = move || state.active.get() == Some(tab);
    let name = move || SharedString::from(file_paths::leaf_display_name(&tab.name.get()));
    let label = document_tabs::tab_label(
        palette,
        name,
        selected,
        move || tab.dirty.get(),
        move || {
            if reorder.allows_press(tab.id) {
                state.activate(tab);
            }
        },
    )
    .test_id(&format!("rton-tab-{}", tab.id))
    .focusable(selected);
    let close = document_tabs::close_button(
        palette,
        move || SharedString::from(format!("{} {}", i18n.t("title-close-tab"), name())),
        selected,
        move || state.request_close(tab),
    );
    document_tabs::tab(
        palette,
        width,
        selected,
        reorder.handle(label, tab.id),
        close,
    )
    .style_when(move || reorder.dragging(tab.id), |style| style.opacity(0.5))
    .child(tab_order::marker(
        insertion,
        tab.id,
        palette,
        "rton-tab-insertion-marker",
    ))
}

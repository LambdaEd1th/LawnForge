//! RTON tab gestures act on stable document IDs, not editor instances.
use nsh_core::prelude::*;
use rton_editor_core::WorkerEditorMode;
use rton_tool::file_paths;

use crate::{
    i18n::RtonI18n as I18n,
    tab_order::{self, Insertion, TabOrder},
    ui::{Palette, document_tabs},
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

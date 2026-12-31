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

pub(super) fn strip(state: RtonWorkspace, palette: Palette, i18n: I18n, width: Memo<f32>) -> View {
    use crate::ui::commands as bar;
    let layout = document_tabs::Layout::new(width);
    let reorder = TabOrder::new(state.tabs, |tab| tab.id, layout.width, document_tabs::GAP);
    let insertion = reorder.insertion();
    document_tabs::strip(palette)
        .test_id("rton-tab-strip")
        .child(document_tabs::with_actions(
            layout,
            reorder.viewport(document_tabs::scroll(i18n.t("tabs-open-files"))),
            document_tabs::list().child(each(
                state.tabs,
                |tab| tab.id,
                move |tab, _| {
                    header(
                        state,
                        tab.get_untracked(),
                        reorder,
                        insertion,
                        layout,
                        palette,
                        i18n,
                    )
                },
            )),
            create(state, palette, i18n),
        ))
        .child(bar::group(state.active, move |tab, row| {
            let blocked = move || state.busy.get() || tab.opening_mode().is_some();
            row.child(
                bar::command(
                    palette,
                    "rton-quick-check",
                    nsh_core::t!("desk-validate"),
                    bar::CHECK,
                    bar::Action::First,
                    move || state.validate(i18n),
                )
                .disabled(blocked),
            )
            .child(
                bar::command(
                    palette,
                    "rton-quick-save",
                    i18n.t("toolbar-save-source"),
                    bar::SAVE,
                    bar::Action::Primary,
                    move || state.save(None, i18n),
                )
                .disabled(blocked),
            )
        }))
}

fn header(
    state: RtonWorkspace,
    tab: RtonTab,
    reorder: TabOrder<RtonTab>,
    insertion: Memo<Option<Insertion>>,
    layout: document_tabs::Layout,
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
        layout,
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

/// Keep the same default format and picker in the launcher and the tab list.
pub(super) fn create(state: RtonWorkspace, palette: Palette, i18n: I18n) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .flex_shrink_0()
        .child(
            document_tabs::new_button(
                palette,
                move || {
                    let format =
                        mode_name(state.indicated_mode().unwrap_or(WorkerEditorMode::RtonHex));
                    SharedString::from(
                        i18n.t_args("tabs-new-file", &[("format", format.to_owned())]),
                    )
                },
                move || state.new_default_document(i18n),
            )
            .test_id("rton-new")
            .disabled(move || state.busy.get()),
        )
        .child(super::new_menu(state, palette, i18n, true))
}

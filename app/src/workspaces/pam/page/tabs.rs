use crate::i18n::I18n;
use crate::ui::file_menu;
use nsh_core::prelude::*;
use pam_tool::model::EditorTab;

use crate::{
    tab_order::{self, Insertion, TabOrder},
    ui::{Palette, document_tabs, workspace},
    workspaces::pam::workspace::{PamTab, PamWorkspace},
};

pub(super) fn strip(state: PamWorkspace, palette: Palette, locale: I18n, width: Memo<f32>) -> View {
    let file_open = signal(false);
    let layout = document_tabs::Layout::new(width);
    let reorder = TabOrder::new(state.tabs, |tab| tab.id, layout.width, document_tabs::GAP);
    let insertion = reorder.insertion();
    document_tabs::strip(palette)
        .test_id("pam-tab-strip")
        .child(document_tabs::with_actions(
            layout,
            reorder.viewport(document_tabs::scroll(locale.pam("animations"))),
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
                        locale,
                    )
                },
            )),
            file_menu::anchored(
                palette,
                file_open,
                document_tabs::file_trigger(palette, file_open)
                    .test_id("pam-file-menu")
                    .element_ref(&state.clear_trigger)
                    .disabled(move || state.busy.get()),
            )
            .child(
                file_menu::item(
                    palette,
                    nsh_core::t!("desk-folder"),
                    workspace::FOLDER,
                    move || state.open(true),
                )
                .test_id("pam-load-folder"),
            )
            .child(
                file_menu::item(
                    palette,
                    nsh_core::t!("desk-open"),
                    workspace::FILE,
                    move || state.open(false),
                )
                .test_id("pam-load-files"),
            )
            .child(file_menu::divider(palette))
            .child(
                file_menu::item(
                    palette,
                    nsh_core::t!("desk-close-all"),
                    super::X,
                    move || state.request_clear(),
                )
                .test_id("pam-clear-tabs"),
            ),
        ))
        .child(super::commands::file_actions(state, palette, locale, width))
}

fn header(
    state: PamWorkspace,
    tab: PamTab,
    reorder: TabOrder<PamTab>,
    insertion: Memo<Option<Insertion>>,
    layout: document_tabs::Layout,
    palette: Palette,
    locale: I18n,
) -> View {
    let active = move || state.active.get() == Some(tab);
    let name = computed(move || tab.model.with(EditorTab::display_name));
    let dirty = computed(move || tab.model.with(EditorTab::is_dirty));
    let choose = document_tabs::tab_label(
        palette,
        move || {
            let name = name.get();
            SharedString::from(if dirty.get() {
                format!("{name} •")
            } else {
                name
            })
        },
        active,
        move || dirty.get(),
        move || {
            if reorder.allows_press(tab.id) {
                state.activate(tab);
            }
        },
    )
    .test_id(&format!("pam-tab-{}", tab.id))
    .focusable(active)
    .label(move || SharedString::from(name.get()));
    let close = document_tabs::close_button(
        palette,
        move || SharedString::from(format!("{} {}", locale.pam("close_tab"), name.get())),
        active,
        move || state.request_close(tab),
    );

    document_tabs::tab(
        palette,
        layout,
        active,
        reorder.handle(choose, tab.id),
        close,
    )
    .style_when(move || reorder.dragging(tab.id), |style| style.opacity(0.5))
    .child(tab_order::marker(
        insertion,
        tab.id,
        palette,
        "pam-tab-insertion-marker",
    ))
}

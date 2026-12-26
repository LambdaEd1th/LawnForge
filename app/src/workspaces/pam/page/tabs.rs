use nsh_core::prelude::*;
use pam_tool::model::{EditorTab, Locale};

use crate::{
    i18n::pam as tr,
    tab_order::{self, Insertion, TabOrder},
    ui::{Palette, document_tabs},
    workspaces::pam::workspace::{PamTab, PamWorkspace},
};

pub(super) fn strip(state: PamWorkspace, palette: Palette, locale: Locale, width: f32) -> View {
    let tab_width = document_tabs::width(width);
    let reorder = TabOrder::new(state.tabs, |tab| tab.id, tab_width, document_tabs::GAP);
    let insertion = reorder.insertion();
    document_tabs::strip(palette)
        .test_id("pam-tab-strip")
        .child(
            reorder
                .viewport(document_tabs::scroll(tr(locale, "animations")))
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
                                    locale,
                                )
                            },
                        ))
                        .child(
                            document_tabs::add_button(palette, tr(locale, "load"), move || {
                                state.open(true)
                            })
                            .test_id("pam-open-tab"),
                        ),
                ),
        )
}

fn header(
    state: PamWorkspace,
    tab: PamTab,
    reorder: TabOrder<PamTab>,
    insertion: Memo<Option<Insertion>>,
    width: f32,
    palette: Palette,
    locale: Locale,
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
        move || SharedString::from(format!("{} {}", tr(locale, "close_tab"), name.get())),
        active,
        move || state.request_close(tab),
    );

    document_tabs::tab(
        palette,
        width,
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

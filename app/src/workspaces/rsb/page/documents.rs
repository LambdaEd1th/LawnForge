use super::*;
use lawnforge_handoff::ToolKind;

pub(super) fn archive_tabs(state: RsbWorkspace, palette: Palette, width: Memo<f32>) -> View {
    use crate::ui::commands as bar;
    let layout = tabs::Layout::new(width);
    tabs::strip(palette)
        .child(tabs::with_actions(
            layout,
            tabs::scroll(nsh_core::t!("rsb.archive")),
            tabs::list().child(each(
                state.tabs,
                |tab| tab.id,
                move |tab, _| {
                    let tab = tab.get_untracked();
                    let name = computed(move || {
                        tab.data
                            .with(|data| SharedString::from(data.document.display_name.clone()))
                    });
                    let selected = move || state.active.get() == Some(tab);
                    let dirty = move || tab.data.with(ArchiveSnapshot::dirty);
                    tabs::tab(
                        palette,
                        layout,
                        selected,
                        tabs::tab_label(
                            palette,
                            move || name.get(),
                            selected,
                            dirty,
                            move || state.activate(tab),
                        )
                        .test_id("rsb-tab")
                        .focusable(true)
                        .child(when(dirty, move || {
                            tabs::unsaved_dot(palette).test_id("rsb-unsaved")
                        })),
                        tabs::close_button(
                            palette,
                            move || {
                                SharedString::from(nsh_core::t!("common.close", name = name.get()))
                            },
                            selected,
                            move || state.request_close(tab),
                        )
                        .disabled(move || tab.busy()),
                    )
                },
            )),
            tabs::add_button(palette, nsh_core::t!("rsb.new-tab"), move || state.choose())
                .test_id("rsb-new-tab"),
        ))
        .child(bar::group(state.active, move |tab, row| {
            row.child(
                bar::command(
                    palette,
                    "rsb-quick-save-as",
                    nsh_core::t!("desk-save-as"),
                    bar::SAVE_AS,
                    bar::Action::First,
                    move || state.save(tab, true),
                )
                .disabled(move || tab.busy()),
            )
            .child(
                bar::command(
                    palette,
                    "rsb-quick-save",
                    nsh_core::t!("desk-save"),
                    bar::SAVE,
                    bar::Action::Primary,
                    move || state.save(tab, false),
                )
                .disabled(move || tab.busy() || !tab.data.with(ArchiveSnapshot::dirty)),
            )
        }))
}

pub(super) fn empty_stage(state: RsbWorkspace, palette: Palette) -> View {
    use crate::ui::{launch, workspace};
    launch::landing(
        palette,
        ToolKind::Rsb,
        "rsb-empty-mark",
        view()
            .test_id("rsb-empty")
            .child(
                launch::title(palette, nsh_core::t!("launch.rsb-title")).test_id("rsb-empty-title"),
            )
            .child(
                launch::description(palette, nsh_core::t!("launch.rsb-intro"))
                    .test_id("rsb-empty-caption"),
            )
            .child(
                workspace::formats(palette, ["RSB", "RSG", "PTX", "RTON"])
                    .test_id("rsb-empty-formats"),
            )
            .child(
                launch::action(
                    palette,
                    nsh_core::t!("archive-open"),
                    Some(OPEN_ARCHIVE),
                    true,
                    move || state.choose(),
                )
                .mt(px(10.0))
                .test_id("rsb-open"),
            ),
    )
}

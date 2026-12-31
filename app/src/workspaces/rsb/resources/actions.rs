//! Selection actions and export status.
use super::*;

pub(super) fn resource_footer(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    ready: &Arc<CatalogView>,
    items: Items,
) -> View {
    let counts = computed(move || {
        items.with(|rows| {
            let folders = rows
                .iter()
                .filter(|item| matches!(item.target, BrowserTarget::Folder(_)))
                .count();
            (folders, rows.len() - folders)
        })
    });
    browser::status_surface(palette)
        .test_id("rsb-status")
        .min_h(px(42.0))
        .py(px(5.0))
        .child(
            view()
                .test_id("rsb-resource-status")
                .flex_row()
                .flex_wrap()
                .justify_between()
                .items_center()
                .child(dynamic(move || {
                    let (folders, files) = counts.get();
                    label(
                        nsh_core::t!("manifest.summary", folders = folders, files = files),
                        11.0,
                        400,
                        palette.muted,
                    )
                    .line_height(px(16.0))
                }))
                .child(
                    label(
                        nsh_core::t!(
                            "manifest.mapping",
                            mapped = ready.catalog.mapped,
                            missing = ready.catalog.missing,
                            files = ready.file_count
                        ),
                        11.0,
                        400,
                        palette.muted,
                    )
                    .line_height(px(16.0)),
                ),
        )
        .child(dynamic(move || {
            workspace_notice(state, Some(tab)).map(|(text, error)| {
                let tone = if error { Tone::Error } else { Tone::Normal };
                browser::notice(palette, text, tone, tab.busy())
            })
        }))
        .child(if ready.sources.is_empty() {
            label(
                nsh_core::t!("manifest.no-manifest"),
                11.0,
                400,
                palette.muted,
            )
            .line_height(px(16.0))
            .into_element()
        } else {
            let summary = nsh_core::t!(
                "manifest.merged",
                count = ready.sources.len(),
                resources = ready.catalog.rows.len() - ready.catalog.unlisted
            );
            footer_disclosure(palette, ready.clone(), false, move || {
                if tab.data.with(ArchiveSnapshot::dirty) {
                    nsh_core::t!("manifest.unsaved", summary = summary).into()
                } else {
                    summary.clone().into()
                }
            })
            .into_element()
        })
        .child((!ready.warnings.is_empty()).then(|| {
            let summary: SharedString =
                nsh_core::t!("manifest.warnings", count = ready.warnings.len()).into();
            footer_disclosure(palette, ready.clone(), true, move || summary.clone())
        }))
}

fn footer_disclosure(
    palette: Palette,
    ready: Arc<CatalogView>,
    warnings: bool,
    summary: impl Fn() -> SharedString + Clone + 'static,
) -> View {
    let open = signal(false);
    let ink = if warnings {
        palette.warning
    } else {
        palette.muted
    };
    view()
        .child(
            button("", move || open.update(|value| *value = !*value))
                .label(summary.clone())
                .focusable(true)
                .accessibility_state(move || AccessibilityState {
                    expanded: Some(open.get()),
                    ..Default::default()
                })
                .h(px(16.0))
                .justify_start()
                .gap(px(4.0))
                .child(
                    warnings.then(|| crate::ui::workspace::notice_mark(ink, Tone::Warning, false)),
                )
                .child(dynamic(move || {
                    icon(if open.get() { COLLAPSE } else { RIGHT }, ink, 14.0)
                }))
                .child(
                    text(summary)
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .text_color(rgb(ink))
                        .number_of_lines(1),
                ),
        )
        .child(when(
            move || open.get(),
            move || {
                let len = if warnings {
                    ready.warnings.len()
                } else {
                    ready.sources.len()
                };
                let height = px(len.min(3) as f32 * 18.0);
                let ready = ready.clone();
                live_rows(len, 18.0, move |i| {
                    let lines = if warnings {
                        &ready.warnings
                    } else {
                        &ready.sources
                    };
                    view().child(
                        label(lines[i].clone(), 11.0, 450, palette.muted)
                            .line_height(px(18.0))
                            .number_of_lines(1),
                    )
                })
                // live_rows uses a zero flex basis for viewport-filling
                // lists. In this auto-sized footer it needs a fixed basis.
                .h(height)
                .basis(height)
                .flex_grow(0.0)
                .flex_shrink_0()
            },
        ))
}

pub(super) fn resource_action(
    palette: Palette,
    title: impl Into<SharedString>,
    ink: u32,
    run: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), run)
        .h(px(crate::ui::target_size(36.0)))
        .px(|| px(if window().width.0 < 380.0 { 6.0 } else { 11.0 }))
        .rounded(px(13.0))
        .bg(rgb(palette.control))
        .flex_shrink_0()
        .focusable(true)
        .hover(move |s| s.bg(rgb(palette.accent_soft)))
        .disabled_style(|s| s.opacity(0.36))
        .child(
            label(title, 12.0, 600, ink)
                .flex_shrink_1()
                .text_center()
                .number_of_lines(if is_desktop() { 1 } else { 2 }),
        )
}

pub(super) fn operations(
    tab: RsbTab,
    palette: Palette,
    selected: SelectedResources,
    ready: Arc<CatalogView>,
    controls: ResourceControls,
    counter: Option<SelectionList<BrowserItem>>,
) -> View {
    let ResourceControls {
        compact,
        paired_edits,
        editing,
    } = controls;
    let SelectedResources { current, indices } = selected;
    let exporting = move || tab.export_cancel.with(Option::is_some);
    let show_edits = move || editing.get() && !exporting();
    let define = move || {
        !tab.busy()
            && current.with(|row| {
                row.as_ref()
                    .is_some_and(|row| row.state != MappingState::Unlisted)
            })
    };
    let extract = move || !tab.busy() && current.with(|row| row.as_ref().is_some_and(can_extract));
    let export = dynamic(move || {
        let ready = ready.clone();
        let indices = indices.get();
        let count = indices.len();
        let cancel = exporting();
        let caption = if cancel {
            nsh_core::t!("manifest.cancel")
        } else {
            nsh_core::t!("manifest.export", count = count)
        };
        studio::action(
            palette,
            caption,
            if cancel {
                "M6 6l12 12M6 18 18 6"
            } else {
                crate::ui::workspace::DOWNLOAD
            },
            !cancel,
            move || {
                if cancel {
                    tab.cancel_export()
                } else {
                    tab.export_selected(&ready, indices.clone());
                }
            },
        )
        .style_when(move || compact.get(), |s| s.flex_1())
        .style_when(move || compact.get() && show_edits(), |s| s.hidden())
        .h(px(crate::ui::target_size(40.0)))
        .test_id(if cancel {
            "rsb-cancel-export"
        } else {
            "rsb-export-selected"
        })
        .disabled(move || !cancel && (tab.busy() || count == 0))
    });
    // The four labels can be longer than a phone screen in translation.
    let edits = if paired_edits {
        crate::ui::form::paired_fields()
    } else {
        view().flex_row().flex_wrap()
    }
    .gap(px(6.0))
    .items_center()
    .test_id("rsb-definition-actions")
    .style_when(move || compact.get(), |v| v.flex_1().min_w(px(0.0)))
    .style_when(move || compact.get() && !show_edits(), |s| s.hidden())
    .child(
        resource_action(
            palette,
            nsh_core::t!("manifest.replace"),
            palette.muted,
            move || tab.open_draft(Mode::Replace),
        )
        .disabled(move || !extract()),
    )
    .child(
        resource_action(
            palette,
            nsh_core::t!("manifest.edit"),
            palette.muted,
            move || tab.open_draft(Mode::Edit),
        )
        .disabled(move || !define()),
    )
    .child(
        resource_action(
            palette,
            nsh_core::t!("manifest.add"),
            palette.muted,
            move || tab.open_draft(Mode::Add),
        )
        .disabled(move || tab.busy()),
    )
    .child(
        resource_action(
            palette,
            nsh_core::t!("manifest.delete-definition"),
            palette.muted,
            move || tab.open_draft(Mode::Delete),
        )
        .disabled(move || !define()),
    );
    studio::surface(palette)
        .test_id("rsb-resource-operations")
        .style_when(
            move || {
                compact.get()
                    && !editing.get()
                    && !exporting()
                    && indices.with(|ids| ids.is_empty())
                    && (counter.is_none() || tab.selection.with(|s| s.targets.is_empty()))
            },
            |s| s.hidden(),
        )
        .py(px(6.0))
        .px(px(9.0))
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .child(counter.map(|choices| choices.counter(palette, || true)))
        .child(edits)
        .child(export)
}

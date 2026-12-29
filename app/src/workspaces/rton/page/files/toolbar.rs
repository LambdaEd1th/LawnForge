//! Search, multi-selection and batch export actions.
use super::*;

pub(super) fn toolbar(
    list: List,
    palette: Palette,
    i18n: I18n,
    compact: bool,
    select_all: ElementRef,
) -> View {
    sheet_header_card(palette)
        .test_id("rton-files-header")
        .gap(px(10.0))
        .child(
            view()
                .flex_row()
                .items_start()
                .gap(px(10.0))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(9.0))
                                .h(px(16.0))
                                .child(icon(workspace::FOLDER, palette.accent_text, 16.0))
                                .child(
                                    label(i18n.t("file-list-title"), 16.0, 650, palette.ink)
                                        .line_height(px(15.0))
                                        .letter_spacing(px(-0.3))
                                        .truncate(),
                                ),
                        )
                        .child(selection_summary(list, palette, i18n)),
                )
                .child(selection_actions(list, palette, i18n, compact, select_all)),
        )
        .child(exports(list.state, palette, i18n))
}

pub(super) fn selection_actions(
    list: List,
    palette: Palette,
    i18n: I18n,
    compact: bool,
    select_all: ElementRef,
) -> View {
    let state = list.state;
    let no_visible_selection = move || {
        list.filtered.with(|items| {
            state
                .file_selection
                .with(|selected| !items.iter().any(|item| selected.contains(&item.key)))
        })
    };
    expressive::connected()
        .flex_shrink_0()
        .child(
            expressive::bulk(
                palette,
                i18n.t("file-list-select-all"),
                SELECT_ALL,
                Edge::First,
                compact,
                34.0,
                move || list.select_visible(true),
            )
            .element_ref(&select_all)
            .test_id("rton-files-select-all")
            .disabled(move || state.busy.get() || list.filtered.with(Vec::is_empty)),
        )
        .child(
            expressive::bulk(
                palette,
                i18n.t("file-list-select-none"),
                SELECT_NONE,
                Edge::Last,
                compact,
                34.0,
                move || list.select_visible(false),
            )
            .test_id("rton-files-select-none")
            .disabled(move || state.busy.get() || no_visible_selection()),
        )
}

pub(super) fn exports(state: RtonWorkspace, palette: Palette, i18n: I18n) -> View {
    output::formats(
        palette,
        "rton-files-export-",
        BatchExportMode::ALL.map(|mode| (mode.label(), mode)),
        move || state.busy.get() || state.file_selection.with(HashSet::is_empty),
        move |mode| state.export_selected(mode, i18n),
    )
}

pub(super) fn selection_summary(list: List, palette: Palette, i18n: I18n) -> impl IntoElement {
    dynamic(move || {
        let selection = list.state.file_selection.with(HashSet::len).to_string();
        let total = list.items.with(Vec::len).to_string();
        let summary = if list.panel.query.with(|query| query.trim().is_empty()) {
            i18n.t_args(
                "file-list-selected-count",
                &[("selected", selection), ("total", total)],
            )
        } else {
            i18n.t_args(
                "file-list-match-count",
                &[
                    ("visible", list.filtered.with(Vec::len).to_string()),
                    ("total", total),
                    ("selected", selection),
                ],
            )
        };
        label(summary, 11.0, 400, palette.muted)
            .line_height(px(16.5))
            .test_id("rton-files-selection")
    })
}

pub(super) fn search(
    list: List,
    palette: Palette,
    i18n: I18n,
    open: Signal<bool>,
    height: f32,
) -> View {
    let hint = i18n.t("file-list-search-placeholder");
    let composing = signal(false);
    let focused = signal(false);
    let focus_ink = if palette.dark {
        palette.accent
    } else {
        palette.accent_text
    };
    let frame = element_ref();
    frame.on_focus_in(move || focused.set(true));
    frame.on_focus_out(move || focused.set(false));
    view()
        .test_id("rton-file-search-frame")
        .element_ref(&frame)
        .relative()
        .rounded_full()
        .bg(rgb(palette.control))
        .style_when(
            move || focused.get(),
            move |s| s.inset_ring(px(2.0)).inset_ring_color(rgb(focus_ink)),
        )
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h(px(height))
        .gap(px(8.0))
        .px(px(14.0))
        .child(icon(SEARCH, palette.muted, 18.0))
        .child(
            form::text_input(palette)
                .label(hint.clone())
                .placeholder(hint)
                .value(move || list.panel.query.get())
                .on_change(move |text: &str| list.panel.query.set(text.to_owned()))
                .test_id("rton-file-search")
                .flex_1()
                .h(px(32.0))
                .pl(px(2.0))
                .pr(move || {
                    px(if list.panel.query.with(String::is_empty) {
                        0.0
                    } else {
                        30.0
                    })
                })
                .bg(rgba(0))
                .text_size(px(13.0))
                .disabled_style(|style| style.opacity(0.46))
                // Native inputs get their own key events before raw workspace
                // capture on both Web and native hosts.
                .on_composition_change(move |event: &Composition| composing.set(event.composing))
                .on_key_press(move |key: &str| {
                    if key == "Escape" && !composing.get_untracked() {
                        open.set(false);
                    }
                })
                .disabled(move || list.items.with(Vec::is_empty)),
        )
        .child(when(
            move || list.panel.query.with(|value| !value.is_empty()),
            move || {
                button(i18n.t("file-list-clear-search"), move || {
                    list.panel.query.set(String::new())
                })
                .test_id("rton-file-search-clear")
                .absolute()
                .right(px(5.0))
                .top(px((height - 26.0) / 2.0))
                .focusable(true)
                .size(px(26.0))
                .rounded(px(8.0))
                .hover(move |style| style.bg(rgb(palette.accent_soft)))
                .child(icon(CLOSE, palette.muted, 15.0))
            },
        ))
}

pub(super) fn batch_status(state: RtonWorkspace, palette: Palette, i18n: I18n) -> impl IntoElement {
    dynamic(move || {
        if let Some(progress) = state.batch_progress.get() {
            let status = i18n.t_args(
                "status-batch-progress",
                &[
                    ("format", progress.mode.label().to_owned()),
                    ("completed", progress.completed.to_string()),
                    ("total", progress.total.to_string()),
                ],
            );
            Some(
                view()
                    .flex_shrink_0()
                    .gap(px(4.0))
                    .child(
                        label(status, 11.0, 550, palette.muted).test_id("rton-files-batch-status"),
                    )
                    .child(
                        control(
                            palette,
                            i18n.t("unsaved-changes-cancel"),
                            false,
                            move || state.cancel_batch_export(i18n),
                        )
                        .test_id("rton-files-cancel-export"),
                    ),
            )
        } else {
            state.file_list_feedback().map(|(status, error)| {
                view().flex_shrink_0().child(
                    label(
                        status,
                        11.0,
                        550,
                        if error { palette.error } else { palette.muted },
                    )
                    .number_of_lines(2)
                    .test_id("rton-files-batch-status"),
                )
            })
        }
    })
}

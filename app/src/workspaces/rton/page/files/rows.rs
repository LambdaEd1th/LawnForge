//! Folder disclosure, file selection and row actions.
use super::*;

pub(super) fn row_view(list: List, row: Row, palette: Palette, i18n: I18n) -> View {
    let state = list.state;
    match row {
        Row::Folder {
            name,
            path,
            depth,
            count,
            selected,
            ..
        } => {
            let checked = match selected {
                0 => Checked::False,
                n if n == count => Checked::True,
                _ => Checked::Mixed,
            };
            let selection_path = path.clone();
            let collapse_path = path.clone();
            let shape_path = path.clone();
            let removal_path = path.clone();
            let expanded = computed(move || {
                list.panel
                    .collapsed
                    .with(|paths| !paths.contains(&shape_path))
            });
            let disclosure = element_ref();
            row_shell(depth).child(
                view()
                    .test_id("rton-file-folder")
                    .flex_1()
                    .min_w(px(0.0))
                    .flex_row()
                    .items_center()
                    .h(px(46.0))
                    .gap(px(8.0))
                    .px(px(8.0))
                    .rounded(px(10.0))
                    .hover(move |style| style.bg(rgb(palette.accent_soft)))
                    .child(
                        button(path.clone(), move || {
                            disclosure.focus();
                            list.panel.toggle_folder(&collapse_path)
                        })
                        .test_id("rton-file-collapse")
                        .element_ref(&disclosure)
                        .accessibility_state(move || AccessibilityState {
                            expanded: Some(expanded.get()),
                            ..Default::default()
                        })
                        .focusable(true)
                        .flex_shrink_0()
                        .size(px(18.0))
                        .rounded(px(4.0))
                        .child(folder_triangle(palette.faint, expanded)),
                    )
                    .child(check_slot(
                        18.0,
                        checkbox(
                            state,
                            palette,
                            i18n,
                            &path,
                            checked,
                            "rton-file-subtree-select",
                            move || {
                                state.select_files(
                                    list.folder_keys(&selection_path, false),
                                    checked != Checked::True,
                                );
                            },
                        ),
                    ))
                    .child(
                        label(name, 12.0, 650, palette.muted)
                            .flex_1()
                            .font_family(MONO_FONT_FAMILY)
                            .line_height(px(18.0))
                            .truncate(),
                    )
                    .child(
                        label(
                            i18n.t_args("file-list-file-count", &[("count", count.to_string())]),
                            12.0,
                            500,
                            palette.faint,
                        )
                        .truncate(),
                    )
                    .child(
                        remove_button(
                            palette,
                            i18n.t("title-remove-path"),
                            "rton-file-remove",
                            move || {
                                state.remove_files(list.folder_keys(&removal_path, true), i18n);
                            },
                        )
                        .size(px(20.0))
                        .rounded(px(4.0))
                        .disabled(move || state.busy.get()),
                    ),
            )
        }
        Row::File {
            item,
            name,
            depth,
            selected,
        } => {
            let key = item.key;
            row_shell(depth).child(
                view()
                    .rounded(px(12.0))
                    .bg(rgb(if item.active {
                        palette.accent_soft
                    } else if selected {
                        crate::ui::mix(palette.control, palette.accent, 10)
                    } else {
                        palette.control
                    }))
                    .hover(move |s| s.bg(rgb(crate::ui::mix(palette.control, palette.accent, 16))))
                    .flex_row()
                    .items_center()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(48.0))
                    .test_id("rton-file-row")
                    .child(check_slot(
                        32.0,
                        checkbox(
                            state,
                            palette,
                            i18n,
                            &item.path,
                            if selected {
                                Checked::True
                            } else {
                                Checked::False
                            },
                            "rton-file-select",
                            move || {
                                state.select_files(vec![key], !selected);
                            },
                        ),
                    ))
                    .child(
                        button(name.clone(), move || {
                            list.panel.cursor.set(Some(file_row_key(key)));
                            state.open_list_item(key, i18n);
                        })
                        .test_id("rton-file-open-row")
                        .accessibility_description(item.path.clone())
                        .tooltip(
                            crate::ui::tooltip(item.path)
                                .placement(Placement::Bottom)
                                .delay(450.0)
                                .disabled(move || state.busy.get()),
                        )
                        .focusable(true)
                        .flex_1()
                        .min_w(px(0.0))
                        .justify_start()
                        .h(px(44.0))
                        .px(px(10.0))
                        .disabled(move || state.busy.get())
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(4.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(
                                            label(
                                                name,
                                                13.0,
                                                650,
                                                if item.active {
                                                    palette.on_soft
                                                } else {
                                                    palette.ink
                                                },
                                            )
                                            .test_id("rton-file-name")
                                            // Give the text its actual lane width before
                                            // deciding whether it needs an ellipsis.
                                            .flex_shrink(1.0)
                                            .line_height(px(19.5))
                                            .truncate(),
                                        )
                                        .child(item.dirty.then(|| {
                                            label("*", 11.0, 700, palette.warning)
                                                .test_id("rton-file-dirty-mark")
                                                .flex_shrink_0()
                                        })),
                                )
                                .child(
                                    label(item.detail, 12.0, 400, palette.muted)
                                        .line_height(px(18.0))
                                        .truncate(),
                                ),
                        ),
                    )
                    .child(
                        remove_button(
                            palette,
                            i18n.t("title-remove-file"),
                            "rton-file-remove",
                            move || {
                                state.remove_files(vec![key], i18n);
                            },
                        )
                        .size(px(24.0))
                        .mr(px(4.0))
                        .disabled(move || state.busy.get()),
                    ),
            )
        }
    }
}

fn row_shell(depth: usize) -> View {
    view()
        .flex_row()
        .items_start()
        .w_full()
        .min_w(px(0.0))
        .h(px(ROW_HEIGHT))
        .pl(px(depth.min(5) as f32 * 14.0))
}

fn folder_triangle(ink: u32, expanded: Memo<bool>) -> Svg {
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><path d="M1.5 0l5 4-5 4z" fill="#{ink:06x}"/></svg>"##,
    );
    svg(ImageSrc::svg_markup(&markup))
        .size(px(8.0))
        .flex_shrink_0()
        .rotate(move || deg(if expanded.get() { 90.0 } else { 0.0 }))
}

fn check_slot(width: f32, content: CheckboxElement) -> View {
    view()
        .w(px(width))
        .h(px(32.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .child(content)
}

fn checkbox(
    state: RtonWorkspace,
    palette: Palette,
    i18n: I18n,
    path: &str,
    checked: Checked,
    id: &'static str,
    action: impl Fn() + 'static,
) -> CheckboxElement {
    let title = i18n.t_args("aria-select-file", &[("name", path.to_owned())]);
    expressive::selection_box(palette, move || checked)
        .accessibility_label(SharedString::from(title))
        .on_change(move |_: &bool| action())
        .test_id(id)
        .disabled(move || state.busy.get())
}

fn remove_button(
    palette: Palette,
    title: String,
    id: &'static str,
    action: impl Fn() + 'static,
) -> View {
    button(title, action)
        .test_id(id)
        .focusable(true)
        .flex_shrink_0()
        .w(px(26.0))
        .h(px(26.0))
        .rounded(px(6.0))
        .hover(move |style| style.bg(rgb(palette.control_hover)))
        .child(icon(CLOSE, palette.muted, 12.0))
}

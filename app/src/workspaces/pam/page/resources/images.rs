use std::sync::Arc;

use nsh_base::{checkbox, input};
use nsh_core::prelude::*;
use pam_editor_core::{PamDocument, parse_image_file_name};
use pam_tool::model::Locale;

use crate::{
    i18n::pam as tr,
    ui::{Palette, button, icon, label},
    workspaces::pam::workspace::{PamTab, PamWorkspace},
};

use super::{Panel, filter_regex, thumbnail::thumbnail};

use super::ROW_HEIGHT;
const IMAGE: &str = "M4 4h16v16H4ZM4 16l5-5 4 4 3-3 4 4M15 8h.01";
const CHECK: &str = "m5 12 4 4L19 6";
const CHECK_ALL: &str = "m3 12 4 4 8-8m-3 7 2 2 7-8";
const SQUARE: &str = "M5 5h14v14H5Z";

#[derive(Clone)]
struct Source {
    tab: PamTab,
    document: Arc<PamDocument>,
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.tab == other.tab && Arc::ptr_eq(&self.document, &other.document)
    }
}

#[derive(PartialEq)]
struct Filtered {
    invalid: bool,
    rows: Vec<usize>,
}

pub(super) fn panel(state: PamWorkspace, palette: Palette, locale: Locale, compact: bool) -> Panel {
    // The tab signal also changes for visibility and other playback settings.
    // Do not compile the query or recreate the row/thumbnail on those writes.
    let source = computed(move || {
        let tab = state.active.get()?;
        let document = tab.model.with(|model| model.document.clone());
        Some(Source { tab, document })
    });
    let query = computed(move || {
        state.active.get().map_or_else(String::new, |tab| {
            tab.model.with(|model| model.image_regex.clone())
        })
    });
    let filtered = computed(move || {
        let regex = filter_regex(&query.get());
        let rows = source.with(|source| {
            source.as_ref().map_or_else(Vec::new, |source| {
                source
                    .document
                    .pam
                    .image
                    .iter()
                    .enumerate()
                    .filter_map(|(index, item)| regex.matches(&item.name).then_some(index))
                    .collect()
            })
        });
        Filtered {
            invalid: regex.invalid(),
            rows,
        }
    });
    let invalid = move || filtered.with(|filter| filter.invalid);
    let accessible_filter = tr(locale, "regex");
    let body = view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(10.0))
        .child(
            input()
                .test_id("pam-images-filter")
                .label(accessible_filter.clone())
                .placeholder(accessible_filter)
                .value(move || query.get())
                .on_key_press(move |key: &str| {
                    if key == "Escape" {
                        state.close_resource_sheet();
                    }
                })
                .on_change(move |text: &str| {
                    if let Some(tab) = state.active.get_untracked() {
                        tab.model
                            .update(|model| model.image_regex = text.to_owned());
                    }
                })
                .accessibility_state(move || AccessibilityState {
                    invalid: invalid(),
                    ..Default::default()
                })
                .w_full()
                .h(px(40.0))
                .flex_shrink_0()
                .px(px(12.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(move || {
                    rgb(if invalid() {
                        palette.error
                    } else {
                        palette.border
                    })
                })
                .bg(rgb(palette.card))
                .text_color(rgb(palette.ink))
                .text_size(px(11.0)),
        )
        .child(
            list(
                move || filtered.with(|filter| filter.rows.len()),
                move |position| {
                    let index = computed(move || {
                        filtered.with(|filter| filter.rows.get(position.index()).copied())
                    });
                    view().h(px(ROW_HEIGHT)).pr(px(3.0)).child(dynamic(move || {
                        let index = index.get()?;
                        source.with(|source| {
                            source
                                .as_ref()
                                .and_then(|source| row(state, palette, source, index))
                        })
                    }))
                },
            )
            .keys(move || filtered.with(|filter| filter.rows.clone()))
            .estimated_item_size(px(ROW_HEIGHT))
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .test_id("pam-images-list"),
        );

    let actions = view()
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .flex_shrink_0()
        .child(bulk(
            state,
            palette,
            tr(locale, "select_all"),
            true,
            compact,
        ))
        .child(bulk(
            state,
            palette,
            tr(locale, "select_none"),
            false,
            compact,
        ));
    Panel {
        actions,
        body,
        visible_rows: computed(move || filtered.with(|filter| filter.rows.len())),
    }
}

fn bulk(
    state: PamWorkspace,
    palette: Palette,
    title: String,
    visible: bool,
    compact: bool,
) -> View {
    button(title.clone(), move || {
        if let Some(tab) = state.active.get_untracked() {
            tab.model.update(|model| model.image_filter.fill(visible));
        }
    })
    .test_id(if visible {
        "pam-images-select-all"
    } else {
        "pam-images-select-none"
    })
    .focusable(true)
    .h(px(30.0))
    .min_w(px(36.0))
    .flex_shrink_0()
    .px(px(9.0))
    .gap(px(7.0))
    .rounded(px(10.0))
    .border_1()
    .border_color(rgb(palette.border))
    .bg(rgb(palette.control))
    .hover(move |style| style.bg(rgb(palette.control_hover)))
    .child(icon(
        if visible { CHECK_ALL } else { SQUARE },
        palette.ink,
        16.0,
    ))
    .child((!compact).then(|| label(title, 11.0, 750, palette.ink).number_of_lines(1)))
}

fn row(state: PamWorkspace, palette: Palette, source: &Source, index: usize) -> Option<View> {
    let tab = source.tab;
    let definition = source.document.pam.image.get(index)?;
    let name = parse_image_file_name(&definition.name);
    let dimensions = definition
        .size
        .map_or_else(String::new, |[width, height]| format!("{width}x{height}"));
    let asset = source.document.images.get(index).cloned().flatten();
    let checked = computed(move || {
        state.active.get() == Some(tab)
            && tab
                .model
                .with(|model| model.image_filter.get(index).copied().unwrap_or(true))
    });
    Some(
        view()
            .test_id(&format!("pam-image-row-{index}"))
            .h(px(ROW_HEIGHT))
            .min_w(px(0.0))
            .flex_row()
            .items_center()
            .px(px(6.0))
            .gap(px(8.0))
            .rounded(px(15.0))
            .border_1()
            .border_color(rgba(0))
            .bg(rgba((palette.control << 8) | 0x94))
            .hover(move |style| {
                style
                    .bg(rgb(palette.accent_soft))
                    .border_color(rgb(palette.border))
            })
            .child(thumbnail(
                palette,
                asset,
                IMAGE,
                format!("pam-image-thumbnail-{index}"),
            ))
            .child(
                label(name, 11.0, 700, palette.ink)
                    .flex_1()
                    .number_of_lines(1),
            )
            .child(
                label(dimensions, 9.0, 500, palette.faint)
                    .font_family("monospace")
                    .flex_shrink_0(),
            )
            .child(
                checkbox()
                    .test_id(&format!("pam-image-visible-{index}"))
                    .accessibility_label(definition.name.clone())
                    .checked(move || checked.get())
                    .on_change(move |&visible: &bool| {
                        if state.active.get_untracked() == Some(tab) {
                            tab.model.update(|model| {
                                if let Some(current) = model.image_filter.get_mut(index) {
                                    *current = visible;
                                }
                            });
                        }
                    })
                    .w(px(24.0))
                    .h(px(24.0))
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .indicator_style(move |style| {
                        style
                            .w(px(15.0))
                            .h(px(15.0))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(rgb(palette.border))
                            .bg(rgb(palette.control))
                            .items_center()
                            .justify_center()
                    })
                    .indicator(when(
                        move || checked.get(),
                        move || {
                            view()
                                .h_full()
                                .w_full()
                                .items_center()
                                .justify_center()
                                .rounded(px(3.0))
                                .bg(rgb(palette.accent_soft))
                                .child(icon(CHECK, palette.accent_text, 11.0))
                        },
                    )),
            ),
    )
}

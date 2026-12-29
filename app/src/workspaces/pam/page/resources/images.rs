use crate::i18n::I18n;
use std::sync::Arc;

use nsh_core::prelude::*;
use pam_editor_core::{PamDocument, parse_image_file_name};

use crate::{
    ui::{
        Palette,
        expressive::{self, Edge},
        label,
    },
    workspaces::pam::workspace::{PamTab, PamWorkspace},
};

use super::{Panel, filter_regex, thumbnail::thumbnail};

use super::ROW_HEIGHT;
const IMAGE: &str = "M4 4h16v16H4ZM4 16l5-5 4 4 3-3 4 4M15 8h.01";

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

pub(super) fn panel(state: PamWorkspace, palette: Palette, locale: I18n, compact: bool) -> Panel {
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
    let body = view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(10.0))
        .child(super::filter_field(
            state,
            palette,
            locale,
            super::ResourceKind::Images,
            query,
            invalid,
        ))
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

    let select = move |visible| {
        if let Some(tab) = state.active.get_untracked() {
            tab.model.update(|model| model.image_filter.fill(visible));
        }
    };
    let actions = expressive::connected()
        .flex_shrink_0()
        .child(
            expressive::bulk(
                palette,
                locale.pam("select_all"),
                super::CHECK_ALL,
                Edge::First,
                compact,
                30.0,
                move || select(true),
            )
            .test_id("pam-images-select-all"),
        )
        .child(
            expressive::bulk(
                palette,
                locale.pam("select_none"),
                super::SQUARE,
                Edge::Last,
                compact,
                30.0,
                move || select(false),
            )
            .test_id("pam-images-select-none"),
        );
    Panel {
        actions,
        body,
        visible_rows: computed(move || filtered.with(|filter| filter.rows.len())),
    }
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
    // Clicking a visibility control after typing a filter can blur the input
    // without focusing the checkbox. Keep keyboard actions in this row.
    let visibility = element_ref();
    Some(
        view()
            .tooltip(crate::ui::tooltip(name.clone()))
            .test_id(&format!("pam-image-row-{index}"))
            .h(px(ROW_HEIGHT))
            .min_w(px(0.0))
            .flex_row()
            .items_center()
            .px(px(6.0))
            .gap(px(8.0))
            .rounded(px(14.0))
            .border_1()
            .border_color(rgba(0))
            .bg(rgb(palette.control))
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
                label(name, 13.0, 580, palette.ink)
                    .flex_1()
                    .number_of_lines(1),
            )
            .child(
                label(dimensions, 11.0, 510, palette.muted)
                    .font_family("monospace")
                    .flex_shrink_0(),
            )
            .child(
                expressive::selection_box(palette, move || crate::ui::checked(checked.get()))
                    .element_ref(&visibility)
                    .test_id(&format!("pam-image-visible-{index}"))
                    .accessibility_label(definition.name.clone())
                    .on_change(move |&visible: &bool| {
                        visibility.focus();
                        if state.active.get_untracked() == Some(tab) {
                            tab.model.update(|model| {
                                if let Some(current) = model.image_filter.get_mut(index) {
                                    *current = visible;
                                }
                            });
                        }
                    }),
            ),
    )
}

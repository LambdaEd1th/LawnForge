//! The legacy RTON text surface, applied to both layers of the NSH Editor.

use nsh_base::{EditorClasses, EditorStyles};
use nsh_core::{
    element::{Style, StyleRefinement},
    prelude::*,
};

use crate::ui::Palette;

pub(super) const FONT_FAMILY: &str = concat!(
    "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, ",
    "\"Liberation Mono\", \"Courier New\", monospace",
);

const GUTTER: f32 = 76.0;
const TEXT_LEFT: f32 = 12.0;
const TEXT_RIGHT: f32 = 18.0;

pub(super) fn editor_classes() -> EditorClasses {
    let mut classes = EditorClasses::default();
    // The legacy editor paints only the current hit, as a normal selection.
    // Hide NSH's separate search rectangles without changing search/replace
    // or suppressing the editor's actual selections. The current hit also
    // carries the SearchMatch class.
    classes.search_match = Some("opacity-0".into());
    classes
}

pub(super) fn editor(palette: Palette) -> EditorStyles {
    let (active_line, selection) = if palette.dark {
        (0x94a3b813, 0x29456f)
    } else {
        (0x1e405c13, 0xd9e7ff)
    };
    let mut styles = EditorStyles::default();
    styles.gutter = Some(
        Style::from(
            StyleRefinement::default()
                .w(px(GUTTER))
                .items_end()
                .pl(px(14.0))
                .pr(px(10.0))
                .border_r_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.card)),
        )
        .into(),
    );
    styles.line_number =
        Some(Style::from(StyleRefinement::default().text_color(rgb(palette.faint))).into());
    // The workspace owns the background. An opaque Content style also
    // paints on the upper layer, hiding the current line underneath.
    styles.content = Some(
        Style::from(
            StyleRefinement::default()
                .pl(px(TEXT_LEFT))
                .pr(px(TEXT_RIGHT))
                .text_color(rgb(palette.ink)),
        )
        .into(),
    );
    styles.active_line = Some(
        Style::from(
            StyleRefinement::default()
                .left(px(-TEXT_LEFT))
                .right(px(-TEXT_RIGHT))
                .bg(rgba(active_line)),
        )
        .into(),
    );
    // The old inline selection colors the ~15px glyph box, not the whole
    // 21px row. Scale just the paint: the Editor still owns hit geometry.
    styles.selection = Some(
        Style::from(
            StyleRefinement::default()
                .bg(rgb(selection))
                .origin_center()
                .scale_y(0.72),
        )
        .into(),
    );
    styles.caret = Some(Style::from(StyleRefinement::default().bg(rgb(palette.accent))).into());
    styles
}

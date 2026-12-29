//! Token colors come from NSH. Selection and find feedback follow the app theme.

use nsh_base::EditorStyles;
use nsh_core::{
    element::{Style, StyleRefinement},
    prelude::*,
};

use crate::ui::{Palette, editor::editor_styles, mix};

const GUTTER: f32 = 76.0;
const TEXT_LEFT: f32 = 12.0;
const TEXT_RIGHT: f32 = 18.0;

pub(super) fn editor(palette: Palette) -> EditorStyles {
    let mut styles = editor_styles(palette);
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
                .bg(rgb(mix(palette.card, palette.ink, 4))),
        )
        .into(),
    );
    // Search rectangles sit behind the selection. Underline the current
    // match outside the glyph band so a manual selection stays distinct.
    styles.search_match = Some(
        Style::from(StyleRefinement::default().rounded(px(4.0)).bg(rgb(mix(
            palette.card,
            palette.accent,
            12,
        ))))
        .into(),
    );
    styles.current_search_match = Some(
        Style::from(
            StyleRefinement::default()
                .border_b(px(2.0))
                .border_color(rgb(palette.focus())),
        )
        .into(),
    );
    styles.selection = Some(
        Style::from(
            StyleRefinement::default()
                .bg(rgb(palette.text_selection()))
                .origin_center()
                .scale_y(0.72),
        )
        .into(),
    );
    styles
}

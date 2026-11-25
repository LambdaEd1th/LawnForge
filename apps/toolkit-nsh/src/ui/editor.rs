//! Shared styles for NSH code editors.
use nsh_base::EditorStyles;
use nsh_core::{
    element::{Style, StyleRefinement},
    prelude::*,
};

use super::Palette;

pub(crate) fn editor_styles(palette: Palette) -> EditorStyles {
    let mut styles = EditorStyles::default();
    styles.gutter = Some(Style::from(StyleRefinement::default().bg(rgb(palette.card))).into());
    styles.line_number =
        Some(Style::from(StyleRefinement::default().text_color(rgb(palette.faint))).into());
    styles.content = Some(
        Style::from(
            StyleRefinement::default()
                .bg(rgb(palette.card))
                .text_color(rgb(palette.ink)),
        )
        .into(),
    );
    styles.active_line =
        Some(Style::from(StyleRefinement::default().bg(rgb(palette.surface))).into());
    styles.selection =
        Some(Style::from(StyleRefinement::default().bg(rgba((palette.accent << 8) | 0x42))).into());
    styles.caret =
        Some(Style::from(StyleRefinement::default().bg(rgb(palette.accent_text))).into());
    styles
}

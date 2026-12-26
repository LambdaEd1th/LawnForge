//! The byte editor's single-line status, with a fixed place for the edit mode.

use nsh_core::prelude::*;
use rton_editor_core::format_bytes;

use super::{Grid, I18n, Palette, hex_mono, offset_digits, selected};
use crate::ui::button;

pub(super) fn view(grid: Grid, palette: Palette, i18n: I18n) -> View {
    let selection = grid.cursor.get();
    let insert = grid.insert.get();
    let mode = i18n.t(if insert {
        "hex-insert"
    } else {
        "hex-overwrite"
    });
    let surface = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    let (border, hover_border) = if palette.dark {
        (0x94a3b83d, 0x94a3b857)
    } else {
        (0x334f4c33, 0x334f4c4d)
    };
    let facts = nsh_core::prelude::view()
        .test_id("rton-hex-status")
        .flex_1()
        .min_w(px(0.0))
        .overflow_hidden()
        .flex_row()
        .items_center()
        .gap(px(14.0));
    let fact = |value: String, id: &'static str| {
        hex_mono(SharedString::from(value), rgb(palette.muted))
            .flex_shrink_0()
            .test_id(id)
    };
    let facts = if let Some((doc, offset, byte)) = selected(grid) {
        let digits = offset_digits(doc.len());
        let facts = facts
            .child(fact(format_bytes(doc.len()), "rton-hex-summary-size"))
            .child(fact(
                format!("Offset {offset:0digits$X}"),
                "rton-hex-summary-offset",
            ))
            .child(fact(
                format!("Value 0x{byte:02X}"),
                "rton-hex-summary-value",
            ));
        if selection.anchor == selection.head {
            facts
        } else {
            let range = selection.range(doc.len());
            facts.child(fact(
                i18n.t_args(
                    "hex-selection",
                    &[
                        ("start", format!("{:0digits$X}", range.start)),
                        ("end", format!("{:0digits$X}", range.end - 1)),
                        ("count", range.len().to_string()),
                    ],
                ),
                "rton-hex-summary-selection",
            ))
        }
    } else {
        facts.child(fact(i18n.t("hex-empty"), "rton-hex-summary-empty"))
    };

    nsh_core::prelude::view()
        .test_id("rton-hex-summary")
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h(px(31.0))
        // The internal facts keep the legacy 14px gap. A smaller minimum
        // before the right-aligned mode keeps the value legible at 390px.
        .gap(px(4.0))
        .px(px(12.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .bg(rgb(surface))
        .child(facts)
        .child(
            button(mode.clone(), move || {
                grid.pending.set(None);
                grid.insert.update(|mode| *mode = !*mode);
                grid.focus.focus();
            })
            .focusable(true)
            .test_id("rton-hex-mode")
            .h(px(22.0))
            .px(px(8.0))
            .flex_shrink_0()
            .rounded(px(4.0))
            .border_1()
            .border_color(if insert {
                rgb(palette.accent)
            } else {
                rgba(border)
            })
            .bg(rgb(if insert { palette.accent_soft } else { surface }))
            .when(!insert, |button| {
                button.hover(move |style| {
                    style
                        .border_color(rgba(hover_border))
                        .bg(rgb(palette.accent_soft))
                })
            })
            .child(hex_mono(
                SharedString::from(mode),
                rgb(if insert {
                    palette.accent_text
                } else {
                    palette.ink
                }),
            )),
        )
}

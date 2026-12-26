//! Paint rules for the legacy hex and ASCII cells, independent of row reuse.

use nsh_core::prelude::{Rgba, rgb, rgba};

use super::{Lane, Palette};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Highlight {
    None,
    Caret,
    Block,
    RangeCaret,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    None,
    Match,
    Current,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct CellPaint {
    pub(super) fill: Rgba,
    pub(super) ink: Rgba,
    pub(super) edge: Rgba,
}

pub(super) fn surface_raised(palette: Palette) -> u32 {
    if palette.dark {
        palette.control
    } else {
        palette.card
    }
}

pub(super) fn strong_border(palette: Palette) -> Rgba {
    if palette.dark {
        rgb(0x94a3b8).alpha(0.24)
    } else {
        rgb(0x334f4c).alpha(0.20)
    }
}

pub(super) fn focus_ring(palette: Palette) -> Rgba {
    if palette.dark {
        rgb(0x62e0d3).alpha(0.40)
    } else {
        rgb(0x33ccbb).alpha(0.28)
    }
}

pub(super) fn cell(
    palette: Palette,
    lane: Lane,
    highlight: Highlight,
    hit: Hit,
    focused: bool,
    hovered: bool,
) -> CellPaint {
    let hex = lane == Lane::Hex;
    let transparent = rgba(0);
    let raised = rgb(surface_raised(palette));
    let accent = rgb(palette.accent);
    let accent_ink = rgb(palette.accent_text);
    let mut paint = CellPaint {
        fill: transparent,
        ink: rgb(match (lane, palette.dark) {
            (Lane::Hex, false) => 0x6d28d9,
            (Lane::Hex, true) => 0xc4b5fd,
            (Lane::Ascii, false) => 0xb45309,
            (Lane::Ascii, true) => 0xfdba74,
        }),
        edge: transparent,
    };

    match highlight {
        Highlight::None | Highlight::Caret if hovered || highlight == Highlight::Caret => {
            paint.fill = raised;
            if hex {
                paint.edge = strong_border(palette);
            } else {
                paint.ink = accent_ink;
            }
        }
        Highlight::Block => {
            paint.fill = accent.alpha(if hex { 0.20 } else { 0.22 });
            paint.ink = accent_ink;
            if hex {
                paint.edge = accent.alpha(0.50);
            }
        }
        Highlight::RangeCaret => {
            paint.fill = raised.blend(accent.alpha(if hex { 0.30 } else { 0.34 }));
            paint.ink = accent_ink;
            if hex {
                paint.edge = accent;
            }
        }
        Highlight::None | Highlight::Caret => {}
    }

    if focused {
        paint.ink = accent_ink;
        // The legacy combined block + caret selector outranks :focus.
        if highlight != Highlight::RangeCaret {
            paint.fill = rgb(palette.accent_soft);
            if hex {
                paint.edge = accent;
            }
        }
    }

    let amber = rgb(0xd9a441);
    let border_warning = if palette.dark { amber } else { rgb(0xa56900) };
    match hit {
        Hit::None => {}
        Hit::Match => {
            if highlight != Highlight::RangeCaret {
                paint.fill = amber.alpha(if hex { 0.22 } else { 0.24 });
                if hex {
                    paint.edge = border_warning.alpha(0.46);
                }
            }
            if !hex {
                paint.ink = rgb(palette.ink);
            }
        }
        Hit::Current => {
            // NSH keeps the full found range selected. Dioxus only moved its
            // caret, so the entire current span should still look amber.
            paint.fill = amber.alpha(if hex { 0.42 } else { 0.46 });
            paint.ink = rgb(palette.ink);
            if hex {
                paint.edge = accent.blend(border_warning.alpha(0.72));
            }
        }
    }
    paint
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: Palette = Palette {
        dark: true,
        background: 0x121314,
        card: 0x151618,
        surface: 0x1a1b1d,
        control: 0x1f2023,
        control_hover: 0x27292b,
        ink: 0xeceef0,
        muted: 0xa5a8ad,
        faint: 0x8a8e94,
        border: 0x303235,
        accent: 0x33ccbb,
        accent_text: 0x6cf8e6,
        accent_soft: 0x204240,
        warning: 0xfbbf24,
        error: 0xff897d,
    };

    #[test]
    fn hex_caret_keeps_number_ink_until_it_is_focused_or_part_of_a_block() {
        let caret = cell(DARK, Lane::Hex, Highlight::Caret, Hit::None, false, false);
        assert_eq!(caret.fill, rgb(DARK.control));
        assert_eq!(caret.ink, rgb(0xc4b5fd));
        assert_eq!(caret.edge, strong_border(DARK));

        let focused = cell(DARK, Lane::Hex, Highlight::Caret, Hit::None, true, false);
        assert_eq!(focused.ink, rgb(DARK.accent_text));
        assert_eq!(focused.fill, rgb(DARK.accent_soft));

        let block = cell(DARK, Lane::Hex, Highlight::Block, Hit::None, false, true);
        assert_eq!(block.fill, rgb(DARK.accent).alpha(0.20));
        assert_eq!(block.ink, rgb(DARK.accent_text));
    }

    #[test]
    fn current_search_hit_colors_the_entire_selected_range_in_both_lanes() {
        let hex = cell(
            DARK,
            Lane::Hex,
            Highlight::RangeCaret,
            Hit::Current,
            true,
            true,
        );
        let ascii = cell(
            DARK,
            Lane::Ascii,
            Highlight::Block,
            Hit::Current,
            false,
            true,
        );
        assert_eq!(hex.fill, rgb(0xd9a441).alpha(0.42));
        assert_eq!(ascii.fill, rgb(0xd9a441).alpha(0.46));
        assert_eq!(hex.ink, rgb(DARK.ink));
        assert_eq!(ascii.ink, rgb(DARK.ink));
        assert_eq!(ascii.edge, rgba(0));
    }
}

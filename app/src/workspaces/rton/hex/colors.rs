//! Choose the same state colors for both lanes, independent of row reuse.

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
}

pub(super) fn cell(
    p: Palette,
    lane: Lane,
    highlight: Highlight,
    hit: Hit,
    focused: bool,
    hovered: bool,
    muted: bool,
) -> CellPaint {
    let solid = |fill, ink| CellPaint {
        fill: rgb(fill),
        ink: rgb(ink),
    };
    // A find operation selects the whole hit. Paint it as one unit even
    // while focus is in the query field, or the pointer crosses a group.
    match hit {
        Hit::Current => return solid(p.accent, Palette::ON_ACCENT),
        Hit::Match if highlight == Highlight::None => {
            return solid(p.search_match(), p.ink);
        }
        _ => {}
    }
    match highlight {
        Highlight::RangeCaret => solid(p.accent, Palette::ON_ACCENT),
        Highlight::Caret if focused => solid(p.accent, Palette::ON_ACCENT),
        Highlight::Caret | Highlight::Block => solid(p.accent_soft, p.on_soft),
        Highlight::None if hovered => solid(p.control_hover, p.ink),
        Highlight::None => CellPaint {
            fill: rgba(0),
            ink: rgb(if muted {
                p.muted
            } else if lane == Lane::Hex {
                p.ink
            } else {
                p.on_soft
            }),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::Accent;

    #[test]
    fn focus_disambiguates_the_editable_lane_and_hover_preserves_selection() {
        let p = Palette::for_accent(Accent::Mint, true);
        for lane in [Lane::Hex, Lane::Ascii] {
            let paired = cell(p, lane, Highlight::Caret, Hit::None, false, false, false);
            assert_eq!(paired.fill, rgb(p.accent_soft));
            assert_eq!(paired.ink, rgb(p.on_soft));
            let focused = cell(p, lane, Highlight::Caret, Hit::None, true, true, false);
            assert_eq!(focused.ink, rgb(Palette::ON_ACCENT));
            assert_eq!(focused.fill, rgb(p.accent));
            let block = cell(p, lane, Highlight::Block, Hit::None, false, true, true);
            assert_eq!(block.fill, paired.fill);
            assert_eq!(block.ink, paired.ink);
        }
    }

    #[test]
    fn current_search_hit_colors_the_entire_selected_range_in_both_lanes() {
        for seed in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::for_accent(seed, dark);
                for lane in [Lane::Hex, Lane::Ascii] {
                    let ordinary = cell(p, lane, Highlight::None, Hit::Match, false, false, false);
                    assert_eq!(ordinary.fill, rgb(p.search_match()));
                    assert_ne!(ordinary.fill, rgb(p.accent_soft));
                    let selected = cell(p, lane, Highlight::Block, Hit::Match, false, true, false);
                    assert_eq!(selected.fill, rgb(p.accent_soft));
                    for state in [
                        Highlight::None,
                        Highlight::Caret,
                        Highlight::RangeCaret,
                        Highlight::Block,
                    ] {
                        let hit = cell(p, lane, state, Hit::Current, true, true, false);
                        assert_eq!(hit.fill, rgb(p.accent));
                        assert_eq!(hit.ink, rgb(Palette::ON_ACCENT));
                        assert_ne!(hit.fill, ordinary.fill);
                        assert_ne!(hit.fill, rgb(p.accent_soft));
                        assert_ne!(hit.fill, rgb(p.warning));
                    }
                }
            }
        }
    }
}

//! Find/replace state for one mounted binary surface.
use std::{borrow::Cow, ops::Range, sync::Arc, time::Duration};

use nsh_core::prelude::*;
use rton_editor_core::{ByteDocument, HexSearchMatch, HexSearchResult};

use super::{Grid, I18n, Lane, Palette, Selection, parse_bytes};
use crate::workspaces::rton::{
    find_bar::{self, action, caption, case_toggle, close, filled_field, rail},
    processing,
    workspace::RtonTab,
};

#[derive(Clone, PartialEq)]
struct Query {
    document: ByteDocument,
    text: String,
    lane: Lane,
    folded: bool,
}

#[derive(PartialEq)]
struct Answer {
    query: Query,
    result: Result<HexSearchResult, String>,
}

#[derive(Clone, Copy)]
pub(super) struct Find {
    open: Signal<bool>,
    lane: Signal<Lane>,
    query: Signal<String>,
    replacement: Signal<String>,
    match_case: Signal<bool>,
    answer: Signal<Option<Arc<Answer>>>,
    input: ElementRef,
    owner: Owner,
}

impl Find {
    pub(super) fn new(open: Signal<bool>) -> Self {
        Self {
            open,
            lane: signal(Lane::Hex),
            query: signal(String::new()),
            replacement: signal(String::new()),
            match_case: signal(true),
            answer: signal(None),
            input: element_ref(),
            owner: Owner::current(),
        }
    }

    fn query(self, tab: RtonTab) -> Option<Query> {
        let lane = self.lane.get();
        Some(Query {
            document: tab.hex.current.get()?,
            text: self.query.get(),
            lane,
            folded: lane == Lane::Ascii && !self.match_case.get(),
        })
    }

    pub(super) fn bind(self, tab: RtonTab, active: Memo<bool>) {
        // A generation guards asynchronous results; it isn't UI state.
        let generation = stored(0_u64);
        effect(move || {
            let query = (self.open.get() && active.get())
                .then(|| self.query(tab))
                .flatten();
            let serial = generation.get().wrapping_add(1);
            generation.replace(serial);
            if self.answer.with_untracked(Option::is_some) {
                after_answer(move || self.answer.set(None));
            }
            let Some(query) = query else { return };
            let Ok(pattern) = pattern(query.lane, &query.text, false) else {
                return;
            };
            drop(spawn(async move {
                timer(Duration::from_millis(110)).await;
                let still_current = || {
                    generation.get() == serial
                        && active.get_untracked()
                        && self.open.get_untracked()
                        && untracked(|| self.query(tab)).as_ref() == Some(&query)
                };
                if !still_current() {
                    return;
                }
                let result =
                    processing::find_bytes(query.document.clone(), pattern, query.folded).await;
                if still_current() {
                    self.answer.set(Some(Arc::new(Answer { query, result })));
                }
            }));
        });
        effect(move || {
            if self.open.get() && active.get() {
                after_answer(move || {
                    if self.open.get_untracked() && active.get_untracked() {
                        self.input.focus();
                    }
                });
            }
        });
    }

    fn current(self, tab: RtonTab) -> Option<Arc<Answer>> {
        let answer = self.answer.get()?;
        (self.open.get() && self.query(tab).as_ref() == Some(&answer.query)).then_some(answer)
    }

    pub(super) fn contains(self, offset: usize) -> bool {
        self.open.get()
            && self.answer.with(|answer| {
                answer
                    .as_ref()
                    .and_then(|answer| answer.result.as_ref().ok())
                    .is_some_and(|result| current_match(&result.matches, offset).is_some())
            })
    }

    pub(super) fn active_span(self, offset: usize) -> Option<(usize, usize)> {
        if !self.open.get() {
            return None;
        }
        self.answer.with(|answer| {
            let matches = &answer.as_ref()?.result.as_ref().ok()?.matches;
            let hit = &matches[current_match(matches, offset)?];
            Some((hit.offset, hit.offset.saturating_add(hit.length)))
        })
    }

    fn navigate(self, grid: Grid, forward: bool) {
        let Some(answer) = untracked(|| self.current(grid.tab)) else {
            return;
        };
        let Ok(result) = &answer.result else { return };
        let offset = grid.cursor.get_untracked().range(grid.len()).start;
        if let Some(hit) = relative_match(&result.matches, offset, forward) {
            let span = span(hit);
            grid.pending.set(None);
            grid.cursor
                .set(Selection::new(span.start, span.end - 1, answer.query.lane));
            grid.reveal(span.start);
        }
    }

    fn replace(self, grid: Grid, all: bool) {
        let Some(answer) = untracked(|| self.current(grid.tab)) else {
            return;
        };
        let Ok(result) = &answer.result else { return };
        let lane = answer.query.lane;
        let Ok(replacement) = self
            .replacement
            .with_untracked(|text| pattern(lane, text, true))
        else {
            return;
        };
        if all {
            if !result.capped {
                grid.tab
                    .replace_byte_matches(result.matches.iter().map(span), replacement.into());
            }
        } else {
            let offset = grid.cursor.get_untracked().range(grid.len()).start;
            if let Some(hit) = current_match(&result.matches, offset)
                .map(|index| &result.matches[index])
                .or_else(|| relative_match(&result.matches, offset, true))
            {
                grid.tab.edit_bytes(span(hit), replacement.into());
                grid.go(hit.offset, lane, false, false);
                grid.reveal(hit.offset.min(grid.len().saturating_sub(1)));
            }
        }
    }

    fn dismiss(self, grid: Grid) {
        self.open.set(false);
        // The rail unmounts when it closes. Give the still-mounted byte
        // surface focus after the Find input and close button are gone.
        self.owner.run(|| {
            after_answer(move || {
                if !self.open.get_untracked() {
                    grid.focus.focus();
                }
            });
        });
    }

    fn status(self, grid: Grid, i18n: I18n) -> (String, bool) {
        let lane = self.lane.get();
        let query_empty = self.query.with(String::is_empty);
        if query_empty {
            return (i18n.t("hex-type-search"), false);
        }
        if let Err(key) = self.query.with(|text| pattern(lane, text, false)) {
            return (i18n.t(key), true);
        }
        if let Err(key) = self.replacement.with(|text| pattern(lane, text, true)) {
            return (i18n.t(key), true);
        }
        let Some(answer) = self.current(grid.tab) else {
            return (
                i18n.t_args("inspector-searching-scanned", &[("count", "0".into())]),
                false,
            );
        };
        match &answer.result {
            Err(message) => (
                i18n.t_args("inspector-scan-error", &[("message", message.clone())]),
                true,
            ),
            Ok(result) if result.capped => (
                i18n.t_args(
                    "inspector-capped",
                    &[("limit", result.matches.len().to_string())],
                ),
                false,
            ),
            Ok(result) if result.matches.is_empty() => (i18n.t("hex-no-matches"), false),
            Ok(result) => {
                let count = result.matches.len().to_string();
                let offset = grid.cursor.get().range(answer.query.document.len()).start;
                let status = match current_match(&result.matches, offset) {
                    Some(index) => i18n.t_args(
                        "editor-current-match",
                        &[("current", (index + 1).to_string()), ("total", count)],
                    ),
                    None => i18n.t_args("hex-matches", &[("count", count)]),
                };
                (status, false)
            }
        }
    }

    pub(super) fn panel(self, grid: Grid, palette: Palette, i18n: I18n) -> View {
        let available = move |all: bool| {
            self.current(grid.tab).is_some_and(|answer| {
                answer
                    .result
                    .as_ref()
                    .is_ok_and(|result| !result.matches.is_empty() && (!all || !result.capped))
            })
        };
        let replacement_valid = move || {
            let lane = self.lane.get();
            self.replacement
                .with(|text| pattern(lane, text, true).is_ok())
        };
        let field_hint = move |replacement| {
            i18n.t(match (self.lane.get(), replacement) {
                (Lane::Hex, false) => "hex-search-hex",
                (Lane::Ascii, false) => "hex-search-ascii",
                (Lane::Hex, true) => "hex-replace-hex",
                (Lane::Ascii, true) => "hex-replace-ascii",
            })
        };
        rail(palette)
            .test_id("rton-hex-find-bar")
            .child(
                view()
                    .flex_row()
                    .flex_shrink_0()
                    .gap(px(4.0))
                    .role(AccessibilityRole::Group)
                    .label(i18n.t("hex-search-mode"))
                    .children(
                        [
                            (Lane::Hex, "HEX", "rton-hex-find-mode-hex"),
                            (Lane::Ascii, "ASCII", "rton-hex-find-mode-ascii"),
                        ]
                        .into_iter()
                        .map(move |(lane, title, id)| {
                            let selected = move || self.lane.get() == lane;
                            let border = move || mode_border(palette, selected());
                            let background = move || {
                                rgb(if selected() {
                                    palette.accent_soft
                                } else {
                                    find_bar::button_background(palette)
                                })
                            };
                            find_bar::action_frame(palette, title.into(), move || {
                                self.lane.set(lane)
                            })
                            .test_id(id)
                            .border_color(border)
                            .bg(background)
                            .hover(move |style| {
                                style.border_color(border).bg(move || {
                                    if selected() {
                                        background()
                                    } else {
                                        rgb(palette.control_hover)
                                    }
                                })
                            })
                            .accessibility_state(move || AccessibilityState {
                                selected: selected(),
                                ..Default::default()
                            })
                            .child(
                                caption(title.into(), palette.ink).text_color(move || {
                                    rgb(if selected() {
                                        palette.accent_text
                                    } else {
                                        palette.ink
                                    })
                                }),
                            )
                        }),
                    ),
            )
            .child(
                filled_field(palette, move || field_hint(false), self.query, 170.0)
                    .test_id("rton-hex-find-input")
                    .element_ref(&self.input)
                    .on_submit(move |_: &str| self.navigate(grid, true)),
            )
            .child(
                action(palette, i18n.t("hex-previous"), move || {
                    self.navigate(grid, false)
                })
                .test_id("rton-hex-find-previous")
                .disabled(move || !available(false)),
            )
            .child(
                action(palette, i18n.t("hex-next"), move || {
                    self.navigate(grid, true)
                })
                .test_id("rton-hex-find-next")
                .disabled(move || !available(false)),
            )
            .child(case_toggle(
                palette,
                i18n.t("hex-case-sensitive"),
                self.match_case,
                move || self.lane.get() == Lane::Ascii,
                "rton-hex-find-case",
            ))
            .child(
                filled_field(palette, move || field_hint(true), self.replacement, 170.0)
                    .test_id("rton-hex-find-replacement"),
            )
            .child(
                action(palette, i18n.t("hex-replace"), move || {
                    self.replace(grid, false)
                })
                .test_id("rton-hex-find-replace")
                .disabled(move || !available(false) || !replacement_valid()),
            )
            .child(
                action(palette, i18n.t("hex-replace-all"), move || {
                    self.replace(grid, true)
                })
                .test_id("rton-hex-find-replace-all")
                .disabled(move || !available(true) || !replacement_valid()),
            )
            .child(
                view()
                    .test_id("rton-hex-find-count")
                    .h(px(28.0))
                    .min_w(px(0.0))
                    .flex_shrink(1.0)
                    .justify_center()
                    .child(dynamic(move || {
                        let (status, failed) = self.status(grid, i18n);
                        caption(status, if failed { palette.error } else { palette.muted })
                    })),
            )
            .child(
                close(palette, i18n.t("hex-close-search"), move || {
                    self.dismiss(grid)
                })
                .test_id("rton-hex-find-close"),
            )
    }
}

fn mode_border(palette: Palette, selected: bool) -> AdaptiveColor {
    if selected {
        rgb(palette.accent).into()
    } else {
        find_bar::button_border(palette)
    }
}

fn pattern(lane: Lane, text: &str, allow_empty: bool) -> Result<Vec<u8>, &'static str> {
    let input = if lane == Lane::Hex {
        Cow::Owned(
            text.replace("0x", "")
                .replace("0X", "")
                .replace([',', '_', ':', '-'], ""),
        )
    } else {
        Cow::Borrowed(text)
    };
    match parse_bytes(lane, &input) {
        Some(bytes) if allow_empty || !bytes.is_empty() => Ok(bytes),
        Some(_) if lane == Lane::Hex => Err("hex-enter-hex"),
        Some(_) => Err("hex-enter-ascii"),
        None if lane == Lane::Ascii => Err("hex-ascii-chars"),
        None if input
            .chars()
            .any(|ch| !ch.is_ascii_whitespace() && !ch.is_ascii_hexdigit()) =>
        {
            Err("hex-hex-chars")
        }
        None => Err("hex-hex-even"),
    }
}

fn span(hit: &HexSearchMatch) -> Range<usize> {
    hit.offset..hit.offset + hit.length
}

fn current_match(matches: &[HexSearchMatch], offset: usize) -> Option<usize> {
    let index = matches
        .partition_point(|hit| hit.offset <= offset)
        .checked_sub(1)?;
    span(&matches[index]).contains(&offset).then_some(index)
}

fn relative_match(
    matches: &[HexSearchMatch],
    offset: usize,
    forward: bool,
) -> Option<&HexSearchMatch> {
    let current = current_match(matches, offset);
    if forward {
        matches
            .get(matches.partition_point(|hit| hit.offset <= offset))
            .or_else(|| matches.first())
    } else {
        current
            .unwrap_or_else(|| matches.partition_point(|hit| hit.offset < offset))
            .checked_sub(1)
            .map(|index| &matches[index])
            .or_else(|| matches.last())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_accepts_legacy_hex_notation_and_one_byte_ascii() {
        assert_eq!(
            pattern(Lane::Hex, "0x52, 0X54:4f-4E", false),
            Ok(b"RTON".to_vec())
        );
        assert_eq!(pattern(Lane::Hex, "AB 0", false), Err("hex-hex-even"));
        assert_eq!(pattern(Lane::Hex, "GH", false), Err("hex-hex-chars"));
        assert_eq!(
            pattern(Lane::Ascii, " é ", false),
            Ok(vec![0x20, 0xe9, 0x20])
        );
        assert_eq!(pattern(Lane::Ascii, "中", true), Err("hex-ascii-chars"));
        assert_eq!(pattern(Lane::Hex, " ", true), Ok(Vec::new()));
        assert_eq!(pattern(Lane::Ascii, "", false), Err("hex-enter-ascii"));
    }

    #[test]
    fn next_and_previous_wrap_and_skip_the_match_under_the_cursor() {
        let matches = [
            HexSearchMatch {
                offset: 4,
                length: 3,
            },
            HexSearchMatch {
                offset: 12,
                length: 2,
            },
        ];
        assert_eq!(current_match(&matches, 5), Some(0));
        assert_eq!(current_match(&matches, 7), None);
        assert_eq!(relative_match(&matches, 3, true), Some(&matches[0]));
        assert_eq!(relative_match(&matches, 5, true), Some(&matches[1]));
        assert_eq!(relative_match(&matches, 8, false), Some(&matches[0]));
        assert_eq!(relative_match(&matches, 5, false), Some(&matches[1]));
        assert_eq!(relative_match(&matches, 12, true), Some(&matches[0]));
        assert_eq!(relative_match(&[], 0, false), None);
    }
}

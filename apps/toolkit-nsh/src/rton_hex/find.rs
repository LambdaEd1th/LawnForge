//! Find/replace state for one mounted binary surface.
use std::{borrow::Cow, ops::Range, sync::Arc, time::Duration};

use nsh_base::input;
use nsh_core::prelude::*;
use rton_editor_core::{ByteDocument, HexSearchMatch, HexSearchResult};

use super::{Grid, I18n, Lane, Palette, Selection, button, label, parse_bytes};
use crate::{rton_processing, rton_workspace::RtonTab};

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
    serial: Signal<u64>,
    answer: Signal<Option<Arc<Answer>>>,
    input: ElementRef,
}

impl Find {
    pub(super) fn new(open: Signal<bool>) -> Self {
        Self {
            open,
            lane: signal(Lane::Hex),
            query: signal(String::new()),
            replacement: signal(String::new()),
            match_case: signal(true),
            serial: signal(0),
            answer: signal(None),
            input: element_ref(),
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
        effect(move || {
            let query = (self.open.get() && active.get())
                .then(|| self.query(tab))
                .flatten();
            let serial = self.serial.get_untracked().wrapping_add(1);
            self.serial.set(serial);
            self.answer.set(None);
            let Some(query) = query else { return };
            let Ok(pattern) = pattern(query.lane, &query.text, false) else {
                return;
            };
            drop(spawn(async move {
                timer(Duration::from_millis(110)).await;
                let still_current = || {
                    self.serial.get_untracked() == serial
                        && active.get_untracked()
                        && self.open.get_untracked()
                        && untracked(|| self.query(tab)).as_ref() == Some(&query)
                };
                if !still_current() {
                    return;
                }
                let result =
                    rton_processing::find_bytes(query.document.clone(), pattern, query.folded)
                        .await;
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

    fn navigate(self, grid: Grid, forward: bool) {
        let Some(answer) = untracked(|| self.current(grid.tab)) else {
            return;
        };
        let Ok(result) = &answer.result else { return };
        let offset = grid.cursor.get_untracked().range(grid.len()).start;
        if let Some(hit) = relative_match(&result.matches, offset, forward) {
            let span = span(hit);
            grid.pending.set(None);
            grid.cursor.set(Selection {
                anchor: span.start,
                head: span.end - 1,
                lane: answer.query.lane,
            });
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
        view()
            .test_id("rton-hex-find-bar")
            .flex_row()
            .flex_wrap()
            .items_center()
            .flex_shrink_0()
            .gap(px(5.0))
            .px(px(8.0))
            .py(px(6.0))
            .border_b_1()
            .border_color(rgb(palette.border))
            .child(
                view()
                    .flex_row()
                    .gap(px(4.0))
                    .role(AccessibilityRole::Group)
                    .label(i18n.t("hex-search-mode"))
                    .children(
                        [
                            (Lane::Hex, "Hex", "rton-hex-find-mode-hex"),
                            (Lane::Ascii, "ASCII", "rton-hex-find-mode-ascii"),
                        ]
                        .into_iter()
                        .map(move |(lane, title, id)| {
                            control(palette, title.into(), id, move || self.lane.set(lane))
                                .bg(move || {
                                    rgb(if self.lane.get() == lane {
                                        palette.accent_soft
                                    } else {
                                        palette.control
                                    })
                                })
                                .accessibility_state(move || AccessibilityState {
                                    selected: self.lane.get() == lane,
                                    ..Default::default()
                                })
                        }),
                    ),
            )
            .child(
                field(palette, self.query, move || field_hint(false))
                    .test_id("rton-hex-find-input")
                    .element_ref(&self.input)
                    .on_submit(move |_: &str| self.navigate(grid, true)),
            )
            .child(
                control(
                    palette,
                    i18n.t("hex-previous"),
                    "rton-hex-find-previous",
                    move || self.navigate(grid, false),
                )
                .disabled(move || !available(false)),
            )
            .child(
                control(
                    palette,
                    i18n.t("hex-next"),
                    "rton-hex-find-next",
                    move || self.navigate(grid, true),
                )
                .disabled(move || !available(false)),
            )
            .child(
                control(
                    palette,
                    i18n.t("hex-case-sensitive"),
                    "rton-hex-find-case",
                    move || self.match_case.update(|value| *value = !*value),
                )
                .bg(move || {
                    rgb(if self.lane.get() == Lane::Ascii && self.match_case.get() {
                        palette.accent_soft
                    } else {
                        palette.control
                    })
                })
                .accessibility_state(move || AccessibilityState {
                    selected: self.lane.get() == Lane::Ascii && self.match_case.get(),
                    ..Default::default()
                })
                .disabled(move || self.lane.get() != Lane::Ascii),
            )
            .child(
                field(palette, self.replacement, move || field_hint(true))
                    .test_id("rton-hex-find-replacement"),
            )
            .child(
                control(
                    palette,
                    i18n.t("hex-replace"),
                    "rton-hex-find-replace",
                    move || self.replace(grid, false),
                )
                .disabled(move || !available(false) || !replacement_valid()),
            )
            .child(
                control(
                    palette,
                    i18n.t("hex-replace-all"),
                    "rton-hex-find-replace-all",
                    move || self.replace(grid, true),
                )
                .disabled(move || !available(true) || !replacement_valid()),
            )
            .child(control(
                palette,
                i18n.t("hex-close-search"),
                "rton-hex-find-close",
                move || {
                    self.open.set(false);
                    grid.focus.focus();
                },
            ))
            .child(dynamic(move || {
                let (status, failed) = self.status(grid, i18n);
                label(
                    status,
                    11.0,
                    550,
                    if failed { palette.error } else { palette.muted },
                )
                .test_id("rton-hex-find-count")
            }))
    }
}

fn field(
    palette: Palette,
    value: Signal<String>,
    hint: impl Fn() -> String + Copy + 'static,
) -> Input {
    input()
        .placeholder(hint)
        .label(move || SharedString::from(hint()))
        .value(move || value.get())
        .on_change(move |text: &str| value.set(text.to_owned()))
        .w(px(116.0))
        .h(px(31.0))
        .px(px(8.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .text_color(rgb(palette.ink))
        .text_size(px(12.0))
}

fn control(palette: Palette, title: String, id: &'static str, action: impl Fn() + 'static) -> View {
    button(title.clone(), action)
        .test_id(id)
        .focusable(true)
        .flex_shrink_0()
        .h(px(31.0))
        .px(px(8.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control))
        .child(label(title, 12.0, 630, palette.ink).number_of_lines(1))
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

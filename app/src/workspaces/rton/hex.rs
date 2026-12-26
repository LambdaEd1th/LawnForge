//! The binary surface is a virtualized NSH grid. Structured text still uses
//! NSH's built-in code editor.
use std::{ops::Range, sync::Arc};

use nsh_base::EditorCommand;
use nsh_core::{keymap::Keystroke, prelude::*};
use rton_editor_core::{ByteDocument, ByteRead};

use crate::{i18n::RtonI18n as I18n, ui::Palette, workspaces::rton::workspace::RtonTab};

mod colors;
mod edit_menu;
mod find;
mod inspector;
mod row;
mod splitter;
mod summary;
use edit_menu::EditMenu;
use find::Find;

const ROW: f32 = 28.0;
const CELL_HEIGHT: f32 = 22.0;
const HEX_GAP: f32 = 4.0;
const ASCII_GAP: f32 = 1.0;
const LANE_GAP: f32 = 12.0;
const ROW_PADDING: f32 = 12.0;
const MAX_COLUMNS: usize = 16;
const COMPACT_COLUMNS: usize = 8;
const COMPACT_WIDTH: f32 = 560.0;
const MIN_SCROLL_WIDTH: f32 = 680.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
    Hex,
    Ascii,
}

#[derive(Clone, Copy, PartialEq)]
struct Selection {
    anchor: usize,
    head: usize,
    caret: usize,
    lane: Lane,
}

impl Selection {
    fn new(anchor: usize, head: usize, lane: Lane) -> Self {
        Self {
            anchor,
            head,
            caret: head,
            lane,
        }
    }

    fn range(self, len: usize) -> Range<usize> {
        self.head.min(self.anchor).min(len.saturating_sub(1))
            ..self.head.max(self.anchor).saturating_add(1).min(len)
    }

    fn context_target(self, offset: usize, lane: Lane, len: usize) -> Self {
        if self.range(len).contains(&offset) {
            // The clicked byte supplies the caret and pane, not a new range end.
            Self {
                caret: offset,
                lane,
                ..self
            }
        } else {
            Self::new(offset, offset, lane)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditOrigin {
    Key,
    Clipboard,
}

#[derive(Clone, Copy)]
struct Grid {
    tab: RtonTab,
    cursor: Signal<Selection>,
    pending: Signal<Option<u8>>,
    insert: Signal<bool>,
    columns: Memo<usize>,
    digits: Memo<usize>,
    ch: f32,
    length: Memo<usize>,
    focused: Signal<bool>,
    pointer_selecting: Signal<bool>,
    focus: ElementRef,
    list: ElementRef,
    find: Find,
    current_hit: Memo<Option<(usize, usize)>>,
    menu: EditMenu,
}

impl Grid {
    fn offset_width(self) -> f32 {
        ((self.digits.get() + 2) as f32 * self.ch).round()
    }

    fn glyph_slot(self, lane: Lane) -> f32 {
        match lane {
            Lane::Hex => 2.6 * self.ch,
            Lane::Ascii => self.ch,
        }
    }

    fn cell_width(self, lane: Lane, column: usize) -> f32 {
        snapped_column(self.glyph_slot(lane), column)
    }

    fn content_width(self) -> f32 {
        let columns = self.columns.get() as f32;
        2.0 * ROW_PADDING
            + self.offset_width()
            + 2.0 * LANE_GAP
            + (columns * self.glyph_slot(Lane::Hex)).round()
            + (columns * self.glyph_slot(Lane::Ascii)).round()
            + (columns - 1.0) * (HEX_GAP + ASCII_GAP)
    }

    fn len(self) -> usize {
        self.length.get_untracked()
    }

    fn go(self, head: usize, lane: Lane, extend: bool, reveal: bool) {
        self.pending.set(None);
        let head = head.min(self.len().saturating_sub(1));
        let previous = self.cursor.get_untracked();
        self.cursor.set(Selection::new(
            if extend { previous.anchor } else { head },
            head,
            lane,
        ));
        let columns = self.columns.get_untracked();
        if reveal && head / columns != previous.caret / columns {
            self.reveal(head);
        }
    }

    fn reveal(self, offset: usize) {
        self.list.scroll_to_index(
            (offset / self.columns.get_untracked()) as u32,
            percentage(0.35),
            Points(0.0),
            false,
        );
    }

    fn input(self, bytes: Vec<u8>, origin: EditOrigin) {
        if bytes.is_empty() {
            return;
        }
        let cursor = self.cursor.get_untracked();
        let len = self.len();
        let span = cursor.range(len);
        let explicit = cursor.anchor != cursor.head;
        let end = if explicit {
            span.end
        } else if self.insert.get_untracked() {
            span.start
        } else {
            span.start.saturating_add(bytes.len()).min(len)
        };
        let written = span.start.saturating_add(bytes.len());
        let next = if origin == EditOrigin::Clipboard {
            written - 1
        } else {
            written
        };
        self.replace(span.start..end, bytes.into(), next, origin);
    }

    fn clear(self, origin: EditOrigin) {
        let span = self.cursor.get_untracked().range(self.len());
        if span.is_empty() {
            return;
        }
        let insert = self.insert.get_untracked();
        let next = match (origin, insert) {
            (EditOrigin::Clipboard, true) => span.start.saturating_sub(1),
            (EditOrigin::Clipboard, false) => span.end - 1,
            (EditOrigin::Key, _) => span.start,
        };
        let fill = if insert {
            Arc::from([])
        } else {
            vec![0; span.len()].into()
        };
        self.replace(span, fill, next, origin);
    }

    fn replace(self, span: Range<usize>, bytes: Arc<[u8]>, caret: usize, origin: EditOrigin) {
        let before = self.tab.hex.current.get_untracked();
        self.tab.edit_bytes(span, bytes);
        // A no-op clipboard edit must not collapse an existing selection.
        if origin == EditOrigin::Key || self.tab.hex.current.get_untracked() != before {
            self.go(caret, self.cursor.get_untracked().lane, false, true);
        }
    }

    fn select_all(self) {
        let len = self.len();
        if len != 0 {
            self.pending.set(None);
            self.cursor
                .set(Selection::new(0, len - 1, self.cursor.get_untracked().lane));
        }
    }

    fn copy(self, cut: bool) {
        let cursor = self.cursor.get_untracked();
        let span = cursor.range(self.len());
        if span.is_empty() {
            return;
        }
        let data = self
            .tab
            .hex
            .current
            .with_untracked(|doc| doc.as_ref()?.range_to_vec(span.start, span.end));
        if let Some(data) = data {
            let write = set_clipboard_text(match cursor.lane {
                Lane::Hex => data
                    .iter()
                    .map(|byte| format!("{byte:02X}"))
                    .collect::<Vec<_>>()
                    .join(" "),
                Lane::Ascii => data.into_iter().map(char::from).collect(),
            });
            drop(spawn(async move {
                let _ = write.await;
            }));
            if cut {
                self.clear(EditOrigin::Clipboard);
            }
        }
    }

    fn paste(self) {
        let selection = self.cursor.get_untracked();
        let document = self.tab.hex.current.get_untracked();
        let answer = clipboard_text();
        drop(spawn(async move {
            let text = answer.await;
            if self.cursor.get_untracked() != selection
                || self.tab.hex.current.get_untracked() != document
            {
                return;
            }
            if let Some(bytes) = parse_clipboard(selection.lane, &text) {
                self.input(bytes, EditOrigin::Clipboard);
            }
        }));
    }

    fn key(self, event: &KeyEvent) {
        let cmd = event.modifiers.ctrl || event.modifiers.cmd;
        let key = event.key.as_str();
        let cursor = self.cursor.get_untracked();
        if cmd && !event.modifiers.alt {
            match key.to_ascii_lowercase().as_str() {
                "a" => self.select_all(),
                "c" => self.copy(false),
                "x" => self.copy(true),
                "v" => self.paste(),
                "z" | "y" => {
                    self.tab
                        .command(if event.modifiers.shift || key.eq_ignore_ascii_case("y") {
                            EditorCommand::Redo
                        } else {
                            EditorCommand::Undo
                        });
                    self.go(cursor.caret, cursor.lane, false, true);
                }
                _ => {}
            }
            return;
        }
        if event.modifiers.alt {
            return;
        }
        let columns = self.columns.get_untracked();
        let next = match key {
            "ArrowLeft" => cursor.caret.saturating_sub(1),
            "ArrowRight" => cursor.caret.saturating_add(1),
            "ArrowUp" => cursor.caret.saturating_sub(columns),
            "ArrowDown" => cursor.caret.saturating_add(columns),
            "PageUp" => cursor.caret.saturating_sub(columns * 16),
            "PageDown" => cursor.caret.saturating_add(columns * 16),
            "Home" => cursor.caret / columns * columns,
            "End" => cursor.caret / columns * columns + columns - 1,
            "Backspace" | "Delete" => return self.clear(EditOrigin::Key),
            "Insert" => {
                self.pending.set(None);
                return self.insert.update(|mode| *mode = !*mode);
            }
            "Escape" => return self.pending.set(None),
            _ => {
                let mut chars = key.chars();
                let Some(ch) = chars.next().filter(|_| chars.next().is_none()) else {
                    return;
                };
                match cursor.lane {
                    Lane::Hex => {
                        if let Some(digit) = ch.to_digit(16) {
                            if let Some(high) = self.pending.get_untracked() {
                                self.input(vec![(high << 4) | digit as u8], EditOrigin::Key);
                            } else {
                                self.pending.set(Some(digit as u8));
                            }
                        }
                    }
                    Lane::Ascii => {
                        if let Ok(byte) = u8::try_from(u32::from(ch)) {
                            self.input(vec![byte], EditOrigin::Key);
                        }
                    }
                }
                return;
            }
        };
        self.go(next, cursor.lane, event.modifiers.shift, true);
    }
}

fn parse_bytes(lane: Lane, text: &str) -> Option<Vec<u8>> {
    match lane {
        Lane::Ascii => text
            .chars()
            .map(|ch| u8::try_from(u32::from(ch)).ok())
            .collect(),
        Lane::Hex => {
            let digits: Vec<_> = text
                .chars()
                .filter(|ch| !ch.is_ascii_whitespace())
                .map(|ch| ch.to_digit(16).map(|digit| digit as u8))
                .collect::<Option<_>>()?;
            let (pairs, remainder) = digits.as_chunks::<2>();
            remainder
                .is_empty()
                .then(|| pairs.iter().map(|pair| pair[0] << 4 | pair[1]).collect())
        }
    }
}

fn parse_clipboard(lane: Lane, text: &str) -> Option<Vec<u8>> {
    if lane == Lane::Ascii {
        return parse_bytes(lane, text);
    }
    // Unlike Find, pasting expects complete bytes within each token.
    let mut bytes = Vec::new();
    for token in text.split(|ch: char| ch.is_ascii_whitespace() || ",;:-".contains(ch)) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let digits = token
            .strip_prefix("0x")
            .or_else(|| token.strip_prefix("0X"))
            .unwrap_or(token);
        if digits.is_empty() || !digits.len().is_multiple_of(2) {
            return None;
        }
        for pair in digits.as_bytes().as_chunks::<2>().0 {
            let digit = |i| char::from(pair[i]).to_digit(16).map(|n| n as u8);
            bytes.push(digit(0)? << 4 | digit(1)?);
        }
    }
    (!bytes.is_empty()).then_some(bytes)
}

fn keys() -> KeyCapture {
    let mut bindings = Vec::new();
    for key in [
        "left", "right", "up", "down", "pageup", "pagedown", "home", "end",
    ] {
        for key in [key.to_owned(), format!("shift+{key}")] {
            bindings.extend(Keystroke::parse_with(&key, false));
        }
    }
    for key in ["backspace", "delete", "insert", "space"] {
        bindings.extend(Keystroke::parse_with(key, false));
    }
    for modifier in ["ctrl", "cmd"] {
        for key in ["a", "c", "v", "x", "z", "shift+z", "y"] {
            bindings.extend(Keystroke::parse_with(&format!("{modifier}+{key}"), false));
        }
    }
    KeyCapture::keys(bindings)
}

pub(crate) fn surface(
    tab: RtonTab,
    width: Memo<f32>,
    viewport: Memo<f32>,
    locale: Signal<&'static str>,
    search_open: Signal<bool>,
    active: Memo<bool>,
) -> View {
    let editor_width = signal(0.0_f32);
    let table_width = signal(0.0_f32);
    let inspector_width = signal(splitter::DEFAULT_WIDTH);
    let columns = computed(move || {
        let measured = editor_width.get();
        column_count(if measured > 0.0 {
            measured
        } else {
            width.get()
        })
    });
    let length = computed(move || {
        tab.hex
            .current
            .with(|doc| doc.as_ref().map_or(0, ByteDocument::len))
    });
    let has_bytes = computed(move || length.get() != 0);
    let inspector = computed(move || has_bytes.get() && viewport.get() > 900.0);
    let digits = computed(move || offset_digits(length.get()));
    // The old layout is expressed in `ch`. Measure once for the surface,
    // so all cached rows and the fixed header use the same font metrics.
    // NSH rounds measured text widths up to whole points. Averaging a
    // long metric sample keeps that rounding out of the per-digit width.
    const METRIC_DIGITS: usize = 256;
    let font = format!("400 12px {}", super::MONO_FONT_FAMILY);
    let digit_width = measure_text(&font, &"0".repeat(METRIC_DIGITS)).0 / METRIC_DIGITS as f32;
    let ch = if digit_width.is_finite() && digit_width > 1.0 {
        digit_width
    } else {
        7.2
    };
    let find = Find::new(search_open);
    find.bind(tab, active);
    let cursor = signal(Selection::new(0, 0, Lane::Hex));
    let grid = Grid {
        tab,
        cursor,
        pending: signal(None),
        insert: signal(false),
        columns,
        digits,
        ch,
        length,
        focused: signal(false),
        pointer_selecting: signal(false),
        focus: element_ref(),
        list: element_ref(),
        find,
        current_hit: computed(move || find.active_span(cursor.get().caret)),
        menu: EditMenu::new(active),
    };
    effect(move || {
        let Some(offset) = tab.hex.jump_to.get() else {
            return;
        };
        // Consume even when this view is no longer active. A jump belongs to
        // the visit that produced it, not the next time the tab is selected.
        after_answer(move || {
            if tab.hex.jump_to.get_untracked() != Some(offset) {
                return;
            }
            tab.hex.jump_to.set(None);
            if active.get_untracked() && offset < grid.len() {
                // The Inspector stays open and owns focus during source jumps.
                grid.go(offset, Lane::Hex, false, false);
                grid.reveal(offset);
            }
        });
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rton-hex")
        .on_layout(move |bounds: &Bounds<Points>| {
            remember_width(editor_width, bounds.size.width.0);
        })
        .child(when(
            move || has_bytes.get(),
            move || {
                dynamic(move || summary::view(grid, Palette::current(), I18n::new(locale.get())))
            },
        ))
        .child(
            view()
                .test_id("rton-hex-body")
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .flex_row()
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .relative()
                        .focusable(true)
                        .element_ref(&grid.focus)
                        .on_focus(move || grid.focused.set(true))
                        .on_blur(move || grid.focused.set(false))
                        .on_mouse_up(move |_: &MouseEvent| grid.pointer_selecting.set(false))
                        .on_mouse_leave(move |_: &MouseEvent| grid.pointer_selecting.set(false))
                        .capture_keys(keys())
                        .on_key_down(move |event: &KeyEvent| grid.key(event))
                        .role(AccessibilityRole::Group)
                        .label("Hex / ASCII")
                        .test_id("rton-hex-grid")
                        .on_layout(move |bounds: &Bounds<Points>| {
                            remember_width(table_width, bounds.size.width.0);
                        })
                        .child(when(
                            move || has_bytes.get(),
                            move || dynamic(move || header(grid, Palette::current())),
                        ))
                        .child(when(
                            move || has_bytes.get(),
                            move || {
                                // A fixed header, with the old horizontal byte
                                // scroll extent below it. The list continues to
                                // own vertical scrolling and recycle rows.
                                scroll()
                                    .horizontal()
                                    .test_id("rton-hex-horizontal-scroll")
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .min_w(px(0.0))
                                    .on_scroll(move |_: &ScrollEvent| {
                                        grid.pointer_selecting.set(false);
                                        grid.menu.dismiss(grid.focus);
                                    })
                                    .child(
                                        list(
                                            move || grid.length.get().div_ceil(columns.get()),
                                            move |pos| row::line(grid, pos),
                                        )
                                        .test_id("rton-hex-vertical-scroll")
                                        .estimated_item_size(px(ROW))
                                        .w(move || {
                                            px(table_width
                                                .get()
                                                .max(MIN_SCROLL_WIDTH)
                                                .max(grid.content_width()))
                                        })
                                        .h_full()
                                        .flex_shrink_0()
                                        .on_scroll(move |_: &ScrollEvent| {
                                            grid.pointer_selecting.set(false);
                                            grid.menu.dismiss(grid.focus);
                                        })
                                        .element_ref(&grid.list),
                                    )
                            },
                        ))
                        .child(when(
                            move || !has_bytes.get(),
                            move || {
                                view()
                                    .test_id("rton-hex-empty")
                                    .flex_1()
                                    .items_center()
                                    .justify_center()
                                    .bg(move || rgba(if dark() { 0x08111bb8 } else { 0xf8fafcb8 }))
                                    .child(hex_mono(
                                        move || {
                                            SharedString::from(
                                                I18n::new(locale.get()).t("hex-empty"),
                                            )
                                        },
                                        move || rgb(Palette::current().muted),
                                    ))
                            },
                        ))
                        .child(grid.menu.backdrop(grid.focus))
                        .child(grid.menu.popup(grid, locale)),
                )
                .child(when(
                    move || inspector.get(),
                    move || {
                        dynamic(move || {
                            splitter::handle(
                                inspector_width,
                                Palette::current(),
                                I18n::new(locale.get()),
                            )
                        })
                    },
                ))
                .child(when(
                    move || inspector.get(),
                    move || inspector::panel(grid, inspector_width, locale),
                )),
        )
        .child(when(
            move || has_bytes.get() && search_open.get() && active.get(),
            move || dynamic(move || find.panel(grid, Palette::current(), I18n::new(locale.get()))),
        ))
}

fn remember_width(width: Signal<f32>, next: f32) {
    if next.is_finite() && next > 0.0 && (next - width.get_untracked()).abs() >= 0.5 {
        width.set(next);
    }
}

fn column_count(width: f32) -> usize {
    if width.is_finite() && width <= COMPACT_WIDTH {
        COMPACT_COLUMNS
    } else {
        MAX_COLUMNS
    }
}

fn snapped_column(slot: f32, column: usize) -> f32 {
    // NSH lays out whole-pixel boxes on Web. Snap the edges of successive
    // `ch` slots, not every slot in isolation, so 16 bytes never drift away
    // from the ASCII lane by a pixel fraction per column.
    (slot * (column + 1) as f32).round() - (slot * column as f32).round()
}

fn offset_digits(length: usize) -> usize {
    let max_offset = length.saturating_sub(1).max(1);
    (max_offset.ilog10() as usize + 1)
        .max(max_offset.ilog(16) as usize + 1)
        .max(8)
}

fn hex_mono(value: impl IntoReactive<SharedString>, ink: impl IntoReactive<AdaptiveColor>) -> Text {
    text(value)
        .font_family(super::MONO_FONT_FAMILY)
        .font_weight(FontWeight(400))
        .text_size(px(12.0))
        .line_height(px(12.0))
        .text_color(ink)
        .number_of_lines(1)
}

fn selected(grid: Grid) -> Option<(ByteDocument, usize, u8)> {
    let document = grid.tab.hex.current.get()?;
    let offset = grid
        .cursor
        .get()
        .caret
        .min(document.len().saturating_sub(1));
    let byte = document.byte_at(offset)?;
    Some((document, offset, byte))
}

fn header(grid: Grid, palette: Palette) -> View {
    let columns = grid.columns.get();
    view()
        .test_id("rton-hex-column-header")
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h(px(28.0))
        .px(px(ROW_PADDING))
        .gap(px(LANE_GAP))
        .bg(rgb(palette.control))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            hex_mono("OFFSET", rgb(palette.faint))
                .test_id("rton-hex-column-offset")
                .w(move || px(grid.offset_width()))
                .flex_shrink_0()
                .text_right(),
        )
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .gap(px(HEX_GAP))
                .children((0..columns).map(|column| {
                    hex_mono(format!("{column:02X}"), rgb(palette.faint))
                        .test_id("rton-hex-column-byte")
                        .w(px(grid.cell_width(Lane::Hex, column)))
                        .flex_shrink_0()
                        .text_center()
                })),
        )
        .child(
            hex_mono("ASCII", rgb(palette.faint))
                .test_id("rton-hex-column-ascii")
                .flex_shrink_0(),
        )
}

fn ascii(byte: u8) -> char {
    if (0x20..=0x7e).contains(&byte) {
        char::from(byte)
    } else {
        '.'
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_layout_uses_the_surface_breakpoint_and_does_not_accumulate_glyph_rounding() {
        assert_eq!(column_count(560.0), 8);
        assert_eq!(column_count(560.1), 16);
        assert_eq!(column_count(f32::NAN), 16);
        for slot in [7.2246, 7.4179, 18.784, 19.287] {
            for count in [8, 16] {
                let total: f32 = (0..count).map(|i| snapped_column(slot, i)).sum();
                assert_eq!(total, (slot * count as f32).round());
            }
        }
        assert_eq!(offset_digits(100_000_000), 8);
        assert_eq!(offset_digits(100_000_001), 9);
    }

    #[test]
    fn parses_hex_and_latin1_without_lossy_conversion() {
        assert_eq!(
            parse_bytes(Lane::Hex, "00 4f\nff"),
            Some(vec![0, 0x4f, 0xff])
        );
        assert_eq!(parse_bytes(Lane::Hex, "f"), None);
        assert_eq!(parse_bytes(Lane::Hex, "GG"), None);
        assert_eq!(parse_bytes(Lane::Hex, "D E"), Some(vec![0xde]));
        assert_eq!(parse_clipboard(Lane::Hex, "D E"), None);
        assert_eq!(
            parse_clipboard(Lane::Hex, "0xDE AD-be:ef;0XFF,0102"),
            Some(vec![0xde, 0xad, 0xbe, 0xef, 0xff, 1, 2])
        );
        assert_eq!(parse_bytes(Lane::Ascii, "aé"), Some(vec![b'a', 0xe9]));
        assert_eq!(parse_bytes(Lane::Ascii, "中文"), None);
        assert_eq!(parse_bytes(Lane::Hex, ""), Some(vec![]));
        assert_eq!(parse_clipboard(Lane::Hex, ""), None);
    }

    #[test]
    fn selection_survives_undo_to_a_smaller_document() {
        let selection = Selection::new(99, 101, Lane::Hex);
        assert_eq!(selection.range(0), 0..0);
        assert_eq!(selection.range(5), 4..5);
        assert_eq!(Selection::new(4, 2, Lane::Ascii).range(5), 2..5);
    }

    #[test]
    fn context_click_retargets_the_caret_and_pane_without_truncating_a_range() {
        let range = Selection::new(6, 2, Lane::Hex);
        let inside = range.context_target(4, Lane::Ascii, 20);
        assert_eq!(inside.range(20), 2..7);
        assert_eq!(inside.caret, 4);
        assert!(inside.lane == Lane::Ascii);
        assert_eq!(inside.anchor, 6);
        let outside = inside.context_target(0, Lane::Hex, 20);
        assert_eq!(outside.range(20), 0..1);
        assert_eq!(outside.caret, 0);
        assert!(outside.lane == Lane::Hex);
    }
}

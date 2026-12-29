//! The binary surface is a virtualized NSH grid. Structured text still uses
//! NSH's built-in code editor.
use std::{ops::Range, rc::Rc, sync::Arc};

use nsh_base::EditorCommand;
use nsh_core::{keymap::Keystroke, prelude::*};
use rton_editor_core::{ByteDocument, ByteRead};

use crate::{
    i18n::RtonI18n as I18n,
    ui::{self, Palette},
    workspaces::rton::workspace::RtonTab,
};

mod colors;
mod edit_menu;
mod find;
mod inspector;
mod layout;
mod row;
mod summary;
use super::{remember_width, short_window};
use edit_menu::EditMenu;
use find::Find;
use layout::Tracks;

fn summary_height() -> f32 {
    if short_window() { 44.0 } else { 56.0 }
}

const ROW: f32 = 30.0;
const CELL_HEIGHT: f32 = 26.0;
const FONT_SIZE: f32 = 13.0;
const MAX_COLUMNS: usize = 16;
const COMPACT_COLUMNS: usize = 8;
const NARROW_COLUMNS: usize = 4;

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

/// A preview reads its original buffer without creating an editor tab,
/// a byte history or a second copy of the file.
#[derive(Clone, Copy)]
enum Source {
    Editor(Stored<RtonTab>),
    Preview(Stored<Rc<dyn AsRef<[u8]>>>),
}

impl Source {
    fn editor(self) -> Option<RtonTab> {
        match self {
            Self::Editor(tab) => Some(tab.get()),
            Self::Preview(_) => None,
        }
    }

    fn len(self) -> usize {
        match self {
            Self::Editor(tab) => tab
                .get()
                .hex
                .current
                .with(|doc| doc.as_ref().map_or(0, ByteDocument::len)),
            Self::Preview(data) => data.with(|data| data.as_ref().as_ref().len()),
        }
    }

    fn slice(self, span: Range<usize>) -> Option<Vec<u8>> {
        match self {
            Self::Editor(tab) => tab
                .get()
                .hex
                .current
                .with_untracked(|doc| doc.as_ref()?.range_to_vec(span.start, span.end)),
            Self::Preview(data) => {
                data.with(|data| data.as_ref().as_ref().get(span).map(<[u8]>::to_vec))
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Grid {
    source: Source,
    cursor: Signal<Selection>,
    pending: Signal<Option<u8>>,
    insert: Signal<bool>,
    columns: Memo<usize>,
    digits: Memo<usize>,
    offset_label: Memo<String>,
    tracks: Memo<Tracks>,
    workspace_width: Memo<f32>,
    length: Memo<usize>,
    focused: Signal<bool>,
    pointer_selecting: Signal<bool>,
    focus: ElementRef,
    list: ElementRef,
    find: Option<Find>,
    current_hit: Memo<Option<(usize, usize)>>,
    menu: EditMenu,
}

impl Grid {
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
        let Some(tab) = self.source.editor() else {
            return;
        };
        let before = tab.hex.current.get_untracked();
        tab.edit_bytes(span, bytes);
        // A no-op clipboard edit must not collapse an existing selection.
        if origin == EditOrigin::Key || tab.hex.current.get_untracked() != before {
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
        let data = self.source.slice(span);
        if let Some(data) = data {
            let write = set_clipboard_text(match cursor.lane {
                Lane::Hex => {
                    use std::fmt::Write;
                    let mut text = String::with_capacity(data.len().saturating_mul(3));
                    for byte in data {
                        if !text.is_empty() {
                            text.push(' ');
                        }
                        let _ = write!(text, "{byte:02X}");
                    }
                    text
                }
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
        let Some(tab) = self.source.editor() else {
            return;
        };
        let selection = self.cursor.get_untracked();
        let document = tab.hex.current.get_untracked();
        let answer = clipboard_text();
        drop(spawn(async move {
            let text = answer.await;
            if self.cursor.get_untracked() != selection
                || tab.hex.current.get_untracked() != document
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
                _ if self.source.editor().is_none() => {}
                "x" => self.copy(true),
                "v" => self.paste(),
                "z" | "y" => {
                    let Some(tab) = self.source.editor() else {
                        return;
                    };
                    tab.command(if event.modifiers.shift || key.eq_ignore_ascii_case("y") {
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
            _ if self.source.editor().is_none() => return,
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

fn make_grid(
    source: Source,
    width: Memo<f32>,
    table_width: Signal<f32>,
    locale: Signal<&'static str>,
    active: Memo<bool>,
    find: Option<Find>,
) -> Grid {
    let length = computed(move || source.len());
    let digits = computed(move || offset_digits(length.get()));
    // NSH rounds measured text widths up to whole points. Averaging a
    // long metric sample keeps that rounding out of the per-digit width.
    const METRIC_DIGITS: usize = 256;
    let font = format!("400 {FONT_SIZE}px {}", super::MONO_FONT_FAMILY);
    let digit_width = measure_text(&font, &"0".repeat(METRIC_DIGITS)).0 / METRIC_DIGITS as f32;
    let ch = if digit_width.is_finite() && digit_width > 1.0 {
        digit_width
    } else {
        7.8
    };
    let tracks = computed(move || {
        let measured = table_width.get();
        Tracks::new(
            if measured > 0.0 {
                measured
            } else {
                width.get()
            },
            digits.get(),
            ch,
        )
    });
    let columns = computed(move || tracks.get().columns);
    let cursor = signal(Selection::new(0, 0, Lane::Hex));
    Grid {
        source,
        cursor,
        pending: signal(None),
        insert: signal(false),
        columns,
        digits,
        offset_label: computed(move || I18n::new(locale.get()).t("hex-inspector-offset")),
        tracks,
        workspace_width: width,
        length,
        focused: signal(false),
        pointer_selecting: signal(false),
        focus: element_ref(),
        list: element_ref(),
        find,
        current_hit: computed(move || find?.active_span(cursor.get().caret)),
        menu: EditMenu::new(active),
    }
}

pub(crate) fn hex_preview(bytes: impl AsRef<[u8]> + 'static, locale: Signal<&'static str>) -> View {
    let source = Source::Preview(stored(Rc::new(bytes)));
    let table_width = signal(0.0);
    let grid = make_grid(
        source,
        computed(|| window().width.0),
        table_width,
        locale,
        computed(|| true),
        None,
    );
    after_answer(move || grid.focus.focus());
    grid_view(
        grid,
        table_width,
        computed(move || grid.length.get() > 0),
        locale,
    )
}

pub(crate) fn surface(
    tab: RtonTab,
    panels: super::splitter::Panels,
    viewport: Memo<f32>,
    locale: Signal<&'static str>,
    search_open: Signal<bool>,
    active: Memo<bool>,
) -> View {
    let table_width = signal(0.0_f32);
    let find = Find::new(search_open);
    find.bind(tab, active);
    let grid = make_grid(
        Source::Editor(stored(tab)),
        panels.workspace,
        table_width,
        locale,
        active,
        Some(find),
    );
    let columns = grid.columns;
    let has_bytes = computed(move || grid.length.get() != 0);
    let inspector = computed(move || has_bytes.get() && panels.bytes.width() > 0.0);
    // NSH sees a focusable grid, not a native text input. Let printable
    // shortcut keys reach the ASCII lane like any other byte.
    effect(move || {
        if active.get() && grid.focused.get() {
            for key in crate::ui::dialog::HELP_SHORTCUTS {
                on_key_with(
                    key,
                    KeyOptions {
                        for_focus: true,
                        pass_through: true,
                        ..Default::default()
                    },
                    |_| {},
                );
            }
        }
    });
    let previous_columns = stored(columns.get_untracked());
    effect(move || {
        let current = columns.get();
        let changed =
            previous_columns.with(|previous| std::mem::replace(previous, current) != current);
        if changed && active.get_untracked() {
            after_answer(move || {
                if active.get_untracked() && grid.len() > 0 {
                    grid.reveal(grid.cursor.get_untracked().caret);
                }
            });
        }
    });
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
        .bg(|| rgb(Palette::current().background))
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
                        .rounded(px(22.0))
                        .bg(|| rgb(Palette::current().tool_surface()))
                        .child(when(
                            move || has_bytes.get(),
                            move || summary::strip(grid, locale, inspector, viewport, active),
                        ))
                        .child(grid_view(grid, table_width, has_bytes, locale)),
                )
                .child(when(
                    move || inspector.get(),
                    move || {
                        dynamic(move || {
                            panels.bytes.handle(
                                Palette::current(),
                                "rton-hex-inspector-splitter",
                                I18n::new(locale.get()).t("hex-inspector-resize"),
                            )
                        })
                    },
                ))
                .child(when(
                    move || inspector.get(),
                    move || inspector::panel(grid, computed(move || panels.bytes.width()), locale),
                )),
        )
        .child(when(
            move || has_bytes.get() && search_open.get() && active.get(),
            move || dynamic(move || find.panel(grid, Palette::current(), I18n::new(locale.get()))),
        ))
}

// Keep a single keyboard and menu target alive even after deleting the
// last byte. Undo must work from the empty state without another click.
fn grid_view(
    grid: Grid,
    table_width: Signal<f32>,
    has_bytes: Memo<bool>,
    locale: Signal<&'static str>,
) -> View {
    let show_header = signal(true);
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
            // A short viewport must still expose a complete, editable row.
            let fits = bounds.size.height.0 >= ROW + header_height();
            if show_header.get_untracked() != fits {
                show_header.set(fits);
            }
        })
        .child(when(
            move || has_bytes.get() && show_header.get(),
            move || dynamic(move || header(grid, Palette::current())),
        ))
        .child(when(move || has_bytes.get(), move || byte_rows(grid)))
        .child(when(
            move || !has_bytes.get(),
            move || {
                dynamic(move || {
                    empty_state(
                        I18n::new(locale.get()),
                        Palette::current(),
                        grid.source.editor().is_none(),
                    )
                })
            },
        ))
        .child(grid.menu.backdrop(grid.focus))
        .child(grid.menu.popup(grid, locale))
}

fn byte_rows(grid: Grid) -> impl IntoElement {
    let scrolling = move |_: &ScrollEvent| {
        grid.pointer_selecting.set(false);
        grid.menu.dismiss(grid.focus);
    };
    // The horizontal viewport is only needed below the four-column
    // minimum. Changing the number of columns reuses the same list.
    scroll()
        .horizontal()
        .test_id("rton-hex-horizontal-scroll")
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .on_scroll(scrolling)
        .child(
            list(
                move || grid.length.get().div_ceil(grid.columns.get()),
                move |pos| row::line(grid, pos),
            )
            .test_id("rton-hex-vertical-scroll")
            .estimated_item_size(px(ROW))
            .w(move || px(grid.tracks.get().width))
            .h_full()
            .flex_shrink_0()
            .on_scroll(scrolling)
            .element_ref(&grid.list),
        )
}

fn empty_state(i18n: I18n, p: Palette, preview: bool) -> View {
    view()
        .test_id("rton-hex-empty")
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .child(
            view()
                .w(px(64.0))
                .h(px(54.0))
                .rounded(px(20.0))
                .items_center()
                .justify_center()
                .bg(rgb(p.accent_soft))
                .child(ui::icon(ui::studio::GRID, p.on_soft, 26.0)),
        )
        .child(ui::label(
            if preview {
                nsh_core::t!("archive.preview-empty")
            } else {
                i18n.t("hex-empty")
            },
            14.0,
            550,
            p.muted,
        ))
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
        .text_size(px(FONT_SIZE))
        .line_height(px(16.0))
        .text_color(ink)
        .number_of_lines(1)
}

fn selected(grid: Grid) -> Option<(ByteDocument, usize, u8)> {
    let document = grid.source.editor()?.hex.current.get()?;
    let offset = grid
        .cursor
        .get()
        .caret
        .min(document.len().saturating_sub(1));
    let byte = document.byte_at(offset)?;
    Some((document, offset, byte))
}

fn header_height() -> f32 {
    if short_window() { 30.0 } else { 36.0 }
}

fn header(grid: Grid, p: Palette) -> View {
    let columns = grid.columns.get();
    let current = computed(move || grid.cursor.get().caret % columns);
    view()
        .test_id("rton-hex-column-header")
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h(|| px(header_height()))
        .px(move || px(grid.tracks.get().pad))
        .gap(move || px(grid.tracks.get().gutter))
        .bg(rgb(ui::mix(p.tool_surface(), p.control_hover, 58)))
        .child(
            hex_mono(grid.offset_label.get().to_uppercase(), rgb(p.muted))
                .test_id("rton-hex-column-offset")
                .w(move || px(grid.tracks.get().address))
                .flex_shrink_0()
                .text_center(),
        )
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .children((0..columns).map(|column| {
                    let active = move || current.get() == column;
                    view()
                        .test_id("rton-hex-column-byte")
                        .w(move || px(grid.tracks.get().cell(Lane::Hex, column)))
                        .ml(move || px(grid.tracks.get().gap(Lane::Hex, column)))
                        .h(px(24.0))
                        .rounded(px(9.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .style_when(active, move |s| s.bg(rgb(p.accent_soft)))
                        .child(hex_mono(format!("{column:02X}"), move || {
                            rgb(if active() { p.on_soft } else { p.muted })
                        }))
                })),
        )
        .child(
            hex_mono("ASCII", rgb(p.muted))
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
    fn addresses_grow_at_the_decimal_boundary() {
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

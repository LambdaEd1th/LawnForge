//! The binary surface is a virtualized NSH grid. Structured text still uses
//! NSH's built-in code editor.
use std::{ops::Range, sync::Arc};

use nsh_base::EditorCommand;
use nsh_core::{keymap::Keystroke, prelude::*};
use rton_editor_core::{ByteDocument, ByteRead};

use crate::{
    i18n::RtonI18n as I18n,
    ui::{Palette, button, label},
    workspaces::rton::workspace::RtonTab,
};

mod edit_menu;
mod find;
use edit_menu::EditMenu;
use find::Find;

const CELL: f32 = 21.0;
const ASCII: f32 = 9.0;
const OFFSET: f32 = 62.0;
const ROW: f32 = 24.0;
const MAX_COLUMNS: usize = 32;
const INSPECTOR: f32 = 310.0;

#[derive(Clone, Copy, PartialEq, Eq)]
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

    fn highlight(self, offset: usize, len: usize) -> Highlight {
        let range = self.range(len);
        if !range.contains(&offset) {
            Highlight::None
        } else if self.caret == offset && range.len() > 1 {
            Highlight::RangeCaret
        } else {
            Highlight::Selected
        }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Highlight {
    None,
    Selected,
    RangeCaret,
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
    focus: ElementRef,
    list: ElementRef,
    find: Find,
    menu: EditMenu,
}

impl Grid {
    fn len(self) -> usize {
        self.tab
            .hex
            .current
            .with_untracked(|doc| doc.as_ref().map_or(0, ByteDocument::len))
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
            let write = set_clipboard(match cursor.lane {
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
        let answer = clipboard_string();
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
    locale: Signal<&'static str>,
    search_open: Signal<bool>,
    active: Memo<bool>,
) -> View {
    let table_width = signal(0.0_f32);
    let inspector = computed(move || width.get() > 900.0);
    let columns = computed(move || {
        let measured = table_width.get();
        let available = if measured > 0.0 {
            measured
        } else {
            width.get() - if inspector.get() { INSPECTOR } else { 0.0 }
        };
        (((available - OFFSET - 54.0) / (CELL + ASCII)).floor() as usize).clamp(1, MAX_COLUMNS)
    });
    let find = Find::new(search_open);
    find.bind(tab, active);
    let grid = Grid {
        tab,
        cursor: signal(Selection::new(0, 0, Lane::Hex)),
        pending: signal(None),
        insert: signal(false),
        columns,
        focus: element_ref(),
        list: element_ref(),
        find,
        menu: EditMenu::new(active),
    };
    effect(move || {
        let Some(offset) = tab.hex.jump_to.get() else {
            return;
        };
        // Consume even when this view is no longer active. A jump belongs to
        // the visit that produced it, not the next time the tab is selected.
        tab.hex.jump_to.set(None);
        if active.get_untracked() && offset < grid.len() {
            // The Inspector stays open and owns focus during source jumps.
            grid.go(offset, Lane::Hex, false, false);
            grid.reveal(offset);
        }
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .test_id("rton-hex")
        .child(dynamic(move || {
            summary(grid, Palette::current(), I18n::new(locale.get()))
        }))
        .child(when(
            move || search_open.get() && active.get(),
            move || dynamic(move || find.panel(grid, Palette::current(), I18n::new(locale.get()))),
        ))
        .child(
            view()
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
                        .capture_keys(keys())
                        .on_key_down(move |event: &KeyEvent| grid.key(event))
                        .role(AccessibilityRole::Group)
                        .label("Hex / ASCII")
                        .test_id("rton-hex-grid")
                        .on_layout(move |bounds: &Bounds<Points>| {
                            let next = bounds.size.width.0;
                            if (next - table_width.get_untracked()).abs() >= 0.5 {
                                table_width.set(next);
                            }
                        })
                        .child(dynamic(move || header(columns.get(), Palette::current())))
                        .child(
                            virtual_list(
                                move || {
                                    tab.hex
                                        .current
                                        .with(|bytes| bytes.as_ref().map_or(0, ByteDocument::len))
                                        .div_ceil(columns.get())
                                },
                                move |pos| {
                                    // NSH recycles cells when the viewport jumps. Read
                                    // the current position inside the reactive binding.
                                    dynamic(move || line(grid, pos.index(), Palette::current()))
                                },
                            )
                            .estimated_item_size(Points(ROW))
                            .flex_1()
                            .min_h(px(0.0))
                            .on_scroll(move |_: &ScrollEvent| {
                                grid.menu.dismiss(grid.focus);
                            })
                            .element_ref(&grid.list),
                        )
                        .child(grid.menu.backdrop(grid.focus))
                        .child(grid.menu.popup(grid, locale)),
                )
                .child(when(
                    move || inspector.get(),
                    move || {
                        dynamic(move || {
                            inspect_byte(grid, Palette::current(), I18n::new(locale.get()))
                        })
                    },
                )),
        )
}

fn mono(value: impl Into<SharedString>, ink: u32, size: f32) -> Text {
    label(value, size, 520, ink)
        .font_family("monospace")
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

fn summary(grid: Grid, palette: Palette, i18n: I18n) -> View {
    let insert = grid.insert.get();
    let selection = grid.cursor.get();
    let selected_item = selected(grid);
    let status = selected_item
        .as_ref()
        .map(|(doc, offset, byte)| {
            if selection.anchor != selection.head {
                let range = selection.range(doc.len());
                i18n.t_args(
                    "hex-selection",
                    &[
                        ("start", format!("{:08X}", range.start)),
                        ("end", format!("{:08X}", range.end - 1)),
                        ("count", range.len().to_string()),
                    ],
                )
            } else {
                format!(
                    "{offset:08X} · {byte:02X} · {}",
                    i18n.t_args(
                        "hex-inspector-byte-count",
                        &[("count", doc.len().to_string())]
                    )
                )
            }
        })
        .unwrap_or_else(|| i18n.t("hex-empty"));
    let mode = i18n.t(if insert {
        "hex-insert"
    } else {
        "hex-overwrite"
    });
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .h(px(31.0))
        .gap(px(8.0))
        .px(px(12.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.surface))
        .child(mono(status, palette.muted, 11.0).test_id("rton-hex-status"))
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
            .border_color(rgb(palette.border))
            .bg(rgb(if insert {
                palette.accent_soft
            } else {
                palette.control
            }))
            .child(mono(mode, palette.ink, 11.0)),
        )
}

fn header(columns: usize, palette: Palette) -> View {
    view()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h(px(28.0))
        .px(px(12.0))
        .gap(px(9.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(mono("OFFSET", palette.faint, 11.0).w(px(OFFSET)))
        .child(view().flex_row().children((0..columns).map(|column| {
            mono(format!("{column:02X}"), palette.faint, 11.0)
                .w(px(CELL))
                .text_center()
        })))
        .child(mono("ASCII", palette.faint, 11.0))
}

fn line(grid: Grid, row: usize, palette: Palette) -> View {
    let columns = grid.columns.get();
    let base = row.saturating_mul(columns);
    let len = grid
        .tab
        .hex
        .current
        .with(|document| document.as_ref().map_or(0, ByteDocument::len));
    let document = grid.tab.hex.current.get();
    let cells = move |lane| {
        let document = document.clone();
        (0..columns).map(move |column| {
            let offset = base + column;
            match document
                .as_ref()
                .and_then(|document| document.byte_at(offset))
            {
                Some(byte) => cell(grid, offset, len, byte, lane, palette),
                None => view().w(px(if lane == Lane::Hex { CELL } else { ASCII })),
            }
        })
    };
    view()
        .h(px(ROW))
        .px(px(12.0))
        .flex_row()
        .items_center()
        .gap(px(9.0))
        .when(!row.is_multiple_of(2), |view| view.bg(rgb(palette.surface)))
        .child(mono(format!("{base:08X}"), palette.faint, 11.0).w(px(OFFSET)))
        .child(view().flex_row().children(cells(Lane::Hex)))
        .child(view().flex_row().children(cells(Lane::Ascii)))
}

fn cell(grid: Grid, offset: usize, len: usize, byte: u8, lane: Lane, palette: Palette) -> View {
    let highlight = move || grid.cursor.get().highlight(offset, len);
    let hovered = signal(false);
    // Legacy uses a stronger sRGB mint mix at the caret in both panes, and
    // an accent edge around the Hex cell. ASCII keeps its full glyph width.
    let caret_fill = rgb(if palette.dark {
        palette.control
    } else {
        palette.card
    })
    .blend(rgb(palette.accent).alpha(if lane == Lane::Hex { 0.30 } else { 0.34 }));
    let selection_ink = if palette.dark {
        palette.accent_text
    } else {
        // Darken the original light-theme teal for small byte glyphs on mint.
        u32::from(rgb(palette.accent_text).blend(rgb(palette.ink).alpha(0.25))) >> 8
    };
    let title = match lane {
        Lane::Hex => format!("{byte:02X}"),
        Lane::Ascii => ascii(byte).to_string(),
    };
    let description = format!("{offset:08X}: {title}");
    view()
        .role(AccessibilityRole::Button)
        .label(description)
        .items_center()
        .justify_center()
        .test_id(&format!(
            "rton-{}-byte-{offset}",
            if lane == Lane::Hex { "hex" } else { "ascii" }
        ))
        .w(px(if lane == Lane::Hex { CELL } else { ASCII }))
        .h(px(20.0))
        .rounded(px(3.0))
        .flex_shrink_0()
        .bg(move || match highlight() {
            Highlight::RangeCaret => caret_fill,
            Highlight::Selected => rgb(palette.accent_soft),
            _ if hovered.get() => rgb(palette.control_hover),
            _ if grid.find.contains(offset) => rgba((palette.warning << 8) | 0x30),
            _ => rgba(0),
        })
        .when(lane == Lane::Hex, |cell| {
            cell.inset_ring(move || {
                px(if highlight() == Highlight::RangeCaret {
                    1.0
                } else {
                    0.0
                })
            })
            .inset_ring_color(rgb(if palette.dark {
                palette.accent
            } else {
                palette.accent_text
            }))
        })
        .on_press_down(move |event: &PressEvent| {
            // A press that reaches the grid while the menu is still open is
            // for dismissal, not selection.
            if grid.menu.dismiss(grid.focus) {
                return;
            }
            grid.go(offset, lane, event.modifiers.shift, false);
            grid.focus.focus();
        })
        .on_press(move |event: &PressEvent| {
            // An accessibility/keyboard activation has no pointer-down
            // transition. Don't reset a pointer selection on release.
            if event.clicks == 0 && !grid.menu.dismiss(grid.focus) {
                grid.go(offset, lane, event.modifiers.shift, false);
                grid.focus.focus();
            }
        })
        .on_mouse_enter(move |event: &MouseEvent| {
            hovered.set(true);
            if event.pressed_button == Some(MouseButton::Left) {
                grid.go(offset, lane, true, false);
            }
        })
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
        .on_context_menu(move |event: &ContextMenuEvent| {
            if !grid.menu.dismiss(grid.focus) {
                grid.menu.show(grid, offset, lane, event.page_position);
            }
        })
        .child(dynamic(move || {
            let cursor = grid.cursor.get();
            let next = if lane == Lane::Hex && cursor.caret == offset {
                grid.pending.get().map(|digit| format!("{digit:X}_"))
            } else {
                None
            };
            mono(
                next.unwrap_or_else(|| title.clone()),
                if cursor.highlight(offset, len) != Highlight::None {
                    selection_ink
                } else if lane == Lane::Hex {
                    palette.ink
                } else {
                    palette.muted
                },
                12.0,
            )
        }))
}

fn ascii(byte: u8) -> char {
    if (0x20..=0x7e).contains(&byte) {
        char::from(byte)
    } else {
        '.'
    }
}

fn inspect_byte(grid: Grid, palette: Palette, i18n: I18n) -> View {
    let information = selected(grid).map(|(document, offset, byte)| {
        let mut rows = vec![
            ("hex-inspector-offset", format!("{offset:08X}")),
            ("hex-inspector-byte", format!("0x{byte:02X}")),
            ("hex-inspector-decimal", byte.to_string()),
            ("hex-inspector-ascii", ascii(byte).to_string()),
        ];
        if let Some(region) = rton_editor_core::inspect_special_region(&document, offset) {
            rows.push(("hex-inspector-region", region));
        }
        let tag = rton_editor_core::rton_tag_info(byte);
        if let Some(tag) = tag {
            rows.push(("hex-inspector-tag", format!("{} · 0x{byte:02X}", tag.name)));
            rows.push(("hex-inspector-category", tag.category.to_owned()));
        }
        if let Some(payload) = rton_editor_core::inspect_rton_payload(&document, offset, byte, tag)
        {
            rows.push(("hex-inspector-payload-kind", payload.label));
            rows.push(("hex-inspector-value", payload.value));
            if let Some(bytes) = payload.bytes {
                rows.push(("hex-inspector-bytes", bytes));
            }
            if let Some(range) = payload.range {
                rows.push(("hex-inspector-range", range));
            }
        }
        if let Some(data) = rton_editor_core::read_rton_varint(&document, offset) {
            rows.push(("hex-inspector-unsigned", data.value));
            rows.push(("hex-inspector-zigzag", data.zigzag));
            rows.push(("hex-inspector-bytes", data.bytes));
            rows.push((
                "hex-inspector-next-offset",
                rton_editor_core::format_inspector_offset(data.next_offset),
            ));
        }
        if let Some(run) = rton_editor_core::inspect_ascii_run(&document, offset) {
            rows.push(("hex-inspector-ascii-run", run.text));
        }
        rows
    });
    view()
        .w(px(INSPECTOR))
        .flex_shrink_0()
        .min_h(px(0.0))
        .bg(rgb(palette.surface))
        .test_id("rton-hex-inspector")
        .border_l_1()
        .border_color(rgb(palette.border))
        .child(
            view()
                .h(px(32.0))
                .flex_shrink_0()
                .justify_center()
                .px(px(10.0))
                .border_b_1()
                .border_color(rgb(palette.border))
                .child(label(i18n.t("hex-inspector-title"), 12.0, 700, palette.ink)),
        )
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view().p(px(10.0)).gap(px(8.0)).children(
                    information
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(key, value)| {
                            view()
                                .flex_row()
                                .justify_between()
                                .items_center()
                                .gap(px(6.0))
                                .child(label(i18n.t(key), 11.0, 550, palette.muted).flex_shrink_0())
                                .child(mono(value, palette.ink, 11.0))
                        }),
                ),
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn highlight_follows_the_current_byte_not_the_range_bounds_or_active_pane() {
        let range = Selection::new(5, 2, Lane::Hex);
        assert_eq!(range.highlight(2, 8), Highlight::RangeCaret);
        let moved = range.context_target(4, Lane::Ascii, 8);
        assert_eq!(moved.highlight(4, 8), Highlight::RangeCaret);
        for offset in [2, 3, 5] {
            assert_eq!(moved.highlight(offset, 8), Highlight::Selected);
        }
        assert_eq!(moved.highlight(6, 8), Highlight::None);
        assert_eq!(moved.highlight(4, 3), Highlight::None);
        assert_eq!(
            Selection::new(2, 2, Lane::Ascii).highlight(2, 8),
            Highlight::Selected
        );
    }
}

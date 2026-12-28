//! JSON strings are confined to one line. A colon after the closing quote,
//! possibly on a later line, distinguishes a property name from a value.
use std::{ops::Range, time::Duration};

use nsh_base::editor::{EditorHighlighter, EditorText, EditorTextEdit, EditorToken, EditorTokens};
use nsh_core::time::Instant;

#[derive(Default)]
pub(super) struct Highlighter {
    line: usize,
    offset: usize,
    revisit: bool,
}

impl EditorHighlighter for Highlighter {
    fn edited(&mut self, edit: &EditorTextEdit) {
        if edit.first_line <= self.line {
            self.line = edit.first_line;
            self.offset = edit.start_byte - edit.start.column;
            self.revisit = self.line > 0;
        }
    }

    fn frontier(&self) -> usize {
        self.line
    }

    fn highlight(
        &mut self,
        text: &EditorText,
        last_line: usize,
        budget: Duration,
        tokens: &mut EditorTokens,
    ) -> bool {
        let started = Instant::now();
        if std::mem::take(&mut self.revisit) {
            // Inserting or deleting a colon may change the previous string.
            // Count only LF, just like EditorText (U+2028 is valid in a string).
            let mut before = text.rope().bytes_at(self.offset).reversed();
            let mut start = self.offset;
            let mut row = self.line;
            while let Some(byte) = before.next() {
                start -= 1;
                if byte == b'\n' {
                    row -= 1;
                } else if !byte.is_ascii_whitespace() {
                    if byte == b'"' {
                        self.offset = start - before.take_while(|&b| b != b'\n').count();
                        self.line = row;
                    }
                    break;
                }
            }
        }
        let mut buffer = String::new();
        while self.line <= last_line && self.offset <= text.len() {
            text.read_line(self.offset, &mut buffer);
            let line = buffer.strip_suffix('\n').unwrap_or(&buffer);
            let end = self.offset + line.len();
            tokens.line(
                self.line,
                scan(line, || {
                    text.rope().bytes_at(end).find(|b| !b.is_ascii_whitespace()) == Some(b':')
                }),
            );
            self.line += 1;
            self.offset = end + 1;
            if started.elapsed() >= budget {
                break;
            }
        }
        self.line > last_line || self.offset > text.len()
    }

    fn guess(
        &mut self,
        text: &EditorText,
        first_line: usize,
        offset: usize,
        last_line: usize,
        tokens: &mut EditorTokens,
    ) -> bool {
        // NSH uses a fresh highlighter for a jump far beyond the parsed lines.
        self.line = first_line;
        self.offset = offset;
        self.highlight(text, last_line, Duration::MAX, tokens)
    }
}

fn scan(
    line: &str,
    next_is_colon: impl Fn() -> bool,
) -> impl Iterator<Item = (Range<usize>, EditorToken)> {
    let bytes = line.as_bytes();
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let start = at;
            let byte = *bytes.get(at)?;
            at += 1;
            let token = match byte {
                b'"' => {
                    let mut kind = EditorToken::String;
                    while let Some(&byte) = bytes.get(at) {
                        at += 1;
                        match byte {
                            b'\\' if at < bytes.len() => at += 1,
                            b'"' => {
                                let rest = line[at..].trim_ascii_start();
                                if rest.starts_with(':') || (rest.is_empty() && next_is_colon()) {
                                    // NSH's adaptive blue for names, green for strings.
                                    kind = EditorToken::Title;
                                }
                                break;
                            }
                            _ => {}
                        }
                    }
                    kind
                }
                b'-' | b'0'..=b'9' => {
                    while matches!(
                        bytes.get(at),
                        Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
                    ) {
                        at += 1;
                    }
                    EditorToken::Number
                }
                b'a'..=b'z' => {
                    while bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
                        at += 1;
                    }
                    if !matches!(&line[start..at], "true" | "false" | "null") {
                        continue;
                    }
                    EditorToken::Number
                }
                _ => continue,
            };
            return Some((start..at, token));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use EditorToken::{Number, String as Value, Title as Key};

    fn tokens(line: &str) -> Vec<(&str, EditorToken)> {
        scan(line, || false)
            .map(|(range, kind)| (&line[range], kind))
            .collect()
    }

    #[test]
    fn distinguishes_identical_keys_and_values_in_nested_json() {
        assert_eq!(
            tokens(r#"{"same": "same", "数组": ["a:b", {"🌱" : ""}]}"#),
            [
                (r#""same""#, Key),
                (r#""same""#, Value),
                (r#""数组""#, Key),
                (r#""a:b""#, Value),
                (r#""🌱""#, Key),
                (r#""""#, Value),
            ]
        );
    }

    #[test]
    fn escaped_quotes_backslashes_and_incomplete_strings_stay_together() {
        assert_eq!(
            tokens(r#"{"a\"b": "\":123", "\\": "unfinished\"#),
            [
                (r#""a\"b""#, Key),
                (r#""\":123""#, Value),
                (r#""\\""#, Key),
                (r#""unfinished\"#, Value),
            ]
        );
    }

    #[test]
    fn preserves_number_and_literal_colors_outside_strings() {
        assert_eq!(
            tokens(r#"[-3.5e+12, 0, true, false, null, "null"]"#),
            [
                ("-3.5e+12", Number),
                ("0", Number),
                ("true", Number),
                ("false", Number),
                ("null", Number),
                (r#""null""#, Value),
            ]
        );
    }

    #[test]
    fn a_colon_can_follow_a_key_on_another_line() {
        let line = "\"name\"  \t";
        assert_eq!(scan(line, || true).next(), Some((0..6, Key)));
        assert_eq!(scan(line, || false).next(), Some((0..6, Value)));
        assert_eq!(scan("\"na", || true).next(), Some((0..3, Value)));
    }
}

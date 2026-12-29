//! Bounded, lossless text reads for an archive preview. A page never splits
//! a UTF-8 sequence, UTF-16 surrogate pair or CRLF line ending.
use std::borrow::Cow;

const PAGE: usize = 128 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

impl TextEncoding {
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        let encoding = match bytes {
            [0xff, 0xfe, ..] => Self::Utf16Le,
            [0xfe, 0xff, ..] => Self::Utf16Be,
            _ => Self::Utf8,
        };
        encoding.page(bytes, 0).map(|_| encoding)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
        }
    }

    pub fn pages(bytes: &[u8]) -> usize {
        bytes.len().div_ceil(PAGE).max(1)
    }

    fn unit(self, bytes: &[u8]) -> u16 {
        let pair = [bytes[0], bytes[1]];
        match self {
            Self::Utf16Be => u16::from_be_bytes(pair),
            _ => u16::from_le_bytes(pair),
        }
    }

    fn boundary(self, bytes: &[u8], page: usize) -> usize {
        let at = page.saturating_mul(PAGE);
        if at == 0 || at >= bytes.len() {
            return at.min(bytes.len());
        }
        // Prefer a nearby complete line. Keep the same boundary regardless
        // of which direction the user is paging.
        let before = &bytes[at - 4096..at];
        match self {
            Self::Utf8 => {
                if let Some(last) = before.iter().rposition(|&byte| byte == b'\n') {
                    return at - before.len() + last + 1;
                }
                let mut end = at;
                while end > at - 3 && bytes[end] & 0xc0 == 0x80 {
                    end -= 1;
                }
                if bytes[end - 1..=end] == *b"\r\n" {
                    end - 1
                } else {
                    end
                }
            }
            _ => {
                if let Some(last) = before
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .rposition(|pair| self.unit(pair) == 10)
                {
                    return at - before.len() + (last + 1) * 2;
                }
                let previous = self.unit(&bytes[at - 2..]);
                if (0xd800..=0xdbff).contains(&previous) || previous == 13 {
                    at - 2
                } else {
                    at
                }
            }
        }
    }

    /// No replacement characters are inserted. Invalid text or binary control
    /// bytes direct the viewer to the original byte grid instead.
    pub fn page(self, bytes: &[u8], page: usize) -> Option<Cow<'_, str>> {
        if page >= Self::pages(bytes) {
            return None;
        }
        let data = &bytes[self.boundary(bytes, page)..self.boundary(bytes, page + 1)];
        let text = match self {
            Self::Utf8 => {
                let data = if page == 0 {
                    data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data)
                } else {
                    data
                };
                Cow::Borrowed(std::str::from_utf8(data).ok()?)
            }
            _ => {
                let data = if page == 0 { data.get(2..)? } else { data };
                if !data.len().is_multiple_of(2) {
                    return None;
                }
                let chars =
                    char::decode_utf16(data.as_chunks::<2>().0.iter().map(|pair| self.unit(pair)));
                Cow::Owned(chars.collect::<Result<String, _>>().ok()?)
            }
        };
        (!text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r' | '\x0c')))
        .then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_unicode_and_rejects_binary_payloads() {
        for bytes in [
            b"\xff".as_slice(),
            b"ab\0cd",
            b"\xff\xfeA",
            b"\xfe\xff\xd8\0",
            b"\x01\x02",
        ] {
            assert_eq!(TextEncoding::detect(bytes), None);
        }
        for bytes in [b"\xef\xbb\xbfA".as_slice(), b"\xff\xfeA\0", b"\xfe\xff\0A"] {
            let enc = TextEncoding::detect(bytes).unwrap();
            assert_eq!(enc.page(bytes, 0).unwrap(), "A");
            assert_eq!(enc.page(bytes, 1), None);
        }
    }

    #[test]
    fn page_boundaries_preserve_every_character_and_line_ending() {
        for size in [PAGE - 1, PAGE - 2, PAGE / 2 - 2, PAGE - 50] {
            let text = format!("{}🌻资料\r\n{}", "a".repeat(size), "b".repeat(PAGE + 1));
            for data in [
                text.as_bytes().to_vec(),
                "\u{feff}"
                    .encode_utf16()
                    .chain(text.encode_utf16())
                    .flat_map(u16::to_le_bytes)
                    .collect(),
                "\u{feff}"
                    .encode_utf16()
                    .chain(text.encode_utf16())
                    .flat_map(u16::to_be_bytes)
                    .collect(),
            ] {
                let enc = TextEncoding::detect(&data).unwrap();
                let actual: String = (0..TextEncoding::pages(&data))
                    .map(|i| enc.page(&data, i).unwrap())
                    .collect();
                assert_eq!(actual, text);
            }
        }
    }
}

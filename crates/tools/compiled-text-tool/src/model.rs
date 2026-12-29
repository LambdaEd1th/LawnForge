#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Plain,
    Compiled,
}

impl SourceKind {
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Plain => "converter.plain",
            Self::Compiled => "converter.compiled",
        }
    }
}

pub fn detect_source_kind(name: &str, data: &[u8]) -> SourceKind {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".compiled") || lower.ends_with(".compiled.txt") {
        return SourceKind::Compiled;
    }
    // Keep the old Base64 heuristic without a second copy of a whole input.
    let (mut symbols, mut padding) = (0_usize, 0_usize);
    for &byte in data {
        match byte {
            byte if byte.is_ascii_whitespace() => continue,
            b'=' => padding += 1,
            b'+' | b'/' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => padding = 0,
            _ => return SourceKind::Plain,
        }
        symbols += 1;
    }
    let decoded = (symbols / 4 * 3).checked_sub(padding);
    if symbols.is_multiple_of(4) && decoded.is_some_and(|size| size > 0 && size.is_multiple_of(24))
    {
        SourceKind::Compiled
    } else {
        SourceKind::Plain
    }
}

pub fn plain_output_name(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".compiled.txt") {
        let stem = &name[..name.len() - ".compiled.txt".len()];
        return if stem.is_empty() {
            "decoded.txt".to_string()
        } else {
            format!("{stem}.txt")
        };
    }
    if lower.ends_with(".compiled") {
        let stem = &name[..name.len() - ".compiled".len()];
        return if stem.is_empty() {
            "decoded.txt".to_string()
        } else {
            stem.to_string()
        };
    }
    if name.is_empty() {
        "decoded.txt".to_string()
    } else {
        name.to_string()
    }
}

pub fn compiled_output_name(name: &str) -> String {
    if name.to_ascii_lowercase().ends_with(".compiled") {
        name.to_string()
    } else if name.is_empty() {
        "untitled.txt.compiled".to_string()
    } else {
        format!("{name}.compiled")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_compiled_names_and_aligned_base64_without_overflow() {
        assert_eq!(
            detect_source_kind("LEVEL.COMPILED.TXT", b"invalid"),
            SourceKind::Compiled
        );
        assert_eq!(
            detect_source_kind("input.txt", b"AAAAAAAAAAAAAAAA\r\nAAAAAAAAAAAAAAAA"),
            SourceKind::Compiled
        );
        assert_eq!(detect_source_kind("input.txt", b"===="), SourceKind::Plain);
        assert_eq!(
            detect_source_kind("input.txt", "植物".as_bytes()),
            SourceKind::Plain
        );
        assert_eq!(detect_source_kind("input.txt", b""), SourceKind::Plain);
    }
}

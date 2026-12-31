use serde_rton::Value;
use std::io::{self, Write};
mod reconcile;
#[cfg(test)]
mod tests;

use crate::{CoreError, DecodedDocument, Result, TextFormat};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRender {
    pub text: String,
    pub truncated: bool,
}

pub fn parse_text(text: &str, format: TextFormat) -> Result<DecodedDocument> {
    parse_text_with_original(text, format, None)
}

/// Parse text with the client’s value rules. Keep the types of unchanged
/// fields when editing a projection of an open binary document.
pub fn parse_text_with_original(
    text: &str,
    format: TextFormat,
    original: Option<&Value>,
) -> Result<DecodedDocument> {
    parse_projection(text, format, original).map(|(doc, _)| doc)
}

pub(crate) fn parse_projection(
    text: &str,
    format: TextFormat,
    original: Option<&Value>,
) -> Result<(DecodedDocument, Option<serde_rton::china::Issue>)> {
    use serde_rton::china::{Issue, Text};

    let Text {
        mut value,
        has_runtime_handle_syntax,
    } = match format {
        TextFormat::Json => serde_json::from_str::<Text>(text)?,
        TextFormat::Yaml if is_empty_yaml_document(text) => Text {
            value: Value::Object(Vec::new()),
            has_runtime_handle_syntax: false,
        },
        TextFormat::Yaml => yaml_serde::from_str::<Text>(text)?,
        TextFormat::Toml => toml::from_str::<Text>(text)?,
    };
    if let Some(before) = original {
        reconcile::restore(&mut value, before);
    }
    Ok((
        DecodedDocument::new(value, false, None),
        has_runtime_handle_syntax.then_some(Issue::RuntimeHandleSyntax),
    ))
}

pub fn value_to_text(value: &Value, format: TextFormat) -> Result<String> {
    if let Some(text) = empty_object_text(value, format) {
        return Ok(text.to_string());
    }

    match format {
        TextFormat::Json => {
            ensure_json_safe_value(value)?;
            serde_json::to_string_pretty(value).map_err(CoreError::Json)
        }
        TextFormat::Yaml => yaml_serde::to_string(value).map_err(CoreError::Yaml),
        TextFormat::Toml => toml::to_string_pretty(value).map_err(CoreError::TomlSer),
    }
}

pub fn value_to_text_limited(
    value: &Value,
    format: TextFormat,
    max_bytes: usize,
) -> Result<TextRender> {
    if let Some(text) = empty_object_text(value, format) {
        return Ok(limit_text(text.to_string(), max_bytes));
    }

    match format {
        TextFormat::Json => value_to_json_limited(value, max_bytes),
        TextFormat::Yaml => {
            let text = yaml_serde::to_string(value).map_err(CoreError::Yaml)?;
            Ok(limit_text(text, max_bytes))
        }
        TextFormat::Toml => {
            let text = toml::to_string_pretty(value).map_err(CoreError::TomlSer)?;
            Ok(limit_text(text, max_bytes))
        }
    }
}

fn is_empty_yaml_document(text: &str) -> bool {
    matches!(text.trim(), "" | "---" | "...")
}

fn empty_object_text(value: &Value, format: TextFormat) -> Option<&'static str> {
    let Value::Object(entries) = value else {
        return None;
    };
    if !entries.is_empty() {
        return None;
    }

    Some(match format {
        TextFormat::Json => "{}",
        TextFormat::Yaml => "---\n",
        TextFormat::Toml => "\n",
    })
}

fn value_to_json_limited(value: &Value, max_bytes: usize) -> Result<TextRender> {
    ensure_json_safe_value(value)?;
    let mut writer = LimitedStringWriter::new(max_bytes);
    match serde_json::to_writer_pretty(&mut writer, value) {
        Ok(()) => Ok(writer.finish(false)),
        Err(_error) if writer.truncated => Ok(writer.finish(true)),
        Err(error) => Err(CoreError::Json(error)),
    }
}

fn limit_text(text: String, max_bytes: usize) -> TextRender {
    if text.len() <= max_bytes {
        return TextRender {
            text,
            truncated: false,
        };
    }

    let end = text
        .char_indices()
        .map(|(index, _)| index)
        .take_while(|index| *index <= max_bytes)
        .last()
        .unwrap_or(0);
    TextRender {
        text: text[..end].to_string(),
        truncated: true,
    }
}

struct LimitedStringWriter {
    output: String,
    max_bytes: usize,
    truncated: bool,
}

impl LimitedStringWriter {
    fn new(max_bytes: usize) -> Self {
        Self {
            output: String::new(),
            max_bytes,
            truncated: false,
        }
    }

    fn finish(self, truncated: bool) -> TextRender {
        TextRender {
            text: self.output,
            truncated: truncated || self.truncated,
        }
    }
}

impl Write for LimitedStringWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.output.len() >= self.max_bytes {
            self.truncated = true;
            return Err(io::Error::other("text render limit reached"));
        }

        let remaining = self.max_bytes - self.output.len();
        if bytes.len() <= remaining {
            self.output.push_str(&String::from_utf8_lossy(bytes));
            return Ok(bytes.len());
        }

        let take = bytes[..remaining]
            .iter()
            .rposition(|byte| (*byte & 0b1100_0000) != 0b1000_0000)
            .unwrap_or(0);
        self.output
            .push_str(&String::from_utf8_lossy(&bytes[..take]));
        self.truncated = true;
        Err(io::Error::other("text render limit reached"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn ensure_json_safe_value(value: &Value) -> Result<()> {
    match value {
        Value::Float(value) if !value.is_finite() => {
            Err(CoreError::NonFiniteJson(describe_non_finite(*value as f64)))
        }
        Value::Double(value) if !value.is_finite() => {
            Err(CoreError::NonFiniteJson(describe_non_finite(*value)))
        }
        Value::Array(items) => {
            for item in items {
                ensure_json_safe_value(item)?;
            }
            Ok(())
        }
        Value::Object(entries) => {
            for (_, item) in entries {
                ensure_json_safe_value(item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn describe_non_finite(value: f64) -> &'static str {
    if value.is_nan() {
        "NaN"
    } else if value.is_sign_negative() {
        "-Infinity"
    } else {
        "Infinity"
    }
}

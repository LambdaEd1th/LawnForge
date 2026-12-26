//! Intrinsic metrics for the few legacy labels with CSS line-height: normal.
use nsh_core::prelude::*;

use super::label;

#[cfg(target_arch = "wasm32")]
pub(crate) fn measure_lines<const N: usize>(samples: [(&str, u8, u16); N]) -> Option<[f32; N]> {
    use wasm_bindgen::JsCast;
    use web_sys::HtmlElement;

    const FONT: &str = "\"Roboto Flex\", -apple-system, BlinkMacSystemFont, \"Segoe UI\", Roboto, \"Helvetica Neue\", \"PingFang SC\", \"Hiragino Sans GB\", \"Microsoft YaHei\", \"Noto Sans\", \"Liberation Sans\", Arial, sans-serif";
    let document = web_sys::window()?.document()?;
    let probe = document
        .create_element("span")
        .ok()?
        .dyn_into::<HtmlElement>()
        .ok()?;
    probe.set_attribute("aria-hidden", "true").ok()?;
    document.body()?.append_child(&probe).ok()?;
    let result = (|| {
        let mut lines = [0.0; N];
        for (line, (text, size, weight)) in lines.iter_mut().zip(samples) {
            probe.set_attribute("style", &format!("position:fixed;visibility:hidden;pointer-events:none;top:0;left:0;display:block;width:max-content;white-space:nowrap;font:{weight} {size}px/normal {FONT}")).ok()?;
            probe.set_text_content(Some(text));
            *line = probe.offset_height() as f32;
            if *line <= 0.0 {
                return None;
            }
        }
        Some(lines)
    })();
    probe.remove();
    result
}

/// Latin and Cyrillic match NSH's default sample, but the browser gives
/// mixed Han text the taller fallback font's line box. Measure just these
/// four heading sizes, once per host, without storing any document text.
#[derive(Clone, Copy)]
pub(crate) enum PortalText {
    Caption,
    CardTitle,
    LibraryTitle,
    SectionTitle,
}

impl PortalText {
    pub(crate) fn line(self, text: &str) -> f32 {
        let i = self as usize;
        if !text.chars().any(|ch| matches!(ch, '\u{3400}'..='\u{9fff}')) {
            return [13.0, 20.0, 27.0, 29.0][i];
        }
        const NATIVE: [f32; 4] = [16.0, 24.0, 32.0, 36.0];
        #[cfg(target_arch = "wasm32")]
        {
            thread_local! {
                static LINES: [f32; 4] = measure_lines([
                    ("资源", 11, 800),
                    ("工具", 17, 800),
                    ("格式库", 23, 830),
                    ("工作区", 25, 700),
                ]).unwrap_or(NATIVE);
            }
            LINES.with(|lines| lines[i])
        }
        #[cfg(not(target_arch = "wasm32"))]
        NATIVE[i]
    }

    pub(crate) fn label(self, text: String, weight: u16, ink: u32) -> Text {
        let size = [11.0, 17.0, 23.0, 25.0][self as usize];
        let height = self.line(&text);
        label(text, size, weight, ink).line_height(px(height))
    }
}

pub(crate) fn portal_kicker(title: String, ink: u32) -> Text {
    PortalText::Caption
        .label(title.to_uppercase(), 800, ink)
        .letter_spacing(px(1.43))
}

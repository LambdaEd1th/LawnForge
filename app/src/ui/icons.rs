//! The same 24-unit symbols identify a destination on the rail, in search,
//! on the dashboard and inside each workspace.
use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::prelude::*;

use super::Palette;
use crate::navigation::AppRoute;
use lawnforge_handoff::ToolKind;

pub(crate) const PLUS: &str = "M4 12h16M12 4v16";
pub(crate) const STACK: &str = "M3 5h18v12H3zM6 20h12M9 5v12";
pub(crate) const RESUME: &str = "M3 12a9 9 0 1 1 3 6.7M3 5v7h7m2-5v5l4 2";
pub(crate) const MENU: &str = "M4 6h16M4 12h16M4 18h16";
pub(crate) const SEARCH: &str = "M17 10.5a6.5 6.5 0 1 1-13 0 6.5 6.5 0 0 1 13 0Zm-2 4.7 5 5";
pub(crate) const CLOSE: &str = "M6 6l12 12M6 18 18 6";
pub(crate) const KEYBOARD: &str = "M4 5.5h16A1.5 1.5 0 0 1 21.5 7v10a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 17V7A1.5 1.5 0 0 1 4 5.5ZM6 9h.01M9 9h.01M12 9h.01M15 9h.01M18 9h.01M6 12h.01M9 12h.01M12 12h.01M15 12h.01M18 12h.01M8 15h8";
pub(crate) const ARROW: &str = "M4 12h15m-6-6 6 6-6 6";
pub(crate) const CHECK: &str = "M4.5 12.5l5 5 10-11";
pub(crate) const EDIT: &str =
    "M4 16 16.5 3.5a1.5 1.5 0 0 1 2 0l2 2a1.5 1.5 0 0 1 0 2L8 20l-5 1 1-5ZM14 6l4 4";
pub(crate) const CHEVRON: &str = "m9 6 6 6-6 6";

pub(crate) fn route(route: AppRoute) -> &'static str {
    use AppRoute::*;
    match route {
        Home => "M3 10l9-7 9 7v9a2 2 0 0 1-2 2h-5v-7h-4v7H5a2 2 0 0 1-2-2z",
        Libraries => "M4 4v16M8 4v16m4-16v16m3-15 3-1 4 15-3 1z",
        About => "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM12 11v5m0-9v.4",
        Tool(kind) => tool(kind),
    }
}

pub(crate) fn tool(kind: ToolKind) -> &'static str {
    use ToolKind::*;
    match kind {
        Rsb => "M3 7l9-5 9 5-9 5zM3 12l9 5 9-5M3 17l9 5 9-5",
        RsbPatch => "M4 8h15m-4-4 4 4-4 4m5 4H5m4-4-4 4 4 4",
        Pak => {
            "M3 7V5a1 1 0 0 1 1-1h5l2 3h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM3 10h18M14 10v2m0 3v1"
        }
        Dzip => "M3 5h18v4H3zM5 9v9a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9m-9 4h4",
        Smf => "M12 2 3 7v10l9 5 9-5V7zM3 7l9 5 9-5m-9 5v10M7.5 4.5l9 5",
        CompiledText => "M4 5h16M4 10h10M4 15h6M4 20h6m5-7-3 3 3 3m4-6 3 3-3 3",
        CryptData => {
            "M6 10h12a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2Zm1 0V8a5 5 0 1 1 10 0v2m-5 4v3"
        }
        Rton => {
            "M9 3H8a2 2 0 0 0-2 2v4a3 3 0 0 1-3 3 3 3 0 0 1 3 3v4a2 2 0 0 0 2 2h1m6-18h1a2 2 0 0 1 2 2v4a3 3 0 0 0 3 3 3 3 0 0 0-3 3v4a2 2 0 0 1-2 2h-1"
        }
        Pam => {
            "M2.5 6.5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2zM10 9l5 3-5 3z"
        }
        Particle => {
            "M10 4c1 6 2 7 8 8-6 1-7 2-8 8-1-6-2-7-8-8 6-1 7-2 8-8Zm8-2v5m-2.5-2.5h5M19 16v5m-2.5-2.5h5"
        }
        Reanim => {
            "M3 11h6v8H3zM15 4h6v8h-6zM6 7c1-2 3-3 5-3m-2-2 2 2-2 2m9 10c-1 2-3 3-5 3m2 2-2-2 2-2"
        }
        Wem => "M3 10v4m4-8v12m5-15v18m5-14v10m4-7v4",
        Bnk => "M4 6v12c0 4 16 4 16 0V6M4 6c0-4 16-4 16 0S4 10 4 6Zm0 6c0 4 16 4 16 0",
        Newton => "M3 3h6v6H3zM15 15h6v6h-6zM15 5h6v6h-6zM6 9v7q0 2 2 2h7M6 12l9-4",
    }
}

/// The leaves and stem are scaled together to keep the mark sharp.
pub(crate) fn brand(p: Palette, size: f32) -> Svg {
    let data = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 36 36">
        <path fill="#{a:06x}" d="M4 3q10 0 13 8C21 4 26 2 34 2v7c0 9-6 15-15 15h-2C8 24 2 18 2 9V3z"/>
        <path fill="#{b:06x}" d="M16 20C16 10 23 4 34 2l-1 6c-2 9-7 12-17 12ZM4 24h26a2 2 0 0 1 2 2c-1 5-4 7-10 7H12c-6 0-9-3-10-7q0-2 2-2Z"/>
        <path fill="none" stroke="#{c:06x}" stroke-width="2.7" stroke-linecap="round" d="M9 11l8 8 10-10M17 19v5"/>
        </svg>"##,
        a = p.accent,
        b = p.on_soft,
        c = p.tool_surface()
    );
    svg(format!(
        "data:image/svg+xml;base64,{}",
        STANDARD.encode(data)
    ))
    .size(px(size))
    .flex_shrink_0()
    .accessibility_elements_hidden(true)
}

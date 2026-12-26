//! RTON editor pages, document sessions and background processing.
mod find_bar;
mod hex;
mod hex_state;
mod page;
mod processing;
mod workspace;

pub(crate) use page::rton_page;
pub(crate) use workspace::RtonWorkspace;

const MONO_FONT_FAMILY: &str = concat!(
    "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, ",
    "\"Liberation Mono\", \"Courier New\", monospace",
);

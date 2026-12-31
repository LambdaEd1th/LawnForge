mod cursor;
mod indexed;
mod locator;
mod payload;
mod primitives;
mod strings;
mod tags;
mod types;
mod walker;

pub use locator::locate_rton_value_offset;
pub(crate) use locator::{framed_rton_end, framed_rton_start};
pub use payload::{inspect_rton_payload, inspect_special_region};
pub use primitives::{format_inspector_offset, read_rton_varint};
pub use strings::{RtonStringInspection, RtonStringTableIndex, inspect_ascii_run};
pub use tags::rton_tag_info;
pub use types::{
    RtonAsciiRun, RtonPayloadInfo, RtonStringInfo, RtonStringLocation, RtonStringMode, RtonTagInfo,
    RtonVarintInfo,
};

#[cfg(test)]
mod tests;

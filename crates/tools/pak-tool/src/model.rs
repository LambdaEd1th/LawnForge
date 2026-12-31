//! Shared names and metadata display for both archive frontends.
use pak_archive::{
    CompressionLevel, FlatProfile, PakArchive, PakCompression, PakDirectoryLayout, PakFormat,
    PakTimestamp, PathSeparator,
};

pub fn source_format_label(archive: &PakArchive) -> Option<&'static str> {
    let info = archive.source_info()?;
    // An all-zlib PS3 PAK has no distinguishing platform field.
    if info.format == PakFormat::xbox360(PakCompression::Zlib)
        && info.directory_layout == PakDirectoryLayout::CanonicalZlib
    {
        return Some("Xbox 360 / PS3 · zlib");
    }
    Some(format_label(info.format))
}

pub fn document_format_label(archive: &PakArchive) -> &'static str {
    if archive
        .source_info()
        .is_some_and(|s| s.format == archive.options().format)
        && let Some(label) = source_format_label(archive)
    {
        return label;
    }
    format_label(archive.options().format)
}

pub fn normalized_pak_name(name: &str) -> String {
    if name.to_ascii_lowercase().ends_with(".pak") {
        name.to_string()
    } else {
        format!("{name}.pak")
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

/// One menu item per wire format. PS3's default for new files is edited separately.
pub const OUTPUT_FORMATS: [PakFormat; 8] = [
    PakFormat::pc(PakCompression::None),
    PakFormat::pc(PakCompression::Zlib),
    PakFormat::plain(PakCompression::None),
    PakFormat::plain(PakCompression::Zlib),
    PakFormat::xbox360(PakCompression::None),
    PakFormat::xbox360_xctd(),
    PakFormat::xbox360(PakCompression::Zlib),
    PakFormat::ps3(PakCompression::Zlib),
];

fn format_item(format: PakFormat) -> (&'static str, &'static str) {
    use FlatProfile::{PcXor, Plain, Ps3, Xbox360};
    use PakCompression::{None as Raw, Zlib};
    match format {
        PakFormat::Xbox360Xctd => ("xbox-xctd", "Xbox 360 · XCTD (LZX)"),
        PakFormat::Flat {
            profile,
            compression,
        } => match (profile, compression) {
            (PcXor, Raw) => ("pc-raw", "PC XOR · Raw"),
            (PcXor, Zlib) => ("pc-zlib", "PC XOR · zlib"),
            (Plain, Raw) => ("plain-raw", "Plain · Raw"),
            (Plain, Zlib) => ("plain-zlib", "Plain · zlib"),
            (Xbox360, Raw) => ("xbox-raw", "Xbox 360 · Raw"),
            (Xbox360, Zlib) => ("xbox-zlib", "Xbox 360 · zlib"),
            (Ps3, _) => ("ps3", "PS3 · PvZ"),
        },
    }
}

pub fn format_label(format: PakFormat) -> &'static str {
    format_item(format).1
}

pub fn format_code(format: PakFormat) -> &'static str {
    format_item(format).0
}

pub fn parse_format(value: &str) -> Option<PakFormat> {
    OUTPUT_FORMATS
        .into_iter()
        .find(|&f| format_code(f) == value)
}

pub fn ps3_default(format: PakFormat) -> Option<PakCompression> {
    format.ps3_default()
}

pub fn uses_console_paths(format: PakFormat) -> bool {
    format.uses_console_paths()
}

pub fn storage_label(method: PakCompression) -> &'static str {
    match method {
        PakCompression::None => "Raw",
        PakCompression::Zlib => "zlib",
    }
}

pub fn compression_level_code(value: CompressionLevel) -> &'static str {
    match value {
        CompressionLevel::Fast => "fast",
        CompressionLevel::Default => "default",
        CompressionLevel::Best => "best",
    }
}
pub fn parse_compression_level(value: &str) -> CompressionLevel {
    match value {
        "fast" => CompressionLevel::Fast,
        "best" => CompressionLevel::Best,
        _ => CompressionLevel::Default,
    }
}
pub fn separator_code(value: PathSeparator) -> &'static str {
    match value {
        PathSeparator::Preserve => "preserve",
        PathSeparator::ForwardSlash => "forward",
        PathSeparator::Backslash => "backward",
    }
}
pub fn parse_separator(value: &str) -> PathSeparator {
    match value {
        "forward" => PathSeparator::ForwardSlash,
        "backward" => PathSeparator::Backslash,
        _ => PathSeparator::Preserve,
    }
}
pub fn timestamp_label(value: PakTimestamp) -> String {
    match value {
        PakTimestamp::None => "—".to_string(),
        PakTimestamp::PopCap(value) => format_filetime(value).unwrap_or_else(|| value.to_string()),
    }
}

fn format_filetime(ticks: u64) -> Option<String> {
    const WINDOWS_TO_UNIX_SECONDS: i128 = 11_644_473_600;
    let unix_seconds = i128::from(ticks) / 10_000_000 - WINDOWS_TO_UNIX_SECONDS;
    let unix_seconds = i64::try_from(unix_seconds).ok()?;
    let days = unix_seconds.div_euclid(86_400);
    let seconds = unix_seconds.rem_euclid(86_400);
    let (year, month, day) = civil_date_from_unix_days(days)?;
    let hour = seconds / 3_600;
    let minute = (seconds % 3_600) / 60;
    let second = seconds % 60;
    Some(format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"
    ))
}

fn civil_date_from_unix_days(days: i64) -> Option<(i64, i64, i64)> {
    let shifted = days.checked_add(719_468)?;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted.checked_sub(146_096)?
    } / 146_097;
    let day_of_era = shifted.checked_sub(era.checked_mul(146_097)?)?;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era.checked_add(era.checked_mul(400)?)?;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    (1..=12).contains(&month).then_some((year, month, day))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_formats_and_save_names_are_pak_only() {
        for format in OUTPUT_FORMATS {
            assert_eq!(parse_format(format_code(format)), Some(format));
        }
        assert_eq!(parse_format("tv-store"), None);
        assert_eq!(parse_format("tv-deflate"), None);
        assert_eq!(normalized_pak_name("MAIN.PAK"), "MAIN.PAK");
        assert_eq!(normalized_pak_name("base.zip"), "base.zip.pak");
    }
}

//! Shared names and metadata display for both archive frontends.
use pak_archive::{
    CompressionLevel, FlatProfile, PakArchive, PakCompression, PakEntryKind, PakFormat,
    PakTimestamp, PathSeparator, ZipCompression,
};

pub fn source_format_label(archive: &PakArchive) -> &'static str {
    archive
        .source_info()
        .map(|info| format_label(info.format))
        .unwrap_or("新归档")
}
pub fn unix_mode_label(mode: Option<u32>) -> String {
    mode.map(|mode| format!("{mode:o}"))
        .unwrap_or_else(|| "—".to_string())
}
pub fn file_count(archive: &PakArchive) -> usize {
    archive
        .entries()
        .iter()
        .filter(|entry| entry.kind() != PakEntryKind::Directory)
        .count()
}
pub fn normalized_pak_name(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".pak") || lower.ends_with(".zip") {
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

pub fn format_label(format: PakFormat) -> &'static str {
    match format {
        PakFormat::Flat {
            profile: FlatProfile::PcXor,
            compression: PakCompression::None,
        } => "PC XOR · Raw",
        PakFormat::Flat {
            profile: FlatProfile::PcXor,
            compression: PakCompression::Zlib,
        } => "PC XOR · zlib",
        PakFormat::Flat {
            profile: FlatProfile::Plain,
            compression: PakCompression::None,
        } => "Plain · Raw",
        PakFormat::Flat {
            profile: FlatProfile::Plain,
            compression: PakCompression::Zlib,
        } => "Plain · zlib",
        PakFormat::Flat {
            profile: FlatProfile::Xbox360,
            compression: PakCompression::None,
        } => "Xbox 360 · Raw",
        PakFormat::Flat {
            profile: FlatProfile::Xbox360,
            compression: PakCompression::Zlib,
        } => "Xbox 360 · zlib",
        PakFormat::TvZip {
            compression: ZipCompression::Stored,
        } => "TV ZIP · Stored",
        PakFormat::TvZip {
            compression: ZipCompression::Deflated,
        } => "TV ZIP · Deflate",
    }
}

pub fn format_code(format: PakFormat) -> &'static str {
    match format {
        PakFormat::Flat {
            profile: FlatProfile::PcXor,
            compression: PakCompression::None,
        } => "pc-raw",
        PakFormat::Flat {
            profile: FlatProfile::PcXor,
            compression: PakCompression::Zlib,
        } => "pc-zlib",
        PakFormat::Flat {
            profile: FlatProfile::Plain,
            compression: PakCompression::None,
        } => "plain-raw",
        PakFormat::Flat {
            profile: FlatProfile::Plain,
            compression: PakCompression::Zlib,
        } => "plain-zlib",
        PakFormat::Flat {
            profile: FlatProfile::Xbox360,
            compression: PakCompression::None,
        } => "xbox-raw",
        PakFormat::Flat {
            profile: FlatProfile::Xbox360,
            compression: PakCompression::Zlib,
        } => "xbox-zlib",
        PakFormat::TvZip {
            compression: ZipCompression::Stored,
        } => "tv-store",
        PakFormat::TvZip {
            compression: ZipCompression::Deflated,
        } => "tv-deflate",
    }
}

pub fn parse_format(value: &str) -> Option<PakFormat> {
    Some(match value {
        "pc-raw" => PakFormat::pc(PakCompression::None),
        "pc-zlib" => PakFormat::pc(PakCompression::Zlib),
        "plain-raw" => PakFormat::plain(PakCompression::None),
        "plain-zlib" => PakFormat::plain(PakCompression::Zlib),
        "xbox-raw" => PakFormat::xbox360(PakCompression::None),
        "xbox-zlib" => PakFormat::xbox360(PakCompression::Zlib),
        "tv-store" => PakFormat::TvZip {
            compression: ZipCompression::Stored,
        },
        "tv-deflate" => PakFormat::TvZip {
            compression: ZipCompression::Deflated,
        },
        _ => return None,
    })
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
pub fn kind_label(kind: PakEntryKind) -> &'static str {
    match kind {
        PakEntryKind::File => "文件",
        PakEntryKind::Directory => "文件夹",
        PakEntryKind::Symlink => "符号链接",
    }
}

pub fn zip_compression_label(value: ZipCompression) -> &'static str {
    match value {
        ZipCompression::Stored => "Stored",
        ZipCompression::Deflated => "Deflate",
    }
}
pub fn timestamp_label(value: PakTimestamp) -> String {
    match value {
        PakTimestamp::None => "—".to_string(),
        PakTimestamp::PopCap(value) => format_filetime(value).unwrap_or_else(|| value.to_string()),
        PakTimestamp::ZipMsDos { date, time } => {
            let year = 1980 + u32::from(date >> 9);
            let month = u32::from((date >> 5) & 0x0f);
            let day = u32::from(date & 0x1f);
            let hour = u32::from(time >> 11);
            let minute = u32::from((time >> 5) & 0x3f);
            let second = u32::from(time & 0x1f) * 2;
            format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
        }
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

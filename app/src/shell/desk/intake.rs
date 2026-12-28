//! Classify only names. Picker and drop handles stay intact so large archives
//! still use the range and streaming readers owned by their workspaces.
use lawnforge_handoff::ToolKind;

use crate::platform::files::SelectedFile;

pub(super) fn name(file: &SelectedFile) -> String {
    #[cfg(target_arch = "wasm32")]
    {
        file.name()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        file.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

fn detect(name: &str) -> Option<ToolKind> {
    let lower = name.to_ascii_lowercase();
    let (stem, ext) = lower.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    match ext {
        "wav" | "ogg" | "oga" | "aac" | "m4a" | "mp4" => Some(ToolKind::Wem),
        "zip" => Some(ToolKind::Pak),
        "json" | "yaml" | "yml" | "toml" if stem.ends_with(".newton") => Some(ToolKind::Newton),
        "json" | "yaml" | "yml" | "toml" if stem.ends_with(".rton") => Some(ToolKind::Rton),
        _ => ToolKind::from_path(name),
    }
}

/// Ambiguous input is a single choice, never a partial background import.
/// Keep PNGs with their PAM and numbered volumes with the main DZip file.
pub(super) fn destination<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<ToolKind> {
    let mut destination = None;
    let mut needs_pam = false;
    let mut needs_dzip = false;
    for name in names {
        let ext = name.rsplit_once('.')?.1;
        if ext.eq_ignore_ascii_case("png") {
            needs_pam = true;
        } else if ext.len() == 3 && ext.bytes().all(|b| b.is_ascii_digit()) {
            needs_dzip = true;
        } else {
            let kind = detect(name)?;
            if destination.is_some_and(|previous| previous != kind) {
                return None;
            }
            destination = Some(kind);
        }
    }
    destination
        .filter(|k| (!needs_pam || *k == ToolKind::Pam) && (!needs_dzip || *k == ToolKind::Dzip))
}

pub(super) fn candidates(name: &str) -> Vec<ToolKind> {
    use ToolKind::*;
    if let Some(kind) = detect(name) {
        return vec![kind];
    }
    match name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "json" | "yaml" | "yml" | "toml" => vec![Rton, Pam, Newton, Reanim],
        "xml" => vec![Particle],
        "png" => vec![Pam],
        number if number.len() == 3 && number.bytes().all(|b| b.is_ascii_digit()) => vec![Dzip],
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ToolKind::*;

    #[test]
    fn detects_all_tool_families_and_compound_extensions() {
        for (name, tool) in [
            ("bundle.OBB", Rsb),
            ("update.rsbp", RsbPatch),
            ("data.pak", Pak),
            ("assets.dzip", Dzip),
            ("level.smf", Smf),
            ("dialog.compiled.txt", CompiledText),
            ("effect.cdat", CryptData),
            ("text.RTON", Rton),
            ("dancer.pam.YML", Pam),
            ("spark.trail.compiled", Particle),
            ("walk.reanim.compiled", Reanim),
            ("sound.aac", Wem),
            ("media.BNK", Bnk),
            ("resources.newton.json", Newton),
        ] {
            assert_eq!(destination([name]), Some(tool), "{name}");
        }
    }

    #[test]
    fn keeps_companions_and_never_silently_splits_an_ambiguous_selection() {
        assert_eq!(destination(["body.PNG", "anim.pam", "head.png"]), Some(Pam));
        assert_eq!(destination(["vol.001", "vol.dz", "vol.002"]), Some(Dzip));
        assert_eq!(destination(["a.rsb", "b.obb"]), Some(Rsb));
        for cases in [
            &["image.png"][..],
            &["vol.001"],
            &["a.json"],
            &["a.yaml"],
            &["file"],
            &["a.rsb", "a.pak"],
            &["doc.rton", "unknown.ext"],
            &["a.dz", "b.png"],
            &[".wav"],
            &[],
        ] {
            assert_eq!(destination(cases.iter().copied()), None);
        }
        assert_eq!(candidates("example.JSON"), vec![Rton, Pam, Newton, Reanim]);
    }
}

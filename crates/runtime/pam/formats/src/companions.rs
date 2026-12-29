//! Match an animation's image references before decompressing any other entries.
use std::collections::{HashMap, HashSet};

use crate::{Result, decode_source, parse_image_file_name};

/// Prefer a sibling of the animation, then an exact path, then a unique basename.
/// Never silently substitute an arbitrary resolution when a name is ambiguous.
pub fn companion_indices<'a>(
    path: &str,
    bytes: &[u8],
    entries: impl Iterator<Item = (usize, &'a str)>,
) -> Result<Vec<(usize, String)>> {
    let pam = decode_source(path, bytes)?;
    if pam.image.is_empty() {
        return Ok(Vec::new());
    }
    let mut paths = HashMap::new();
    let mut basenames = HashMap::new();
    for (i, name) in entries {
        if !ends_in_png(name) {
            continue;
        }
        let full = normalize(name);
        let add = |index: &mut HashMap<String, Option<usize>>, key: String| {
            index
                .entry(key)
                .and_modify(|v| *v = None)
                .or_insert(Some(i));
        };
        add(&mut basenames, full.rsplit('/').next().unwrap().to_owned());
        add(&mut paths, full);
    }
    let full = normalize(path);
    let parent = full.rsplit_once('/').map(|(dir, _)| dir);
    let lookup = |name: &str| {
        let key = normalize(&format!("{name}.png"));
        parent
            .and_then(|dir| paths.get(&format!("{dir}/{key}")))
            .or_else(|| paths.get(&key))
            .or_else(|| basenames.get(&key))
            .copied()
            .flatten()
    };
    let mut seen = HashSet::new();
    let mut matches = Vec::new();
    for image in pam.image {
        let name = parse_image_file_name(&image.name);
        if name.is_empty() || !seen.insert(normalize(&name)) {
            continue;
        }
        let candidate = lookup(&name).or_else(|| {
            let (_, alternative) = image.name.split_once('|')?;
            lookup(&parse_image_file_name(alternative))
        });
        if let Some(i) = candidate {
            matches.push((i, format!("{name}.png")));
        }
    }
    Ok(matches)
}

fn normalize(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

fn ends_in_png(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("png"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pam_editor_core::{ImageInfo, PamInfo};

    fn lookup(path: &str, names: &[&str], files: &[&str]) -> Vec<(usize, String)> {
        let animation = PamInfo {
            version: 6,
            frame_rate: 24,
            position: [0.; 2],
            size: [4., 3.],
            image: names
                .iter()
                .map(|name| ImageInfo {
                    name: (*name).into(),
                    size: Some([4, 3]),
                    transform: vec![1., 0., 0., 1., 0., 0.],
                })
                .collect(),
            sprite: vec![],
            main_sprite: None,
        };
        let bytes = pam_editor_core::encode_json(&animation).unwrap();
        companion_indices(path, bytes.as_bytes(), files.iter().copied().enumerate()).unwrap()
    }

    #[test]
    fn siblings_and_exact_paths_win_over_basename_collisions() {
        let files = ["other/leaf.png", "leaf.png", r"Plants\LEAF.PNG"];
        for (path, index) in [("plants/foo.pam.json", 2), ("foo.pam.json", 1)] {
            assert_eq!(
                lookup(path, &["leaf", "LEAF[3]"], &files),
                [(index, "leaf.png".into())]
            );
        }
        assert_eq!(
            lookup("foo.pam.json", &["other/leaf"], &files),
            [(0, "other/leaf.png".into())]
        );
    }

    #[test]
    fn falls_back_to_unique_aliases_and_skips_ambiguous_or_missing_assets() {
        let files = ["a/leaf.png", "b/leaf.png", "c/alternate.PNG", "missing.jpg"];
        let names = ["leaf", "missing", "atlas$stem(2)|alternate"];
        assert_eq!(
            lookup("foo.pam.json", &names, &files),
            [(2, "stem.png".into())]
        );
        assert!(lookup("a/foo.pam.json", &["leaf"], &["a/leaf.png", "A/LEAF.PNG"]).is_empty());
    }
}

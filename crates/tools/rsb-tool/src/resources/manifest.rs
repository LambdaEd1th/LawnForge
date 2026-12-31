//! Parse embedded and external resource definitions into the same model.
use super::*;
use rsb_archive::{ResourcesDescription, Rsb};
use serde_json::Value;
use std::io::Cursor;

pub fn embedded_manifest(archive: &ArchiveDocument) -> Result<ManifestData, String> {
    let metadata = archive.metadata_bytes()?;
    read_embedded_manifest(&metadata)
}

pub fn read_embedded_manifest(metadata: &[u8]) -> Result<ManifestData, String> {
    let metadata_len = metadata.len();
    let mut reader = Rsb::open(Cursor::new(metadata)).map_err(|error| error.to_string())?;
    let header = reader.header.clone();
    let [structure, detail, strings] = [
        header.part1_begin_offset,
        header.part2_begin_offset,
        header.part3_begin_offset,
    ];
    if [structure, detail, strings] == [0, 0, 0] {
        return Ok(ManifestData::default());
    }
    let length = header.information_section_size as usize;
    if structure == 0
        || structure >= detail
        || detail > strings
        || strings as usize >= length
        || length > MAX_MANIFEST_BYTES
        || length > metadata_len
    {
        return Err("内嵌资源描述的区段范围无效或超过 128 MiB 限制".into());
    }
    // Keep all parser seeks within the metadata, never the packet payloads.
    let description = reader
        .read_resources_description("")
        .map_err(|error| error.to_string())?;
    let source = format!("RSB v{} · 内嵌资源描述", header.version);
    Ok(from_description(description, &source))
}

fn from_description(description: ResourcesDescription, source: &str) -> ManifestData {
    let mut resources = Vec::new();
    for (group, composite) in description.groups {
        for (subgroup, simple) in composite.subgroups {
            for (id, item) in simple.resources {
                let mut entry = ResourceEntry {
                    id,
                    path: item.path,
                    // The embedded descriptor uses a different numeric type
                    // namespace from NEWTON (in particular Image is 0, not 1).
                    kind: if item.res_type == 0 {
                        "Image".into()
                    } else {
                        format!("Type {}", item.res_type)
                    },
                    group: group.trim_end_matches("_CompositeShell").into(),
                    subgroup: subgroup.clone(),
                    resolution: simple.res.clone(),
                    language: simple.language.clone(),
                    source: source.into(),
                    ..Default::default()
                };
                if let Some(texture) = item.ptx_info {
                    entry.parent = texture.parent;
                    entry.atlas = entry.parent.is_empty();
                    if !entry.parent.is_empty() {
                        entry.region = texture
                            .ax
                            .parse()
                            .ok()
                            .zip(texture.ay.parse().ok())
                            .zip(texture.aw.parse().ok().zip(texture.ah.parse().ok()))
                            .map(|((x, y), (width, height))| AtlasRegion {
                                x,
                                y,
                                width,
                                height,
                            });
                    }
                }
                resources.push(entry);
            }
        }
    }
    resources.sort_by_key(entry_key);
    ManifestData {
        resources,
        sources: vec![source.into()],
        warnings: Vec::new(),
        pairs: Default::default(),
    }
}

fn resource_kind(value: i32) -> &'static str {
    match value {
        1 => "Image",
        2 => "PopAnim",
        3 => "SoundBank",
        4 => "File",
        5 => "PrimeFont",
        6 => "RenderEffect",
        7 => "DecodedSoundBank",
        _ => "Unknown",
    }
}

fn string(value: &Value, field: &str) -> String {
    match &value[field] {
        Value::String(value) => value.clone(),
        Value::Number(value) => value.to_string(),
        _ => String::new(),
    }
}

fn path_string(value: &Value) -> String {
    match value {
        Value::String(path) => path.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("/"),
        _ => String::new(),
    }
}

fn unsigned(value: &Value, field: &str) -> Option<u32> {
    value[field]
        .as_u64()
        .and_then(|value| u32::try_from(value).ok())
        .or_else(|| value[field].as_str()?.parse().ok())
}

/// Keep the original typed tree for edits. Both read-only and editable
/// manifests must expose the same decimal UID and unnamed-parent convention.
pub(super) fn decode_rton(bytes: &[u8]) -> Result<(serde_rton::Frame, Value), String> {
    let original =
        serde_rton::Frame::from_bytes(bytes).map_err(|error| format!("RTON 解码失败：{error}"))?;
    let value = serde_json::to_value(original.value()).map_err(|e| e.to_string())?;
    Ok((original, value))
}

pub fn parse_manifest(name: &str, bytes: &[u8]) -> Result<ManifestData, String> {
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err("资源清单超过 128 MiB 限制".into());
    }
    let value: Value = if bytes.starts_with(b"RTON") {
        let (_, value) = decode_rton(bytes)?;
        value
    } else if name.to_ascii_lowercase().ends_with(".newton") {
        let manifest = newton_manifest::from_bytes(bytes)
            .map_err(|error| format!("NEWTON 解码失败：{error}"))?;
        serde_json::to_value(manifest).map_err(|error| error.to_string())?
    } else {
        serde_json::from_slice(bytes)
            .map_err(|error| format!("清单不是可识别的 RTON / NEWTON / JSON：{error}"))?
    };
    parse_manifest_json(name, value)
}

/// An external manifest augments the catalog; it is never an archive edit.
pub fn parse_external_manifest(name: &str, bytes: &[u8]) -> Result<ManifestData, String> {
    let mut data = parse_manifest(name, bytes)?;
    let source = format!("外部清单 · {name}");
    data.pairs = Default::default();
    data.sources = vec![source.clone()];
    for entry in &mut data.resources {
        entry.source.clone_from(&source);
    }
    Ok(data)
}

pub(crate) fn parse_manifest_json(name: &str, value: Value) -> Result<ManifestData, String> {
    // Also accept the v3 description.json shape emitted by the RSB codec.
    if value["groups"].is_object() {
        let description: ResourcesDescription = serde_json::from_value(value)
            .map_err(|error| format!("资源描述 JSON 无效：{error}"))?;
        return Ok(from_description(description, name));
    }
    let groups = value["groups"]
        .as_array()
        .ok_or_else(|| "清单缺少 groups 数组；请选择资源清单，而不是普通配置文件".to_string())?;
    let mut parents = HashMap::<String, (String, String)>::new();
    for group in groups {
        if let Some(subgroups) = group["subgroups"].as_array() {
            for subgroup in subgroups {
                parents.insert(
                    string(subgroup, "id"),
                    (string(group, "id"), string(subgroup, "res")),
                );
            }
        }
    }
    let mut output = ManifestData {
        sources: vec![name.into()],
        pairs: consistency::ManifestPairs::new(name),
        ..Default::default()
    };
    for group in groups {
        let Some(items) = group["resources"].as_array() else {
            continue;
        };
        let subgroup = string(group, "id");
        if subgroup.is_empty() {
            output
                .warnings
                .push(format!("{name}：跳过没有 ID 的资源组"));
            continue;
        }
        let parent = string(group, "parent");
        let composite = if !parent.is_empty() {
            parent
        } else {
            parents
                .get(&subgroup)
                .map(|p| p.0.clone())
                .unwrap_or_else(|| subgroup.clone())
        };
        let resolution = string(group, "res");
        let resolution = if resolution.is_empty() {
            parents
                .get(&subgroup)
                .map(|p| p.1.clone())
                .unwrap_or_default()
        } else {
            resolution
        };
        let group_id: Arc<str> = subgroup.as_str().into();
        for item in items {
            let id = string(item, "id");
            if id.is_empty() {
                output
                    .warnings
                    .push(format!("{name} / {subgroup}：跳过没有 ID 的资源"));
                continue;
            }
            output.pairs.insert(&group_id, &id, unsigned(item, "slot"));
            let kind = string(item, "type");
            let kind = kind
                .parse::<i32>()
                .map(|kind| resource_kind(kind).to_string())
                .unwrap_or(kind);
            let parent = string(item, "parent");
            let region = if !parent.is_empty() {
                // NEWTON's optional-nonzero fields omit a coordinate when it
                // equals zero. Width/height are still required; invalid explicit
                // coordinates must not be silently converted to zero.
                (if item["ax"].is_null() {
                    Some(0)
                } else {
                    unsigned(item, "ax")
                })
                .zip(if item["ay"].is_null() {
                    Some(0)
                } else {
                    unsigned(item, "ay")
                })
                .zip(unsigned(item, "aw").zip(unsigned(item, "ah")))
                .map(|((x, y), (width, height))| AtlasRegion {
                    x,
                    y,
                    width,
                    height,
                })
            } else {
                None
            };
            output.resources.push(ResourceEntry {
                id,
                path: path_string(&item["path"]),
                kind,
                group: composite.clone(),
                subgroup: subgroup.clone(),
                resolution: resolution.clone(),
                language: string(group, "loc"),
                parent,
                atlas: item["atlas"].as_bool().unwrap_or(false),
                region,
                source: name.into(),
            });
        }
    }
    Ok(output)
}

use super::*;

pub(super) fn emitter_inspector(
    tab: DocumentTab,
    sections: Sections,
    palette: Palette,
    narrow: Memo<bool>,
) -> View {
    let selected = computed(move || tab.selection.with(|selection| selection.main));
    panel(palette)
        .test_id("particle-inspector")
        .child(dynamic(move || {
            tab.form_epoch.get();
            let doc = tab.doc.get_untracked();
            let index = selected.get();
            let ParticleDocument::Particle { particles, .. } = doc.as_ref() else {
                return view();
            };
            let Some(emitter) = particles.emitters.get(index) else {
                return view()
                    .flex_1()
                    .min_h(px(0.0))
                    .justify_center()
                    .items_center()
                    .gap(px(7.0))
                    .child(ui::badge(palette, EMITTER, 35.0))
                    .child(label(
                        nsh_core::t!("animation.choose-emitter"),
                        13.0,
                        690,
                        palette.ink,
                    ))
                    .child(label(
                        nsh_core::t!("animation.advanced"),
                        11.0,
                        530,
                        palette.muted,
                    ));
            };
            let tracks = model::emitter_tracks(emitter);
            view()
                .flex_1()
                .min_h(px(0.0))
                .child(studio::heading(
                    palette,
                    SPARK,
                    emitter_name(emitter, index),
                ))
                .child(properties(
                    palette,
                    if narrow.get() { 2 } else { 3 },
                    [
                        (
                            "animation.image",
                            emitter
                                .image
                                .clone()
                                .or_else(|| emitter.image_path.clone())
                                .unwrap_or_else(|| "—".into()),
                        ),
                        (
                            "animation.image-frames",
                            emitter.image_frames.unwrap_or(1).to_string(),
                        ),
                        (
                            "animation.emitter-type",
                            emitter.emitter_type.unwrap_or(1).to_string(),
                        ),
                        (
                            "animation.flags",
                            format!("0x{:08X}", emitter.particle_flags),
                        ),
                        (
                            "animation.fields",
                            emitter.field.as_ref().map_or(0, Vec::len).to_string(),
                        ),
                        (
                            "animation.system-fields",
                            emitter
                                .system_field
                                .as_ref()
                                .map_or(0, Vec::len)
                                .to_string(),
                        ),
                    ],
                ))
                .child(
                    view()
                        .test_id("particle-track-heading")
                        .mt(px(13.0))
                        .mb(px(6.0))
                        .mx(px(1.0))
                        .h(px(30.0))
                        .flex_shrink_0()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(studio::heading(
                            palette,
                            CURVE,
                            nsh_core::t!("studio-active-tracks"),
                        ))
                        .child(studio::badge(palette, tracks.len().to_string())),
                )
                .child(track_list(
                    palette,
                    tab,
                    sections,
                    Some(index),
                    tracks,
                    nsh_core::t!("animation.no-tracks"),
                ))
        }))
}

pub(super) fn trail_overview(trail: &Trail, palette: Palette) -> View {
    panel(palette)
        .test_id("trail-properties")
        .child(studio::heading(
            palette,
            CURVE,
            nsh_core::t!("animation.trail"),
        ))
        .child(properties(
            palette,
            2,
            [
                (
                    "animation.image",
                    trail.image.clone().unwrap_or_else(|| "—".into()),
                ),
                ("animation.point-limit", trail.max_points.to_string()),
                (
                    "animation.min-distance",
                    model::format_float(trail.min_point_distance),
                ),
                ("animation.flags", format!("0x{:08X}", trail.trail_flags)),
            ],
        ))
}

pub(super) fn curves(
    palette: Palette,
    tab: DocumentTab,
    sections: Sections,
    trail: &Trail,
) -> View {
    panel(palette)
        .test_id("trail-curves")
        .child(studio::heading(
            palette,
            CURVE,
            nsh_core::t!("animation.curves"),
        ))
        .child(
            track_list(
                palette,
                tab,
                sections,
                None,
                model::trail_tracks(trail),
                nsh_core::t!("animation.no-curves"),
            )
            .mt(px(12.0)),
        )
}

pub(super) fn emitter_name(emitter: &ParticlesEmitter, index: usize) -> String {
    emitter
        .name
        .clone()
        .unwrap_or_else(|| nsh_core::t!("animation.emitter-name", number = index + 1))
}

fn properties<const N: usize>(
    palette: Palette,
    columns: usize,
    items: [(&'static str, String); N],
) -> View {
    view()
        .test_id("particle-properties")
        .grid()
        .grid_cols(columns as u16)
        .gap(px(7.0))
        .mt(px(12.0))
        .flex_shrink_0()
        .children(items.into_iter().map(|(name, value)| {
            view()
                .test_id("particle-property")
                .rounded(px(10.0))
                .min_w(px(0.0))
                .h(px(50.0))
                .bg(rgb(palette.control))
                .px(px(9.0))
                .py(px(8.0))
                .gap(px(4.0))
                .child(
                    label(nsh_core::t!(name), 11.0, 480, palette.muted)
                        .line_height(px(14.0))
                        .number_of_lines(1),
                )
                .child(
                    label(value, 13.0, 600, palette.ink)
                        .line_height(px(14.0))
                        .number_of_lines(1),
                )
        }))
}

fn track_list(
    p: Palette,
    tab: DocumentTab,
    sections: Sections,
    emitter: Option<usize>,
    tracks: Vec<TrackSummary<'_>>,
    missing: impl Into<SharedString>,
) -> View {
    let version = tab.doc.with_untracked(|doc| doc.source_version());
    if tracks.is_empty() {
        return empty_list(p, missing);
    }
    view().flex_1().min_h(px(0.0)).child(
        scroll()
            .test_id("particle-track-scroll")
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .child(
                view()
                    .gap(px(4.0))
                    .children(tracks.into_iter().map(|track| {
                        let name = track.name;
                        button(name, move || {
                            let source = tab.draft.get_untracked();
                            let Some(range) = track_range(&source, emitter, name) else {
                                return;
                            };
                            if sections.primary() || untracked(window).width.0 < 955.0 {
                                sections.show_source();
                            }
                            after_answer(move || {
                                if let Some(api) = tab.editor.api::<EditorApi>() {
                                    api.focus();
                                    api.set_selections(vec![range]);
                                    api.reveal_position(range.head, true);
                                }
                            });
                        })
                        .test_id("particle-track")
                        .focusable(true)
                        .disabled(move || tab.draft_changed())
                        .tooltip(crate::ui::tooltip(nsh_core::t!("studio-edit-xml")))
                        .h(px(62.0))
                        .min_w(px(0.0))
                        .px(px(10.0))
                        .gap(px(9.0))
                        .rounded(px(14.0))
                        .bg(rgb(p.control))
                        .hover(move |s| s.bg(rgb(p.accent_soft)))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(4.0))
                                .child(label(name, 13.0, 620, p.ink).truncate())
                                .child(
                                    label(
                                        particle_codec::xml::format_track_nodes_for_version(
                                            track.points,
                                            version,
                                        ),
                                        12.0,
                                        460,
                                        p.muted,
                                    )
                                    .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                                    .truncate(),
                                ),
                        )
                        .child(node_plot(p, &track))
                        .child(studio::badge(p, track.nodes.to_string()))
                        .child(icon(CODE, p.accent_text, 17.0))
                    })),
            ),
    )
}

/// A marker is a decoded node at its real time and value. A vertical line
/// denotes a value range. No linear interpolation is assumed between nodes.
fn node_plot(p: Palette, track: &TrackSummary<'_>) -> Option<Svg> {
    use std::fmt::Write;
    if track.nodes < 2 {
        return None;
    }
    let points = track.points.iter().filter_map(|point| {
        let low = point.low_value.unwrap_or(0.0);
        let high = point.high_value.unwrap_or(0.0);
        (point.time.is_finite() && low.is_finite() && high.is_finite()).then_some((
            point.time as f64,
            low as f64,
            high as f64,
        ))
    });
    let (min, max) = points.clone().fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(min, max), (_, a, b)| (min.min(a).min(b), max.max(a).max(b)),
    );
    if min > max {
        return None;
    }
    let y = |v: f64| {
        if min == max {
            18.0
        } else {
            31.0 - 26.0 * (v - min) / (max - min)
        }
    };
    let mut path = String::new();
    for (time, low, high) in points.step_by(track.nodes.div_ceil(64)) {
        let x = 4.0 + 76.0 * time.clamp(0.0, 1.0);
        let _ = write!(path, "M{x:.2} {:.2}V{:.2}", y(low) + 0.1, y(high));
    }
    let image = ImageSrc::svg_markup(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 84 36"><path d="M3 34h78" stroke="currentColor" opacity=".3"/><path d="{path}" stroke="currentColor" stroke-width="4" stroke-linecap="round"/></svg>"#
    ));
    Some(
        svg(image)
            .test_id("particle-node-plot")
            .text_color(rgb(p.accent_text))
            .w(px(84.0))
            .h(px(36.0))
            .flex_shrink_0(),
    )
}

// Only normalized, applied source is eligible. The codec writes each track
// on its own line, and an emitter can repeat the same tag as another emitter.
fn track_range(source: &str, emitter: Option<usize>, tag: &str) -> Option<EditorSelection> {
    let mut current = None;
    let prefix = format!("<{tag}>");
    for (line, text) in source.lines().enumerate() {
        let body = text.trim_start();
        if body == "<Emitter>" {
            current = Some(current.map_or(0, |n| n + 1));
        }
        if current == emitter
            && let Some(value) = body.strip_prefix(&prefix)
        {
            let start = text.len() - value.len();
            let end = start + value.find('<')?;
            let line = u32::try_from(line).ok()?;
            let point = |idx| EditorPosition::new(line, text[..idx].encode_utf16().count() as u32);
            return Some(EditorSelection::new(point(start), point(end)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locate_only_the_selected_emitters_track() {
        let xml = "<Emitter>\n  <SpawnRate>9</SpawnRate>\n</Emitter>\n<Emitter>\n  <SpawnRate>12</SpawnRate>\n</Emitter>";
        let range = track_range(xml, Some(1), "SpawnRate").unwrap();
        assert_eq!(range.anchor, EditorPosition::new(4, 13));
        assert_eq!(range.head, EditorPosition::new(4, 15));
        assert!(track_range(xml, Some(2), "SpawnRate").is_none());
        assert!(track_range("<WidthOverLife>0</WidthOverLife>", None, "WidthOverLife").is_some());
    }
}

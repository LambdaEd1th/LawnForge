//! Mapping summary and properties for the current selection.
use super::*;

fn detail_symbol(palette: Palette, (glyph, ink): (&'static str, u32)) -> View {
    view()
        .h(px(90.0))
        .mt(px(-4.0))
        .mb(px(14.0))
        .flex_shrink_0()
        .rounded(px(7.0))
        .bg(rgb(palette.control))
        .items_center()
        .justify_center()
        .child(crate::ui::icon_with_stroke(glyph, ink, 43.0, 1.6))
}

fn detail_heading(
    palette: Palette,
    name: impl Into<SharedString>,
    mapping: Option<MappingState>,
    explanation: impl Into<SharedString>,
) -> View {
    view()
        .child(
            view()
                .items_start()
                .gap(px(9.0))
                .child(label(name, 12.0, 700, palette.ink).line_height(px(15.0)))
                .child(mapping_badge(palette, mapping, false)),
        )
        .child(
            label(explanation, 11.0, 400, palette.muted)
                .line_height(px(18.7))
                .my(px(12.0)),
        )
}

fn detail_facts(palette: Palette, facts: impl IntoIterator<Item = (String, String)>) -> View {
    view()
        .gap(px(5.0))
        .children(facts.into_iter().map(|(key, value)| {
            let empty = value.is_empty();
            view()
                .pt(px(8.0))
                .gap(px(5.0))
                .child(label(key, 12.0, 460, palette.muted).line_height(px(16.0)))
                .child(
                    label(value, 13.0, 560, palette.ink)
                        .line_height(px(18.0))
                        .when(empty, |text| text.h(px(0.0))),
                )
        }))
}

fn detail_action(palette: Palette, name: String, run: impl Fn() + 'static) -> View {
    button(name.clone(), run)
        .h(px(36.0))
        .px(px(12.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(rgba(0))
        .focusable(true)
        .hover(move |style| {
            style
                .bg(rgb(palette.accent_soft))
                .border_color(rgba((palette.accent << 8) | 0x47))
        })
        .focus_visible(move |style| style.border_color(rgb(palette.accent)))
        .disabled_style(|style| style.opacity(0.35))
        .child(label(name, 11.0, 720, palette.muted).number_of_lines(1))
}

fn mapping_summary(
    tab: RsbTab,
    ready: &Arc<CatalogView>,
    p: Palette,
    sheet: Option<Signal<bool>>,
) -> View {
    let compact = sheet.is_some();
    let catalog = &ready.catalog;
    let total = catalog.rows.len() as u64;
    let rows = [
        ("mapped", nsh_core::t!("studio-rsb-mapped"), catalog.mapped),
        (
            "unlisted",
            nsh_core::t!("studio-rsb-unlisted"),
            catalog.unlisted,
        ),
        (
            "missing",
            nsh_core::t!("studio-rsb-missing"),
            catalog.missing,
        ),
        (
            "ambiguous",
            nsh_core::t!("studio-rsb-ambiguous"),
            catalog.ambiguous,
        ),
        (
            "program",
            nsh_core::t!("studio-rsb-program"),
            catalog.program,
        ),
    ];
    view()
        .gap(px(8.0))
        .test_id("rsb-mapping-summary")
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(studio::heading(
                    p,
                    studio::STATS,
                    nsh_core::t!("studio-rsb-mapping"),
                ))
                .child(studio::badge(p, total.to_string())),
        )
        .children(
            rows.into_iter()
                .filter(|(_, _, count)| !compact || *count > 0)
                .map(|(key, title, count)| {
                    let root = ready.clone();
                    button(title.clone(), move || {
                        batch(|| {
                            if let Some(open) = sheet {
                                open.set(false);
                            }
                            tab.navigate(String::new(), &root);
                            tab.kind.set(String::new());
                            tab.group.set(String::new());
                            tab.mapping.update(|v| {
                                *v = if v == key {
                                    String::new()
                                } else {
                                    key.to_string()
                                }
                            });
                        });
                    })
                    .test_id(&format!("rsb-map-{key}"))
                    .flex_col()
                    .items_stretch()
                    .focusable(true)
                    .disabled(count == 0)
                    .disabled_style(|s| s.opacity(0.55))
                    .accessibility_state(move || AccessibilityState {
                        pressed: Some(checked_state(tab.mapping.with(|value| value == key))),
                        ..Default::default()
                    })
                    .p(px(8.0))
                    .gap(px(0.0))
                    .rounded(px(12.0))
                    .bg(move || {
                        if tab.mapping.with(|value| value == key) {
                            rgb(p.accent_soft)
                        } else {
                            rgba(0)
                        }
                    })
                    .hover(move |s| s.bg(rgb(p.control)))
                    .child(studio::fact(p, title, count.to_string()).py(px(4.0)))
                    .child(studio::meter(
                        p,
                        count as u64,
                        total,
                        if matches!(key, "missing" | "ambiguous") {
                            p.warning
                        } else {
                            p.accent
                        },
                    ))
                }),
        )
        .child((!compact).then(|| {
            label(nsh_core::t!("manifest.gestures"), 12.0, 450, p.muted).line_height(px(20.0))
        }))
}

fn selection_summary(
    palette: Palette,
    ready: &CatalogView,
    selection: &BrowserSelection,
    indices: &[usize],
) -> View {
    let paths = selection.targets.iter().map(|target| match target {
        BrowserTarget::Folder(path) => (
            folder_name(path, &ready.tree.directories[path].name).into_owned(),
            true,
        ),
        BrowserTarget::Resource(index) => {
            let entry = &ready.catalog.rows[*index].entry;
            let name = if entry.path.is_empty() {
                &entry.id
            } else {
                &entry.path
            };
            (name.clone(), false)
        }
    });
    let size = indices.iter().try_fold(0_u64, |bytes, &index| {
        bytes.checked_add(ready.catalog.rows[index].size?)
    });
    browser::selection_summary(palette, selection.targets.len(), indices.len(), size, paths)
}

pub(super) fn details(
    state: RsbWorkspace,
    tab: RsbTab,
    palette: Palette,
    selected: SelectedResources,
    ready: Arc<CatalogView>,
    sheet: Option<Signal<bool>>,
) -> View {
    let compact = sheet.is_some();
    studio::surface(palette)
        .overflow_hidden()
        .flex_shrink_0()
        .role(AccessibilityRole::Region)
        .label(nsh_core::t!("manifest.details"))
        .test_id("rsb-resource-details")
        .child(
            scroll().flex_1().min_h(px(0.0)).w_full().child(
                view()
                    .p(px(if compact { 12.0 } else { 18.0 }))
                    .child(dynamic(move || {
                        if let Some(summary) = tab.selection.with(|selection| {
                            (selection.targets.len() > 1).then(|| {
                                selection_summary(
                                    palette,
                                    &ready,
                                    selection,
                                    &selected.indices.get(),
                                )
                            })
                        }) {
                            return summary;
                        }
                        let Some(row) = selected.current.get() else {
                            if let Some(BrowserTarget::Folder(path)) =
                                tab.selection.with(|selection| selection.only().cloned())
                                && let Some(folder) = ready.tree.directories.get(&path)
                            {
                                let location = ready.clone();
                                let mut facts = vec![(
                                    nsh_core::t!("manifest.contained"),
                                    folder.resources.to_string(),
                                )];
                                if let Some(size) = folder.size {
                                    facts.push((nsh_core::t!("manifest.size"), format_bytes(size)));
                                }
                                facts.push((
                                    nsh_core::t!("manifest.children"),
                                    folder.children.len().to_string(),
                                ));
                                return view()
                                    .child((!compact).then(|| {
                                        detail_symbol(palette, (RESOURCE_FOLDER, FOLDER_INK))
                                    }))
                                    .child(detail_heading(
                                        palette,
                                        folder_name(&path, &folder.name).into_owned(),
                                        None,
                                        nsh_core::t!("manifest.organization"),
                                    ))
                                    .child(detail_facts(palette, facts))
                                    .child(view().items_start().mt(px(18.0)).child(
                                        detail_action(
                                            palette,
                                            nsh_core::t!("desk-folder"),
                                            move || {
                                                if let Some(open) = sheet {
                                                    open.set(false);
                                                }
                                                tab.navigate(path.clone(), &location)
                                            },
                                        ),
                                    ));
                            }
                            return mapping_summary(tab, &ready, palette, sheet);
                        };
                        let symbol = (!compact)
                            .then(|| detail_symbol(palette, resource_glyph(palette, &row)));
                        let explanation = mapping_explanation(&row);
                        let mut entry = row.entry;
                        if row.state == MappingState::Unlisted {
                            entry.group = nsh_core::t!("manifest.unlisted-group");
                            entry.source = nsh_core::t!("manifest.file-index");
                        }
                        let mut facts = vec![
                            (nsh_core::t!("manifest.path"), entry.path),
                            (nsh_core::t!("archive-type"), entry.kind),
                            (nsh_core::t!("desk-groups"), entry.group),
                            (nsh_core::t!("manifest.group"), entry.subgroup),
                        ];
                        facts.extend(
                            [
                                (nsh_core::t!("common.resolution"), entry.resolution),
                                (nsh_core::t!("common.language"), entry.language),
                            ]
                            .into_iter()
                            .filter(|(_, value)| !value.is_empty()),
                        );
                        if entry.atlas {
                            facts.push((
                                nsh_core::t!("manifest.atlas"),
                                nsh_core::t!("manifest.yes"),
                            ));
                        }
                        if !entry.parent.is_empty() {
                            facts.push((nsh_core::t!("manifest.parent-id"), entry.parent));
                        }
                        if let Some(region) = entry.region {
                            facts.push((
                                nsh_core::t!("manifest.crop"),
                                format!(
                                    "x={}, y={}\n{} × {}",
                                    region.x, region.y, region.width, region.height
                                ),
                            ));
                        }
                        if let Some(size) = row.size {
                            facts.push((nsh_core::t!("archive-file-size"), format_bytes(size)));
                        }
                        facts.push((nsh_core::t!("manifest.source"), entry.source));
                        view()
                            .child(symbol)
                            .child(detail_heading(
                                palette,
                                if entry.id.is_empty() {
                                    nsh_core::t!("manifest.packet-file")
                                } else {
                                    entry.id
                                },
                                Some(row.state),
                                explanation,
                            ))
                            .child(detail_facts(palette, facts))
                            .children(row.locations.into_iter().map(|location| {
                                view()
                                    .items_start()
                                    .gap(px(9.0))
                                    .mt(px(16.0))
                                    .pt(px(12.0))
                                    .border_t_1()
                                    .border_color(rgb(palette.border))
                                    .child(
                                        label(
                                            location.packet_name.clone(),
                                            11.0,
                                            400,
                                            palette.muted,
                                        )
                                        .line_height(px(14.0)),
                                    )
                                    .child(
                                        label(location.path.clone(), 12.0, 480, palette.ink)
                                            .font_family("monospace")
                                            .line_height(px(14.0)),
                                    )
                                    .child(
                                        detail_action(
                                            palette,
                                            nsh_core::t!("manifest.reveal"),
                                            move || {
                                                if let Some(open) = sheet {
                                                    open.set(false);
                                                }
                                                state.locate_resource(tab, location.clone())
                                            },
                                        )
                                        .test_id("rsb-locate-file")
                                        .disabled(move || tab.busy()),
                                    )
                            }))
                    })),
            ),
        )
}

fn mapping_explanation(row: &MappedResource) -> String {
    use rsb_tool::resources::ParentIssue;
    match row.state {
        MappingState::File => nsh_core::t!("manifest.file-match"),
        MappingState::AtlasChild => nsh_core::t!("manifest.atlas-match", parent = row.entry.parent),
        MappingState::Missing => match row.parent_issue {
            Some(ParentIssue::NotInSubgroup) => nsh_core::t!("manifest.missing-parent"),
            Some(ParentIssue::NotAnAtlas) => nsh_core::t!("manifest.invalid-parent"),
            None => nsh_core::t!("manifest.missing-file"),
        },
        MappingState::Ambiguous => nsh_core::t!("manifest.ambiguous-match"),
        MappingState::Program => nsh_core::t!("manifest.program-file"),
        MappingState::Unlisted => nsh_core::t!("manifest.unlisted-file"),
    }
}

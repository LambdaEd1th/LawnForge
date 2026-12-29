use super::*;

#[test]
fn click_counts_do_not_activate_a_replacement_at_the_same_position() {
    let folder = BrowserItem {
        target: BrowserTarget::Folder("atlases".into()),
        count: 1,
    };
    let file = BrowserItem {
        target: BrowserTarget::Resource(0),
        count: 1,
    };
    let mut selection = BrowserSelection::default();
    assert!(!selection.press(std::slice::from_ref(&folder), 0, 1, false, false));
    assert!(selection.press(&[folder], 0, 2, false, false));
    assert!(!selection.press(std::slice::from_ref(&file), 0, 3, false, false));
    assert_eq!(selection.focused, Some(file.target.clone()));
    assert!(selection.press(std::slice::from_ref(&file), 0, 4, false, false));
    assert!(!selection.press(std::slice::from_ref(&file), 0, 5, false, false));
    selection.select(std::slice::from_ref(&file), 0, false, false);
    assert!(!selection.press(&[file], 0, 6, false, false));
}
use crate::archive::view_model::BrowserSortDirection;
use crate::resources::{
    FileSizeMap, ManifestData, ResourceEntry, ResourceLocation, build_catalog,
    build_catalog_with_sizes, normalize_path,
};

fn catalog() -> ResourceCatalog {
    build_catalog(
        &ManifestData {
            resources: vec![
                ResourceEntry {
                    id: "A".into(),
                    path: "images\\plants\\Pea.png".into(),
                    kind: "Image".into(),
                    group: "Plant".into(),
                    ..Default::default()
                },
                ResourceEntry {
                    id: "B".into(),
                    path: "Images/Plants/Pea.png".into(),
                    kind: "Image".into(),
                    subgroup: "Variant".into(),
                    ..Default::default()
                },
                ResourceEntry {
                    id: "C".into(),
                    path: "images/plants2/Leaf".into(),
                    kind: "Image".into(),
                    ..Default::default()
                },
                ResourceEntry {
                    id: "D".into(),
                    path: "effects/fire".into(),
                    kind: "RenderEffect".into(),
                    ..Default::default()
                },
                ResourceEntry {
                    id: "E".into(),
                    path: "!program".into(),
                    ..Default::default()
                },
                ResourceEntry {
                    id: "F".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        &[],
    )
}

#[test]
fn selection_supports_toggle_ranges_and_deduplicated_recursive_folders() {
    let catalog = catalog();
    let tree = DirectoryIndex::build(&catalog);
    let items = tree.items(&catalog, "IMAGES/PLANTS", BrowserFilter::default());
    let mut selection = BrowserSelection::default();
    selection.select(&items, 0, false, false);
    assert_eq!(selection.targets.len(), 1);
    selection.select(&items, 1, true, false);
    assert_eq!(selection.targets.len(), 2);
    selection.select(&items, 0, true, false);
    assert_eq!(selection.targets.len(), 1);
    assert_eq!(selection.only(), Some(&items[1].target));
    assert_eq!(selection.focused.as_ref(), selection.only());
    selection.select(&items, 1, false, true);
    assert_eq!(selection.targets.len(), 2);
    selection
        .targets
        .insert(BrowserTarget::Folder("IMAGES".into()));
    selection
        .targets
        .insert(BrowserTarget::Folder("IMAGES/PLANTS".into()));
    let indices = tree.selected_indices(&selection);
    assert_eq!(indices.len(), 3);
    assert!(indices.iter().all(|&index| {
        catalog.rows[index]
            .entry
            .path
            .to_ascii_lowercase()
            .starts_with("image")
    }));
    selection.targets = BTreeSet::from([BrowserTarget::Folder("IMAGES/PLANTS".into())]);
    assert_eq!(
        tree.selected_indices(&selection).len(),
        2,
        "plants2 is not a child of plants"
    );
}

#[test]
fn unchecking_the_last_row_clears_focus_and_a_stale_press_cannot_open_it() {
    let items = [BrowserItem {
        target: BrowserTarget::Resource(42),
        count: 1,
    }];
    let mut selection = BrowserSelection::all(&items);
    selection.select(&items, 0, true, false);
    assert!(selection.targets.is_empty());
    assert!(selection.focused.is_none());
    assert!(!selection.press(&items, 1, 2, false, false));
    assert!(selection.targets.is_empty());
    assert!(!selection.press(&items, 0, 2, false, false));
    assert_eq!(selection.only(), Some(&items[0].target));
}

#[test]
fn folders_merge_case_and_separators_but_preserve_resource_variants() {
    let catalog = catalog();
    let tree = DirectoryIndex::build(&catalog);
    assert_eq!(tree.directories["IMAGES/PLANTS"].resources, 2);
    assert_eq!(tree.directories[""].resources, 6);
    let rows = tree.items(&catalog, "IMAGES/PLANTS", BrowserFilter::default());
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| matches!(row.target, BrowserTarget::Resource(_)))
    );
    let index = catalog
        .rows
        .iter()
        .position(|row| row.entry.id == "A")
        .unwrap();
    assert_eq!(tree.paths[index].name, "Pea.png");
}

#[test]
fn root_shows_folders_and_virtual_resources_stay_separate() {
    let catalog = catalog();
    let tree = DirectoryIndex::build(&catalog);
    let rows = tree.items(&catalog, "", BrowserFilter::default());
    assert_eq!(rows.len(), 4);
    assert!(
        rows.iter()
            .all(|row| matches!(row.target, BrowserTarget::Folder(_)))
    );
    assert_eq!(tree.directories[PROGRAM_FOLDER].resources, 1);
    assert_eq!(tree.directories[UNPATHED_FOLDER].resources, 1);
}

#[test]
fn directory_labels_follow_manifest_case_without_changing_navigation_keys() {
    let catalog = catalog();
    let tree = DirectoryIndex::build(&catalog);
    assert_eq!(tree.directories["IMAGES"].name, "images");
    assert_eq!(tree.directories["IMAGES/PLANTS"].name, "plants");
    assert_eq!(tree.directories["EFFECTS"].name, "effects");
    let labels = tree
        .breadcrumbs("IMAGES/PLANTS")
        .iter()
        .map(|path| tree.directories[path].name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(labels, vec!["Resources", "images", "plants"]);
    assert_eq!(
        tree.items(&catalog, "IMAGES/PLANTS", BrowserFilter::default())
            .len(),
        2
    );
    assert_eq!(
        catalog
            .rows
            .iter()
            .find(|row| row.entry.id == "A")
            .unwrap()
            .entry
            .path,
        "images\\plants\\Pea.png"
    );
}

#[test]
fn resource_items_sort_by_name_and_size_in_both_directions() {
    let files = vec![
        ResourceLocation {
            packet_index: 0,
            packet_name: "Packet".into(),
            path: "a-large.bin".into(),
        },
        ResourceLocation {
            packet_index: 0,
            packet_name: "Packet".into(),
            path: "b-small.bin".into(),
        },
    ];
    let sizes = FileSizeMap::from([
        ((0, normalize_path("a-large.bin")), 100_u64),
        ((0, normalize_path("b-small.bin")), 10_u64),
    ]);
    let catalog = build_catalog_with_sizes(&ManifestData::default(), &files, &sizes);
    assert_eq!(
        catalog
            .rows
            .iter()
            .find(|row| row.entry.path == "a-large.bin")
            .and_then(|row| row.size),
        Some(100)
    );
    let tree = DirectoryIndex::build(&catalog);
    let names = |sort: BrowserSort| {
        tree.items(
            &catalog,
            "",
            BrowserFilter {
                sort,
                ..Default::default()
            },
        )
        .into_iter()
        .map(|item| match item.target {
            BrowserTarget::Resource(index) => catalog.rows[index].entry.path.clone(),
            BrowserTarget::Folder(path) => panic!("unexpected folder {path}"),
        })
        .collect::<Vec<_>>()
    };
    let sort = |key, direction| BrowserSort { key, direction };
    assert_eq!(
        names(sort(BrowserSortKey::Name, BrowserSortDirection::Ascending)),
        ["a-large.bin", "b-small.bin"]
    );
    assert_eq!(
        names(sort(BrowserSortKey::Name, BrowserSortDirection::Descending)),
        ["b-small.bin", "a-large.bin"]
    );
    assert_eq!(
        names(sort(BrowserSortKey::Size, BrowserSortDirection::Ascending)),
        ["b-small.bin", "a-large.bin"]
    );
    assert_eq!(
        names(sort(BrowserSortKey::Size, BrowserSortDirection::Descending)),
        ["a-large.bin", "b-small.bin"]
    );
}

#[test]
fn manifest_spelling_outranks_physical_paths_and_preserves_mixed_case() {
    let mut catalog = build_catalog(
        &ManifestData {
            resources: vec![ResourceEntry {
                id: "PEA".into(),
                path: "images/MySprites/Pea.png".into(),
                kind: "Image".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        &[
            crate::resources::ResourceLocation {
                packet_index: 0,
                packet_name: "Atlas".into(),
                path: "IMAGES/MYSPRITES/PEA.PNG".into(),
            },
            crate::resources::ResourceLocation {
                packet_index: 0,
                packet_name: "Atlas".into(),
                path: "IMAGES/MYSPRITES/UNLISTED.DAT".into(),
            },
        ],
    );
    // Exercise physical fallbacks encountered before the manifest resource.
    catalog
        .rows
        .sort_by_key(|row| row.state != MappingState::Unlisted);
    let tree = DirectoryIndex::build(&catalog);
    assert_eq!(tree.directories["IMAGES"].name, "images");
    assert_eq!(tree.directories["IMAGES/MYSPRITES"].name, "MySprites");
    assert_eq!(tree.directories["IMAGES/MYSPRITES"].resources, 2);
    let mapped = catalog
        .rows
        .iter()
        .find(|row| row.entry.id == "PEA")
        .unwrap();
    assert_eq!(mapped.state, MappingState::File);
    assert_eq!(mapped.locations[0].path, "IMAGES/MYSPRITES/PEA.PNG");
    let unlisted_index = catalog
        .rows
        .iter()
        .position(|row| row.state == MappingState::Unlisted)
        .unwrap();
    assert_eq!(tree.paths[unlisted_index].name, "UNLISTED.DAT");
}

#[test]
fn search_is_recursive_and_respects_directory_boundaries() {
    let catalog = catalog();
    let tree = DirectoryIndex::build(&catalog);
    assert_eq!(
        tree.items(
            &catalog,
            "IMAGES",
            BrowserFilter {
                query: "pea",
                ..Default::default()
            }
        )
        .len(),
        2
    );
    assert!(
        tree.items(
            &catalog,
            "IMAGES/PLANTS",
            BrowserFilter {
                query: "leaf",
                ..Default::default()
            }
        )
        .is_empty()
    );
    assert!(!is_descendant("IMAGES/PLANTS2", "IMAGES/PLANTS"));
}

#[test]
fn filters_keep_only_matching_directories_and_counts() {
    let catalog = catalog();
    let tree = DirectoryIndex::build(&catalog);
    let rows = tree.items(
        &catalog,
        "",
        BrowserFilter {
            group: "Plant",
            kind: "Image",
            state: "missing",
            ..Default::default()
        },
    );
    assert_eq!(
        rows,
        vec![BrowserItem {
            target: BrowserTarget::Folder("IMAGES".into()),
            count: 1
        }]
    );
}

#[test]
fn expansion_and_breadcrumbs_are_path_based() {
    let tree = DirectoryIndex::build(&catalog());
    assert_eq!(tree.visible_tree(&BTreeSet::new()).len(), 1);
    let expanded = BTreeSet::from([String::new(), "IMAGES".into()]);
    assert!(
        tree.visible_tree(&expanded)
            .contains(&("IMAGES/PLANTS".into(), 2))
    );
    assert_eq!(
        tree.breadcrumbs("IMAGES/PLANTS"),
        vec!["", "IMAGES", "IMAGES/PLANTS"]
    );
}

#[test]
fn navigating_after_back_discards_forward_history() {
    let mut history = NavigationHistory::default();
    history.navigate("IMAGES".into());
    history.navigate("IMAGES/PLANTS".into());
    history.back();
    assert!(history.can_forward());
    history.forward();
    assert_eq!(history.current(), "IMAGES/PLANTS");
    history.back();
    history.navigate("EFFECTS".into());
    assert!(!history.can_forward());
    history.navigate("EFFECTS".into());
    history.back();
    assert_eq!(history.current(), "IMAGES");
}

#[test]
fn large_icon_and_detail_views_are_virtualized() {
    for grid in [false, true] {
        let window = item_window(250_000, 123_456.0, 700, 1000, grid);
        assert!(window.start > 0);
        assert!(window.end - window.start < 120);
        assert_eq!(window.start % window.columns, 0);
        let tail = item_window(17, 1_000_000.0, 700, 1000, grid);
        assert_eq!(tail.end, 17);
    }
}

#[test]
fn cached_orders_keep_ties_unknown_sizes_and_subtree_filters() {
    use crate::resources::MappedResource;
    use std::sync::Arc;

    let mut catalog = ResourceCatalog::default();
    for i in 0..768 {
        let name = ["é", "É", "Aa", "aa", "花"][i % 5];
        let group = if i % 2 == 0 { "A" } else { "B" };
        catalog.rows.push(MappedResource {
            entry: ResourceEntry {
                path: format!("{group}/{name}"),
                group: group.into(),
                kind: ["Image", "image", "Font"][i % 3].into(),
                subgroup: ["É", "é", "Sun"][i % 7 % 3].into(),
                ..Default::default()
            },
            state: MappingState::File,
            locations: vec![],
            parent_issue: None,
            search: format!("id-{i:04}"),
            size: (i % 4 != 0).then_some((i % 11) as u64),
        });
    }
    let tree = DirectoryIndex::build(&catalog);
    let serialized = crate::resources::catalog::encode(&tree).unwrap();
    for key in [
        BrowserSortKey::Name,
        BrowserSortKey::Type,
        BrowserSortKey::Size,
    ] {
        for direction in [
            BrowserSortDirection::Ascending,
            BrowserSortDirection::Descending,
        ] {
            let sort = BrowserSort { key, direction };
            let find = |current, query| {
                tree.items(
                    &catalog,
                    current,
                    BrowserFilter {
                        query,
                        sort,
                        ..Default::default()
                    },
                )
            };
            assert_eq!(find("", "id-0001").len(), 1);
            assert!(tree.order.get(sort).is_none());

            // Compare both the first partial query and a later full query with
            // the original comparator, including exact duplicate display names.
            let mut expected: Vec<usize> = (0..catalog.rows.len()).collect();
            expected.sort_by(|&a, &b| {
                let (a_row, b_row) = (&catalog.rows[a], &catalog.rows[b]);
                let name = compare_text(&tree.paths[a].name, &tree.paths[b].name);
                match key {
                    BrowserSortKey::Name => sort.apply(name),
                    BrowserSortKey::Type => sort
                        .apply(
                            compare_text(&a_row.entry.kind, &b_row.entry.kind).then_with(|| {
                                compare_text(&a_row.entry.subgroup, &b_row.entry.subgroup)
                            }),
                        )
                        .then(name),
                    BrowserSortKey::Size => compare_size(a_row.size, b_row.size, sort).then(name),
                }
                .then(a.cmp(&b))
            });
            let rows = |folder: &str| {
                expected
                    .iter()
                    .copied()
                    .filter(|&i| is_descendant(&tree.paths[i].folder, folder))
                    .map(|i| BrowserItem {
                        target: BrowserTarget::Resource(i),
                        count: 1,
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(find("A", "ID-"), rows("A"));
            let first = tree.order.get(sort);
            assert_eq!(find("", "id-"), rows(""));
            if sort != BrowserSort::default() {
                assert!(Arc::ptr_eq(&first.unwrap(), &tree.order.get(sort).unwrap()));
            }
            assert_eq!(find("B", ""), rows("B"));
            assert_eq!(
                find("", "").iter().map(|row| row.count).collect::<Vec<_>>(),
                [384, 384]
            );
        }
    }
    assert_eq!(
        crate::resources::catalog::encode(&tree).unwrap(),
        serialized
    );
    let restored: DirectoryIndex = crate::resources::catalog::decode(&serialized).unwrap();
    assert_eq!(restored, tree);
    let size_desc = BrowserSort {
        key: BrowserSortKey::Size,
        direction: BrowserSortDirection::Descending,
    };
    assert!(tree.order.get(size_desc).is_some());
    assert!(restored.order.get(size_desc).is_none());
    assert!(
        DirectoryIndex::build(&catalog)
            .order
            .get(size_desc)
            .is_none()
    );
}

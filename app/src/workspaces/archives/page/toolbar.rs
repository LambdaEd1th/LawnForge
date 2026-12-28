use nsh_base::{SelectItem, SelectValue};
use nsh_core::prelude::*;

use super::{DOWNLOAD, Row, Selection, SelectionList, breadcrumb, browser, pak, ui};
use crate::{
    navigation::AppRoute,
    ui::{
        Palette,
        expressive::{self, Edge},
        file_menu, label,
        select::{SelectAppearance, select_control, select_trigger},
        studio,
    },
    workspaces::archives::{
        model::{Data, Kind, Scope},
        workspace::{Dialog, Tab, Workspace},
    },
};

pub(super) fn summary(
    state: Workspace,
    tab: Tab,
    p: Palette,
    compact: Memo<bool>,
    width: Signal<f32>,
    settings_focus: ElementRef,
) -> View {
    let pak = state.kind == Kind::Pak;
    let blocked = move || state.io.busy.get();
    // Reserve the full extraction caption when long translations can't fit
    // beside the folder and import controls in a single row.
    let icon_only = computed(move || width.get() < 504.0);
    browser::heading(p, "archive-summary")
        .child(when(
            move || !compact.get(),
            move || {
                dynamic(move || {
                    tab.doc.with(|doc| {
                        let (route, info) = match &doc.data {
                            Data::Pak(data) => (
                                AppRoute::Pak,
                                format!(
                                    "{} · {} · {} · {}",
                                    doc.format(),
                                    nsh_core::t!(
                                        "archive-file-count",
                                        count = pak::file_count(data)
                                    ),
                                    nsh_core::t!(
                                        "archive-folder-count",
                                        count = doc.catalog.directories.len()
                                    ),
                                    pak::format_bytes(doc.catalog.size)
                                ),
                            ),
                            Data::Dzip(draft) => (
                                AppRoute::Dzip,
                                format!(
                                    "{} · {} / {} {} · {}",
                                    nsh_core::t!("archive-file-count", count = draft.entries.len()),
                                    draft.loaded,
                                    draft.options.volumes,
                                    nsh_core::t!("studio-volumes"),
                                    ui::units(doc.catalog.size)
                                ),
                            ),
                        };
                        studio::identity(p, route, "archive-document-name", doc.name.clone(), info)
                            .flex_1()
                    })
                })
            },
        ))
        .child((!pak).then(|| {
            when(
                move || !compact.get(),
                move || {
                    dynamic(move || {
                        tab.doc.with(|doc| {
                            let bytes = doc.catalog.size;
                            let packed = doc.catalog.packed;
                            view()
                                .test_id("archive-compression")
                                .w(percentage(0.19))
                                .mr(px(10.0))
                                .gap(px(7.0))
                                .child(
                                    label(
                                        packed.map_or_else(
                                            || "待重建".into(),
                                            |amount| {
                                                format!(
                                                    "{} → {}",
                                                    ui::units(bytes),
                                                    ui::units(amount)
                                                )
                                            },
                                        ),
                                        12.0,
                                        530,
                                        p.muted,
                                    )
                                    .truncate(),
                                )
                                .child(packed.map(|size| {
                                    let max = size.max(bytes);
                                    view()
                                        .gap(px(4.0))
                                        .child(studio::meter(p, bytes, max, p.faint).h(px(5.0)))
                                        .child(studio::meter(p, size, max, p.accent).h(px(5.0)))
                                }))
                        })
                    })
                },
            )
        }))
        .child(dynamic(move || {
            let narrow = compact.get();
            let settings = studio::toggle(
                p,
                nsh_core::t!("studio-archive-settings"),
                ui::SETTINGS,
                move || !narrow && state.inspector.get() && tab.settings.shown.get(),
                move || {
                    tab.settings
                        .toggle(state, tab, width.get_untracked() < 900.0);
                    if tab.settings.shown.get_untracked() && state.inspector.get_untracked() {
                        after_answer(move || settings_focus.focus());
                    }
                },
            )
            .test_id("archive-quick-properties")
            .disabled(blocked);
            if narrow {
                return settings.size(px(40.0));
            }
            let tree = crate::ui::panels::toggle(
                p,
                "archive-toggle-folders",
                nsh_core::t!("studio-folders"),
                super::TREE,
                state.tree,
            );
            let details = studio::toggle(
                p,
                nsh_core::t!("desk-details"),
                crate::ui::panels::DETAILS,
                move || state.inspector.get() && !tab.settings.shown.get(),
                move || {
                    batch(|| {
                        let hide =
                            state.inspector.get_untracked() && !tab.settings.shown.get_untracked();
                        tab.settings.shown.set(false);
                        state.inspector.set(!hide);
                    })
                },
            )
            .test_id("archive-toggle-details");
            expressive::connected()
                .child(Edge::First.shape(tree, 36.0))
                .child(Edge::Middle.shape(details, 36.0))
                .child(Edge::Last.shape(settings, 36.0))
        }))
        .child(dynamic(move || {
            let small = icon_only.get();
            let title = nsh_core::t!("studio-import-files");
            let import = move || state.import(tab);
            let add = if small {
                studio::icon_action(p, title, file_menu::ADD, import).size(px(40.0))
            } else {
                studio::action(p, title, file_menu::ADD, false, import)
                    .style_when(move || compact.get(), |s| s.flex_1().px(px(5.0)))
            }
            .test_id("archive-add-files")
            .disabled(blocked);
            if !pak {
                return Edge::Single.shape(add, 40.0);
            }
            let folder = studio::icon_action(
                p,
                nsh_core::t!("studio-folder-new"),
                file_menu::FOLDER_ADD,
                move || state.show(Dialog::Folder(tab)),
            )
            .size(px(40.0))
            .test_id("archive-create-folder")
            .disabled(blocked);
            expressive::pair(folder, add, 40.0)
                .style_when(move || compact.get() && !small, |s| s.flex_1())
        }))
        .child(dynamic(move || {
            let label = if tab.selection.with(|s| !s.targets.is_empty()) {
                nsh_core::t!("studio-extract-selection")
            } else {
                nsh_core::t!("studio-extract-all")
            };
            studio::action(p, label, DOWNLOAD, true, move || state.extract(tab))
                .test_id("archive-extract")
                .disabled(blocked)
                .style_when(move || compact.get(), |s| s.flex_1().px(px(5.0)))
        }))
}

pub(super) fn list_header(
    state: Workspace,
    tab: Tab,
    p: Palette,
    narrow: Memo<bool>,
    choices: SelectionList<Row>,
) -> View {
    view()
        .test_id("archive-list-toolbar")
        .gap(px(8.0))
        .p(px(12.0))
        .min_w(px(0.0))
        .flex_shrink_0()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .min_w(px(0.0))
                .child(
                    studio::icon_action(
                        p,
                        nsh_core::t!("studio-up"),
                        "M12 20V4m-7 7 7-7 7 7",
                        move || tab.up(state.kind),
                    )
                    .test_id("archive-up")
                    .disabled(move || tab.directory.with(String::is_empty)),
                )
                .child(breadcrumb(state, tab, p))
                .child(choices.counter(p, move || narrow.get()))
                .child((state.kind == Kind::Dzip).then(|| {
                    browser::view_switch(
                        p,
                        tab.tiles,
                        ["archive-list-mode", "archive-grid-mode"],
                        move || tab.selection.update(Selection::clear_press),
                    )
                })),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    browser::search(
                        p,
                        nsh_core::t!("archive-search"),
                        tab.query,
                        move || {
                            tab.limit.set(state.kind.page_size());
                            tab.selection.set(Selection::default());
                        },
                        element_ref(),
                        |input| input,
                    )
                    .test_id("archive-search")
                    .flex_1(),
                )
                .child(scope_switch(state, tab, p, narrow)),
        )
}

fn scope_switch(state: Workspace, tab: Tab, p: Palette, narrow: Memo<bool>) -> View {
    let volumes = computed(move || {
        tab.doc.with(|doc| match &doc.data {
            Data::Dzip(draft) => draft.options.volumes,
            Data::Pak(_) => 0,
        })
    });
    view()
        .w(move || px(if narrow.get() { 117.0 } else { 172.0 }))
        .flex_shrink_0()
        .test_id("archive-scope")
        .child(dynamic(move || {
            let current = nsh_core::t!("studio-directory");
            let all = nsh_core::t!("studio-all-files");
            let mut items = vec![
                SelectItem::new("dir", current.clone()),
                SelectItem::new("all", all.clone()),
            ];
            if volumes.get() > 1 {
                items.extend(
                    (0..volumes.get())
                        .map(|i| SelectItem::new(i.to_string(), format!("Volume {i}"))),
                );
            }
            select_control(p)
                .accessibility_label(nsh_core::t!("studio-archive-scope"))
                .items(items)
                .value(move || match tab.scope.get() {
                    Scope::Directory => SelectValue::from("dir"),
                    Scope::Files => SelectValue::from("all"),
                    Scope::Volume(v) => SelectValue::from(v.to_string()),
                })
                .trigger(select_trigger(
                    p,
                    SelectAppearance::Form,
                    move || match tab.scope.get() {
                        Scope::Directory => current.clone().into(),
                        Scope::Files => all.clone().into(),
                        Scope::Volume(v) => format!("Volume {v}").into(),
                    },
                ))
                .on_change(move |value: &Option<SharedString>| {
                    let Some(value) = value else { return };
                    let scope = match value.as_ref() {
                        "dir" => Scope::Directory,
                        "all" => Scope::Files,
                        _ => {
                            let Ok(index) = value.parse() else { return };
                            Scope::Volume(index)
                        }
                    };
                    tab.set_scope(state.kind, scope)
                })
        }))
}

pub(super) fn largest(tab: Tab, doc: &super::Document, p: Palette) -> Option<View> {
    let mut files = doc
        .catalog
        .entries
        .iter()
        .filter(|entry| entry.kind == super::PakEntryKind::File)
        .collect::<Vec<_>>();
    if files.is_empty() {
        return None;
    }
    let by_size =
        |a: &&super::Row, b: &&super::Row| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path));
    if files.len() > 5 {
        files.select_nth_unstable_by(5, by_size);
        files.truncate(5);
    }
    files.sort_by(by_size);
    let largest = files[0].size;
    Some(
        view()
            .test_id("archive-largest")
            .gap(px(4.0))
            .child(studio::heading(p, studio::STATS, nsh_core::t!("studio-largest")).mb(px(6.0)))
            .children(files.into_iter().map(|file| {
                let target = file.target.clone();
                let directory = super::parent(&file.path).to_owned();
                let name = file.name();
                distribution_row(
                    p,
                    name,
                    ui::units(file.size),
                    file.size,
                    largest,
                    move || {
                        batch(|| {
                            tab.navigate(Kind::Pak, directory.clone());
                            tab.selection.set(Selection::one(target.clone()));
                            tab.pane.set(super::Pane::Inspector);
                        })
                    },
                )
                .tooltip(crate::ui::tooltip(file.path.clone()))
                .test_id("archive-largest-file")
            })),
    )
}

pub(super) fn volumes(tab: Tab, doc: &super::Document, p: Palette) -> Option<View> {
    let Data::Dzip(draft) = &doc.data else {
        return None;
    };
    if draft.options.volumes < 2 {
        return None;
    }
    let mut stats = std::collections::BTreeMap::new();
    for entry in draft.entries.iter() {
        let (count, size) = stats.entry(entry.volume).or_insert((0, 0_u64));
        *count += 1;
        *size = size.saturating_add(entry.size);
    }
    let largest = stats.values().map(|(_, bytes)| *bytes).max()?;
    Some(
        view()
            .test_id("archive-volumes")
            .gap(px(4.0))
            .my(px(10.0))
            .child(studio::heading(
                p,
                studio::STATS,
                nsh_core::t!("studio-volume-size"),
            ))
            .children(stats.into_iter().take(8).map(|(index, (count, size))| {
                distribution_row(
                    p,
                    &format!("Volume {index}"),
                    format!("{count} · {}", ui::units(size)),
                    size,
                    largest,
                    move || {
                        tab.query.set(String::new());
                        tab.set_scope(Kind::Dzip, Scope::Volume(index));
                    },
                )
                .test_id("archive-volume-filter")
            })),
    )
}

fn distribution_row(
    p: Palette,
    name: &str,
    detail: String,
    value: u64,
    largest: u64,
    choose: impl Fn() + 'static,
) -> View {
    crate::ui::button(
        format!("{} · {name}", nsh_core::t!("desk-properties")),
        choose,
    )
    .focusable(true)
    .min_w(px(0.0))
    .flex_col()
    .h(px(52.0))
    .gap(px(7.0))
    .px(px(9.0))
    .rounded(px(12.0))
    .hover(move |s| s.bg(rgb(p.background)))
    .child(
        view()
            .w_full()
            .flex_row()
            .gap(px(7.0))
            .items_center()
            .child(label(name.to_owned(), 13.0, 610, p.ink).flex_1().truncate())
            .child(label(detail, 12.0, 500, p.muted).flex_shrink_0()),
    )
    .child(studio::meter(p, value, largest, p.accent).h(px(6.0)))
}

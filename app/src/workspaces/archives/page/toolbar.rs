use lawnforge_handoff::ToolKind;
use nsh_base::{SelectItem, SelectValue};
use nsh_core::prelude::*;

use super::{DOWNLOAD, Row, Selection, SelectionList, breadcrumb, browser, pak, ui};
use crate::{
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
    let size = crate::ui::target_size(40.0);
    let emphasize_extract = computed(move || !super::emphasize_save(tab));
    let all = SharedString::from(nsh_core::t!("studio-extract-all"));
    let selected = SharedString::from(nsh_core::t!("studio-extract-selection"));
    let extract_width = studio::action_width(&all).max(studio::action_width(&selected));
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
                                ToolKind::Pak,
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
                                ToolKind::Dzip,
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
                                            || nsh_core::t!("archive.pending"),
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
                return settings.size(px(size));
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
            let side = crate::ui::target_size(36.0);
            expressive::connected()
                .child(Edge::First.shape(tree.size(px(side)), side))
                .child(Edge::Middle.shape(details.size(px(side)), side))
                .child(Edge::Last.shape(settings.size(px(side)), side))
        }))
        .child(dynamic(move || {
            let small = icon_only.get();
            let title = nsh_core::t!("studio-import-files");
            let import = move || state.import(tab);
            let add = if small {
                studio::icon_action(p, title, file_menu::ADD, import).size(px(size))
            } else {
                studio::action(p, title, file_menu::ADD, false, import)
                    .style_when(move || compact.get(), |s| s.flex_1().px(px(5.0)))
            }
            .test_id("archive-add-files")
            .h(px(size))
            .disabled(blocked);
            if !pak {
                return Edge::Single.shape(add, size);
            }
            let folder = studio::icon_action(
                p,
                nsh_core::t!("studio-folder-new"),
                file_menu::FOLDER_ADD,
                move || state.show(Dialog::Folder(tab)),
            )
            .size(px(size))
            .test_id("archive-create-folder")
            .disabled(blocked);
            expressive::pair(folder, add, size)
                .style_when(move || compact.get() && !small, |s| s.flex_1())
        }))
        .child(dynamic(move || {
            let label = if tab.selection.with(|s| !s.targets.is_empty()) {
                selected.clone()
            } else {
                all.clone()
            };
            studio::action(p, label, DOWNLOAD, emphasize_extract.get(), move || {
                state.extract(tab)
            })
            .test_id("archive-extract")
            .h(px(size))
            .rounded_full()
            .disabled(blocked)
            .style_when(move || !compact.get(), move |s| s.w(px(extract_width)))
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
                    // Keep the row height stable when the selection counter appears.
                    .size(px(crate::ui::target_size(36.0)))
                    .disabled(move || tab.directory.with(String::is_empty)),
                )
                .child(breadcrumb(state, tab, p))
                .child(choices.counter(p, move || narrow.get()))
                .child((state.kind == Kind::Dzip).then(|| {
                    browser::view_switch(
                        p,
                        tab.tiles,
                        ["archive-list-mode", "archive-grid-mode"],
                        move || tab.clicks.set(Default::default()),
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
                            tab.clicks.set(Default::default());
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

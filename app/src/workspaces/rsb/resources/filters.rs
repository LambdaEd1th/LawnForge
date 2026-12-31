//! Resource search, filters and display controls.
use super::*;

pub(super) fn resource_toolbar(
    tab: RsbTab,
    palette: Palette,
    counter: Option<SelectionList<BrowserItem>>,
    ready: Arc<CatalogView>,
    controls: ResourceControls,
    sheet: Option<Signal<bool>>,
) -> View {
    let compact = controls.compact.get();
    let editing = controls.editing;
    let filter_open = signal(false);

    let filtered = move || {
        [tab.group, tab.kind, tab.mapping]
            .iter()
            .any(|field| !field.with(String::is_empty))
    };
    let layout = view()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .flex_shrink_0()
        .child(browser::view_switch(
            palette,
            tab.grid,
            ["rsb-view-list", "rsb-view-grid"],
            move || tab.clicks.set(Default::default()),
        ))
        .child(sheet.map(|open| {
            view_switch_button(
                palette,
                nsh_core::t!("manifest.pane"),
                PANEL,
                move || open.get(),
                move || open.set(true),
            )
            .test_id("rsb-toggle-details")
        }));

    let settings =
        studio::surface(palette)
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .py(px(6.0))
            .px(px(9.0))
            .child(compact.then(|| {
                view_switch_button(
                    palette,
                    nsh_core::t!("studio-rsb-filters"),
                    studio::FILTER,
                    move || filter_open.get() || filtered(),
                    move || filter_open.update(|show| *show = !*show),
                )
                .test_id("rsb-toggle-filters")
            }))
            .child((!compact).then(|| {
                label(nsh_core::t!("studio-rsb-filters"), 13.0, 620, palette.ink).pl(px(5.0))
            }))
            .child((!compact).then(|| filters(tab, palette, &ready, false)))
            .child(view().flex_1().min_w(px(0.0)))
            .child(counter.map(|choices| choices.counter(palette, move || compact)))
            .child(layout)
            .child(compact.then(|| {
                view_switch_button(
                    palette,
                    nsh_core::t!("studio-rsb-edit"),
                    "M4 20l1-5L16 4l4 4L9 19l-5 1Zm10-14 4 4",
                    move || editing.get(),
                    move || editing.update(|edit| *edit = !*edit),
                )
                .test_id("rsb-toggle-editor-actions")
                .disabled(move || tab.export_cancel.with(Option::is_some))
                .tooltip(crate::ui::tooltip(nsh_core::t!("studio-rsb-edit")))
            }));
    view()
        .test_id("rsb-resource-toolbar")
        .flex_shrink_0()
        .gap(px(5.0))
        .child(settings)
        .child(compact.then(|| {
            when(move || filter_open.get(), {
                let catalog = ready.clone();
                move || {
                    studio::surface(palette)
                        .p(px(9.0))
                        .child(filters(tab, palette, &catalog, true))
                }
            })
        }))
}

fn filters(tab: RsbTab, palette: Palette, ready: &CatalogView, narrow: bool) -> View {
    let catalog = &ready.catalog;
    let groups = std::iter::once(SelectItem::new("", nsh_core::t!("manifest.all-groups")))
        .chain(catalog.groups.iter().map(|(group, count)| {
            let label = if group == rsb_tool::resources::UNLISTED_GROUP {
                nsh_core::t!("manifest.unlisted-group")
            } else {
                group.clone()
            };
            SelectItem::new(group.clone(), format!("{label} ({count})"))
        }))
        .collect();
    let kinds = std::iter::once(SelectItem::new("", nsh_core::t!("manifest.all-types")))
        .chain(
            catalog
                .kinds
                .iter()
                .cloned()
                .map(|kind| SelectItem::new(kind.clone(), kind)),
        )
        .collect();
    let states = [
        ("", nsh_core::t!("manifest.all-states"), catalog.rows.len()),
        ("mapped", nsh_core::t!("studio-rsb-mapped"), catalog.mapped),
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
            "unlisted",
            nsh_core::t!("studio-rsb-unlisted"),
            catalog.unlisted,
        ),
        (
            "program",
            nsh_core::t!("studio-rsb-program"),
            catalog.program,
        ),
    ]
    .into_iter()
    .map(|(value, title, count)| SelectItem::new(value, format!("{title} ({count})")))
    .collect();
    let select_width = move || {
        if narrow {
            ((window().width.0 - 68.0) / 3.0).clamp(82.0, 166.0)
        } else {
            172.0
        }
    };
    view()
        .flex_row()
        .flex_shrink_0()
        .min_h(px(34.0))
        .flex_wrap()
        .gap(px(6.0))
        .items_center()
        .child(filter(
            tab,
            palette,
            nsh_core::t!("desk-groups"),
            tab.group,
            groups,
            select_width,
        ))
        .child(filter(
            tab,
            palette,
            nsh_core::t!("manifest.resource-type"),
            tab.kind,
            kinds,
            select_width,
        ))
        .child(filter(
            tab,
            palette,
            nsh_core::t!("archive-mapping"),
            tab.mapping,
            states,
            select_width,
        ))
        .child(when(
            move || {
                [tab.group, tab.kind, tab.mapping, tab.query]
                    .into_iter()
                    .any(|field| !field.with(String::is_empty))
            },
            move || {
                resource_action(
                    palette,
                    nsh_core::t!("manifest.clear"),
                    palette.accent_text,
                    move || {
                        batch(|| {
                            for field in [tab.group, tab.kind, tab.mapping, tab.query] {
                                field.set(String::new());
                            }
                            reset_selection(tab);
                        })
                    },
                )
                .px(px(5.0))
                .h(px(30.0))
            },
        ))
}

fn view_switch_button(
    palette: Palette,
    title: String,
    glyph: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    run: impl Fn() + 'static,
) -> View {
    button(title, run)
        .size(|| {
            px(crate::ui::target_size(if window().width.0 < 380.0 {
                30.0
            } else {
                36.0
            }))
        })
        .rounded(px(12.0))
        .flex_shrink_0()
        .focusable(true)
        .border_1()
        .bg(move || {
            rgba(if selected() {
                palette.accent_soft << 8 | 0xff
            } else {
                0
            })
        })
        .border_color(move || {
            rgba(if selected() {
                palette.border << 8 | 0xff
            } else {
                0
            })
        })
        .hover(move |s| s.bg(rgb(palette.accent_soft)))
        .accessibility_state(move || AccessibilityState {
            pressed: Some(checked_state(selected())),
            ..Default::default()
        })
        .child(dynamic(move || {
            icon(
                glyph,
                if selected() {
                    palette.accent_text
                } else {
                    palette.muted
                },
                16.0,
            )
        }))
}

fn filter(
    tab: RsbTab,
    palette: Palette,
    title: String,
    value: Signal<String>,
    options: Vec<SelectItem>,
    max_w: impl Fn() -> f32 + 'static,
) -> SelectElement {
    let options = Prop::from(options);
    let caption = SharedString::from(title);
    let title = caption.clone();
    let trigger = select_trigger(palette, SelectAppearance::Form, move || {
        selected_title(&caption, value, options)
    })
    .h(px(34.0))
    .max_w(move || px(max_w()))
    .flex_shrink_0();
    select_with_items(
        searchable_select(palette).trigger(trigger),
        title,
        value,
        options,
        move || reset_selection(tab),
    )
}

pub(in crate::workspaces::rsb) fn resource_select(
    palette: Palette,
    title: String,
    value: Signal<String>,
    options: Vec<SelectItem>,
    changed: impl Fn() + 'static,
) -> SelectElement {
    let options = Prop::from(options);
    let caption = SharedString::from(title);
    let title = caption.clone();
    let trigger = select_trigger(palette, SelectAppearance::Compact, move || {
        selected_title(&caption, value, options)
    })
    .min_w(px(90.0));
    select_with_items(
        select_control(palette).trigger(trigger),
        title,
        value,
        options,
        changed,
    )
}

fn selected_title(
    title: &SharedString,
    value: Signal<String>,
    options: Prop<Vec<SelectItem>>,
) -> SharedString {
    let active = value.get();
    options.with(|items| {
        items
            .iter()
            .find(|item| item.value.as_ref() == active)
            .map_or_else(|| title.clone(), |item| item.title.clone())
    })
}

fn select_with_items(
    control: SelectElement,
    title: SharedString,
    value: Signal<String>,
    options: Prop<Vec<SelectItem>>,
    changed: impl Fn() + 'static,
) -> SelectElement {
    control
        .accessibility_label(Some(title))
        .items(options)
        .value(move || SelectValue::from(value.get()))
        .on_change(move |next: &Option<SharedString>| {
            batch(|| {
                value.set(next.as_ref().map_or_else(String::new, ToString::to_string));
                changed();
            });
        })
}

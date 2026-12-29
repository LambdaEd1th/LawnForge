//! Loaded SoundBank browser. Keep the scroll/selection model virtualized;
//! its header, search and sort controls stay put while the rows scroll.
use super::*;
use crate::{ui::file_menu, workspaces::archive_browser::entry};
use nsh_base::ContextMenuEvents;

const SEARCH: &str = "M21 21l-4.35-4.35 M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0";
const ROW_HEIGHT: f32 = 56.0;

pub(super) fn list(
    state: Workspace,
    tab: Tab,
    section: BrowserSection,
    palette: Palette,
    phone: Memo<bool>,
) -> View {
    let found = computed(move || {
        visible_rows(
            &tab.index.get(),
            section,
            &tab.query.get(),
            tab.sort.get(),
            tab.page.get(),
        )
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .child(header(tab, section, palette, phone))
        .child(when(
            move || found.with(|(rows, _)| !rows.is_empty()),
            move || {
                view().flex_1().min_h(px(0.0)).p(px(6.0)).child(live_rows(
                    move || found.with(|(rows, _)| rows.len()),
                    ROW_HEIGHT,
                    move |i| {
                        found
                            .with(|(rows, _)| rows.get(i).cloned())
                            .map_or_else(view, |row| item(state, tab, palette, row, phone.get()))
                    },
                ))
            },
        ))
        .child(when(
            move || found.with(|(rows, _)| rows.is_empty()),
            move || {
                view()
                    .test_id("bnk-no-matches")
                    .flex_1()
                    .min_h(px(0.0))
                    .items_center()
                    .justify_center()
                    .gap(px(7.0))
                    .p(px(24.0))
                    .child(glyph(SEARCH, palette.accent_text, 26.0))
                    .child(label(
                        nsh_core::t!("desk-no-results"),
                        14.0,
                        620,
                        palette.muted,
                    ))
                    .child(
                        label(
                            nsh_core::t!("common.clear-search"),
                            11.0,
                            400,
                            palette.faint,
                        )
                        .max_w(px(220.0))
                        .line_height(px(12.0))
                        .text_center(),
                    )
            },
        ))
        .child(when(
            move || found.with(|(_, total)| *total > ROW_PAGE_SIZE),
            move || {
                let count = move || found.with(|(_, total)| total.div_ceil(ROW_PAGE_SIZE));
                let arrow = move |forward: bool| {
                    button(
                        if forward {
                            nsh_core::t!("common.next")
                        } else {
                            nsh_core::t!("common.previous")
                        },
                        move || {
                            tab.clicks.set(Default::default());
                            tab.page.update(|page| {
                                *page = if forward {
                                    (*page + 1).min(count().saturating_sub(1))
                                } else {
                                    page.saturating_sub(1)
                                }
                            });
                        },
                    )
                    .focusable(true)
                    .w(px(34.0))
                    .h(px(34.0))
                    .rounded(px(12.0))
                    .disabled(move || {
                        if forward {
                            tab.page.get() + 1 >= count()
                        } else {
                            tab.page.get() == 0
                        }
                    })
                    .disabled_style(|s| s.opacity(0.42))
                    .child(glyph(
                        if forward { NEXT } else { "m15 18-6-6 6-6" },
                        palette.ink,
                        13.0,
                    ))
                };
                view()
                    .test_id("bnk-pagination")
                    .h(px(39.0))
                    .flex_shrink_0()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    .child(arrow(false))
                    .child(dynamic(move || {
                        label(
                            nsh_core::t!(
                                "common.page",
                                page = tab.page.get() + 1,
                                pages = count(),
                                count = found.with(|(_, total)| *total)
                            ),
                            11.0,
                            400,
                            palette.faint,
                        )
                    }))
                    .child(arrow(true))
            },
        ))
}

fn header(tab: Tab, section: BrowserSection, palette: Palette, phone: Memo<bool>) -> View {
    view()
        .test_id("bnk-list-heading")
        .flex_shrink_0()
        .style_when(move || !phone.get(), |v| v.flex_row().items_center())
        .px(px(12.0))
        .py(px(12.0))
        .gap(px(10.0))
        .child(studio::heading(
            palette,
            section_icon(section),
            nsh_core::t!(section.label_key()),
        ))
        .child(
            view()
                .style_when(move || !phone.get(), |v| v.flex_1())
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(search(tab, palette))
                .child(
                    view()
                        .test_id("bnk-sort-controls")
                        .role(AccessibilityRole::Group)
                        .label(nsh_core::t!("common.sort"))
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .p(px(2.0))
                        .gap(px(2.0))
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.control))
                        .children(
                            [
                                ("archive-name", BrowserSortKey::Name),
                                ("archive-type", BrowserSortKey::Type),
                                ("archive-size", BrowserSortKey::Size),
                            ]
                            .map(|(name, key)| sort_control(tab, palette, name, key)),
                        ),
                ),
        )
}

fn search(tab: Tab, palette: Palette) -> View {
    let query = form::bound_input(palette, nsh_core::t!("bnk.search"), tab.query, move || {
        tab.clicks.set(Default::default());
        tab.page.set(0)
    })
    .test_id("bnk-search");
    form::search_box(palette, element_ref(), query)
        .test_id("bnk-search-shell")
        .flex_1()
}

fn sort_control(
    tab: Tab,
    palette: Palette,
    name_key: &'static str,
    key: BrowserSortKey,
) -> impl IntoElement {
    let name = nsh_core::t!(name_key);
    let active = move || tab.sort.get().key == key;
    let ink = move || {
        rgb(if active() {
            palette.accent_text
        } else {
            palette.faint
        })
    };
    let hint = move || {
        let name = nsh_core::t!(name_key);
        let order = if tab.sort.get().aria_value(key) == "ascending" {
            nsh_core::t!("common.descending")
        } else {
            nsh_core::t!("common.ascending")
        };
        SharedString::from(nsh_core::t!("common.sort-by", name = name, order = order))
    };
    let focus = element_ref();
    let control = nsh_base::toggle()
        .element_ref(&focus)
        .pressed(active)
        .accessibility_label(name.clone())
        .on_change(move |_: &bool| {
            focus.focus();
            batch(|| {
                tab.clicks.set(Default::default());
                tab.sort.update(|sort| *sort = sort.toggled(key));
                tab.page.set(0);
            })
        })
        .test_id("bnk-sort")
        .group()
        .cursor(Cursor::Pointer)
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(34.0))
        .px(px(5.0))
        .gap(px(3.0))
        .rounded(px(11.0))
        .bg(move || {
            if active() {
                rgb(palette.accent_soft).alpha(1.0)
            } else {
                rgba(0)
            }
        })
        .hover(move |s| {
            s.bg(if active() {
                rgb(palette.accent_soft).alpha(1.0)
            } else {
                rgb(palette.surface)
            })
        })
        .transition_colors()
        .duration(120.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .focus_visible(move |s| {
            s.outline(px(2.0))
                .outline_offset(px(1.0))
                .outline_color(rgb(palette.focus()))
        })
        .child(
            label(name, 12.0, 600, palette.faint)
                .text_color(ink)
                .number_of_lines(1)
                .group_hover(move |s| {
                    s.text_color(if active() {
                        rgb(palette.accent_text)
                    } else {
                        rgb(palette.ink)
                    })
                }),
        )
        .child(
            text(move || SharedString::from(tab.sort.get().indicator(key)))
                .text_color(ink)
                .text_size(px(12.0))
                .font_weight(FontWeight(760))
                .w(px(9.0))
                .text_center()
                .opacity(move || if active() { 1.0_f32 } else { 0.42 })
                .accessibility_elements_hidden(true),
        );
    view().tooltip(crate::ui::tooltip(hint)).child(control)
}

fn item(state: Workspace, tab: Tab, palette: Palette, row: RowModel, phone: bool) -> View {
    let selection = row.selection;
    let current = move || tab.selection.get() == selection;
    let path = match row.glyph {
        "audio" => AUDIO,
        "hierarchy" => TREE,
        _ => CHUNKS,
    };
    let focus = element_ref();
    let open = move || {
        if let Some(media) = tab.media(selection) {
            state.open_media(tab, media);
        }
    };
    let row = view()
        .role(AccessibilityRole::Button)
        .label(row.title.clone())
        .cursor(Cursor::Pointer)
        .focus_visible(move |s| {
            s.outline(px(2.0))
                .outline_color(rgb(palette.accent_text))
                .outline_offset(px(-2.0))
        })
        .active(|s| s.opacity(0.84))
        .on_press_down(move |event: &PressEvent| {
            tab.clicks.update(|clicks| clicks.begin(selection, event));
        })
        .on_press(move |event: &PressEvent| {
            // Leave search before opening a media row so its filter survives the handoff.
            focus.focus();
            let mut activate = false;
            tab.clicks
                .update(|clicks| activate = clicks.press(&selection, event.clicks));
            tab.selection.set(selection);
            if activate {
                open();
            }
        })
        .on_key_down(move |event: &KeyEvent| {
            if !event.repeat && event.key.as_str() == "Enter" {
                tab.clicks.set(Default::default());
                tab.selection.set(selection);
                open();
            }
        })
        .element_ref(&focus)
        .test_id("bnk-row")
        .focusable(true)
        .w_full()
        .min_w(px(0.0))
        .h(px(ROW_HEIGHT))
        .flex_row()
        .items_center()
        .justify_start()
        .group()
        .gap(px(9.0))
        .px(px(8.0))
        .py(px(5.0))
        .rounded(px(13.0))
        .border_1()
        .border_color(move || {
            if current() {
                rgb(mix(palette.border, palette.accent, 24)).alpha(1.0)
            } else {
                rgba(0)
            }
        })
        .bg(move || {
            if current() {
                rgb(palette.accent_soft).alpha(1.0)
            } else {
                rgba(0)
            }
        })
        // Read the selection in the style binding. Reading it while building
        // the row would unmount its menu as soon as a right-click selects it.
        .hover(move |s| {
            s.bg(move || {
                rgb(if current() {
                    palette.accent_soft
                } else {
                    palette.control
                })
            })
        })
        .transition_colors()
        .duration(120.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .child(
            view()
                .test_id("bnk-row-icon")
                .w(px(36.0))
                .h(px(36.0))
                .flex_shrink_0()
                .rounded(px(12.0))
                .bg(rgb(palette.control))
                .items_center()
                .justify_center()
                .child(glyph(path, palette.accent_text, 14.0)),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(
                    label(row.title, 14.0, 620, palette.muted)
                        .text_color(move || {
                            rgb(if current() {
                                palette.ink
                            } else {
                                palette.muted
                            })
                        })
                        .group_hover(move |s| s.text_color(rgb(palette.ink)))
                        .truncate(),
                )
                .child(
                    label(
                        format!("{} · {}", row.type_label, row.detail),
                        11.0,
                        400,
                        palette.faint,
                    )
                    .truncate(),
                ),
        )
        .child((!phone).then(|| {
            label(row.meta, 11.0, 400, palette.faint)
                .test_id("bnk-row-meta")
                .font_family("monospace")
                .line_height(px(15.0))
                .flex_shrink_0()
                .number_of_lines(1)
        }));
    let Some(media) = tab.media(selection) else {
        return row;
    };
    if media.action == lawnforge_handoff::EntryAction::Archive
        || media.data_chunk.is_none()
        || media.size == 0
    {
        return row;
    }
    let menu = file_menu::context(palette)
        .trigger(row)
        .disabled(move || state.io.busy.get())
        .on_open_change(move |event: &ContextMenuEvents| {
            if matches!(event, ContextMenuEvents::OpenChange(true, _)) {
                tab.clicks.set(Default::default());
                tab.selection.set(selection);
            }
        });
    let menu = entry::menu(
        menu,
        palette,
        media.action,
        move || state.io.busy.get(),
        move |mode| {
            if let Some(media) = tab.media(selection) {
                state.open_media_as(tab, media, mode);
            }
        },
    );
    view().w_full().h(px(ROW_HEIGHT)).child(menu)
}

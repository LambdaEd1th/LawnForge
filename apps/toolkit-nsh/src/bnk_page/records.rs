//! Loaded SoundBank browser. Keep the scroll/selection model virtualized;
//! its header, search and sort controls stay put while the rows scroll.
use super::*;

const SEARCH: &str = "M21 21l-4.35-4.35 M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0";
const ROW_HEIGHT: f32 = 45.0;

pub(super) fn list(tab: Tab, section: BrowserSection, palette: Palette, phone: bool) -> View {
    let found = computed(move || {
        visible_rows(
            &tab.doc.get(),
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
                            .map_or_else(view, |row| item(tab, palette, row, phone))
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
                    .child(label("没有匹配项", 10.0, 700, palette.muted))
                    .child(
                        label("尝试清除搜索文本或切换分类。", 8.0, 400, palette.faint)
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
                    button(if forward { "下一页" } else { "上一页" }, move || {
                        tab.page.update(|page| {
                            *page = if forward {
                                (*page + 1).min(count().saturating_sub(1))
                            } else {
                                page.saturating_sub(1)
                            }
                        });
                    })
                    .focusable(true)
                    .w(px(27.0))
                    .h(px(27.0))
                    .rounded(px(9.0))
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
                            format!(
                                "第 {} / {} 页 · {} 项",
                                tab.page.get() + 1,
                                count(),
                                found.with(|(_, total)| *total)
                            ),
                            8.0,
                            400,
                            palette.faint,
                        )
                    }))
                    .child(arrow(true))
            },
        ))
}

fn header(tab: Tab, section: BrowserSection, palette: Palette, phone: bool) -> View {
    view()
        .test_id("bnk-list-heading")
        .flex_shrink_0()
        .when(!phone, |v| v.flex_row().items_center())
        .h(px(if phone { 94.0 } else { 55.0 }))
        .px(px(12.0))
        .py(px(10.0))
        .gap(px(10.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            view()
                .flex_shrink_0()
                .gap(px(3.0))
                .child(
                    label("BROWSER", 8.0, 850, palette.accent_text)
                        .line_height(px(9.0))
                        .letter_spacing(px(1.28)),
                )
                .child(
                    label(section.label(), 13.0, 800, palette.ink)
                        .line_height(px(19.0))
                        .number_of_lines(1),
                ),
        )
        .child(
            view()
                .when(!phone, |v| v.flex_1())
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(search(tab, palette))
                .child(
                    view()
                        .test_id("bnk-sort-controls")
                        .role(AccessibilityRole::Group)
                        .label("列表排序")
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .p(px(2.0))
                        .gap(px(2.0))
                        .rounded(px(10.0))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.control))
                        .children(
                            [
                                ("名称", BrowserSortKey::Name),
                                ("类型", BrowserSortKey::Type),
                                ("大小", BrowserSortKey::Size),
                            ]
                            .map(|(name, key)| sort_control(tab, palette, name, key)),
                        ),
                ),
        )
}

fn search(tab: Tab, palette: Palette) -> View {
    let field = element_ref();
    let focus = signal(false);
    view()
        .test_id("bnk-search-shell")
        .role(AccessibilityRole::Group)
        .focusable(false)
        .on_press(move || field.focus())
        .flex_1()
        .min_w(px(0.0))
        .h(px(32.0))
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .px(px(9.0))
        .rounded(px(11.0))
        .border_1()
        .border_color(move || {
            rgb(if focus.get() {
                palette.accent
            } else {
                palette.border
            })
        })
        .bg(rgb(palette.control))
        .style_with(move |s| {
            if focus.get() {
                s.shadow(vec![BoxShadow {
                    spread: px(1.0),
                    color: rgb(palette.accent).into(),
                    ..Default::default()
                }])
            } else {
                s
            }
        })
        .child(glyph(SEARCH, palette.faint, 14.0))
        .child(
            input_field(
                palette,
                "搜索 ID、类型或块…",
                tab.query,
                move || tab.page.set(0),
            )
            .element_ref(&field)
            .on_focus(move || focus.set(true))
            .on_blur(move || focus.set(false))
            .flex_1()
            .h(px(11.0))
            .px(px(10.0))
            .border(px(0.0))
            .rounded(px(0.0))
            .bg(rgba(0))
            .text_size(px(9.0))
            .focus_visible(|s| s.outline(px(0.0)))
            .test_id("bnk-search"),
        )
}

fn sort_control(
    tab: Tab,
    palette: Palette,
    name: &'static str,
    key: BrowserSortKey,
) -> impl IntoElement {
    let active = move || tab.sort.get().key == key;
    let ink = move || {
        rgb(if active() {
            palette.accent_text
        } else {
            palette.faint
        })
    };
    let hint = dynamic(move || {
        let order = if tab.sort.get().aria_value(key) == "ascending" {
            "倒序"
        } else {
            "正序"
        };
        label(format!("按{name}{order}排列"), 11.0, 600, palette.ink)
    });
    let focus = element_ref();
    let control = nsh_base::toggle()
        .element_ref(&focus)
        .pressed(active)
        .accessibility_label(name)
        .on_change(move |_: &bool| {
            focus.focus();
            batch(|| {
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
        .h(px(26.0))
        .px(px(5.0))
        .gap(px(3.0))
        .rounded(px(7.0))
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
                rgb(palette.surface).alpha(0.76)
            })
        })
        .transition_colors()
        .duration(120.0)
        .focus_visible(move |s| {
            s.outline(px(2.0))
                .outline_offset(px(1.0))
                .outline_color(rgb(palette.accent).alpha(0.52))
        })
        .child(
            label(name, 8.0, 760, palette.faint)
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
                .text_size(px(8.0))
                .font_weight(FontWeight(760))
                .w(px(9.0))
                .text_center()
                .opacity(move || if active() { 1.0_f32 } else { 0.42 })
                .accessibility_elements_hidden(true),
        );
    view()
        .tooltip(nsh_base::tooltip().child(hint))
        .child(control)
}

fn item(tab: Tab, palette: Palette, row: RowModel, phone: bool) -> View {
    let selection = row.selection;
    let current = move || tab.selection.get() == selection;
    let path = match row.glyph {
        "audio" => AUDIO,
        "hierarchy" => TREE,
        _ => CHUNKS,
    };
    let focus = element_ref();
    button(row.title.clone(), move || {
        // Activating the record leaves search: subsequent typing must not
        // silently change the filter or leave the search outline painted.
        focus.focus();
        tab.selection.set(selection);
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
            rgb(mixed(palette.border, palette.accent, 24)).alpha(1.0)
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
    .hover(move |s| {
        s.bg(rgb(if current() {
            palette.accent_soft
        } else {
            palette.control
        }))
    })
    .transition_colors()
    .duration(120.0)
    .child(
        view()
            .test_id("bnk-row-icon")
            .w(px(29.0))
            .h(px(29.0))
            .flex_shrink_0()
            .rounded(px(9.0))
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
                label(row.title, 9.0, 760, palette.muted)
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
                    8.0,
                    400,
                    palette.faint,
                )
                .truncate(),
            ),
    )
    .child((!phone).then(|| {
        label(row.meta, 8.0, 400, palette.faint)
            .test_id("bnk-row-meta")
            .font_family("monospace")
            .line_height(px(9.0))
            .flex_shrink_0()
            .number_of_lines(1)
    }))
}

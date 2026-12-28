//! Search the local tool registry. Only the selected route leaves this dialog.
use lawnforge_handoff::ToolKind;
use nsh_base::input;
use nsh_core::{LiveRegion, keymap::When, prelude::*};

use super::{Shell, available};
use crate::{
    home::tool_badge,
    i18n::I18n,
    tool_registry::{TOOLS, ToolDescriptor},
    ui::{Palette, button, icon, icons, label},
};

pub(super) fn bind_shortcut(shell: Shell) {
    on_key(crate::ui::dialog::SEARCH_SHORTCUT, move |_| {
        shell.search.show(shell, false)
    });
}

fn matches(lang: I18n, query: &str) -> Vec<ToolDescriptor> {
    let query = query.trim().trim_start_matches('.').to_lowercase();
    // Pasted names and compound extensions follow the same rules as
    // archive handoffs. This only inspects the query text, never the file.
    let inferred = ToolKind::from_path(&format!(".{query}")).map(crate::navigation::AppRoute::from);
    let mut found = Vec::new();
    for tool in TOOLS.into_iter().filter(|tool| available(tool.route)) {
        let name = tool.label.to_lowercase();
        let rank = if query.is_empty()
            || tool.slug == query
            || name == query
            || inferred == Some(tool.route)
        {
            0
        } else if name.starts_with(&query) || tool.slug.starts_with(&query) {
            1
        } else if tool.tags.iter().any(|t| t.eq_ignore_ascii_case(&query)) {
            2
        } else {
            let terms = format!(
                "{} {} {} {} {} {} {}",
                tool.slug,
                tool.library,
                name,
                tool.tags.join(" "),
                lang.t(tool.family.key()),
                lang.t(&format!("tool-{}-summary", tool.slug)),
                lang.t(&format!("tool-{}-description", tool.slug))
            )
            .to_lowercase();
            if !query.split_whitespace().all(|term| terms.contains(term)) {
                continue;
            }
            3
        };
        found.push((rank, tool));
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, tool)| tool).collect()
}

/// The text field owns arrow keys only while focused. Tab and Escape
/// remain under the modal’s control. Wrap the selection at both ends.
pub(super) fn navigate_list(
    focused: Signal<bool>,
    selected: Signal<usize>,
    list: ElementRef,
    offset: Signal<f32>,
    list_height: impl Fn() -> f32 + Copy + 'static,
    count: impl Fn() -> usize + Copy + 'static,
    row: f32,
) {
    effect(move || {
        if !focused.get() {
            return;
        }
        for direction in ["up", "down"] {
            on_key_with(
                direction,
                KeyOptions {
                    when: When::Always,
                    repeat: true,
                    for_focus: true,
                    ..Default::default()
                },
                move |_| {
                    let n = count();
                    if n == 0 {
                        return;
                    }
                    let index = selected.get_untracked().min(n - 1);
                    let next = if direction == "up" {
                        (index + n - 1) % n
                    } else {
                        (index + 1) % n
                    };
                    selected.set(next);
                    let y = next as f32 * row;
                    let current = offset.get_untracked();
                    let visible = current.clamp(y + row - list_height().max(row), y).max(0.0);
                    if current != visible {
                        list.scroll_to(point(px(0.0), px(visible)), false);
                    }
                },
            );
        }
    });
}

const ROW: f32 = 60.0;

pub(super) fn panel(shell: Shell, p: Palette, lang: I18n) -> Dialog {
    let search = shell.search;
    let query = signal(String::new());
    let selected = signal(0usize);
    let results = computed(move || matches(lang, &query.get()));
    let list = element_ref();
    let rows = TOOLS.map(|_| element_ref());
    let offset = signal(0.0_f32);
    let list_height = move || (window().height.0 - 194.0).clamp(ROW, ROW * 6.0);
    let open = move |tool: ToolDescriptor| {
        search.visible.set(false);
        shell.open(tool.route);
    };
    let focused = signal(false);
    navigate_list(
        focused,
        selected,
        list,
        offset,
        list_height,
        move || results.get_untracked().len(),
        ROW,
    );
    search.dialog(lang.t("tools-search")).child(
        view()
            .test_id("lawnforge-search")
            .w_full()
            .max_w(px(560.0))
            .max_h_full()
            .rounded(px(28.0))
            .p(px(12.0))
            .bg(rgb(p.tool_surface()))
            .shadow(crate::ui::workspace::document_shadow(p.dark))
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .flex_shrink_0()
                    .gap(px(10.0))
                    .pl(px(12.0))
                    .pr(px(6.0))
                    .h(px(50.0))
                    .child(icon(icons::SEARCH, p.accent_text, 23.0))
                    .child(
                        input()
                            .test_id("lawnforge-search-input")
                            .auto_focus(true)
                            .auto_capitalize(AutoCapitalize::None)
                            .auto_correct(false)
                            .submit_behavior(SubmitBehavior::Submit)
                            .accessibility_controls(Some(list))
                            .accessibility_active_descendant(move || {
                                let index = selected.get();
                                results.get().get(index).map(|_| rows[index])
                            })
                            .on_focus(move || focused.set(true))
                            .on_blur(move || focused.set(false))
                            .label(lang.t("tools-search"))
                            .placeholder(lang.t("tools-query"))
                            .value(move || query.get())
                            .on_change(move |value: &str| {
                                batch(|| {
                                    selected.set(0);
                                    query.set(value.to_owned());
                                });
                                list.scroll_to(point(px(0.0), px(0.0)), false);
                            })
                            .on_submit(move |_: &str| {
                                if let Some(tool) =
                                    results.get_untracked().get(selected.get_untracked())
                                {
                                    open(*tool);
                                }
                            })
                            .flex_1()
                            .min_w(px(0.0))
                            .h(px(44.0))
                            .border(px(0.0))
                            .rounded(px(0.0))
                            .px(px(0.0))
                            .bg(rgba(0))
                            .text_size(px(16.0))
                            .text_color(rgb(p.ink)),
                    )
                    .child(
                        button(lang.t("tools-close"), move || search.dismiss())
                            .test_id("lawnforge-search-close")
                            .size(px(38.0))
                            .rounded_full()
                            .bg(rgb(p.control))
                            .hover(move |s| s.bg(rgb(p.control_hover)))
                            .child(icon(icons::CLOSE, p.muted, 19.0)),
                    ),
            )
            .child(view().h(px(1.0)).bg(rgb(p.border)))
            .child(
                scroll()
                    .element_ref(&list)
                    .role(AccessibilityRole::Listbox)
                    .label(lang.t("tools-search"))
                    .test_id("lawnforge-search-list")
                    .h(move || {
                        px(list_height().min((results.get().len() as f32 * ROW).max(ROW * 2.0)))
                    })
                    .min_h(px(0.0))
                    .on_scroll(move |event: &ScrollEvent| offset.set(event.offset.y.0.max(0.0)))
                    .child(dynamic(move || {
                        let items = results.get();
                        if items.is_empty() {
                            return view()
                                .items_center()
                                .justify_center()
                                .h(px(2.0 * ROW))
                                .gap(px(6.0))
                                .accessibility_live_region(|| LiveRegion::Polite)
                                .child(label(lang.t("tools-no-results"), 16.0, 600, p.ink))
                                .child(label(lang.t("tools-search-tip"), 13.0, 400, p.muted));
                        }
                        view().children(items.into_iter().enumerate().map(|(index, tool)| {
                            let active = move || selected.get() == index;
                            button(tool.label, move || open(tool))
                                .role(AccessibilityRole::Option)
                                .element_ref(&rows[index])
                                .focusable(false)
                                .accessibility_state(move || AccessibilityState {
                                    selected: active(),
                                    ..Default::default()
                                })
                                .test_id(&format!("lawnforge-search-{}", tool.slug))
                                .justify_start()
                                .h(px(ROW))
                                .px(px(12.0))
                                .gap(px(12.0))
                                .rounded(px(16.0))
                                .flex_shrink_0()
                                .bg(move || {
                                    if active() {
                                        rgb(p.accent_soft)
                                    } else {
                                        rgba(0)
                                    }
                                })
                                .hover(move |s| s.bg(rgb(p.control)))
                                .child(tool_badge(p, tool, 38.0))
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .gap(px(2.0))
                                        .child(label(tool.label, 15.0, 600, p.ink))
                                        .child(
                                            label(
                                                lang.t(&format!("tool-{}-summary", tool.slug)),
                                                12.0,
                                                400,
                                                p.muted,
                                            )
                                            .text_color(move || {
                                                rgb(if active() { p.on_soft } else { p.muted })
                                            })
                                            .truncate(),
                                        ),
                                )
                                .child(
                                    icon(icons::ARROW, p.on_soft, 18.0)
                                        .opacity(move || if active() { 1.0_f32 } else { 0.0 }),
                                )
                        }))
                    })),
            ),
    )
}

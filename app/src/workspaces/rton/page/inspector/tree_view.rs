//! Keep the projected NSH tree mounted while individual branches change.

use nsh_base::{SelectValue, TreeEntry, tree};
use nsh_core::{element::ImageSrc, prelude::*};
use rton_editor_core::ValueRow;

use super::{INDEX_ROW_HEIGHT, Palette, Target, button, label, tree_projection};
use crate::workspaces::rton::MONO_FONT_FAMILY;

pub(super) fn rows(target: Target, projection: Memo<tree_projection::Projection>) -> View {
    let index = target.tab.index;
    let inspector = target.tab.inspector;
    let palette = target.palette;
    view()
        .test_id("rton-index-tree-card")
        .rounded(px(16.0))
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .accessibility_state(move || AccessibilityState {
            busy: inspector.tree_pending.get(),
            ..Default::default()
        })
        .child(dynamic(move || {
            inspector.tree_error.get().map(|error| {
                label(error, 11.0, 550, palette.error)
                    .px(px(8.0))
                    .pt(px(6.0))
                    .test_id("rton-index-tree-error")
            })
        }))
        .child(
            tree()
                .items(move || projection.with(|projection| projection.items.clone()))
                .expanded(move || Some(projection.with(|projection| projection.expanded.clone())))
                .selected(move || SelectValue::from(inspector.selected_path.get()))
                .on_expand(move |id: &SharedString| target.set_expanded(id, true))
                .on_collapse(move |id: &SharedString| target.set_expanded(id, false))
                .on_selected_change(move |id: &SharedString| {
                    inspector.selected_path.set(id.to_string());
                })
                .on_action(move |id: &SharedString| target.locate(id.to_string()))
                .render_item(move |entry: &TreeEntry| {
                    let id = entry.id.clone();
                    // Equal TreeEntries and row memos keep the focused controls
                    // attached when an expansion response adds sibling rows.
                    let row = computed(move || projection.with(|tree| tree.rows.get(&id).cloned()));
                    dynamic(move || row.get().map_or_else(view, |row| tree_row(target, row)))
                })
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .accessibility_label(nsh_core::t!("studio-outline"))
                .list_style(|style| style.px(px(2.0)).py(px(6.0)))
                .item_class("h-9 shrink-0 focus-visible:outline-2 focus-visible:-outline-offset-2")
                .test_id("rton-index-rows"),
        )
        .child(when(
            move || index.with(|value| value.as_ref().is_some_and(|i| i.rows.truncated)),
            move || {
                label(
                    target.i18n.t("value-tree-truncated"),
                    11.0,
                    550,
                    palette.muted,
                )
                .px(px(8.0))
                .py(px(6.0))
                .test_id("rton-index-truncated")
            },
        ))
}

fn tree_row(target: Target, row: ValueRow) -> View {
    let palette = target.palette;
    let inspector = target.tab.inspector;
    let disclosure_width = 26.0;
    let container = row.child_count > 0;
    let indent = row.depth.min(8) as f32 * 14.0;
    let path = SharedString::from(row.path);
    let selection_path = path.clone();
    let disclosure_path = path.clone();
    let selected = computed(move || {
        inspector
            .selected_path
            .with(|s| s.as_str() == selection_path.as_str())
    });
    let expanded = computed(move || {
        inspector
            .expanded
            .with(|ids| ids.contains(disclosure_path.as_str()))
    });
    let title = if path.as_str() == "$" {
        "$".to_owned()
    } else {
        row.label
    };
    let action = element_ref();
    view()
        .test_id("rton-index-row")
        // Let the independent disclosure/path buttons handle their presses.
        // Presses in the gap must not trigger Tree's default folder toggle.
        .role(AccessibilityRole::Group)
        .focusable(false)
        .on_press(|| {})
        .relative()
        .w_full()
        .min_w(px(0.0))
        .overflow_hidden()
        .flex_row()
        .items_center()
        .h(px(INDEX_ROW_HEIGHT))
        .pl(px(indent + 2.0))
        .pr(px(4.0))
        .gap(px(3.0))
        .rounded(px(10.0))
        .bg(move || {
            if selected.get() {
                rgb(palette.accent_soft)
            } else {
                rgba(0)
            }
        })
        .hover(move |style| {
            style.bg(move || {
                if selected.get() {
                    rgb(palette.accent_soft)
                } else {
                    rgb(palette.control_hover)
                }
            })
        })
        .child((row.depth > 0).then(|| {
            view()
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(indent - 8.0))
                .w(px(1.0))
                .pointer_events(PointerEvents::None)
                .bg(rgb(palette.border).alpha(0.78))
        }))
        .child(if container {
            let toggle = path.clone();
            let disclosure = element_ref();
            button(path.clone(), move || {
                disclosure.focus();
                target.tab.toggle_inspector_path(toggle.to_string());
            })
            .test_id("rton-index-disclosure")
            .element_ref(&disclosure)
            .accessibility_state(move || AccessibilityState {
                expanded: Some(expanded.get()),
                ..Default::default()
            })
            .focusable(true)
            .h(px(INDEX_ROW_HEIGHT))
            .w(px(disclosure_width))
            .rounded_full()
            .hover(move |s| s.bg(rgb(palette.control_hover)))
            .flex_shrink_0()
            .focus_visible(move |style| {
                style
                    .outline(px(1.0))
                    .outline_offset(px(-1.0))
                    .outline_color(rgb(palette.accent).alpha(0.40))
            })
            .child(disclosure_icon(palette.muted, expanded))
        } else {
            view().w(px(disclosure_width)).flex_shrink_0()
        })
        .child(
            button(title.clone(), move || {
                target.jump(path.to_string(), action);
            })
            .test_id("rton-index-select-path")
            .element_ref(&action)
            .focusable(true)
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .h(px(INDEX_ROW_HEIGHT))
            .gap(px(7.0))
            .rounded(px(10.0))
            .justify_start()
            .focus_visible(move |style| {
                style
                    .outline(px(2.0))
                    .outline_offset(px(-2.0))
                    .outline_color(rgb(palette.accent_text))
            })
            .child(
                mono(title.clone(), 600, palette.ink)
                    .test_id("rton-index-row-key")
                    .tooltip(crate::ui::tooltip(title))
                    .max_w(percentage(0.48))
                    .flex_shrink_0(),
            )
            .child(mono(row.kind, 450, palette.accent_text).flex_shrink_0())
            .child(if container {
                view()
                    .flex_1()
                    .min_w(px(8.0))
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .child(count_pill(palette, row.child_count))
                    .into_element()
            } else {
                mono(row.preview.clone(), 400, palette.muted)
                    .test_id("rton-index-row-preview")
                    .role(AccessibilityRole::Text)
                    .accessible(true)
                    .label(row.preview.clone())
                    .tooltip(crate::ui::tooltip(row.preview))
                    .flex_shrink(1.0)
                    .into_element()
            }),
        )
}

fn mono(value: impl Into<SharedString>, weight: u16, ink: u32) -> Text {
    label(value, 12.0, weight, ink)
        .font_family(MONO_FONT_FAMILY)
        .line_height(px(18.0))
        .number_of_lines(1)
        .truncate()
}

fn disclosure_icon(ink: u32, expanded: Memo<bool>) -> Svg {
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 16"><path d="M2.5 4l5 4-5 4z" fill="#{ink:06x}"/></svg>"##,
    );
    svg(ImageSrc::svg_markup(&markup))
        .w(px(10.0))
        .h(px(16.0))
        .flex_shrink_0()
        .rotate(move || deg(if expanded.get() { 90.0 } else { 0.0 }))
        .transition_transform()
        .duration(165.0)
        .style_when(reduce_motion, |s| s.transition_none())
}

fn count_pill(palette: Palette, count: usize) -> View {
    view()
        .rounded_full()
        .bg(rgb(palette.control))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .min_w(px(22.0))
        .h(px(22.0))
        .px(px(7.0))
        .pt(px(1.0))
        .child(
            label(count.to_string(), 11.0, 600, palette.ink)
                .font_family(MONO_FONT_FAMILY)
                .line_height(px(11.0))
                .tabular_nums()
                .number_of_lines(1),
        )
}

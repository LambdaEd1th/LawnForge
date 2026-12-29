//! Shared styles for NSH code editors.
use nsh_base::{EditorStyles, ScrollbarElement, ScrollbarMode, ScrollbarMotion, scrollbar};
use nsh_core::{
    element::{
        AnyValue, BuiltInScrollbar, NodeRef, Style, StyleRefinement, set_builtin_scrollbars,
    },
    geometry::Axis,
    prelude::*,
};

use super::Palette;

mod json;
mod menu;
pub(crate) use menu::EditMenu;

const BAR_SIZE: f32 = 12.0;

#[derive(Clone, Copy)]
struct EditorScrollTargets {
    vertical: Signal<Option<NodeRef>>,
    horizontal: Signal<Option<NodeRef>>,
}

/// Install once per NSH engine for both the standalone and hosted app.
pub(crate) fn install() {
    // Registration writes NSH's language signal. Let the root component finish
    // mounting before notifying editor subscribers.
    after_answer(|| {
        nsh_base::editor::register_highlighter("json", || Box::<json::Highlighter>::default());
    });

    // NSH's Editor does not expose its scroll refs. Its built-in scrollbar
    // source supplies the nodes and the decoration inherits the editor context.
    set_builtin_scrollbars(
        |bar: &BuiltInScrollbar| {
            Some(
                scroll_decoration()
                    .target(bar.target)
                    .horizontal(bar.horizontal)
                    .into_element(),
            )
        },
        Some(AnyValue::new(())),
    );
}

#[derive(Clone, PartialEq, Props)]
struct ScrollDecorationProps {
    #[prop(default)]
    target: Prop<u32>,
    #[prop(default)]
    horizontal: Prop<bool>,
}

#[component]
fn ScrollDecoration(props: ScrollDecorationProps) -> impl IntoElement {
    let target = NodeRef(props.target.get_untracked());
    let horizontal = props.horizontal.get_untracked();
    let host = view().pointer_events(PointerEvents::BoxNone);
    if let Some(editor) = use_context::<EditorScrollTargets>() {
        let slot = if horizontal {
            editor.horizontal
        } else {
            editor.vertical
        };
        // Publish only after NSH has mounted the scroll node. If the editor
        // disappears during this commit, its owner cancels the callback.
        after_answer(move || slot.set(Some(target)));
        cleanup(move || {
            if slot.try_get() == Some(Some(target)) {
                slot.set(None);
            }
        });
        host
    } else {
        let axis = if horizontal {
            Axis::Horizontal
        } else {
            Axis::Vertical
        };
        let mut motion = ScrollbarMotion::default();
        motion.idle = 700.0;
        motion.exit = 300.0;
        let bar = scroll_bar(target, axis).motion(motion).absolute();
        host.child(if horizontal {
            bar.left_0().right_0().bottom_0().h(px(8.0)).p(px(2.0))
        } else {
            bar.top_0().bottom_0().right_0().w(px(8.0)).p(px(2.0))
        })
    }
}

fn scroll_bar(target: NodeRef, axis: Axis) -> ScrollbarElement {
    scrollbar().scroll(target).axis(axis).thumb_style(|style| {
        style
            .rounded(px(4.0))
            .bg(|| rgba((Palette::current().faint << 8) | 0xbf))
    })
}

/// Place the bars above the Editor's paint layer, not in its scrolling text.
/// Its horizontal Scroll is as tall as the whole document, so a decoration
/// on that Scroll's own bottom would be unreachable most of the time.
pub(crate) fn editor_scrollbars() -> impl IntoElement {
    let targets = EditorScrollTargets {
        vertical: signal(None),
        horizontal: signal(None),
    };
    provide_context(targets);
    dynamic(move || {
        let vertical = targets.vertical.get();
        let horizontal = targets.horizontal.get();
        let overlay = view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::BoxNone);
        let vertical = vertical.map(|target| {
            view()
                .absolute()
                .top_0()
                .right_0()
                .w(px(BAR_SIZE))
                .bottom(px(if horizontal.is_some() { BAR_SIZE } else { 0.0 }))
                .pointer_events(PointerEvents::BoxNone)
                .test_id("rton-editor-scrollbar-y")
                .key(target.0.to_string())
                .child(
                    scroll_bar(target, Axis::Vertical)
                        .mode(ScrollbarMode::Always)
                        .size_full()
                        .p(px(2.0)),
                )
        });
        let horizontal = horizontal.map(|target| {
            view()
                .absolute()
                .left_0()
                .bottom_0()
                .h(px(BAR_SIZE))
                .right(px(BAR_SIZE))
                .pointer_events(PointerEvents::BoxNone)
                .test_id("rton-editor-scrollbar-x")
                .key(target.0.to_string())
                .child(
                    scroll_bar(target, Axis::Horizontal)
                        .mode(ScrollbarMode::Always)
                        .size_full()
                        .p(px(2.0)),
                )
        });
        overlay.child(vertical).child(horizontal)
    })
}

pub(crate) fn editor_styles(palette: Palette) -> EditorStyles {
    let mut styles = EditorStyles::default();
    styles.gutter = Some(Style::from(StyleRefinement::default().bg(rgb(palette.card))).into());
    styles.line_number =
        Some(Style::from(StyleRefinement::default().text_color(rgb(palette.faint))).into());
    styles.content = Some(
        Style::from(
            StyleRefinement::default()
                .bg(rgb(palette.card))
                .text_color(rgb(palette.ink)),
        )
        .into(),
    );
    styles.active_line =
        Some(Style::from(StyleRefinement::default().bg(rgb(palette.surface))).into());
    styles.selection =
        Some(Style::from(StyleRefinement::default().bg(rgb(palette.text_selection()))).into());
    styles.caret =
        Some(Style::from(StyleRefinement::default().bg(rgb(palette.accent_text))).into());
    styles
}

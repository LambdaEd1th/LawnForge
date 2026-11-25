use nsh_core::prelude::*;

use super::Palette;

/// NSH recycles the cell itself, including after a restored scroll position.
/// Read its current position inside the binding so both the content and the
/// input handler follow it to a different record.
pub(crate) fn live_rows(
    length: impl IntoReactive<usize>,
    height: f32,
    row: impl Fn(usize) -> View + Clone + 'static,
) -> VirtualList {
    virtual_list(length, move |position| {
        let row = row.clone();
        view()
            .h(px(height))
            .child(dynamic(move || row(position.index())))
    })
    .estimated_item_size(Points(height))
    .flex_1()
    .min_h(px(0.0))
    .w_full()
}

pub(crate) fn row_layout(palette: Palette, height: f32) -> View {
    view()
        .h(px(height))
        .px(px(12.0))
        .gap(px(8.0))
        .flex_row()
        .items_center()
        .border_b_1()
        .border_color(rgb(palette.border))
        .hover(move |style| style.bg(rgb(palette.surface)))
}

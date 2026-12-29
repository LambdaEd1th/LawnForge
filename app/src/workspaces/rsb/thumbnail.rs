use nsh_core::{prelude::*, t};
use rsb_tool::preview::{PtxPreview, PtxPreviewState};

use super::context;
use crate::workspaces::archive_browser::preview::{
    checkerboard, error_icon, preview_spinner, resolution,
};
use crate::{
    ui::{Palette, button, icon, label, studio, tooltip, workspace},
    workspaces::rsb::session::RsbTab,
};

const EXPAND: &str = "M4 10V4h6m4 0h6v6M4 14v6h6m4 0h6v-6";
const POSTER_HEIGHT: f32 = 196.0;
const EXPORT_GAP: f32 = 8.0;

pub(in crate::workspaces::rsb) fn inspector(
    tab: RsbTab,
    p: Palette,
    state: PtxPreviewState,
) -> View {
    let export_height = crate::ui::target_size(40.0);
    match state {
        // Reserve both the poster and the action. A late preview must not
        // move the channel selector out from under a pointer already on it.
        PtxPreviewState::Loading { .. } => studio::surface(p)
            .test_id("rsb-thumbnail-loading")
            .bg(rgb(p.control))
            .h(px(POSTER_HEIGHT + EXPORT_GAP + export_height))
            .gap(px(10.0))
            .items_center()
            .justify_center()
            .child(preview_spinner(p, 24.0))
            .child(label(t!("rsb-preview-preparing"), 12.0, 550, p.muted)),
        PtxPreviewState::Error { message, .. } => studio::surface(p)
            .test_id("rsb-thumbnail-error")
            .bg(rgb(p.control))
            .p(px(16.0))
            .gap(px(8.0))
            .child(error_icon(p))
            .child(label(t!("rsb-preview-texture-failed"), 14.0, 650, p.ink))
            .child(
                label(message, 12.0, 450, p.muted)
                    .line_height(px(17.0))
                    .role(AccessibilityRole::Alert),
            ),
        PtxPreviewState::Ready(decoded) => thumbnail(tab, p, decoded, export_height),
    }
}

fn thumbnail(tab: RsbTab, p: Palette, decoded: PtxPreview, export_height: f32) -> View {
    let size = signal([0.0; 2]);
    let rendered = [decoded.rendered_width, decoded.rendered_height];
    let scaled = rendered != [decoded.width, decoded.height];
    let poster = button(t!("rsb-preview-expand"), move || tab.open_file_preview())
        .test_id("rsb-physical-ptx-thumbnail")
        .w_full()
        .h(px(POSTER_HEIGHT))
        .flex_col()
        .gap(px(0.0))
        .overflow_hidden()
        .rounded(px(20.0))
        .bg(rgb(p.control))
        .hover(move |s| s.bg(rgb(p.control_hover)))
        .cursor(Cursor::ZoomIn)
        .disabled(move || tab.busy())
        .child(
            view()
                .relative()
                .w_full()
                .h(px(156.0))
                .p(px(10.0))
                .overflow_hidden()
                .pointer_events(PointerEvents::None)
                .on_layout(move |bounds: &Bounds<Points>| {
                    size.set([bounds.size.width.0, bounds.size.height.0]);
                })
                .child(checkerboard(p, move || size.get()))
                .child(
                    image(decoded.asset.url().to_string())
                        .label(decoded.name)
                        .object_fit(ResizeMode::Contain)
                        .w_full()
                        .h_full()
                        .pointer_events(PointerEvents::None),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .flex_1()
                .min_h(px(0.0))
                .gap(px(8.0))
                .px(px(10.0))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(2.0))
                        .child(label(decoded.format, 12.0, 620, p.ink).truncate())
                        .when(scaled, |row| {
                            row.child(label(resolution(rendered), 11.0, 500, p.muted).truncate())
                        }),
                )
                .child(icon(EXPAND, p.accent_text, 19.0)),
        )
        .tooltip(tooltip(t!("rsb-preview-expand")));
    view()
        .gap(px(EXPORT_GAP))
        .child(context::preview(tab, p, decoded.asset, poster))
        .child(
            studio::action_with_hint(
                p,
                t!("rsb-preview-export"),
                t!("rsb-preview-original"),
                workspace::DOWNLOAD,
                true,
                move || tab.export_file_png(),
            )
            .test_id("rsb-thumbnail-export")
            .h(px(export_height))
            .disabled(move || tab.busy()),
        )
}

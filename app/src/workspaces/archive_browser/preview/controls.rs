use std::time::Duration;

use lawnforge_handoff::EntryAction;
use nsh_core::{
    LiveRegion,
    element::{LinkedSignal, linked_signal},
    prelude::*,
    t,
};

use super::{
    IMAGE, PreviewState, Viewer, Viewport, ZOOM_STEP, geometry::MAX_ZOOM, preview_spinner,
    resolution,
};
use crate::{
    tool_registry::ToolDescriptor,
    ui::{
        Palette, button,
        expressive::{self, Edge},
        icon, icons, label, mix, studio, tooltip, workspace,
    },
    workspaces::archive_browser::entry,
};

const MINUS: &str = "M4 12h16";

pub(super) fn header(viewer: Viewer, p: Palette, narrow: Memo<bool>) -> View {
    let compact = computed(|| window().width.0 <= 760.0);
    let file = viewer
        .preview
        .with_untracked(|state| matches!(state, Some(PreviewState::File(_))));
    let feedback = file.then(|| action_feedback(viewer));
    view()
        .test_id("rsb-preview-header")
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(move || px(if narrow.get() { 8.0 } else { 12.0 }))
        .h(move || px(if narrow.get() { 66.0 } else { 76.0 }))
        .px(move || px(if narrow.get() { 12.0 } else { 20.0 }))
        .child(when(
            move || !compact.get(),
            move || {
                view()
                    .size(px(44.0))
                    .rounded(px(16.0))
                    .bg(rgb(p.accent_soft))
                    .items_center()
                    .justify_center()
                    .child(dynamic(move || {
                        let glyph = viewer.preview.with(|state| match state {
                            Some(PreviewState::File(file)) => file.content.icon(),
                            _ => IMAGE,
                        });
                        icon(glyph, p.on_soft, 23.0)
                    }))
            },
        ))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(dynamic(move || {
                    let name = viewer
                        .preview
                        .with(|state| Some(state.as_ref()?.name().to_string()))?;
                    Some(
                        label(
                            name.clone(),
                            if narrow.get() { 15.0 } else { 17.0 },
                            650,
                            p.ink,
                        )
                        .test_id("rsb-preview-name")
                        .truncate()
                        .tooltip(tooltip(name)),
                    )
                }))
                .child(dynamic(move || {
                    let state = viewer.preview.get()?;
                    if let PreviewState::File(file) = &state {
                        return action_result(viewer, p, feedback.is_some_and(|value| value.get()))
                            .or_else(|| Some(file.metadata(p)));
                    }
                    let image = state.image()?;
                    let [w, h] = image.dimensions;
                    let format = if image.apple_channel_order {
                        format!("{} · {}", image.format, t!("rsb-preview-apple"))
                    } else {
                        image.format.clone()
                    };
                    Some(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                label(format!("{w} × {h}"), 12.0, 520, p.muted)
                                    .test_id("rsb-preview-dimensions")
                                    .flex_shrink_0(),
                            )
                            .child(format_badge(format, p)),
                    )
                })),
        )
        .child(dynamic(move || open_tool_button(viewer, p, compact)))
        .child(dynamic(move || {
            let file = viewer.preview.with(|state| match state.as_ref()? {
                PreviewState::File(_) => Some(true),
                state => state.image().map(|_| false),
            })?;
            Some(export_button(viewer, p, compact.get(), file))
        }))
        .child(
            studio::icon_action(p, t!("rsb-preview-close"), icons::CLOSE, move || {
                viewer.close()
            })
            .test_id("rsb-preview-close")
            .size(px(42.0)),
        )
}

pub(super) fn format_badge(format: String, p: Palette) -> Text {
    label(format.clone(), 11.0, 620, p.on_soft)
        .test_id("rsb-preview-format")
        .rounded(px(7.0))
        .bg(rgb(p.accent_soft))
        .px(px(7.0))
        .line_height(px(19.0))
        .min_w(px(0.0))
        .truncate()
        .tooltip(tooltip(format))
}

fn open_tool_button(viewer: Viewer, p: Palette, compact: Memo<bool>) -> Option<View> {
    let kind = viewer.preview.with(|state| match state.as_ref()? {
        PreviewState::File(file) => file.target.map(|(kind, _)| kind),
        _ => None,
    })?;
    let (title, glyph) = entry::command(EntryAction::Tool(kind))?;
    let open = move || viewer.open_target();
    let action = if compact.get() {
        studio::icon_action(p, title, glyph, open).size(px(42.0))
    } else {
        studio::action_with_hint(
            p,
            ToolDescriptor::for_kind(kind).label,
            title.clone(),
            glyph,
            false,
            open,
        )
        .label(title)
    };
    Some(
        action
            .test_id("archive-preview-open-tool")
            .disabled(move || viewer.busy())
            .flex_shrink_0(),
    )
}

fn export_button(viewer: Viewer, p: Palette, compact: bool, file: bool) -> View {
    let export = move || viewer.export_current_preview();
    let (title, original) = if file {
        (t!("desk-export"), t!("common.export"))
    } else {
        (t!("rsb-preview-export"), t!("rsb-preview-original"))
    };
    if compact {
        button(original.clone(), export)
            .tooltip(tooltip(original))
            .size(px(42.0))
            .focusable(true)
            .rounded_full()
            .bg(rgb(p.accent))
            .hover(move |s| s.bg(rgb(mix(p.accent, Palette::ON_ACCENT, 9))))
            .disabled_style(|s| s.opacity(0.4).cursor(Cursor::Default))
            .child(icon(workspace::DOWNLOAD, Palette::ON_ACCENT, 18.0))
    } else {
        studio::action_with_hint(
            p,
            title,
            original.clone(),
            workspace::DOWNLOAD,
            true,
            export,
        )
        .label(original)
    }
    .test_id("rsb-preview-export")
    .disabled(move || viewer.busy())
    .flex_shrink_0()
}

fn action_feedback(viewer: Viewer) -> LinkedSignal<bool> {
    // Only report actions started in this viewer. The effect owns the timer,
    // so another action or closing the dialog cancels the pending reset.
    let pending = stored(false);
    let feedback = linked_signal(move || {
        let busy = viewer.busy();
        let was_busy = pending.replace(busy);
        was_busy && !busy
    });
    effect(move || {
        if feedback.get() {
            let error = viewer
                .notice
                .with_untracked(|notice| matches!(notice, Some((_, true))));
            drop(spawn(async move {
                timer(Duration::from_secs(if error { 6 } else { 2 })).await;
                feedback.set(false);
            }));
        }
    });
    feedback
}

pub(super) fn footer(viewer: Viewer, p: Palette, narrow: Memo<bool>) -> View {
    let hint = t!("rsb-preview-gestures");
    let feedback = action_feedback(viewer);
    view()
        .test_id("rsb-preview-footer")
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .px(px(22.0))
        .h(px(72.0))
        .style_when(
            move || narrow.get(),
            |s| s.flex_col().px(px(6.0)).h(px(86.0)).gap(px(8.0)),
        )
        .child(
            view()
                .test_id("rsb-preview-summary")
                .min_w(px(0.0))
                .min_h(px(22.0))
                .justify_center()
                .style_when(move || !narrow.get(), |s| s.flex_1())
                .style_when(move || narrow.get(), |s| s.items_center().w_full())
                .child(dynamic(move || summary(viewer, p, feedback.get()))),
        )
        .child(zoom_controls(viewer, p))
        .child(when(
            || window().width.0 >= 960.0,
            move || {
                view().flex_1().items_end().min_w(px(0.0)).child(
                    label(hint.clone(), 12.0, 480, p.muted)
                        .truncate()
                        .tooltip(tooltip(hint.clone())),
                )
            },
        ))
}

fn action_result(viewer: Viewer, p: Palette, feedback: bool) -> Option<View> {
    if feedback && let Some((message, error)) = viewer.notice.get() {
        let ink = if error { p.error } else { p.accent_text };
        return Some(
            view()
                .test_id("rsb-preview-result")
                .max_w_full()
                .min_w(px(0.0))
                .accessibility_live_region(|| LiveRegion::Polite)
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .when(!error, |row| row.child(icon(icons::CHECK, ink, 16.0)))
                .child(
                    label(message.clone(), 12.0, 580, ink)
                        .min_w(px(0.0))
                        .truncate()
                        .tooltip(tooltip(message)),
                ),
        );
    }
    None
}

fn summary(viewer: Viewer, p: Palette, feedback: bool) -> Option<View> {
    let state = viewer.preview.get()?;
    let image = state.image()?;
    if matches!(state, PreviewState::Loading { .. }) {
        return Some(
            view()
                .test_id("rsb-preview-loading")
                .max_w_full()
                .items_start()
                .child(
                    view()
                        .test_id("rsb-preview-loading-badge")
                        .max_w_full()
                        .flex_row()
                        .items_center()
                        .gap(px(7.0))
                        .px(px(10.0))
                        .h(px(26.0))
                        .rounded_full()
                        .bg(rgb(p.accent_soft))
                        .child(preview_spinner(p, 14.0).test_id("rsb-preview-spinner"))
                        .child(label(t!("rsb-preview-detail"), 12.0, 550, p.on_soft).truncate()),
                ),
        );
    }
    if let Some(result) = action_result(viewer, p, feedback) {
        return Some(result);
    }
    let text = if image.rendered != image.dimensions {
        format!("{} · {}", image.summary, resolution(image.rendered))
    } else {
        image.summary.clone()
    };
    Some(
        view().max_w_full().child(
            label(text.clone(), 12.0, 520, p.muted)
                .truncate()
                .tooltip(tooltip(text)),
        ),
    )
}

fn zoom_controls(viewer: Viewer, p: Palette) -> View {
    let viewport = viewer.viewport;
    view()
        .test_id("rsb-preview-controls")
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            expressive::connected()
                .child(
                    expressive::choice_with_hint(
                        p,
                        t!("rsb-preview-fit"),
                        t!("rsb-preview-fit-hint"),
                        Edge::First,
                        move || viewport.get().is_fit(),
                        move || viewport.update(Viewport::fit),
                    )
                    .test_id("rsb-preview-fit")
                    .min_w(px(58.0)),
                )
                .child(
                    expressive::choice_with_hint(
                        p,
                        "1:1",
                        t!("rsb-preview-actual"),
                        Edge::Last,
                        move || viewport.get().is_actual(),
                        move || viewport.update(Viewport::actual),
                    )
                    .test_id("rsb-preview-actual")
                    .min_w(px(52.0)),
                ),
        )
        .child(
            expressive::connected()
                .child(
                    Edge::First.shape(
                        studio::icon_action(p, t!("rsb-preview-out"), MINUS, move || {
                            viewport.update(|view| view.zoom_by(1.0 / ZOOM_STEP, None))
                        })
                        .test_id("rsb-preview-out")
                        .w(px(42.0))
                        .disabled(move || viewport.with(|view| view.zoom() <= view.min_zoom())),
                        36.0,
                    ),
                )
                .child(
                    view()
                        .w(px(62.0))
                        .h(px(36.0))
                        .rounded(px(8.0))
                        .bg(rgb(p.control))
                        .justify_center()
                        .items_center()
                        .child(dynamic(move || {
                            let percent = viewport.get().zoom() * 100.0;
                            let text = if percent < 5.0 {
                                format!("{percent:.1}%")
                            } else {
                                format!("{percent:.0}%")
                            };
                            label(text, 13.0, 650, p.ink)
                                .test_id("rsb-preview-zoom")
                                .tooltip(tooltip(t!("rsb-preview-zoom")))
                        })),
                )
                .child(
                    Edge::Last.shape(
                        studio::icon_action(p, t!("rsb-preview-in"), icons::PLUS, move || {
                            viewport.update(|view| view.zoom_by(ZOOM_STEP, None))
                        })
                        .test_id("rsb-preview-in")
                        .w(px(42.0))
                        .disabled(move || viewport.with(|view| view.zoom() >= MAX_ZOOM)),
                        36.0,
                    ),
                ),
        )
}

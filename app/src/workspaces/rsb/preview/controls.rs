use std::time::Duration;

use nsh_core::{LiveRegion, element::linked_signal, prelude::*, t};

use super::{IMAGE, RsbPreview, RsbTab, Viewport, ZOOM_STEP, preview_spinner, resolution};
use crate::{
    ui::{
        Palette, button,
        expressive::{self, Edge},
        file_menu, icon, icons, label, mix, studio, tooltip, workspace,
    },
    workspaces::rsb::preview_geometry::MAX_ZOOM,
};

const MINUS: &str = "M4 12h16";

pub(super) fn header(tab: RsbTab, p: Palette, narrow: Memo<bool>, available: Memo<bool>) -> View {
    let compact = computed(|| window().width.0 <= 760.0);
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
                    .child(icon(IMAGE, p.on_soft, 23.0))
            },
        ))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(dynamic(move || {
                    let name = tab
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
                    let state = tab.preview.get()?;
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
                            .child(
                                label(format.clone(), 11.0, 620, p.on_soft)
                                    .test_id("rsb-preview-format")
                                    .rounded(px(7.0))
                                    .bg(rgb(p.accent_soft))
                                    .px(px(7.0))
                                    .line_height(px(19.0))
                                    .min_w(px(0.0))
                                    .truncate()
                                    .tooltip(tooltip(format)),
                            ),
                    )
                })),
        )
        .child(when(
            move || available.get(),
            move || {
                dynamic(move || {
                    let ready = tab
                        .preview
                        .with(|state| matches!(state, Some(RsbPreview::Ready(_))));
                    actions(tab, p, compact.get(), ready)
                })
            },
        ))
        .child(
            studio::icon_action(p, t!("rsb-preview-close"), icons::CLOSE, move || {
                tab.close_preview()
            })
            .test_id("rsb-preview-close")
            .size(px(42.0)),
        )
}

fn actions(tab: RsbTab, p: Palette, compact: bool, ready: bool) -> View {
    let export = move || tab.export_current_preview();
    let original = t!("rsb-preview-original");
    let export = if compact {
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
            t!("rsb-preview-export"),
            original.clone(),
            workspace::DOWNLOAD,
            true,
            export,
        )
        .label(original)
    }
    .test_id("rsb-preview-export")
    .disabled(move || tab.busy());
    if !ready {
        return export;
    }

    let copy = move || tab.copy_current_preview();
    let title = t!("rsb-preview-copy");
    let copy = if compact {
        studio::icon_action(p, title, file_menu::COPY, copy).size(px(42.0))
    } else {
        studio::action(p, title, file_menu::COPY, false, copy)
    }
    .test_id("rsb-preview-copy")
    .disabled(move || tab.busy());
    expressive::pair(copy, export, if compact { 42.0 } else { 40.0 }).flex_shrink_0()
}

pub(super) fn footer(tab: RsbTab, p: Palette, narrow: Memo<bool>) -> View {
    let hint = t!("rsb-preview-gestures");
    // Only report actions started in this viewer. The effect owns the timer,
    // so another action or closing the dialog cancels the pending reset.
    let pending = stored(false);
    let feedback = linked_signal(move || {
        let busy = tab.busy();
        let was_busy = pending.replace(busy);
        was_busy && !busy
    });
    effect(move || {
        if feedback.get() {
            let error = tab
                .notice
                .with_untracked(|notice| matches!(notice, Some((_, true))));
            drop(spawn(async move {
                timer(Duration::from_secs(if error { 6 } else { 2 })).await;
                feedback.set(false);
            }));
        }
    });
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
                .child(dynamic(move || summary(tab, p, feedback.get()))),
        )
        .child(zoom_controls(tab, p))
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

fn summary(tab: RsbTab, p: Palette, feedback: bool) -> Option<View> {
    let state = tab.preview.get()?;
    let image = state.image()?;
    if matches!(state, RsbPreview::Loading { .. }) {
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
    if feedback && let Some((message, error)) = tab.notice.get() {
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

fn zoom_controls(tab: RsbTab, p: Palette) -> View {
    let viewport = tab.preview_viewport;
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

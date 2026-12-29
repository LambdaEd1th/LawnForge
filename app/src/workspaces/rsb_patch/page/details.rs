//! Metadata and selected packet details.
use super::*;

pub(super) fn details(tab: Tab, summary: Arc<PatchSummary>, p: Palette) -> View {
    studio::surface(p)
        .flex_shrink_0()
        .overflow_hidden()
        .test_id("rsb-patch-details")
        .child(scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
            let selected = tab.selected.get().and_then(|i| summary.records.get(i));
            let mut body = view().p(px(16.0)).gap(px(16.0));
            if let Some(record) = selected {
                body = body.child(
                    view()
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(studio::heading(p, PACKAGE, "RSG"))
                                .child(
                                    studio::icon_action(
                                        p,
                                        nsh_core::t!("studio-close"),
                                        CLOSE,
                                        move || tab.selected.set(None),
                                    )
                                    .test_id("patch-clear-selection"),
                                ),
                        )
                        .child(label(record.name.clone(), 16.0, 620, p.ink).number_of_lines(3))
                        .child(view().items_start().child(change_badge(
                            p,
                            if record.changed {
                                nsh_core::t!("patch.delta")
                            } else {
                                nsh_core::t!("patch.original")
                            },
                            record.changed,
                        )))
                        .child(studio::fact(p, "Delta size", ui::units(record.delta_size)))
                        .child(
                            view()
                                .p(px(12.0))
                                .gap(px(6.0))
                                .rounded(px(14.0))
                                .bg(rgb(p.control))
                                .child(label("Before MD5", 12.0, 590, p.muted))
                                .child(
                                    label(record.before_md5.clone(), 12.0, 530, p.ink)
                                        .number_of_lines(2),
                                ),
                        ),
                );
            }
            body = body.child(
                view()
                    .test_id("patch-overview")
                    .gap(px(5.0))
                    .child(studio::heading(
                        p,
                        studio::STATS,
                        nsh_core::t!("studio-patch-details"),
                    ))
                    .child(studio::fact(
                        p,
                        "VCDIFF",
                        ui::units(summary.total_delta_size),
                    ))
                    .child(studio::fact(
                        p,
                        "RSG",
                        ui::units(
                            summary
                                .total_delta_size
                                .saturating_sub(summary.information_delta_size),
                        ),
                    ))
                    .child(studio::fact(
                        p,
                        nsh_core::t!("studio-patch-header"),
                        format!(
                            "{} · {}",
                            if summary.information_changed {
                                nsh_core::t!("studio-patch-changed")
                            } else {
                                nsh_core::t!("studio-patch-reused")
                            },
                            ui::units(summary.information_delta_size)
                        ),
                    ))
                    .child(studio::meter(
                        p,
                        summary.changed_packet_count,
                        summary.packet_count,
                        p.accent,
                    ))
                    .child(studio::fact(
                        p,
                        nsh_core::t!("studio-patch-changed"),
                        format!(
                            "{} / {} RSG",
                            summary.changed_packet_count, summary.packet_count
                        ),
                    )),
            );
            if selected.is_none()
                && let Some((index, largest)) = summary
                    .records
                    .iter()
                    .enumerate()
                    .filter(|(_, record)| record.changed)
                    .max_by_key(|(_, record)| record.delta_size)
            {
                let name = largest.name.clone();
                body = body.child(
                    button(name.clone(), move || {
                        batch(|| {
                            tab.changed.set(Some(true));
                            tab.query.set(name.clone());
                            tab.limit.set(RECORD_PAGE.max(index + 1));
                            tab.selected.set(Some(index));
                        });
                    })
                    .test_id("patch-open-largest")
                    .flex_col()
                    .items_start()
                    .gap(px(8.0))
                    .p(px(15.0))
                    .rounded(px(16.0))
                    .focusable(true)
                    .bg(rgb(p.accent_soft))
                    .hover(move |s| s.bg(rgb(p.control_hover)))
                    .child(label(
                        nsh_core::t!("studio-patch-largest"),
                        12.0,
                        560,
                        p.on_soft,
                    ))
                    .child(label(largest.name.clone(), 15.0, 650, p.ink).truncate())
                    .child(
                        view()
                            .flex_row()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(label(ui::units(largest.delta_size), 13.0, 580, p.on_soft))
                            .child(icon(studio::NEXT, p.on_soft, 17.0)),
                    ),
                );
            }
            body
        })))
}

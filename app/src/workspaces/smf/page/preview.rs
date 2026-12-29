use super::*;

pub(super) fn preview(p: Palette, tab: Tab, sections: Sections) -> View {
    let encoded = signal(false);
    studio::panel(p)
        .test_id("smf-preview")
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap(px(9.0))
                .justify_between()
                .child(
                    studio::heading(p, ui::CODE, nsh_core::t!("converter.preview"))
                        .test_id("smf-preview-heading"),
                )
                .child(
                    studio::rail(p).children(
                        [
                            (false, "Payload", "smf-view-payload"),
                            (true, "SMF", "smf-view-encoded"),
                        ]
                        .map(|(on, title, id)| {
                            studio::segment(
                                p,
                                title,
                                move || encoded.get() == on,
                                move || encoded.set(on),
                            )
                            .test_id(id)
                        }),
                    ),
                ),
        )
        .child(dynamic(move || {
            let container = encoded.get();
            let (data, kind) = tab.model.with(|m| {
                if container {
                    (
                        m.document.encoded.clone(),
                        if m.dirty() {
                            nsh_core::t!("studio-last-build").to_string()
                        } else {
                            "SMF".into()
                        },
                    )
                } else {
                    (m.document.payload.clone(), m.document.payload_kind.clone())
                }
            });
            let head = data.len().min(256);
            view()
                .min_w(px(0.0))
                .gap(px(10.0))
                .child(
                    view()
                        .test_id("smf-preview-meta")
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(label(
                            nsh_core::t!("converter.first", head = head, total = data.len()),
                            12.0,
                            480,
                            p.muted,
                        ))
                        .child(label(kind, 12.0, 610, p.accent_text).truncate()),
                )
                .child(
                    scroll()
                        .horizontal()
                        .test_id("smf-hex-preview")
                        .role(AccessibilityRole::Region)
                        .label(if container {
                            nsh_core::t!("converter.smf-hex")
                        } else {
                            nsh_core::t!("converter.payload-hex")
                        })
                        .selectable(true)
                        .rounded(px(14.0))
                        .bg(rgb(p.background))
                        .min_w(px(0.0))
                        .w_full()
                        .h(move || {
                            px(if sections.secondary() {
                                (window().height.0 - 390.0).max(195.0)
                            } else {
                                (window().height.0 - 640.0).clamp(175.0, 288.0)
                            })
                        })
                        .child(
                            scroll()
                                .test_id("smf-hex-scroll-y")
                                .w_full()
                                .h_full()
                                .min_w(px(if head == 0 { 0.0 } else { 658.0 }))
                                .flex_shrink_0()
                                .child(
                                    view()
                                        .w_full()
                                        .px(px(12.0))
                                        .py(px(10.0))
                                        .child((head == 0).then(|| {
                                            label(
                                                nsh_core::t!("converter.no-payload"),
                                                13.0,
                                                480,
                                                p.muted,
                                            )
                                        }))
                                        .children(data[..head].chunks(16).enumerate().map(
                                            |(row, bytes)| smf_preview_line(p, row, bytes, 26.0),
                                        )),
                                ),
                        ),
                )
        }))
}

fn smf_preview_line(palette: Palette, row: usize, bytes: &[u8], height: f32) -> View {
    const MONO: &str = "ui-monospace, SFMono-Regular, Menlo, monospace";
    let hex = bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    let ascii = bytes
        .iter()
        .map(|&byte| {
            if byte.is_ascii_graphic() || byte == b' ' {
                char::from(byte)
            } else {
                '·'
            }
        })
        .collect::<String>();

    let lane = |value: String, color| {
        label(value, 12.0, 460, color)
            .font_family(MONO)
            .line_height(px(14.0))
            .number_of_lines(1)
    };
    view()
        .test_id("smf-hex-line")
        .w_full()
        .min_w(px(634.0))
        .h(px(height))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(14.0))
        .child(
            lane(format!("{:08X}", row * 16), palette.accent_text)
                .test_id("smf-hex-offset")
                .w(px(78.0))
                .flex_shrink_0(),
        )
        .child(
            lane(hex, palette.muted)
                .test_id("smf-hex-bytes")
                .flex_1()
                .min_w(px(0.0))
                .letter_spacing(px(0.32)),
        )
        .child(
            lane(ascii, palette.muted)
                .test_id("smf-hex-ascii")
                .w(px(150.0))
                .flex_shrink_0(),
        )
}

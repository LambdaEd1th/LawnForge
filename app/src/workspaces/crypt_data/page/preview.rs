use super::*;

pub(super) fn previews(p: Palette, tab: &CryptTab, sections: Sections) -> View {
    studio::panel(p)
        .test_id("crypt-preview")
        .gap(px(16.0))
        .child(
            studio::heading(p, glyph_path("code"), nsh_core::t!("studio-compare"))
                .test_id("crypt-preview-heading")
                .child(view().flex_1())
                .child(studio::badge(p, "HEX")),
        )
        .child(
            view()
                .test_id("crypt-preview-grid")
                .min_w(px(0.0))
                .gap(px(16.0))
                .style_when(
                    move || sections.secondary() && window().width.0 >= 1240.0,
                    |s| s.flex_row(),
                )
                .child(
                    hex_preview(
                        p,
                        nsh_core::t!("converter.input"),
                        nsh_core::t!(tab.document.source_kind.label_key()),
                        &tab.document.source,
                    )
                    .style_when(
                        move || sections.secondary() && window().width.0 >= 1240.0,
                        |s| s.flex_1(),
                    ),
                )
                .child(
                    match tab.result.as_deref() {
                        Some(bytes) => hex_preview(
                            p,
                            nsh_core::t!("studio-output"),
                            if tab.dirty() {
                                nsh_core::t!("studio-last-build")
                            } else {
                                nsh_core::t!(output_kind_key(tab))
                            },
                            bytes,
                        ),
                        None => card(p, 18.0)
                            .test_id("crypt-preview-pending")
                            .min_h(px(172.0))
                            .border_dashed()
                            .bg(rgb(p.surface))
                            .items_center()
                            .justify_center()
                            .p(px(16.0))
                            .gap(px(8.0))
                            .child(glyph("output", p.accent_text, 26.0))
                            .child(label(nsh_core::t!("converter.pending"), 15.0, 620, p.ink))
                            .child(
                                label(nsh_core::t!("converter.compare"), 13.0, 440, p.muted)
                                    .text_center(),
                            ),
                    }
                    .style_when(
                        move || sections.secondary() && window().width.0 >= 1240.0,
                        |s| s.flex_1(),
                    ),
                ),
        )
}

// A complete row needs space for eight offset digits, 47 monospaced hex
// characters with tracking, 16 ASCII characters, and two 10px gutters.
const PREVIEW_ROW_WIDTH: f32 = 536.0;
const PREVIEW_ROW_PADDING: f32 = 10.0;

fn hex_preview(palette: Palette, name: String, kind: String, bytes: &[u8]) -> View {
    const META_HEIGHT: f32 = 16.0;
    const FRAME: f32 = 18.0;
    const MIN_HEIGHT: f32 = 92.0;
    let lines = preview_lines(bytes);
    let count = lines.len();
    let row_height = 26.0;
    let scroller_height = ((count as f32) * row_height + FRAME).clamp(MIN_HEIGHT, 168.0);
    let column_height = scroller_height + META_HEIGHT + 8.0;
    let rows = view()
        .w_full()
        .px(px(PREVIEW_ROW_PADDING))
        .py(px(8.0))
        .child((count == 0).then(|| {
            view()
                .h(px(MIN_HEIGHT - FRAME))
                .items_center()
                .justify_center()
                .child(label(
                    nsh_core::t!("converter.empty"),
                    11.0,
                    400,
                    palette.faint,
                ))
        }))
        .children(
            lines
                .into_iter()
                .map(|line| preview_row(palette, line, row_height)),
        );

    view()
        .test_id("crypt-preview-column")
        .relative()
        .min_w(px(0.0))
        .min_h(px(column_height))
        .child(
            view()
                .test_id("crypt-preview-meta")
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .top_0()
                .h(px(META_HEIGHT))
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    label(
                        nsh_core::t!(
                            "converter.head",
                            name = name,
                            head = bytes.len().min(128),
                            total = bytes.len()
                        ),
                        11.0,
                        400,
                        palette.muted,
                    )
                    .truncate(),
                )
                .child(label(kind, 11.0, 400, palette.accent_text).flex_shrink_0()),
        )
        .child(
            // Paint outside Scroll so the outline stays around the viewport.
            card(palette, 12.0)
                .test_id("crypt-hex-frame")
                .w_full()
                .h(px(scroller_height))
                .mt(px(META_HEIGHT + 6.0))
                .overflow_hidden()
                .bg(rgb(palette.strong_surface()))
                .child(
                    scroll()
                        .horizontal()
                        .test_id("crypt-hex-preview")
                        .role(AccessibilityRole::Region)
                        .label(nsh_core::t!("converter.hex", name = name))
                        .selectable(true)
                        .w_full()
                        .h_full()
                        .min_w(px(0.0))
                        .child(
                            // NSH Scroll is single-axis. These paired native
                            // views give each preview its own X and Y axes.
                            scroll()
                                .test_id("crypt-hex-scroll-y")
                                .w_full()
                                .h_full()
                                .min_w(px(if count == 0 {
                                    0.0
                                } else {
                                    PREVIEW_ROW_WIDTH + 2.0 * PREVIEW_ROW_PADDING
                                }))
                                .flex_shrink_0()
                                .child(rows),
                        ),
                ),
        )
}

fn preview_row(palette: Palette, line: PreviewLine, height: f32) -> View {
    let lane = |value: String, color| {
        label(value, 11.0, 400, color)
            .font_family(PREVIEW_MONO)
            .line_height(px(14.0))
            .number_of_lines(1)
    };
    view()
        .test_id("crypt-hex-line")
        .w_full()
        .min_w(px(PREVIEW_ROW_WIDTH))
        .h(px(height))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            lane(line.offset, palette.accent_text)
                .test_id("crypt-hex-offset")
                .w(px(62.0))
                .flex_shrink_0(),
        )
        .child(
            lane(line.bytes, palette.muted)
                .test_id("crypt-hex-bytes")
                .flex_1()
                .min_w(px(0.0))
                .letter_spacing(px(0.32)),
        )
        .child(
            lane(line.ascii, palette.faint)
                .test_id("crypt-hex-ascii")
                .w(px(114.0))
                .flex_shrink_0(),
        )
}

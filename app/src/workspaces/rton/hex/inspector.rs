//! Live interpretation of the active byte. The dock and the narrow-screen
//! sheet share the same section order, prefix cache and pinned address.
use nsh_core::prelude::*;
use rton_editor_core::{
    ByteDocument, RtonStringInfo, RtonStringInspection, RtonStringLocation, RtonStringMode,
    RtonStringTableIndex, format_inspector_offset, inspect_ascii_run, inspect_rton_payload,
    inspect_special_region, read_rton_varint, rton_tag_info,
};

use super::{Grid, I18n, Palette, ascii, selected};
use crate::{
    ui::{commands, icon, icons, label, mix, studio},
    workspaces::rton::MONO_FONT_FAMILY,
};

const TAG: &str = "M3 4h9l9 9-8 8-10-10ZM8 8h.1";
const NUMBER: &str = "M10 3 6 21M18 3l-4 18M4 8h17M3 16h17";
const TEXT: &str = "M4 8V5h16v3M12 5v14m-4 0h8";

type Pick = Option<(ByteDocument, usize, u8)>;
type StringCache = Stored<Option<(ByteDocument, RtonStringTableIndex)>>;

pub(super) fn panel(grid: Grid, width: Memo<f32>, locale: Signal<&'static str>) -> View {
    let pick: Memo<Pick> = computed(move || selected(grid));
    let cache: StringCache = stored(None);
    view()
        .w(move || px(width.get()))
        .flex_shrink_0()
        .min_h(px(0.0))
        .rounded(px(22.0))
        .overflow_hidden()
        .bg(|| rgb(Palette::current().tool_surface()))
        .test_id("rton-hex-inspector")
        .child(when(
            move || pick.with(Option::is_some),
            move || header(pick, locale, width),
        ))
        .child(
            scroll()
                .flex_1()
                .min_h(px(0.0))
                .test_id("rton-hex-inspector-scroll")
                .child(dynamic(move || {
                    let style = Rail {
                        width,
                        palette: Palette::current(),
                        i18n: I18n::new(locale.get()),
                        cache,
                    };
                    let picked = pick.get();
                    cache.with(|entry| {
                        if entry.as_ref().is_some_and(|(snapshot, _)| {
                            !picked.as_ref().is_some_and(|(doc, _, _)| doc == snapshot)
                        }) {
                            *entry = None;
                        }
                    });
                    match picked {
                        Some((document, offset, byte)) => style.sections(&document, offset, byte),
                        None => style.empty(),
                    }
                })),
        )
}

fn header(pick: Memo<Pick>, locale: Signal<&'static str>, width: Memo<f32>) -> View {
    view()
        .test_id("rton-hex-inspector-header")
        .h(|| px(super::summary_height()))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .px(px(14.0))
        .gap(px(8.0))
        .child(when(
            move || width.get() >= 265.0,
            move || dynamic(|| icon(commands::INSPECT, Palette::current().accent_text, 20.0)),
        ))
        .child(
            text(move || SharedString::from(I18n::new(locale.get()).t("hex-inspector-title")))
                .role(AccessibilityRole::Header)
                .font_weight(FontWeight(650))
                .text_size(px(16.0))
                .line_height(px(22.0))
                .text_color(|| rgb(Palette::current().ink))
                .flex_1()
                .min_w(px(0.0))
                .truncate(),
        )
        .child(
            mono(
                move || {
                    SharedString::from(pick.with(|picked| {
                        picked.as_ref().map_or_else(String::new, |(_, offset, _)| {
                            format_inspector_offset(*offset)
                        })
                    }))
                },
                || rgb(Palette::current().accent_text),
                600,
                17.0,
            )
            .test_id("rton-hex-inspector-offset")
            .flex_shrink_0()
            .whitespace_nowrap(),
        )
}

fn mono(
    value: impl IntoReactive<SharedString>,
    foreground: impl IntoReactive<AdaptiveColor>,
    weight: u16,
    line_height: f32,
) -> Text {
    text(value)
        .font_family(MONO_FONT_FAMILY)
        .font_weight(FontWeight(weight))
        .text_size(px(12.0))
        .line_height(px(line_height))
        .text_color(foreground)
        .min_w(px(0.0))
}

#[derive(Clone, Copy)]
struct Rail {
    width: Memo<f32>,
    palette: Palette,
    i18n: I18n,
    cache: StringCache,
}

impl Rail {
    fn empty(self) -> View {
        view()
            .test_id("rton-hex-inspector-empty")
            .min_h(px(160.0))
            .p(px(16.0))
            .items_center()
            .justify_center()
            .child(self.note("hex-inspector-empty").text_center())
    }

    fn section(self, id: &'static str, heading: Option<&'static str>) -> View {
        let p = self.palette;
        let block = view()
            .test_id(id)
            .min_w(px(0.0))
            .flex_shrink_0()
            .rounded(px(17.0))
            .p(px(12.0))
            .gap(px(8.0))
            .bg(rgb(mix(p.tool_surface(), p.control_hover, 58)));
        let Some(key) = heading else {
            return block;
        };
        let glyph = match key {
            "hex-inspector-tag" => TAG,
            "hex-inspector-payload" => icons::STACK,
            "hex-inspector-varint" => NUMBER,
            "hex-inspector-string-table" => studio::LIST,
            _ => TEXT,
        };
        block.child(
            view()
                .flex_row()
                .items_center()
                .gap(px(7.0))
                .mb(px(3.0))
                .child(icon(glyph, p.accent_text, 16.0))
                .child(label(self.i18n.t(key), 14.0, 660, p.ink).role(AccessibilityRole::Header)),
        )
    }

    fn metrics(self, byte: u8) -> View {
        let p = self.palette;
        let width = self.width;
        let metric = |key, value: String, primary| {
            let caption = self.i18n.t(key);
            let ink = if primary { p.on_soft } else { p.ink };
            view()
                .test_id("rton-hex-inspector-metric")
                .min_w(px(0.0))
                .flex_1()
                .h(px(62.0))
                .items_center()
                .justify_center()
                .gap(px(3.0))
                .rounded(px(12.0))
                .bg(rgb(if primary {
                    p.accent_soft
                } else {
                    p.tool_surface()
                }))
                .child(
                    text(move || {
                        if key == "hex-inspector-decimal" && width.get() < 296.0 {
                            SharedString::from("DEC")
                        } else {
                            SharedString::from(caption.clone())
                        }
                    })
                    .text_size(px(11.0))
                    .line_height(px(15.0))
                    .font_weight(FontWeight(540))
                    .text_color(rgb(if primary { ink } else { p.muted }))
                    .truncate(),
                )
                .child(
                    mono(SharedString::from(value), rgb(ink), 650, 22.0)
                        .text_size(move || px(if width.get() < 270.0 { 15.0 } else { 18.0 }))
                        .number_of_lines(1),
                )
        };
        view()
            .flex_row()
            .gap(px(4.0))
            .child(metric("hex-inspector-byte", format!("0x{byte:02X}"), true))
            .child(metric("hex-inspector-decimal", byte.to_string(), false))
            .child(metric(
                "hex-inspector-ascii",
                ascii(byte).to_string(),
                false,
            ))
    }

    fn bits(self, byte: u8) -> View {
        let p = self.palette;
        view()
            .test_id("rton-hex-inspector-bits")
            .flex_row()
            .gap(px(3.0))
            .role(AccessibilityRole::Group)
            .label(format!("0b{byte:08b}"))
            .children((0..8).rev().map(|shift| {
                let set = byte & (1 << shift) != 0;
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(26.0))
                    .accessible(false)
                    .when(shift == 3, |v| v.ml(px(5.0)))
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .bg(rgb(if set { p.accent_soft } else { p.tool_surface() }))
                    .child(mono(
                        if set { "1" } else { "0" },
                        rgb(if set { p.on_soft } else { p.muted }),
                        600,
                        16.0,
                    ))
            }))
    }

    fn row(self, key: &'static str, value: impl Into<SharedString>, strong: bool) -> View {
        self.detail(self.i18n.t(key), value, strong)
    }

    fn detail(
        self,
        title: impl Into<SharedString>,
        value: impl Into<SharedString>,
        strong: bool,
    ) -> View {
        let width = self.width;
        view()
            .test_id("rton-hex-inspector-row")
            .min_w(px(0.0))
            .flex_row()
            .items_start()
            .gap(px(8.0))
            .child(
                label(title, 12.0, 500, self.palette.muted)
                    .w(move || px(((width.get() - 52.0) * 0.34).clamp(65.0, 124.0)))
                    .flex_shrink_0(),
            )
            .child(
                mono(
                    value.into(),
                    rgb(if strong {
                        self.palette.on_soft
                    } else {
                        self.palette.ink
                    }),
                    if strong { 650 } else { 450 },
                    17.0,
                )
                .flex_1(),
            )
    }

    fn note(self, key: &'static str) -> Text {
        label(self.i18n.t(key), 12.0, 400, self.palette.muted)
    }

    fn sections(self, document: &ByteDocument, offset: usize, byte: u8) -> View {
        let mut basics = self
            .section("rton-hex-inspector-section-basic", None)
            .p(px(9.0))
            .child(self.metrics(byte))
            .child(self.bits(byte));
        if let Some(region) = inspect_special_region(document, offset) {
            basics = basics.child(self.row("hex-inspector-region", region, false));
        }
        let tag = rton_tag_info(byte);
        let tag_block = self.section("rton-hex-inspector-section-tag", Some("hex-inspector-tag"));
        let tag_block = if let Some(tag) = tag {
            tag_block
                .child(self.row(
                    "hex-inspector-tag",
                    format!("{} · 0x{byte:02X}", tag.name),
                    true,
                ))
                .child(self.row("hex-inspector-category", tag.category, false))
                .child(self.row("hex-inspector-payload-kind", tag.payload_kind, false))
        } else {
            tag_block.child(self.note("hex-inspector-unknown-tag"))
        };
        let mut result = view()
            .px(px(10.0))
            .pb(px(10.0))
            .gap(px(6.0))
            .child(basics)
            .child(tag_block);
        if let Some(payload) = inspect_rton_payload(document, offset, byte, tag) {
            let mut block = self
                .section(
                    "rton-hex-inspector-section-payload",
                    Some("hex-inspector-payload"),
                )
                .child(self.detail(payload.label, payload.value, true));
            if let Some(bytes) = payload.bytes {
                block = block.child(self.row("hex-inspector-bytes", bytes, false));
            }
            if let Some(range) = payload.range {
                block = block.child(self.row("hex-inspector-range", range, false));
            }
            result = result.child(block);
        }
        if let Some(data) = read_rton_varint(document, offset) {
            result = result.child(
                self.section(
                    "rton-hex-inspector-section-varint",
                    Some("hex-inspector-varint"),
                )
                .child(self.row("hex-inspector-unsigned", data.value, true))
                .child(self.row("hex-inspector-zigzag", data.zigzag, false))
                .child(self.row(
                    "hex-inspector-length",
                    self.i18n.t_args(
                        "hex-inspector-byte-count",
                        &[("count", data.length.to_string())],
                    ),
                    false,
                ))
                .child(self.row("hex-inspector-bytes", data.bytes, false))
                .child(self.row(
                    "hex-inspector-next-offset",
                    format_inspector_offset(data.next_offset),
                    false,
                )),
            );
        }
        if matches!(byte, 0x81 | 0x82 | 0x90..=0x93 | 0xb0..=0xb7) {
            result = result.child(self.strings(document, byte, offset));
        }
        if let Some(run) = inspect_ascii_run(document, offset) {
            result = result.child(
                self.section(
                    "rton-hex-inspector-section-ascii-run",
                    Some("hex-inspector-ascii-run"),
                )
                .child(self.row(
                    "hex-inspector-range",
                    format!(
                        "{}..{}",
                        format_inspector_offset(run.start),
                        format_inspector_offset(run.end)
                    ),
                    false,
                ))
                .child(
                    scroll()
                        .test_id("rton-hex-inspector-preview")
                        .max_h(px(92.0))
                        .rounded(px(11.0))
                        .bg(rgb(self.palette.tool_surface()))
                        .child(view().p(px(9.0)).child(mono(
                            SharedString::from(run.text),
                            rgb(self.palette.on_soft),
                            500,
                            17.0,
                        ))),
                ),
            );
        }
        result
    }

    fn strings(self, document: &ByteDocument, byte: u8, offset: usize) -> View {
        let RtonStringInspection {
            info,
            counts,
            limited,
            error,
        } = if RtonStringTableIndex::needs_tables(byte)
            && (1..=RtonStringTableIndex::SCAN_LIMIT).contains(&offset)
        {
            self.cache.with(|entry| {
                // Snapshot identity is O(1); edits/undo change it, while
                // cursor moves reuse the same prefix index for every tag.
                let (_, index) = entry.get_or_insert_with(|| {
                    (document.clone(), RtonStringTableIndex::build(document))
                });
                index.inspect_at(document, offset)
            })
        } else {
            RtonStringTableIndex::default().inspect_at(document, offset)
        };
        let mut block = self.section(
            "rton-hex-inspector-section-string-table",
            Some("hex-inspector-string-table"),
        );
        if let Some(info) = info {
            block = self.string_rows(block, info);
        }
        if let Some((narrow, wide)) = counts {
            block = block.child(self.row(
                "hex-inspector-table-counts",
                if matches!(byte, 0xb0..=0xb7) {
                    format!("Latin-1 {narrow} · UTF-32LE {wide}")
                } else {
                    format!("Latin-1 {narrow} · UTF-8 {wide}")
                },
                false,
            ));
        }
        self.scan_notes(block, limited, error.as_deref())
    }

    fn string_rows(self, mut block: View, info: RtonStringInfo) -> View {
        let mode = match info.mode {
            RtonStringMode::Direct => "hex-inspector-direct",
            RtonStringMode::Definition => "hex-inspector-definition",
            RtonStringMode::Reference => "hex-inspector-reference",
        };
        block = block
            .child(self.row("hex-inspector-mode", self.i18n.t(mode), false))
            .child(self.row("hex-inspector-encoding", info.encoding, false));
        if let Some(table) = info.table {
            block = block.child(self.row("hex-inspector-table", table, false));
        }
        if let Some(location) = info.location {
            let (label, value) = match location {
                RtonStringLocation::TableIndex(index) => ("hex-inspector-index", index.to_string()),
                RtonStringLocation::DataOffset(offset) => {
                    ("hex-inspector-data-offset", offset.to_string())
                }
            };
            block = block.child(self.row(label, value, true));
        }
        for (key, value, strong) in [
            ("hex-inspector-length", info.length, false),
            ("hex-inspector-bytes", info.byte_length, false),
            ("hex-inspector-text", info.text, false),
            ("hex-inspector-resolved", info.resolved_text, true),
        ] {
            if let Some(value) = value {
                block = block.child(self.row(key, value, strong));
            }
        }
        self.scan_notes(block, info.scan_limited, info.scan_error.as_deref())
    }

    fn scan_notes(self, mut block: View, limited: bool, error: Option<&str>) -> View {
        if limited {
            block = block.child(self.note("hex-inspector-scan-limited"));
        }
        if let Some(error) = error {
            block = block.child(label(
                self.i18n
                    .t_args("hex-inspector-scan-error", &[("message", error.to_owned())]),
                12.0,
                400,
                self.palette.muted,
            ));
        }
        block
    }
}

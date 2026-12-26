//! The Hex rail uses the same ordered, independently bordered sections as
//! the Dioxus byte inspector. Its header and scroll viewport stay mounted
//! between caret moves and while the rail is being resized.

use nsh_core::prelude::*;
use rton_editor_core::{
    ByteDocument, RtonStringInfo, RtonStringInspection, RtonStringMode, RtonStringTableIndex,
    format_inspector_offset, inspect_ascii_run, inspect_rton_payload, inspect_special_region,
    read_rton_varint, rton_tag_info,
};

use super::{Grid, I18n, Palette, ascii, selected};
use crate::{ui::label, workspaces::rton::MONO_FONT_FAMILY};

type Pick = Option<(ByteDocument, usize, u8)>;
type StringCache = Stored<Option<(ByteDocument, RtonStringTableIndex)>>;

pub(super) fn panel(grid: Grid, width: Signal<f32>, locale: Signal<&'static str>) -> View {
    let pick: Memo<Pick> = computed(move || selected(grid));
    let cache: StringCache = stored(None);
    view()
        .w(move || px(width.get()))
        .flex_shrink_0()
        .min_h(px(0.0))
        .bg(move || rgba(if dark() { 0x1a1d21eb } else { 0xfdfefeeb }))
        .test_id("rton-hex-inspector")
        .child(when(
            move || pick.with(Option::is_some),
            move || header(pick, locale),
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

fn header(pick: Memo<Pick>, locale: Signal<&'static str>) -> View {
    view()
        .test_id("rton-hex-inspector-header")
        .h(px(34.55))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(10.0))
        .gap(px(10.0))
        .border_b_1()
        .border_color(move || rgb(Palette::current().border))
        .bg(move || rgb(raised(Palette::current())))
        .child(
            text(move || SharedString::from(I18n::new(locale.get()).t("hex-inspector-title")))
                .font_weight(FontWeight(650))
                .text_size(px(13.0))
                .line_height(px(17.55))
                .text_color(move || rgb(Palette::current().ink))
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
                move || rgb(Palette::current().muted),
                400,
                14.85,
            )
            .test_id("rton-hex-inspector-offset")
            .flex_shrink_0()
            .whitespace_nowrap(),
        )
}

fn raised(palette: Palette) -> u32 {
    if palette.dark {
        palette.control
    } else {
        palette.card
    }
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
        .text_size(px(11.0))
        .line_height(px(line_height))
        .text_color(foreground)
        .min_w(px(0.0))
}

#[derive(Clone, Copy)]
struct Rail {
    width: Signal<f32>,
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
        let block = view()
            .test_id(id)
            .min_w(px(0.0))
            .flex_shrink_0()
            .p(px(10.0))
            .gap(px(6.0))
            .border_b_1()
            .border_color(rgb(self.palette.border));
        if let Some(key) = heading {
            block.child(
                label(
                    self.i18n.t(key).to_uppercase(),
                    11.0,
                    700,
                    self.palette.accent_text,
                )
                .mb(px(2.0)),
            )
        } else {
            block
        }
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
                label(title, 12.0, 400, self.palette.muted)
                    .w(move || px(((width.get() - 28.0) * 0.38 / 1.38).max(72.0)))
                    // Preserve the 12px × 1.35 row rail. Intrinsic text
                    // sizing otherwise rounds up each row independently.
                    .h(px(16.2))
                    .flex_shrink_0()
                    .truncate(),
            )
            .child(
                mono(
                    value.into(),
                    rgb(if strong {
                        self.palette.ink
                    } else {
                        self.palette.muted
                    }),
                    500,
                    14.85,
                )
                .flex_1(),
            )
    }

    fn note(self, key: &'static str) -> Text {
        label(self.i18n.t(key), 12.0, 400, self.palette.muted)
    }

    fn sections(self, document: &ByteDocument, offset: usize, byte: u8) -> View {
        let address = format_inspector_offset(offset);
        let hex_byte = format!("0x{byte:02X}");
        let mut basics = self
            .section("rton-hex-inspector-section-basic", None)
            .child(self.row("hex-inspector-offset", address, false))
            .child(self.row("hex-inspector-byte", hex_byte.clone(), false))
            .child(self.row("hex-inspector-decimal", byte.to_string(), false))
            .child(self.row("hex-inspector-ascii", ascii(byte).to_string(), false));
        if let Some(region) = inspect_special_region(document, offset) {
            basics = basics.child(self.row("hex-inspector-region", region, false));
        }
        let tag = rton_tag_info(byte);
        let tag_block = self.section("rton-hex-inspector-section-tag", Some("hex-inspector-tag"));
        let tag_block = if let Some(tag) = tag {
            tag_block
                .child(self.row(
                    "hex-inspector-tag",
                    format!("{} · {hex_byte}", tag.name),
                    true,
                ))
                .child(self.row("hex-inspector-category", tag.category, false))
                .child(self.row("hex-inspector-payload-kind", tag.payload_kind, false))
        } else {
            tag_block.child(self.note("hex-inspector-unknown-tag"))
        };
        let mut result = view().child(basics).child(tag_block);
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
                        .border_1()
                        .border_color(rgb(self.palette.border))
                        .rounded(px(4.0))
                        .bg(rgb(self.palette.control))
                        .child(view().p(px(6.0)).child(mono(
                            SharedString::from(run.text),
                            rgb(if self.palette.dark {
                                0xfdba74
                            } else {
                                0xb45309
                            }),
                            400,
                            15.95,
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
        if let Some((ascii, utf8)) = counts {
            block = block.child(self.row(
                "hex-inspector-table-counts",
                format!("ASCII {ascii} · UTF-8 {utf8}"),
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
        for (key, value, strong) in [
            ("hex-inspector-table", info.table.map(str::to_owned), false),
            ("hex-inspector-index", info.index, true),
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

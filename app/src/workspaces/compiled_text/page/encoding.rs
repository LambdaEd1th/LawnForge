use super::*;

pub(super) fn encoding(state: Workspace, tab: TextTab, palette: Palette) -> View {
    let busy = move || state.io.busy.get();
    studio::panel(palette)
        .test_id("compiled-settings")
        .child(studio::heading(palette, SETTINGS, nsh_core::t!("converter.codec")).mb(px(16.0)))
        .child(
            view()
                .mb(px(12.0))
                .gap(px(7.0))
                .child(compiled_field_label(
                    nsh_core::t!("converter.input-type"),
                    palette,
                ))
                .child(dynamic(move || {
                    let kind = tab.model.with(|model| model.kind);
                    studio::rail(palette)
                        .test_id("compiled-source-kind")
                        .children(
                            [
                                (nsh_core::t!("converter.plain"), SourceKind::Plain),
                                ("Compiled".to_owned(), SourceKind::Compiled),
                            ]
                            .map(|(name, choice)| {
                                studio::segment(
                                    palette,
                                    name,
                                    move || choice == kind,
                                    move || {
                                        state.request(Confirmation::Reinterpret(tab, choice));
                                    },
                                )
                                .flex_1()
                                .disabled(busy)
                            }),
                        )
                })),
        )
        .child(
            view()
                .mb(px(12.0))
                .gap(px(7.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(compiled_field_label("Seed", palette))
                        .child(label("UTF-8", 11.0, 650, palette.muted)),
                )
                .child(
                    crate::ui::form::text_input(palette)
                        .label("Seed")
                        .placeholder(nsh_core::t!("converter.seed"))
                        .masked(true)
                        .auto_fill(AutoFill::Off)
                        .test_id("compiled-seed")
                        .value(move || tab.model.with(|model| model.seed.clone()))
                        .on_change(move |seed: &str| tab.set_seed(seed))
                        .disabled(busy)
                        .w_full()
                        .h(px(40.0))
                        .px(px(11.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                        .text_color(rgb(palette.ink))
                        .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                        .text_size(px(14.0))
                        .focus_visible(move |style| {
                            let ink = if palette.dark {
                                palette.accent
                            } else {
                                palette.accent_text
                            };
                            style
                                .outline(px(2.0))
                                .outline_offset(px(1.0))
                                .outline_color(rgb(ink))
                        }),
                ),
        )
        .child(
            view()
                .mb(px(12.0))
                .gap(px(7.0))
                .child(compiled_field_label(
                    nsh_core::t!("converter.smf-header"),
                    palette,
                ))
                .child(dynamic(move || {
                    let variant = tab.model.with(|model| model.variant);
                    studio::rail(palette)
                        .test_id("compiled-smf-variant")
                        .children(
                            [
                                ("32-bit", HeaderVariant::Compact32),
                                ("64-bit", HeaderVariant::Extended64),
                            ]
                            .map(|(name, choice)| {
                                studio::segment(
                                    palette,
                                    name,
                                    move || choice == variant,
                                    move || {
                                        tab.set_variant(choice);
                                    },
                                )
                                .flex_1()
                                .disabled(busy)
                            }),
                        )
                })),
        )
        .child(
            crate::ui::form::compression_level(
                palette,
                nsh_core::t!("converter.zlib-level"),
                move || tab.model.with(|model| model.level),
                busy,
                move |level| tab.set_level(level),
            )
            .test_id("compiled-zlib")
            .mb(px(15.0)),
        )
        .child(dynamic(move || {
            let locked = tab.initial.with(Option::is_none);
            let needs_encoding = !locked && !tab.model.with(|model| model.encoded_current());
            let (title, glyph) = if locked {
                (nsh_core::t!("converter.decode"), KEY)
            } else if tab.model.with(|model| model.encoded.is_some()) {
                (nsh_core::t!("converter.reencode"), FILE)
            } else {
                (nsh_core::t!("converter.encode"), FILE)
            };
            studio::action(palette, title, glyph, locked || needs_encoding, move || {
                state.process(tab)
            })
            .test_id("compiled-process")
            .w_full()
            .mb(px(10.0))
            .disabled(move || busy() || tab.model.with(|model| model.seed.is_empty()))
        }))
        .child(
            label(
                nsh_core::t!("converter.seed-note"),
                11.0,
                400,
                palette.muted,
            )
            .line_height(px(14.0)),
        )
}

pub(super) fn pipeline(tab: TextTab, p: Palette) -> View {
    studio::panel(p)
        .test_id("compiled-pipeline")
        .child(studio::heading(p, PIPE, nsh_core::t!("converter.formats")).mb(px(10.0)))
        .child(dynamic(move || {
            tab.model.with(|m| {
                let info = m.metadata;
                let plain = if tab.initial.with(Option::is_some) {
                    ui::units(tab.text.with(|s| s.len()) as u64)
                } else {
                    nsh_core::t!("studio-locked")
                };
                let size = |bytes: Option<u64>| bytes.map(ui::units).unwrap_or_else(|| "—".into());
                let mut stages = [
                    ("UTF-8", plain),
                    ("SMF / zlib", size(info.map(|meta| meta.container_size))),
                    ("Rijndael-192", size(info.map(|meta| meta.ciphertext_size))),
                    ("Base64", size(info.map(|meta| meta.encoded_size))),
                ];
                if tab.initial.with(Option::is_none) {
                    stages.reverse();
                }
                view()
                    .min_w(px(0.0))
                    .gap(px(4.0))
                    .child(
                        (info.is_some() && !m.encoded_current()).then(|| {
                            label(nsh_core::t!("studio-last-build"), 12.0, 600, p.warning)
                        }),
                    )
                    .children(stages.into_iter().enumerate().map(|(i, (name, value))| {
                        view()
                            .test_id("compiled-step")
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                view()
                                    .size(px(24.0))
                                    .rounded(px(8.0))
                                    .items_center()
                                    .justify_center()
                                    .bg(rgb(p.accent_soft))
                                    .child(label((i + 1).to_string(), 12.0, 620, p.on_soft)),
                            )
                            .child(studio::fact(p, name, value).flex_1())
                    }))
                    .child(studio::fact(
                        p,
                        nsh_core::t!("converter.smf-header"),
                        info.map_or(m.variant, |meta| meta.variant).label(),
                    ))
                    .child(studio::fact(
                        p,
                        nsh_core::t!("studio-files"),
                        compiled_output_name(&m.name),
                    ))
            })
        }))
}

fn compiled_field_label(title: impl Into<SharedString>, p: Palette) -> Text {
    label(title, 13.0, 570, p.ink)
}

use super::*;

pub(super) fn flow(p: Palette, tab: &CryptTab) -> View {
    let doc = &tab.document;
    let wrapped = doc.source_kind == SourceKind::Wrapped;
    let kind = nsh_core::t!(output_kind_key(tab));
    let size = tab
        .result
        .as_deref()
        .map(|data| format_bytes(data.len()))
        .unwrap_or_else(|| "—".to_string());
    studio::panel(p)
        .test_id("crypt-flow")
        .child(studio::heading(p, glyph_path("output"), nsh_core::t!("studio-output")).mb(px(10.0)))
        .child(
            label(tab.output_name(), 15.0, 640, p.ink)
                .test_id("crypt-output-file")
                .number_of_lines(2)
                .tooltip(crate::ui::tooltip(tab.output_name()))
                .mb(px(6.0)),
        )
        .child(studio::fact(p, nsh_core::t!("converter.output-size"), size))
        .child(studio::fact(p, nsh_core::t!("converter.output-type"), kind))
        .child(studio::fact(
            p,
            nsh_core::t!("converter.declared"),
            doc.declared_raw_size
                .map_or_else(|| "—".to_string(), format_bytes),
        ))
        .child(studio::fact(
            p,
            nsh_core::t!("converter.header"),
            if wrapped { r"CRYPT_RES\n\0" } else { "—" },
        ))
}

// Show the actual affected prefix of the payload. A short raw file is
// passed through. The wrapper itself is not part of the prefix.
fn scope(p: Palette, tab: &CryptTab) -> View {
    let doc = &tab.document;
    let len = doc.declared_raw_size.unwrap_or(doc.source.len());
    let affected = if doc.source_kind == SourceKind::Raw && len < tab.limit {
        0
    } else {
        len.min(tab.limit)
    };
    view()
        .test_id("crypt-scope")
        .gap(px(6.0))
        .mb(px(16.0))
        .child(studio::fact(
            p,
            nsh_core::t!("studio-prefix"),
            format!("{} / {}", format_bytes(affected), format_bytes(len)),
        ))
        .child(studio::meter(p, affected as u64, len as u64, p.accent))
}

pub(super) fn settings(state: CryptWorkspace, palette: Palette, id: u64, kind: SourceKind) -> View {
    let busy = move || state.busy();
    studio::panel(palette)
        .test_id("crypt-settings")
        .child(
            studio::heading(
                palette,
                glyph_path("settings"),
                nsh_core::t!("converter.settings"),
            )
            .test_id("crypt-settings-heading")
            .mb(px(18.0)),
        )
        .child(parameter_row(
            palette,
            nsh_core::t!("converter.key"),
            label("UTF-8", 11.0, 600, palette.muted).test_id("crypt-key-encoding"),
            form::property_input(palette)
                .test_id("crypt-key-field")
                .masked(true)
                .auto_fill(AutoFill::Off)
                .auto_correct(false)
                .value(move || state.tab(id).map_or_else(String::new, |tab| tab.key))
                .disabled(busy)
                .on_change(move |value: &str| state.edit(id, |tab| tab.key = value.to_owned())),
        ))
        .child(parameter_row(
            palette,
            nsh_core::t!("converter.range"),
            text(move || {
                state.tab(id).map_or_else(SharedString::default, |tab| {
                    SharedString::from(format!("{} bytes", tab.limit))
                })
            })
            .test_id("crypt-range-bytes")
            .text_size(px(11.0))
            .font_weight(FontWeight(700))
            .font_family(PREVIEW_MONO)
            .text_color(rgb(palette.accent_text)),
            form::property_input(palette)
                .test_id("crypt-range-field")
                .keyboard_type(KeyboardType::Number)
                .value(move || {
                    state
                        .tab(id)
                        .map_or_else(String::new, |tab| tab.limit.to_string())
                })
                .disabled(busy)
                .on_change(move |value: &str| match value.parse::<usize>() {
                    Ok(limit) => {
                        state.edit(id, |tab| tab.limit = limit);
                        state.status.set(None);
                    }
                    Err(_) => state.status(nsh_core::t!("converter.invalid-range"), Tone::Error),
                }),
        ))
        .child(
            studio::rail(palette)
                .test_id("crypt-presets")
                .mb(px(9.0))
                .children([64, 128, DEFAULT_LIMIT].map(|limit| {
                    studio::segment(
                        palette,
                        limit.to_string(),
                        move || state.tab(id).is_some_and(|tab| tab.limit == limit),
                        move || {
                            state.edit(id, |tab| tab.limit = limit);
                            state.status.set(None);
                        },
                    )
                    .test_id("crypt-preset")
                    .disabled(busy)
                    .flex_1()
                })),
        )
        .child(dynamic(move || {
            state.tab(id).map(|tab| scope(palette, &tab))
        }))
        .child(dynamic(move || {
            state.tab(id).map(|tab| {
                let dirty = tab.dirty();
                let operation = nsh_core::t!(kind.operation_key());
                let action = if tab.result.is_none() {
                    nsh_core::t!("converter.start", operation = operation)
                } else if dirty {
                    nsh_core::t!("converter.apply-again", operation = operation)
                } else {
                    nsh_core::t!("converter.again", operation = operation)
                };
                process_button(
                    state,
                    palette,
                    id,
                    action,
                    tab.document.source_kind == SourceKind::Wrapped,
                    dirty,
                )
            })
        }))
        .child(dynamic(move || {
            state.tab(id).map(|tab| {
                let (message, color) = if tab.document.source_kind == SourceKind::Wrapped {
                    (nsh_core::t!("converter.key-note"), palette.warning)
                } else if tab.document.source.len() < tab.limit {
                    (nsh_core::t!("converter.range-note"), palette.warning)
                } else {
                    (nsh_core::t!("converter.local-note"), palette.muted)
                };
                label(message, 12.0, 450, color)
                    .test_id("crypt-settings-note")
                    .mx(px(2.0))
                    .mt(px(11.0))
                    .line_height(px(18.0))
            })
        }))
}

fn parameter_row(palette: Palette, name: String, hint: impl IntoElement, control: Input) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(7.0))
        .mb(px(12.0))
        .child(
            view()
                .test_id("crypt-setting-caption")
                .flex_row()
                .h(px(18.0))
                .items_center()
                .justify_between()
                .child(form::field_label(palette, name.clone()))
                .child(hint),
        )
        .child(control.label(name).w_full())
}

fn process_button(
    state: CryptWorkspace,
    palette: Palette,
    id: u64,
    action: String,
    decrypt: bool,
    dirty: bool,
) -> View {
    studio::action(
        palette,
        action,
        glyph_path(if decrypt { "unlock" } else { "lock" }),
        dirty,
        move || state.process(id),
    )
    .test_id("crypt-process")
    .disabled(move || state.busy())
    .w_full()
}

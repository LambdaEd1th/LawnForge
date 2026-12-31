use super::*;

fn target_label(target: ExportTarget, source: SourceFormat) -> String {
    use ExportTarget::*;
    match target {
        Automatic => nsh_core::t!(match source {
            SourceFormat::Wem => "wem.auto",
            SourceFormat::Wav => "wem.auto-pcm",
            SourceFormat::Ogg => "wem.auto-vorbis",
            SourceFormat::Opus => "wem.auto-opus",
            SourceFormat::Aac => "wem.auto-aac",
            SourceFormat::Mp4 => "processing.audio-preview-only",
        }),
        Wav => nsh_core::t!("wem.wav"),
        Ogg => "Ogg Vorbis".into(),
        Opus => "Ogg Opus (.opus)".into(),
        Aac => "M4A / AAC".into(),
        PcmWem => "PCM WEM".into(),
        PtAdpcmWem => "PTADPCM WEM".into(),
        ImaAdpcmWem => "IMA ADPCM WEM".into(),
        OpusWem => "Opus WEM".into(),
        VorbisWem => "Vorbis WEM".into(),
        AacWem => "AAC WEM".into(),
    }
}

fn target_detail(target: ExportTarget, source: SourceFormat) -> String {
    use ExportTarget::*;
    nsh_core::t!(match (target, source) {
        (Automatic, SourceFormat::Wem) => "wem.choose",
        (Automatic, SourceFormat::Mp4) => "processing.audio-preview-only",
        (Wav, _) => "wem.decode",
        (Ogg, _) => "wem.vorbis",
        (Opus, _) => "wem.opus",
        (Aac, _) => "wem.aac",
        (PtAdpcmWem, _) => "wem.ptadpcm",
        (ImaAdpcmWem, _) => "wem.ima-adpcm",
        (OpusWem, SourceFormat::Wav) => "wem.opus-encode",
        (OpusWem, _) | (Automatic, SourceFormat::Opus) => "wem.opus-wem",
        (PcmWem, _) | (Automatic, SourceFormat::Wav) => "wem.pcm-wem",
        (VorbisWem, _) | (Automatic, SourceFormat::Ogg) => "wem.vorbis-wem",
        (AacWem, _) | (Automatic, SourceFormat::Aac) => "wem.aac-wem",
    })
}

pub(super) fn converter(state: Workspace, tab: Tab, doc: &Document, p: Palette) -> View {
    let choices = model::available_targets(&doc.info);
    let source = doc.info.format;
    let disabled_reason = choices.is_empty().then(|| {
        doc.warning
            .as_ref()
            .map(|warning| crate::i18n::Message::from(warning).resolve())
            .unwrap_or_else(|| nsh_core::t!("processing.audio-preview-only"))
    });
    let busy = move || state.io.busy.get();
    studio::panel(p)
        .test_id("wem-converter")
        .role(AccessibilityRole::Region)
        .label(nsh_core::t!("wem.convert-export"))
        .child(
            studio::heading(p, CONVERT, nsh_core::t!("wem.convert-export"))
                .test_id("wem-converter-heading"),
        )
        .child(wem_target_field(state, tab, p, choices, source))
        .child(dynamic(move || {
            let detail = disabled_reason
                .clone()
                .unwrap_or_else(|| target_detail(tab.target.get(), source));
            label(detail, 13.0, 460, p.muted)
                .test_id("wem-target-detail")
                .mt(px(9.0))
                .mb(px(15.0))
                .line_height(px(19.0))
        }))
        .child(dynamic(move || {
            studio::action(
                p,
                wem_conversion_label(busy()),
                CONVERT,
                tab.output.with(Option::is_none),
                move || state.convert(tab),
            )
            .test_id("wem-convert")
            .disabled(move || busy() || choices.is_empty())
        }))
        .child((!choices.is_empty()).then(|| {
            dynamic(move || {
                if let Some(output) = tab.output.get() {
                    wem_generated_output(state, tab, output, p)
                } else {
                    wem_output_placeholder(p)
                }
            })
        }))
}

fn wem_conversion_label(busy: bool) -> String {
    if busy {
        nsh_core::t!("wem.converting")
    } else {
        nsh_core::t!("wem.convert")
    }
}

fn wem_target_field(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    choices: &'static [ExportTarget],
    source: SourceFormat,
) -> View {
    use crate::ui::select::field_select;

    let caption = nsh_core::t!("common.output-format");
    let values = choices
        .iter()
        .map(|&choice| SelectItem::new(target_key(choice), target_label(choice, source)))
        .collect::<Vec<_>>();
    view()
        .test_id("wem-output-format")
        .mt(px(14.0))
        .gap(px(8.0))
        .min_w(px(0.0))
        .flex_shrink_0()
        .child(label(caption.clone(), 13.0, 560, palette.muted).line_height(px(14.0)))
        .child(
            field_select(palette, 42.0, move || {
                if choices.is_empty() {
                    "—".into()
                } else {
                    target_label(tab.target.get(), source).into()
                }
            })
            .accessibility_label(caption)
            .items(values)
            .value(move || nsh_base::SelectValue::from(target_key(tab.target.get())))
            .disabled(move || state.io.busy.get() || choices.is_empty())
            .on_change(move |value: &Option<SharedString>| {
                if let Some(choice) = choices
                    .iter()
                    .copied()
                    .find(|&choice| value.as_deref() == Some(target_key(choice)))
                {
                    state.select_target(tab, choice);
                }
            }),
        )
}

fn wem_output_frame(palette: Palette) -> View {
    card(palette, 16.0)
        .mt(px(13.0))
        .flex_shrink_0()
        .bg(rgb(palette.control))
}

fn wem_output_placeholder(palette: Palette) -> View {
    wem_output_frame(palette)
        .test_id("wem-output-placeholder")
        .min_h(px(72.0))
        .p(px(12.0))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            icon(
                "m12 3 1.4 4.6L18 9l-4.6 1.4L12 15l-1.4-4.6L6 9l4.6-1.4L12 3Z",
                palette.faint,
                20.0,
            )
            .flex_shrink_0(),
        )
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(
                    label(nsh_core::t!("wem.empty"), 11.0, 650, palette.muted)
                        .line_height(px(14.0)),
                )
                .child(
                    label(
                        nsh_core::t!("wem.ready-to-export"),
                        11.0,
                        400,
                        palette.muted,
                    )
                    .line_height(px(14.0)),
                ),
        )
}

fn wem_generated_output(state: Workspace, tab: Tab, output: Converted, palette: Palette) -> View {
    let mark = if output.name.to_ascii_lowercase().ends_with(".wem") {
        "W"
    } else {
        "∿"
    };
    wem_output_frame(palette)
        .test_id("wem-output")
        .p(px(11.0))
        .gap(px(10.0))
        .child(
            view()
                .test_id("wem-output-result")
                .flex_row()
                .items_center()
                .gap(px(9.0))
                .child(wem_file_mark(mark, 34.0, 11.0, palette))
                .child(wem_file_labels(
                    output.name,
                    nsh_core::t!(
                        "wem.generated",
                        size = wem_display_bytes(output.bytes.len() as u64)
                    ),
                    palette,
                ))
                .child(
                    view()
                        .w(px(20.0))
                        .h(px(20.0))
                        .rounded_full()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .accessibility_elements_hidden(true)
                        .bg(rgb(palette.accent_soft))
                        .child(label("✓", 11.0, 650, palette.accent_text)),
                ),
        )
        .child(
            studio::action(
                palette,
                nsh_core::t!("common.export"),
                DOWNLOAD,
                true,
                move || state.export(tab),
            )
            .test_id("wem-save")
            .disabled(move || state.io.busy.get()),
        )
}

fn target_key(target: ExportTarget) -> &'static str {
    match target {
        ExportTarget::Automatic => "automatic",
        ExportTarget::Wav => "wav",
        ExportTarget::Ogg => "ogg",
        ExportTarget::Opus => "opus",
        ExportTarget::Aac => "aac",
        ExportTarget::PcmWem => "pcm-wem",
        ExportTarget::PtAdpcmWem => "ptadpcm-wem",
        ExportTarget::ImaAdpcmWem => "ima-adpcm-wem",
        ExportTarget::OpusWem => "opus-wem",
        ExportTarget::VorbisWem => "vorbis-wem",
        ExportTarget::AacWem => "aac-wem",
    }
}

mod converter;
mod empty;
mod player;
mod transport;
mod waveform;

use converter::converter;
use empty::empty;
pub(crate) use player::archive_player;
use player::player;
use transport::controls;
use waveform::waveform;

use super::playback::{BARS, Playback};
use super::workspace::{Converted, Document, Tab, Workspace};
use crate::ui::{sections::Sections, studio};
use nsh_base::{SelectItem, SliderValue, slider};
use nsh_core::{keymap::Keystroke, prelude::*};
use wem_tool::model;
use wem_tool::processing::{ExportTarget, SourceFormat};

use crate::{
    file_io::{Tone, with_drop},
    ui::workspace::{self as ui, DOWNLOAD},
    ui::{Palette, button, card, icon, label, launch, mix},
};

const AUDIO: &str =
    "M9 18V5l12-2v13m-12 2a3 3 0 1 0-6 0a3 3 0 0 0 6 0Zm12-2a3 3 0 1 0-6 0a3 3 0 0 0 6 0Z";
const OPEN_AUDIO: &str =
    "M3 7a3 3 0 0 1 3-3h4l2 2h6a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V7Zm0 3h18";
const PLAY: &str = "M8 5v14l11-7L8 5Z";
const PAUSE: &str = "M9 5v14m6-14v14";
const VOLUME: &str =
    "M4 10v4h4l5 4V6l-5 4H4m12-1c1 1 1.5 2 1.5 3S17 14 16 15m2-8c2 1.5 3 3.2 3 5s-1 3.5-3 5";
const MUTED: &str = "M4 10v4h4l5 4V6l-5 4H4m12 0 5 5m0-5-5 5";
const CONVERT: &str = "M3 7h17l-4-4m5 14H4l4 4";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WemLayout {
    Wide,
    Medium,
    Tablet,
    Phone,
    Tight,
}

impl WemLayout {
    fn at(host_width: f32) -> Self {
        if host_width <= 400.0 {
            Self::Tight
        } else if host_width <= 560.0 {
            Self::Phone
        } else if host_width <= 820.0 {
            Self::Tablet
        } else if host_width <= 1060.0 {
            Self::Medium
        } else {
            Self::Wide
        }
    }

    fn wide(self) -> bool {
        self == Self::Wide
    }

    fn stacked(self) -> bool {
        matches!(self, Self::Tablet | Self::Phone | Self::Tight)
    }

    fn phone(self) -> bool {
        matches!(self, Self::Phone | Self::Tight)
    }

    fn tight(self) -> bool {
        self == Self::Tight
    }
}

pub(crate) fn page(
    state: Workspace,
    shown: Memo<bool>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
    host_width: Memo<f32>,
) -> View {
    let sections = Sections::new();
    let layout = computed(move || WemLayout::at(host_width.get()));
    let scroll_ref = element_ref();
    effect(move || {
        let selected = state.active.get();
        // A view change can remove the previous scroll position on phones.
        let _ = sections.all();
        if shown.get() && selected.is_some() {
            after_answer(move || scroll_ref.scroll_to(point(px(0.0), px(0.0)), false));
        }
    });
    let page = ui::frame()
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
        .style_with(move |style| {
            if shown.get() {
                style.flex().flex_col()
            } else {
                style.hidden()
            }
        })
        .child(
            ui::workspace_card(Palette::current(), state.io, "launch.wem-drop")
                .relative()
                .bg(rgba(0))
                .rounded(px(0.0))
                .border(px(0.0))
                .child(when(
                    move || state.active.get().is_some(),
                    move || {
                        view()
                            .flex_1()
                            .min_h(px(0.0))
                            .gap(px(10.0))
                            .child(dynamic(move || {
                                tabs(state, Palette::current(), viewport)
                                    .child(sections.audio(Palette::current()))
                            }))
                            .child(
                                scroll()
                                    .test_id("wem-scroll")
                                    .element_ref(&scroll_ref)
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .w_full()
                                    .child(
                                        view()
                                            .min_w(px(0.0))
                                            .gap(px(10.0))
                                            .child(dynamic(move || {
                                                state.active.get().map(|tab| {
                                                    loaded(
                                                        sections,
                                                        state,
                                                        tab,
                                                        Palette::current(),
                                                        layout,
                                                        viewport,
                                                        viewport_height,
                                                    )
                                                })
                                            }))
                                            .child(dynamic(move || {
                                                status_footer(state, Palette::current())
                                            })),
                                    ),
                            )
                    },
                ))
                .child(when(
                    move || shown.get() && state.active.get().is_none(),
                    move || {
                        view()
                            .flex_1()
                            .min_h(px(0.0))
                            .gap(px(10.0))
                            .child(dynamic(move || empty(state, Palette::current())))
                            .child(dynamic(move || status_footer(state, Palette::current())))
                    },
                )),
        );
    with_drop(page, "wem-workspace", state.io, move |files| {
        if shown.get_untracked() {
            state.drop_files(files);
        }
    })
}

fn status_footer(state: Workspace, palette: Palette) -> Option<View> {
    state.io.status.get().map(|(message, tone)| {
        let tint = match tone {
            Tone::Normal => palette.accent_text,
            Tone::Warning => palette.warning,
            Tone::Error => palette.error,
        };
        card(palette, 12.0)
            .test_id("wem-status")
            .role(if tone == Tone::Error {
                AccessibilityRole::Alert
            } else {
                AccessibilityRole::Summary
            })
            .min_h(px(29.0))
            .flex_shrink_0()
            .px(px(11.0))
            .gap(px(8.0))
            .flex_row()
            .items_center()
            .bg(rgb(palette.strong_surface()))
            .child(
                view()
                    .size(px(6.0))
                    .rounded_full()
                    .bg(rgb(tint))
                    .flex_shrink_0(),
            )
            .child(label(message, 11.0, 400, palette.muted).number_of_lines(2))
    })
}

fn tabs(state: Workspace, palette: Palette, width: Memo<f32>) -> View {
    let tab_layout = crate::ui::document_tabs::Layout::new(width);
    ui::tab_row(
        palette,
        tab_layout,
        each(
            state.tabs,
            |tab| tab.id(),
            move |tab, _| {
                let tab = tab.get_untracked();
                let doc = tab.document.get();
                dynamic(move || {
                    ui::file_tab(
                        palette,
                        tab_layout,
                        doc.file.name.clone(),
                        state.active.get() == Some(tab),
                        None,
                        move || {
                            if !state.io.busy.get_untracked()
                                && state.active.get_untracked() != Some(tab)
                            {
                                batch(|| {
                                    state.activate(tab);
                                    state.io.status.set(None);
                                });
                            }
                        },
                        move || state.close(tab),
                    )
                })
            },
        ),
        ui::add_tab(palette, move || state.choose())
            .test_id("wem-open-tab")
            .ml(px(3.0))
            .disabled(move || state.io.busy.get()),
    )
}

fn loaded(
    sections: Sections,
    state: Workspace,
    tab: Tab,
    palette: Palette,
    layout: Memo<WemLayout>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
) -> View {
    let doc = tab.document.get();
    view()
        .test_id("wem-loaded")
        .gap(px(10.0))
        .min_w(px(0.0))
        .child(
            player(
                tab.playback,
                &doc,
                palette,
                layout,
                viewport,
                viewport_height,
            )
            .style_when(move || sections.secondary(), |s| s.hidden()),
        )
        .child(
            view()
                .test_id("wem-details")
                .min_w(px(0.0))
                .gap(px(10.0))
                .style_when(move || sections.primary(), |s| s.hidden())
                .style_when(move || !layout.get().phone(), |s| s.flex_row())
                .style_when(
                    move || sections.secondary(),
                    |s| s.w_full().max_w(px(950.0)).self_center(),
                )
                .child(
                    converter(state, tab, &doc, palette)
                        .style_when(move || !layout.get().phone(), |s| s.flex_1()),
                )
                .child(
                    source(tab, &doc, palette)
                        .style_when(
                            move || sections.secondary() && layout.get().phone(),
                            |s| s.hidden(),
                        )
                        .style_when(move || !layout.get().phone(), |s| s.w(percentage(0.42))),
                ),
        )
}

fn source(tab: Tab, doc: &Document, p: Palette) -> View {
    let info = doc.info.clone();
    let channels = doc
        .info
        .channels
        .map_or_else(|| nsh_core::t!("common.unknown"), channel_label);
    let rate = doc
        .info
        .sample_rate
        .map_or_else(|| nsh_core::t!("common.unknown"), model::sample_rate_label);
    studio::panel(p)
        .test_id("wem-source")
        .role(AccessibilityRole::Region)
        .label(nsh_core::t!("wem.source"))
        .gap(px(12.0))
        .child(studio::heading(p, AUDIO, nsh_core::t!("wem.source")).test_id("wem-source-heading"))
        .child(
            view()
                .test_id("wem-source-identity")
                .flex_row()
                .items_center()
                .gap(px(11.0))
                .child(
                    wem_file_mark(model::format_short(doc.info.format), 45.0, 14.0, p)
                        .test_id("wem-source-mark"),
                )
                .child(wem_file_labels(
                    doc.file.name.clone(),
                    model::format_label(doc.info.format).to_owned(),
                    p,
                )),
        )
        .child(
            view().test_id("wem-source-metadata").children(
                [
                    (nsh_core::t!("wem.codec"), doc.info.codec.clone()),
                    (nsh_core::t!("wem.channels"), channels),
                    (nsh_core::t!("wem.rate"), rate),
                    (
                        nsh_core::t!("archive-file-size"),
                        wem_display_bytes(doc.info.byte_size),
                    ),
                ]
                .map(|(title, value)| studio::fact(p, title, value)),
            ),
        )
        .child(view().flex_1())
        .child(
            view()
                .test_id("wem-source-route")
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(studio::badge(p, model::format_short(doc.info.format)))
                .child(icon(crate::ui::icons::ARROW, p.muted, 17.0))
                .child(dynamic(move || {
                    studio::badge(p, model::target_short(tab.target.get(), &info))
                })),
        )
}

fn wem_display_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

fn wem_file_labels(name: String, detail: String, palette: Palette) -> View {
    view()
        .min_w(px(0.0))
        .flex_1()
        .gap(px(4.0))
        .child(
            label(name, 14.0, 640, palette.ink)
                .line_height(px(19.0))
                .truncate(),
        )
        .child(
            label(detail, 11.0, 400, palette.muted)
                .line_height(px(14.0))
                .truncate(),
        )
}

fn wem_file_mark(mark: &'static str, size: f32, radius: f32, palette: Palette) -> View {
    view()
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .rounded(px(radius))
        .items_center()
        .justify_center()
        .accessibility_elements_hidden(true)
        .bg(rgb(palette.accent_soft))
        .child(
            label(mark, 11.0, 650, palette.muted)
                .font_family("ui-monospace, SFMono-Regular, Menlo, monospace"),
        )
}

fn wem_shadow(y: f32, blur: f32, spread: f32, color: u32) -> BoxShadow {
    BoxShadow {
        offset_y: px(y),
        blur: px(blur),
        spread: px(spread),
        color: rgba(color).into(),
        ..Default::default()
    }
}

fn time(seconds: f64) -> String {
    let whole = if seconds.is_finite() && seconds >= 0.0 {
        seconds as u64
    } else {
        0
    };
    if whole >= 3600 {
        format!("{}:{:02}:{:02}", whole / 3600, whole / 60 % 60, whole % 60)
    } else {
        format!("{}:{:02}", whole / 60, whole % 60)
    }
}

fn channel_label(channels: u16) -> String {
    match channels {
        1 => nsh_core::t!("wem.mono"),
        2 => nsh_core::t!("wem.stereo"),
        channels => nsh_core::t!("wem.count", channels = channels),
    }
}

#[cfg(test)]
mod layout_tests {
    use super::{BARS, WemLayout, waveform::waveform_bars};

    #[test]
    fn waveform_keeps_its_bars_without_per_bar_shadow_on_macos() {
        use nsh_core::canvas::CanvasOp;

        let levels = std::array::from_fn(|i| i as f32 / (BARS - 1) as f32);
        let drawing = waveform_bars(0x33ccbb, 600.0, 162.0, levels).finish();
        let fills = drawing
            .ops
            .iter()
            .filter(|op| matches!(op, CanvasOp::Fill(..)));
        assert_eq!(fills.count(), BARS);
        let casts_shadow = drawing
            .ops
            .iter()
            .any(|op| matches!(op, CanvasOp::ShadowBlur(radius) if radius.0 > 0.0));
        assert_eq!(casts_shadow, !cfg!(target_os = "macos"));
    }

    #[test]
    fn audio_layout_uses_host_breakpoints() {
        for (width, expected) in [
            (390.0, WemLayout::Tight),
            (400.0, WemLayout::Tight),
            (401.0, WemLayout::Phone),
            (560.0, WemLayout::Phone),
            (561.0, WemLayout::Tablet),
            (820.0, WemLayout::Tablet),
            (821.0, WemLayout::Medium),
            (1060.0, WemLayout::Medium),
            (1061.0, WemLayout::Wide),
        ] {
            assert_eq!(WemLayout::at(width), expected);
        }
    }
}

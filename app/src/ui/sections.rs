//! Let people focus on one job in the current file. Keep the other panels
//! mounted so selection, drafts, undo history and audio survive a layout change.
use nsh_core::prelude::*;

use super::{Palette, button, checked, icon, icons, label, workspace};

const OVERVIEW: &str = "M3 4h18v16H3zM10 4v16m0-8h11";
const STRUCTURE: &str = "M4 3h5v5H4zM6 8v11h6m-6-7h6m0-2h8v4h-8zm0 7h8v4h-8z";
const PREVIEW: &str = "M2 12Q12-3 22 12 12 27 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0";
const AUDIO: &str = "M3 9v6m4-10v14m5-17v20m5-16v12m4-9v6";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    All,
    Primary,
    Secondary,
}

#[derive(Clone, Copy)]
pub(crate) struct Sections(Signal<Mode>);

type OptionLabel = (&'static str, &'static str);

impl Sections {
    pub(crate) fn new() -> Self {
        Self(signal(Mode::All))
    }

    pub(crate) fn all(self) -> bool {
        self.0.get() == Mode::All
    }
    pub(crate) fn primary(self) -> bool {
        self.0.get() == Mode::Primary
    }
    pub(crate) fn secondary(self) -> bool {
        self.0.get() == Mode::Secondary
    }

    pub(crate) fn converter(self, palette: Palette) -> View {
        self.controls(
            palette,
            ("desk-parameters", workspace::SETTINGS),
            ("desk-preview", PREVIEW),
        )
    }
    pub(crate) fn text(self, palette: Palette) -> View {
        self.controls(
            palette,
            ("desk-edit", icons::EDIT),
            ("desk-parameters", workspace::SETTINGS),
        )
    }
    pub(crate) fn show_source(self) {
        self.0.set(Mode::Secondary);
    }

    pub(crate) fn animation(self, palette: Palette) -> View {
        self.controls(
            palette,
            ("desk-structure", STRUCTURE),
            ("desk-source", workspace::CODE),
        )
    }
    pub(crate) fn audio(self, palette: Palette) -> View {
        self.controls(
            palette,
            ("desk-listen", AUDIO),
            ("desk-convert", workspace::SETTINGS),
        )
    }

    fn controls(self, p: Palette, first: OptionLabel, second: OptionLabel) -> View {
        let options = [
            (Mode::All, "all", ("tools-all", OVERVIEW)),
            (Mode::Primary, "primary", first),
            (Mode::Secondary, "secondary", second),
        ];
        let labeled = || window().width.0 >= 675.0;
        view()
            .test_id("workspace-views")
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .p(px(2.0))
            .gap(px(2.0))
            .rounded_full()
            .bg(rgb(p.tool_surface()))
            .children(options.map(|(mode, id, (key, glyph))| {
                let title = nsh_core::t!(key);
                let active = move || self.0.get() == mode;
                button(title.clone(), move || self.0.set(mode))
                    .test_id(&format!("workspace-view-{id}"))
                    .focusable(true)
                    .accessibility_state(move || AccessibilityState {
                        pressed: Some(checked(active())),
                        ..Default::default()
                    })
                    .tooltip(crate::ui::tooltip(title.clone()))
                    .h(px(30.0))
                    .min_w(px(32.0))
                    .px(move || px(if labeled() { 12.0 } else { 6.0 }))
                    .gap(px(6.0))
                    .rounded_full()
                    .bg(move || {
                        rgb(if active() {
                            p.accent_soft
                        } else {
                            p.tool_surface()
                        })
                    })
                    .hover(move |s| {
                        s.bg(move || rgb(if active() { p.accent_soft } else { p.control }))
                    })
                    .transition_colors()
                    .duration(150.0)
                    .style_when(reduce_motion, |s| s.transition_none())
                    .child(dynamic(move || {
                        icon(glyph, if active() { p.on_soft } else { p.muted }, 16.0)
                    }))
                    .child(when(labeled, move || {
                        label(title.clone(), 13.0, 620, p.muted)
                            .text_color(move || rgb(if active() { p.on_soft } else { p.muted }))
                    }))
            }))
    }
}

/// The overview keeps all panes available, including the original scroll
/// positions. Individual panes use the full width on a phone.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pane {
    Navigation,
    Content,
    Inspector,
    All,
}

impl Pane {
    pub(crate) fn shows(self, pane: Self) -> bool {
        self == Self::All || self == pane
    }
}

pub(crate) fn pane_selector<const N: usize>(
    p: Palette,
    selection: Signal<Pane>,
    options: [(Pane, &'static str, &'static str); N],
) -> View {
    view()
        .test_id("workspace-pane-selector")
        .flex_row()
        .flex_shrink_0()
        .gap(px(3.0))
        .p(px(3.0))
        .rounded_full()
        .bg(rgb(p.control))
        .children(options.map(|(pane, id, key)| {
            let title = nsh_core::t!(key);
            let selected = move || selection.get() == pane;
            button(title.clone(), move || selection.set(pane))
                .test_id(id)
                .focusable(true)
                .accessibility_state(move || AccessibilityState {
                    pressed: Some(checked(selected())),
                    ..Default::default()
                })
                .flex_1()
                .min_w(px(0.0))
                .h(px(36.0))
                .rounded_full()
                .bg(move || {
                    if selected() {
                        rgb(p.accent)
                    } else {
                        rgb(p.control)
                    }
                })
                .hover(move |s| {
                    s.bg(move || {
                        if selected() {
                            rgb(p.accent)
                        } else {
                            rgb(p.control_hover)
                        }
                    })
                })
                .child(
                    label(title, 13.0, 600, p.ink)
                        .flex_shrink_1()
                        .text_size(|| px(if window().width.0 < 360.0 { 12.0 } else { 13.0 }))
                        .text_color(move || {
                            rgb(if selected() {
                                Palette::ON_ACCENT
                            } else {
                                p.muted
                            })
                        })
                        .truncate(),
                )
        }))
}

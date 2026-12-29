//! Let people focus on one job in the current file. Keep the other panels
//! mounted so selection, drafts, undo history and audio survive a layout change.
use nsh_base::{SelectItem, SelectValue};
use nsh_core::prelude::*;

use super::{
    Palette, icon, icons, label,
    select::{SelectAppearance, select_control, select_trigger},
    studio, workspace,
};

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

impl Mode {
    const MODES: [Self; 3] = [Self::All, Self::Primary, Self::Secondary];

    fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Primary => "primary",
            Self::Secondary => "secondary",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Sections(Signal<Mode>);

type OptionLabel = (&'static str, &'static str);

const LABELED_WIDTH: f32 = 675.0;

fn use_menu() -> bool {
    !is_desktop() && window().width.0 < LABELED_WIDTH
}

// Leave a complete file tab visible beside one or two pinned file actions.
fn menu_width(extra: f32) -> Points {
    px((window().width.0 - 248.0 - extra).clamp(134.0 - extra, 152.0))
}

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
        // Compiled Text has a second file action (New) beside Open.
        let compact = use_menu();
        let key = if compact {
            "desk-options"
        } else {
            "desk-parameters"
        };
        self.controls(
            palette,
            ("desk-edit", icons::EDIT),
            (key, workspace::SETTINGS),
        )
        .when(compact, |v| v.w(|| menu_width(super::TOUCH_TARGET)))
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
        let option = move |mode| match mode {
            Mode::All => ("tools-all", OVERVIEW),
            Mode::Primary => first,
            Mode::Secondary => second,
        };
        let labeled = || window().width.0 >= LABELED_WIDTH;
        if use_menu() {
            // The view choice only changes which mounted panes are visible.
            // Keep space for the file tab and its own, separate close target.
            let title = move |mode| {
                let (key, _) = option(mode);
                nsh_core::t!(key)
            };
            let items = Mode::MODES.map(|mode| SelectItem::new(mode.id(), title(mode)));
            return view()
                .test_id("workspace-views")
                .flex_shrink_0()
                .w(|| menu_width(0.0))
                .child(
                    select_control(p)
                        .items(items.to_vec())
                        .accessibility_label(nsh_core::t!("desk-view"))
                        .value(move || SelectValue::from(self.0.get().id()))
                        .trigger(
                            select_trigger(p, SelectAppearance::Compact, move || {
                                title(self.0.get()).into()
                            })
                            .test_id("workspace-view-menu")
                            .gap(px(4.0))
                            .px(px(7.0))
                            .h(px(super::target_size(30.0)))
                            .rounded_full(),
                        )
                        .on_change(move |value: &Option<SharedString>| {
                            if let Some(mode) = Mode::MODES
                                .into_iter()
                                .find(|mode| value.as_deref() == Some(mode.id()))
                            {
                                self.0.set(mode);
                            }
                        }),
                );
        }
        view()
            .test_id("workspace-views")
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .p(px(if is_desktop() { 2.0 } else { 0.0 }))
            .gap(px(2.0))
            .rounded_full()
            .bg(rgb(p.control))
            .children(Mode::MODES.map(|mode| {
                let (key, glyph) = option(mode);
                let id = mode.id();
                let title = nsh_core::t!(key);
                let active = move || self.0.get() == mode;
                studio::segment_control(p, title.clone().into(), 30.0, true, active, move || {
                    self.0.set(mode)
                })
                .test_id(&format!("workspace-view-{id}"))
                .min_w(px(super::target_size(32.0)))
                .px(move || px(if labeled() { 12.0 } else { 6.0 }))
                .gap(px(6.0))
                .child(dynamic(move || {
                    icon(
                        glyph,
                        if active() {
                            Palette::ON_ACCENT
                        } else {
                            p.muted
                        },
                        16.0,
                    )
                }))
                .child(when(labeled, move || {
                    label(title.clone(), 13.0, 620, p.muted).text_color(move || {
                        rgb(if active() {
                            Palette::ON_ACCENT
                        } else {
                            p.muted
                        })
                    })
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
    pane_controls(p, selection, options, false)
}

/// Use a quieter pane switch when the active document section has priority.
pub(crate) fn secondary_pane_selector<const N: usize>(
    p: Palette,
    selection: Signal<Pane>,
    options: [(Pane, &'static str, &'static str); N],
) -> View {
    pane_controls(p, selection, options, true)
}

fn pane_controls<const N: usize>(
    p: Palette,
    selection: Signal<Pane>,
    options: [(Pane, &'static str, &'static str); N],
    secondary: bool,
) -> View {
    studio::rail(p)
        .test_id("workspace-pane-selector")
        .gap(px(3.0))
        .children(options.map(|(pane, id, key)| {
            let title = nsh_core::t!(key);
            let selected = move || selection.get() == pane;
            let activate = move || selection.set(pane);
            if secondary {
                return studio::secondary_segment(p, title, selected, activate)
                    .test_id(id)
                    .flex_1();
            }
            studio::segment_control(p, title.clone().into(), 36.0, true, selected, activate)
                .test_id(id)
                .flex_1()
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

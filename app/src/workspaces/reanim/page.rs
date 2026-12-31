use lawnforge_handoff::ToolKind;
mod inspector;
mod lists;
mod settings;

use inspector::inspector;
use lists::{frame_panel, track_panel};
use settings::settings;

use super::workspace::{Change, Numeric, ReanimTab, ReanimWorkspace, Text};
use crate::ui::{
    sections::{Pane, Sections, pane_selector},
    studio,
};
mod timeline;
use std::collections::HashSet;

use nsh_base::{PaginationItemKind, PaginationItemState, SelectItem, SelectValue, pagination};
use nsh_core::prelude::*;
use reanim_tool::model::{self, FRAMES_PER_PAGE};

use crate::{
    ui::workspace as ui,
    ui::{
        Palette, button, icon, label,
        list::live_rows,
        mix,
        select::{SelectAppearance, select_control, select_trigger},
    },
    workspaces::animation::page::{
        self as surface, CODE, DOWNLOAD, NEXT, PLUS, PREV, TRASH, VERSIONS,
    },
    workspaces::animation::workspace::Selection,
};

const TRACKS: &str = "M4 6h16M4 12h16M4 18h16M8 4v4M15 10v4M11 16v4";
const FRAMES: &str = "M4 5h16v14H4zM8 5v14M16 5v14M4 10h4M16 14h4";
const XFL_IN: &str = "M3 6h6l2 2h10v11H3z";
const XFL_OUT: &str = "M12 3l9 5-9 5-9-5zM3 12l9 5 9-5M3 16l9 5 9-5";
const ROW_HEIGHT: f32 = 54.0;
const ROW_PITCH: f32 = 58.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReanimLayout {
    Wide,
    Split,
    Stacked,
    Phone,
}

impl ReanimLayout {
    fn for_width(width: f32) -> Self {
        if width < 450.0 {
            Self::Phone
        } else if width < 620.0 {
            Self::Stacked
        } else if width < 960.0 {
            Self::Split
        } else {
            Self::Wide
        }
    }

    fn stacked(self) -> bool {
        matches!(self, Self::Stacked | Self::Phone)
    }

    fn panel_columns(self) -> &'static str {
        match self {
            Self::Wide => "minmax(219px, 0.8fr) minmax(246px, 0.96fr) minmax(330px, 1.27fr)",
            Self::Split => "minmax(215px, 0.86fr) minmax(285px, 1.14fr)",
            Self::Stacked | Self::Phone => "minmax(0px, 1fr)",
        }
    }

    fn panel_rows(self, available: f32, focused: bool) -> SharedString {
        match self {
            Self::Wide => format!("{}px", (available - 255.0).max(356.0)).into(),
            Self::Split => "335px 412px".into(),
            Self::Stacked | Self::Phone if focused => {
                format!("{}px", (available - 172.0).max(330.0)).into()
            }
            Self::Stacked | Self::Phone => "318px 375px 470px".into(),
        }
    }

    fn setting_columns(self) -> &'static str {
        match self {
            Self::Phone | Self::Stacked => "repeat(2, minmax(0px, 1fr))",
            Self::Wide | Self::Split => {
                "minmax(130px, 0.7fr) minmax(150px, 0.8fr) minmax(220px, 1.5fr)"
            }
        }
    }

    fn fields(self) -> u16 {
        match self {
            Self::Split => 4,
            Self::Phone | Self::Wide | Self::Stacked => 2,
        }
    }
}

pub(crate) fn page(state: ReanimWorkspace, shown: Memo<bool>, content_width: Memo<f32>) -> View {
    let layout = computed(move || ReanimLayout::for_width(content_width.get()));
    surface::page_in_frame(
        state,
        shown,
        content_width,
        surface::Page {
            test_id: "reanim-workspace",
            drop_hint_key: "launch.reanim-drop",
            status_id: "reanim-status",
            discard_id: "reanim-discard",
            empty,
            loaded: move |state, tab, sections| loaded(state, tab, layout, sections),
        },
    )
}

fn empty(state: ReanimWorkspace, palette: Palette) -> View {
    use crate::ui::launch;
    let busy = move || state.io.busy.get();
    launch::landing(
        palette,
        ToolKind::Reanim,
        "reanim-hero-tracks",
        view()
            .child(
                launch::title(palette, nsh_core::t!("launch.reanim-title"))
                    .test_id("reanim-hero-title"),
            )
            .child(launch::description(
                palette,
                nsh_core::t!("launch.reanim-intro"),
            ))
            .child(
                launch::actions()
                    .test_id("reanim-hero-actions")
                    .child(
                        launch::action(
                            palette,
                            nsh_core::t!("launch.choose"),
                            Some(ui::OPEN_FOLDER),
                            true,
                            move || state.choose(),
                        )
                        .disabled(busy)
                        .test_id("reanim-open"),
                    )
                    .child(
                        launch::action(
                            palette,
                            nsh_core::t!("launch.reanim-import"),
                            Some("M3 6h6l2 2h10v11H3z"),
                            false,
                            move || state.import_xfl(),
                        )
                        .disabled(move || busy() || cfg!(target_arch = "wasm32"))
                        .test_id("reanim-import-xfl"),
                    )
                    .child(
                        launch::action(
                            palette,
                            nsh_core::t!("launch.reanim-new"),
                            None,
                            false,
                            move || state.blank(),
                        )
                        .disabled(busy)
                        .test_id("reanim-new"),
                    ),
            )
            .child(launch::note(palette, nsh_core::t!("launch.reanim-hint"))),
    )
}

fn loaded(
    state: ReanimWorkspace,
    tab: ReanimTab,
    layout: Memo<ReanimLayout>,
    sections: Sections,
) -> View {
    let height = signal(0.0);
    let active = signal(Pane::All);
    let frame_list = element_ref();
    let source_only = move || sections.secondary();
    view().flex_1().min_h(px(0.0)).child(
        scroll()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .on_layout(move |b: &Bounds<Points>| height.set(b.size.height.0))
            .child(
                view()
                    .test_id("reanim-document")
                    .gap(px(9.0))
                    .min_w(px(0.0))
                    .child(dynamic(move || header(state, tab, Palette::current())))
                    .child(dynamic(move || {
                        timeline::scrubber(tab, Palette::current(), frame_list)
                            .style_when(source_only, |s| s.hidden())
                    }))
                    .child(dynamic(move || {
                        pane_selector(
                            Palette::current(),
                            active,
                            [
                                (Pane::Navigation, "reanim-view-tracks", "studio-tracks"),
                                (Pane::Content, "reanim-view-frames", "studio-frames"),
                                (Pane::Inspector, "reanim-view-values", "desk-details"),
                                (Pane::All, "reanim-view-all", "tools-all"),
                            ],
                        )
                        .style_when(
                            move || source_only() || !layout.get().stacked(),
                            |s| s.hidden(),
                        )
                    }))
                    .child(dynamic(move || {
                        main_grid(
                            state,
                            tab,
                            Palette::current(),
                            layout,
                            height,
                            active,
                            frame_list,
                        )
                        .style_when(source_only, |s| s.hidden())
                    }))
                    .child(dynamic(move || {
                        settings(state, tab, Palette::current(), layout)
                            .style_when(source_only, |s| s.hidden())
                    }))
                    .child(
                        surface::source(
                            state,
                            tab,
                            surface::Source {
                                id: "reanim-source",
                                label: nsh_core::t!("animation.reanim-editor"),
                                language: "json",
                                title: nsh_core::t!("animation.json"),
                                hint: nsh_core::t!("animation.json-hint"),
                                apply: nsh_core::t!("common.apply"),
                            },
                        )
                        .style_when(move || sections.primary(), |s| s.hidden())
                        .h(move || {
                            px(if source_only() {
                                (height.get()
                                    - if window().width.0 <= 720.0 {
                                        131.0
                                    } else {
                                        79.0
                                    })
                                .max(392.0)
                            } else {
                                496.0
                            })
                        }),
                    ),
            ),
    )
}

fn main_grid(
    state: ReanimWorkspace,
    tab: ReanimTab,
    palette: Palette,
    layout: Memo<ReanimLayout>,
    height: Signal<f32>,
    active: Signal<Pane>,
    frame_list: ElementRef,
) -> View {
    let focus = move || layout.get().stacked() && active.get() != Pane::All;
    view()
        .test_id("reanim-main-grid")
        .grid()
        .min_w(px(0.0))
        .flex_shrink_0()
        .gap(px(10.0))
        .grid_template_columns(move || SharedString::from(layout.get().panel_columns()))
        .grid_template_rows(move || layout.get().panel_rows(height.get(), focus()))
        // Let the native grid relocate mounted lists and inputs rather
        // than remounting them when a breakpoint is crossed.
        .child(
            track_panel(state, tab, palette)
                .style_when(
                    move || focus() && !active.get().shows(Pane::Navigation),
                    |s| s.hidden(),
                )
                .col_start(1i16)
                .row_start(1i16),
        )
        .child(
            frame_panel(state, tab, palette, frame_list)
                .style_when(
                    move || focus() && !active.get().shows(Pane::Content),
                    |s| s.hidden(),
                )
                .col_start(move || if layout.get().stacked() { 1i16 } else { 2 })
                .row_start(move || {
                    if layout.get().stacked() && !focus() {
                        2i16
                    } else {
                        1
                    }
                }),
        )
        .child(
            inspector(state, tab, palette, layout)
                .style_when(
                    move || focus() && !active.get().shows(Pane::Inspector),
                    |s| s.hidden(),
                )
                .col_start(move || {
                    if layout.get() == ReanimLayout::Wide {
                        3i16
                    } else {
                        1
                    }
                })
                .col_end(move || match layout.get() {
                    ReanimLayout::Wide => 4i16,
                    ReanimLayout::Split => 3,
                    ReanimLayout::Stacked | ReanimLayout::Phone => 2,
                })
                .row_start(move || match layout.get() {
                    ReanimLayout::Wide => 1i16,
                    ReanimLayout::Split => 2,
                    ReanimLayout::Stacked | ReanimLayout::Phone if focus() => 1,
                    ReanimLayout::Stacked | ReanimLayout::Phone => 3,
                }),
        )
}

fn header(state: ReanimWorkspace, tab: ReanimTab, p: Palette) -> View {
    let width = window().width.0;
    let narrow = width <= 720.0;
    let show_icons = width >= 400.0;
    let inset = if show_icons { 6.0 } else { 4.0 };
    let doc = tab.doc.get();
    let tracks = &doc.animation.tracks;
    let frames = tracks.iter().flat_map(|track| &track.transforms);
    let images = frames
        .clone()
        .filter_map(|frame| frame.i.as_deref())
        .collect::<HashSet<_>>()
        .len();
    let title = tab.name.with(|name| name.to_string());
    let origin = if tab.source_size == 0 {
        nsh_core::t!("animation.new")
    } else {
        ui::units(tab.source_size as u64)
    };
    let subtitle = nsh_core::t!(
        "animation.reanim-summary",
        origin = origin,
        tracks = tracks.len(),
        transforms = frames.count(),
        images = images
    );
    let disabled = move || state.blocked(tab);
    studio::bar(p)
        .test_id("reanim-header")
        .child(
            studio::identity(
                p,
                ToolKind::Reanim,
                "reanim-document-title",
                title,
                subtitle,
            )
            .when(!narrow, |v| v.flex_1()),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap(px(6.0))
                .child(
                    studio::icon_action(
                        p,
                        nsh_core::t!("launch.reanim-import"),
                        XFL_IN,
                        move || state.import_xfl(),
                    )
                    .disabled(move || state.io.busy.get() || cfg!(target_arch = "wasm32"))
                    .test_id("reanim-import-xfl"),
                )
                .child(
                    studio::icon_action(
                        p,
                        nsh_core::t!("animation.export-xfl"),
                        XFL_OUT,
                        move || state.export_xfl(tab),
                    )
                    .disabled(move || disabled() || cfg!(target_arch = "wasm32"))
                    .test_id("reanim-export-xfl"),
                )
                .child(
                    studio::action(p, "XML", show_icons.then_some(CODE), false, move || {
                        state.export_xml(tab)
                    })
                    .disabled(disabled)
                    .when(narrow, |v| v.px(px(inset)).flex_1())
                    .test_id("reanim-export-xml"),
                )
                .child(
                    studio::action(p, "JSON", show_icons.then_some(CODE), false, move || {
                        state.export(tab, false)
                    })
                    .disabled(disabled)
                    .when(narrow, |v| v.px(px(inset)).flex_1())
                    .test_id("reanim-export-json"),
                )
                .child(
                    studio::action(
                        p,
                        "Compiled",
                        show_icons.then_some(DOWNLOAD),
                        true,
                        move || state.export(tab, true),
                    )
                    .disabled(disabled)
                    .when(narrow, |v| v.px(px(7.0)))
                    .test_id("reanim-export-compiled"),
                ),
        )
}

fn panel_heading(
    palette: Palette,
    glyph: &'static str,
    title: impl Into<SharedString>,
    right: impl IntoElement,
) -> View {
    view()
        .test_id("reanim-panel-heading")
        .h(px(58.0))
        .flex_shrink_0()
        .px(px(14.0))
        .flex_row()
        .items_center()
        .gap(px(9.0))
        .child(studio::heading(palette, glyph, title).flex_1())
        .child(right)
}

fn detail_panel(palette: Palette) -> View {
    studio::surface(palette).overflow_hidden()
}

fn detail_rows(list: List, id: &'static str, has_rows: impl Fn() -> bool + Copy + 'static) -> List {
    // Native list spacers reproduce the DOM list's eight-pixel top/bottom
    // insets; the reusable row already supplies four pixels after the button.
    list.test_id(id)
        .header(view().h(move || px(if has_rows() { 8.0 } else { 0.0 })))
        .footer(view().h(move || px(if has_rows() { 4.0 } else { 0.0 })))
}

fn section_heading(title: impl Into<SharedString>, palette: Palette) -> nsh_core::element::Text {
    label(title, 14.0, 630, palette.accent_text).line_height(px(19.0))
}

fn placeholder(palette: Palette, message: impl Into<SharedString>, fills_panel: bool) -> View {
    view()
        .test_id("reanim-panel-empty")
        .when(fills_panel, |view| view.flex_1().min_h(px(0.0)))
        // The list variants start one list inset below the header; only
        // the prompt for a missing selection centers in the full body.
        .when(!fills_panel, |view| view.mt(px(8.0)).mx(px(8.0)))
        .flex_shrink_0()
        .py(px(24.0))
        .px(px(14.0))
        .justify_center()
        .items_center()
        .child(
            label(message, 11.0, 400, palette.muted)
                .line_height(px(13.0))
                .text_center(),
        )
}

fn field(
    palette: Palette,
    name: impl Into<SharedString>,
    placeholder: &'static str,
    initial: String,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(&str) + 'static,
) -> View {
    let name = name.into();
    let text = signal(initial);
    view()
        .min_w(px(0.0))
        .gap(px(6.0))
        .flex_shrink_0()
        .child(
            crate::ui::form::field_label(palette, name.clone())
                .line_height(px(14.0))
                .number_of_lines(1),
        )
        .child(
            crate::ui::form::property_input(palette)
                .test_id("reanim-detail-input")
                .label(name)
                .placeholder(placeholder)
                .value(move || text.get())
                .disabled(disabled)
                .on_change(move |value: &str| {
                    batch(|| {
                        text.set(value.to_owned());
                        change(value);
                    })
                })
                .w_full(),
        )
}

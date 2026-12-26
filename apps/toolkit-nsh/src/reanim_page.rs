use std::collections::HashSet;

use nsh_base::{
    PaginationItemKind, PaginationItemState, SelectItem, SelectValue, input, pagination,
};
use nsh_core::prelude::*;
use reanim_tool::model::{self, FRAMES_PER_PAGE};

use crate::{
    animation_page::{
        self as surface, CODE, DOWNLOAD, FORMAT, IMAGE, NEXT, PLUS, PREV, TRASH, VERSIONS,
    },
    animation_workspace::Selection,
    reanim_workspace::{Change, Numeric, ReanimTab, ReanimWorkspace, Text},
    ui::workspace as ui,
    ui::{
        Palette, button, card, icon, label,
        list::live_rows,
        mix,
        select::{SelectAppearance, select_control, select_trigger},
    },
};

const TRACKS: &str = "M4 6h16M4 12h16M4 18h16M8 4v4M15 10v4M11 16v4";
const FRAMES: &str = "M4 5h16v14H4zM8 5v14M16 5v14M4 10h4M16 14h4";
const XFL_IN: &str = "M3 6h6l2 2h10v11H3z";
const XFL_OUT: &str = "M12 3l9 5-9 5-9-5zM3 12l9 5 9-5M3 16l9 5 9-5";
const SCALES: [(&str, &str); 3] = [("none", "未设置"), ("0", "关闭"), ("1", "开启")];
const ROW_HEIGHT: f32 = 45.0;
const ROW_PITCH: f32 = 49.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReanimLayout {
    Wide,
    Split,
    Stacked,
    Phone,
}

impl ReanimLayout {
    fn for_width(width: f32) -> Self {
        if width <= 560.0 {
            Self::Phone
        } else if width <= 820.0 {
            Self::Stacked
        } else if width <= 1120.0 {
            Self::Split
        } else {
            Self::Wide
        }
    }

    fn stacked(self) -> bool {
        matches!(self, Self::Stacked | Self::Phone)
    }

    fn phone(self) -> bool {
        self == Self::Phone
    }

    fn panel_columns(self) -> &'static str {
        match self {
            Self::Wide => "minmax(220px, 0.7fr) minmax(300px, 1fr) minmax(300px, 1.05fr)",
            Self::Split => "minmax(210px, 0.7fr) minmax(320px, 1.3fr)",
            Self::Stacked | Self::Phone => "minmax(0px, 1fr)",
        }
    }

    fn panel_rows(self, viewport_height: f32) -> SharedString {
        match self {
            // The document fills taller windows after reserving space for
            // the toolbar, settings and source card, with a 570px minimum.
            Self::Wide => format!("{}px", (viewport_height - 578.0).max(570.0)).into(),
            Self::Split => "480px 370px".into(),
            Self::Stacked | Self::Phone => "340px 480px 480px".into(),
        }
    }

    fn setting_columns(self) -> &'static str {
        match self {
            Self::Phone => "minmax(0px, 1fr)",
            Self::Stacked => "repeat(2, minmax(0px, 1fr))",
            Self::Wide | Self::Split => {
                "minmax(130px, 0.7fr) minmax(150px, 0.8fr) minmax(220px, 1.5fr)"
            }
        }
    }

    fn fields(self) -> u16 {
        match self {
            Self::Split => 4,
            Self::Phone => 1,
            Self::Wide | Self::Stacked => 2,
        }
    }
}

pub(super) fn page(
    state: ReanimWorkspace,
    shown: Memo<bool>,
    content_width: Memo<f32>,
    viewport_width: Memo<f32>,
    viewport_height: Memo<f32>,
) -> View {
    // These are viewport media queries in Dioxus; opening the navigator
    // must not switch the document to a different grid.
    let layout = computed(move || ReanimLayout::for_width(viewport_width.get()));
    surface::page_in_frame(
        state,
        shown,
        content_width,
        surface::Page {
            test_id: "reanim-workspace",
            drop_hint: "松开以打开 REANIM 或结构化文本",
            status_id: "reanim-status",
            discard_id: "reanim-discard",
            empty,
            loaded: move |state, tab, _| loaded(state, tab, layout, viewport_height),
        },
    )
}

fn track_illustration(palette: Palette) -> View {
    let accent = palette.accent;
    let dot = |x, alpha| {
        view()
            .absolute()
            .top(px(3.0))
            .left(px(x))
            .size(px(7.0))
            .rounded_full()
            .bg(rgb(accent).alpha(alpha))
    };
    view()
        .test_id("reanim-hero-tracks")
        .accessibility_elements_hidden(true)
        .w(px(124.0))
        .h(px(94.0))
        .mb(px(22.0))
        .children([1.0, 0.75, 0.5].into_iter().enumerate().map(|(i, alpha)| {
            view()
                .test_id("reanim-hero-track")
                .absolute()
                .left(px(3.0))
                .right(px(3.0))
                .top(px(5.0 + i as f32 * 25.0))
                .h(px(14.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(rgb(mix(palette.border, accent, 25)))
                .bg(rgb(mix(palette.strong_surface(), accent, 12)))
                .opacity(alpha)
                .child(dot(15.0, 1.0))
                .child(dot(54.0, 0.55))
        }))
        .child(
            view()
                .absolute()
                .right(px(9.0))
                .bottom(px(4.0))
                .size(px(28.0))
                .rounded_full()
                .bg(rgb(accent))
                .shadow([BoxShadow {
                    offset_y: px(8.0),
                    blur: px(22.0),
                    color: rgb(accent).alpha(0.36).into(),
                    ..Default::default()
                }])
                .child(
                    view()
                        .absolute()
                        .left(px(11.0))
                        .top(px(8.0))
                        .w(px(9.0))
                        .h(px(12.0))
                        .bg(rgb(0xffffff))
                        .clip_path("polygon(0 0, 100% 50%, 0 100%)"),
                ),
        )
}

fn launch_action(
    palette: Palette,
    title: &'static str,
    glyph: Option<&'static str>,
    primary: bool,
    press: impl Fn() + 'static,
) -> View {
    let ink = if primary {
        palette.accent_text
    } else {
        palette.ink
    };
    action_style(
        palette,
        primary,
        ui::landing_action(title, glyph, ink, (10.0, 750), press)
            .h(px(34.0))
            .px(px(13.0)),
    )
}

fn action_style(palette: Palette, primary: bool, action: View) -> View {
    action
        .rounded(px(11.0))
        .border_color(rgb(if primary {
            mix(palette.border, palette.accent, 48)
        } else {
            palette.border
        }))
        .bg(rgb(if primary {
            palette.accent_soft
        } else {
            palette.strong_surface()
        }))
        .hover(move |s| {
            s.border_color(rgb(mix(palette.border, palette.accent, 50)))
                .bg(rgb(palette.accent_soft))
        })
        .active(|s| s.translate_y(px(1.0)).opacity(1.0))
        .transition()
        .duration(150.0)
        .style_when(reduce_motion, |s| s.transition_none())
}

fn empty(state: ReanimWorkspace, palette: Palette) -> View {
    let size = || (window().width.0 * 0.03).clamp(21.0, 30.0);
    ui::centered_landing(
        view()
            .px(px(22.0))
            .py(px(40.0))
            .child(track_illustration(palette))
            .child(
                label("REANIM WORKSPACE", 9.0, 800, palette.accent_text)
                    .line_height(px(11.0))
                    .letter_spacing(px(1.44)),
            )
            .child(
                label("编辑 PopCap REANIM 时间轴", 21.0, 600, palette.ink)
                    .text_center()
                    .test_id("reanim-hero-title")
                    .text_size(move || px(size()))
                    .line_height(move || px(1.15 * size()))
                    .mt(px(9.0))
                    .mb(px(8.0)),
            )
            .child(
                label(
                    "打开 compiled 或结构化文本，检查轨道和逐帧变换，调整属性并导出目标平台格式。",
                    12.0,
                    400,
                    palette.muted,
                )
                .line_height(px(21.0))
                .text_center()
                .max_w(px(610.0)),
            )
            .child(
                view()
                    .test_id("reanim-hero-actions")
                    .flex_row()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(8.0))
                    .mt(px(22.0))
                    .child(
                        launch_action(
                            palette,
                            "选择文件",
                            Some(ui::OPEN_FOLDER),
                            true,
                            move || state.choose(),
                        )
                        .disabled(move || state.io.busy.get())
                        .test_id("reanim-open"),
                    )
                    .child(
                        launch_action(
                            palette,
                            "导入 XFL",
                            Some("M3 6h6l2 2h10v11H3z"),
                            false,
                            move || state.import_xfl(),
                        )
                        .disabled(move || state.io.busy.get() || cfg!(target_arch = "wasm32"))
                        .test_id("reanim-import-xfl"),
                    )
                    .child(
                        launch_action(palette, "新建 REANIM", None, false, move || state.blank())
                            .disabled(move || state.io.busy.get())
                            .test_id("reanim-new"),
                    ),
            )
            .child(
                label(
                    "支持 PC、32/64 位移动端 compiled、JSON/YAML/TOML；XFL 目录由桌面版处理",
                    9.0,
                    400,
                    palette.faint,
                )
                .mt(px(16.0))
                .line_height(px(13.0))
                .text_center(),
            ),
    )
}

fn loaded(
    state: ReanimWorkspace,
    tab: ReanimTab,
    layout: Memo<ReanimLayout>,
    viewport_height: Memo<f32>,
) -> View {
    let source_phone = computed(move || layout.get().phone());
    view().flex_1().min_h(px(0.0)).child(
        scroll().flex_1().min_h(px(0.0)).w_full().child(
            view()
                .test_id("reanim-document")
                .min_w(px(0.0))
                .gap(move || px(if layout.get().phone() { 9.0 } else { 12.0 }))
                .p(move || px(if layout.get().phone() { 10.0 } else { 16.0 }))
                .child(dynamic(move || {
                    header(state, tab, Palette::current(), layout.get())
                }))
                .child(dynamic(move || {
                    let doc = tab.doc.get();
                    let tracks = &doc.animation.tracks;
                    let frames = tracks.iter().flat_map(|track| &track.transforms);
                    let image_count = frames
                        .clone()
                        .filter_map(|frame| frame.i.as_deref())
                        .collect::<HashSet<_>>()
                        .len();
                    let palette = Palette::current();
                    let layout = layout.get();
                    view()
                        .test_id("reanim-summary")
                        .grid()
                        .grid_cols(if layout.stacked() { 2u16 } else { 4 })
                        .gap(px(9.0))
                        .children(
                            [
                                ("轨道", tracks.len().to_string(), TRACKS),
                                ("变换帧", frames.count().to_string(), FRAMES),
                                ("图像引用", image_count.to_string(), IMAGE),
                                ("输出布局", model::version_label(doc.version).into(), FORMAT),
                            ]
                            .into_iter()
                            .map(|(name, value, glyph)| {
                                summary_card(palette, name, value, glyph, layout.phone())
                            }),
                        )
                }))
                .child(dynamic(move || {
                    settings(state, tab, Palette::current(), layout)
                }))
                .child(dynamic(move || {
                    main_grid(state, tab, Palette::current(), layout, viewport_height)
                }))
                .child(surface::source(
                    state,
                    tab,
                    source_phone,
                    surface::Source {
                        id: "reanim-source",
                        label: "REANIM JSON 编辑器",
                        language: "json",
                        title: "JSON 源数据",
                        hint: "可以编辑全部 REANIM 字段；应用后会同步结构化面板。",
                        apply: "应用",
                        revert: true,
                    },
                )),
        ),
    )
}

fn main_grid(
    state: ReanimWorkspace,
    tab: ReanimTab,
    palette: Palette,
    layout: Memo<ReanimLayout>,
    viewport_height: Memo<f32>,
) -> View {
    view()
        .test_id("reanim-main-grid")
        .grid()
        .min_w(px(0.0))
        .flex_shrink_0()
        .gap(px(10.0))
        .grid_template_columns(move || SharedString::from(layout.get().panel_columns()))
        .grid_template_rows(move || layout.get().panel_rows(viewport_height.get()))
        // Let the native grid relocate mounted lists and inputs rather
        // than remounting them when a breakpoint is crossed.
        .child(
            track_panel(state, tab, palette)
                .col_start(1i16)
                .row_start(1i16),
        )
        .child(
            frame_panel(state, tab, palette)
                .col_start(move || if layout.get().stacked() { 1i16 } else { 2 })
                .row_start(move || if layout.get().stacked() { 2i16 } else { 1 }),
        )
        .child(
            inspector(state, tab, palette, layout)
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
                    ReanimLayout::Stacked | ReanimLayout::Phone => 3,
                }),
        )
}

fn summary_card(
    palette: Palette,
    name: &'static str,
    value: String,
    glyph: &'static str,
    phone: bool,
) -> View {
    card(palette, 13.0)
        .test_id("reanim-summary-card")
        .bg(rgb(palette.strong_surface()).alpha(0.72))
        .h(px(if phone { 47.0 } else { 54.0 }))
        .min_w(px(0.0))
        .px(px(if phone { 9.0 } else { 12.0 }))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            view()
                .size(px(if phone { 27.0 } else { 30.0 }))
                .flex_shrink_0()
                .rounded(px(10.0))
                .bg(rgb(palette.accent_soft))
                .items_center()
                .justify_center()
                .child(icon(glyph, palette.accent_text, 15.0)),
        )
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(label(name, 8.0, 400, palette.muted).line_height(px(11.0)))
                .child(label(value, 11.0, 700, palette.ink).number_of_lines(1)),
        )
}

fn header(state: ReanimWorkspace, tab: ReanimTab, palette: Palette, layout: ReanimLayout) -> View {
    let phone = layout.phone();
    let doc = tab.doc.get();
    let tracks = &doc.animation.tracks;
    let frames: usize = tracks.iter().map(|track| track.transforms.len()).sum();
    let origin = if tab.source_size == 0 {
        "新建或导入文档".into()
    } else {
        format!("源文件 {}", ui::units(tab.source_size as u64))
    };
    let name = tab.name.with(|name| name.to_string());
    let subtitle = format!("{origin} · {} 条轨道 · {frames} 个变换", tracks.len());
    let identity = view()
        .flex_row()
        .min_w(px(0.0))
        .items_center()
        .gap(px(12.0))
        .child((!phone).then(|| {
            card(palette, 10.0)
                .w(px(50.0))
                .h(px(32.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .border_color(rgb(mix(palette.border, palette.accent, 35)))
                .child(label("REANIM", 8.0, 850, palette.accent_text).letter_spacing(px(0.64)))
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(
                    label(name, if phone { 13.0 } else { 15.0 }, 600, palette.ink)
                        .number_of_lines(1),
                )
                .child(
                    label(subtitle, 9.0, 400, palette.muted)
                        .line_height(px(13.0))
                        .number_of_lines(1),
                ),
        );
    view()
        .test_id("reanim-header")
        .gap(px(18.0))
        .min_w(px(0.0))
        .when(!layout.stacked(), |v| {
            v.flex_row().items_center().justify_between()
        })
        .child(identity.when(!layout.stacked(), |v| v.flex_1()))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(if phone { 5.0 } else { 8.0 }))
                .when(phone, |v| v.pb(px(2.0)))
                .flex_shrink_0()
                .child(
                    header_action(palette, phone, "XFL+", XFL_IN, false, move || {
                        state.import_xfl()
                    })
                    .label("导入 XFL")
                    .disabled(move || state.io.busy.get() || cfg!(target_arch = "wasm32"))
                    .test_id("reanim-import-xfl"),
                )
                .child(
                    header_action(palette, phone, "XFL", XFL_OUT, false, move || {
                        state.export_xfl(tab)
                    })
                    .label("导出 XFL")
                    .disabled(move || state.blocked(tab) || cfg!(target_arch = "wasm32"))
                    .test_id("reanim-export-xfl"),
                )
                .child(
                    header_action(palette, phone, "JSON", CODE, false, move || {
                        state.export(tab, false)
                    })
                    .disabled(move || state.blocked(tab))
                    .test_id("reanim-export-json"),
                )
                .child(
                    header_action(palette, phone, "Compiled", DOWNLOAD, true, move || {
                        state.export(tab, true)
                    })
                    .disabled(move || state.blocked(tab))
                    .test_id("reanim-export-compiled"),
                ),
        )
}

fn header_action(
    palette: Palette,
    phone: bool,
    title: &'static str,
    glyph: &'static str,
    primary: bool,
    run: impl Fn() + 'static,
) -> View {
    let ink = if primary {
        palette.accent_text
    } else {
        palette.ink
    };
    action_style(
        palette,
        primary,
        button(title, run)
            .focusable(true)
            .flex_shrink_0()
            .border_1()
            .gap(px(7.0))
            .px(px(10.0))
            .when(phone, |v| v.w(px(40.0)).px(px(0.0)))
            .h(px(32.0))
            .disabled_style(|s| s.opacity(0.38).cursor(Cursor::Default))
            .child(icon(glyph, ink, if phone { 15.0 } else { 14.0 }))
            .child((!phone).then(|| label(title, 10.0, 750, ink).number_of_lines(1))),
    )
}

fn settings(
    state: ReanimWorkspace,
    tab: ReanimTab,
    palette: Palette,
    layout: Memo<ReanimLayout>,
) -> View {
    let blocked = move || state.blocked(tab);
    surface::panel(palette, 14.0)
        .test_id("reanim-settings")
        .bg(rgb(palette.tool_surface()).alpha(0.72))
        .grid()
        .grid_template_columns(move || SharedString::from(layout.get().setting_columns()))
        .p(px(12.0))
        .gap(px(10.0))
        .child(view().gap(px(4.0)).child(dynamic(move || {
            tab.form_epoch.get();
            let fps = tab.doc.with_untracked(|doc| doc.animation.fps.to_string());
            field(palette, "帧率", "", fps, blocked, move |value| {
                state.set_fps(tab, value)
            })
        })))
        .child(setting_select(
            palette,
            "DoScale",
            &SCALES,
            move || {
                tab.doc
                    .with(|doc| model::do_scale_code(doc.animation.do_scale))
            },
            blocked,
            move |value| state.change(tab, Change::Scale(value.parse().ok())),
        ))
        .child(
            setting_select(
                palette,
                "Compiled 输出布局",
                &VERSIONS,
                move || tab.doc.with(|doc| model::version_code(doc.version)),
                blocked,
                move |value| state.change(tab, Change::Version(model::parse_version(value))),
            )
            .col_span(move || {
                if layout.get() == ReanimLayout::Stacked {
                    2u16
                } else {
                    1
                }
            }),
        )
}

fn setting_select(
    palette: Palette,
    title: &'static str,
    options: &'static [(&'static str, &'static str)],
    value: impl Fn() -> &'static str + Copy + 'static,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(&str) + 'static,
) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(
            label(title, 8.0, 750, palette.muted)
                .line_height(px(10.5))
                .letter_spacing(px(0.32))
                .number_of_lines(1),
        )
        .child(
            select_control(palette)
                .accessibility_label(title)
                .items(
                    options
                        .iter()
                        .map(|&(key, caption)| SelectItem::new(key, caption))
                        .collect::<Vec<_>>(),
                )
                .value(move || SelectValue::from(value()))
                .disabled(disabled)
                .trigger(select_trigger(palette, SelectAppearance::Form, move || {
                    let current = value();
                    options
                        .iter()
                        .find(|&&(key, _)| key == current)
                        .map_or(current, |&(_, caption)| caption)
                        .into()
                }))
                .on_change(move |selected: &Option<SharedString>| {
                    if let Some(selected) = selected {
                        change(selected.as_ref());
                    }
                }),
        )
}

fn panel_heading(
    palette: Palette,
    eyebrow: &'static str,
    title: &'static str,
    right: impl IntoElement,
) -> View {
    view()
        .h(px(52.0))
        .flex_shrink_0()
        .px(px(12.0))
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .border_b_1()
        .border_color(rgb(palette.border))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(ui::kicker(palette, eyebrow))
                .child(label(title, 11.0, 700, palette.ink).number_of_lines(1)),
        )
        .child(right)
}

fn detail_panel(palette: Palette) -> View {
    card(palette, 15.0)
        .min_h(px(0.0))
        .overflow_hidden()
        .bg(rgb(palette.tool_surface()).alpha(0.80))
}

fn detail_rows(list: List, id: &'static str, has_rows: impl Fn() -> bool + Copy + 'static) -> List {
    // Native list spacers reproduce the DOM list's eight-pixel top/bottom
    // insets; the reusable row already supplies four pixels after the button.
    list.test_id(id)
        .header(view().h(move || px(if has_rows() { 8.0 } else { 0.0 })))
        .footer(view().h(move || px(if has_rows() { 4.0 } else { 0.0 })))
}

fn track_panel(state: ReanimWorkspace, tab: ReanimTab, palette: Palette) -> View {
    let blocked = move || state.blocked(tab);
    let count = computed(move || tab.doc.with(|doc| doc.animation.tracks.len()));
    let selected = computed(move || tab.selection.with(|selection| selection.main));
    detail_panel(palette)
        .test_id("reanim-tracks")
        .child(panel_heading(
            palette,
            "TRACKS",
            "轨道",
            view()
                .flex_row()
                .gap(px(4.0))
                .child(
                    surface::symbol_button(palette, "添加轨道", PLUS, move || {
                        state.change(tab, Change::AddTrack)
                    })
                    .disabled(blocked)
                    .test_id("reanim-add-track"),
                )
                .child(
                    surface::symbol_button(palette, "删除所选轨道", TRASH, move || {
                        state.change(tab, Change::RemoveTrack)
                    })
                    .disabled(move || blocked() || count.get() == 0)
                    .test_id("reanim-remove-track"),
                ),
        ))
        .child(when(
            move || count.get() == 0,
            move || placeholder(palette, "没有轨道", false),
        ))
        .child(detail_rows(
            live_rows(count, ROW_PITCH, move |index| {
                let (name, detail) = tab.doc.with(|doc| {
                    let item = doc.animation.tracks.get(index);
                    item.map(|track| {
                        (
                            model::track_name(track, index),
                            format!("{} frames", track.transforms.len()),
                        )
                    })
                    .unwrap_or_default()
                });
                view().px(px(8.0)).child(
                    row(
                        palette,
                        name,
                        detail,
                        (index + 1).to_string(),
                        selected.get() == index,
                        move || {
                            tab.selection.set(Selection {
                                main: index,
                                frame: 0,
                            });
                        },
                    )
                    .test_id("reanim-track-row"),
                )
            }),
            "reanim-track-scroll",
            move || count.get() > 0,
        ))
        .child(dynamic(move || {
            let selected = selected.get();
            tab.form_epoch.get();
            tab.doc
                .with_untracked(|doc| {
                    doc.animation
                        .tracks
                        .get(selected)
                        .map(|item| item.name.clone())
                })
                .map(|name| {
                    field(palette, "轨道名称", "", name, blocked, move |value| {
                        state.change(tab, Change::TrackName(value.to_owned()));
                    })
                    .px(px(12.0))
                    .pt(px(10.0))
                    .pb(px(12.0))
                    .border_t_1()
                    .border_color(rgb(palette.border))
                })
        }))
}

fn frame_panel(state: ReanimWorkspace, tab: ReanimTab, palette: Palette) -> View {
    let blocked = move || state.blocked(tab);
    let track = computed(move || tab.selection.with(|item| item.main));
    let frame = computed(move || tab.selection.with(|item| item.frame));
    let length = computed(move || {
        tab.doc.with(|doc| {
            doc.animation
                .tracks
                .get(track.get())
                .map(|track| track.transforms.len())
        })
    });
    let slice = computed(move || {
        let count = length.get().unwrap_or(0);
        let final_page = count.saturating_sub(1) / FRAMES_PER_PAGE;
        let page = (frame.get() / FRAMES_PER_PAGE).min(final_page);
        let start = page * FRAMES_PER_PAGE;
        (
            page,
            final_page,
            start,
            (start + FRAMES_PER_PAGE).min(count),
        )
    });
    let choose = move |frame| {
        tab.selection.set(Selection {
            main: track.get_untracked(),
            frame,
        })
    };
    detail_panel(palette)
        .test_id("reanim-frames")
        .child(panel_heading(
            palette,
            "TIMELINE",
            "变换帧",
            view()
                .flex_row()
                .gap(px(4.0))
                .child(
                    surface::symbol_button(palette, "添加帧", PLUS, move || {
                        state.change(tab, Change::AddFrame)
                    })
                    .disabled(move || blocked() || length.get().is_none())
                    .test_id("reanim-add-frame"),
                )
                .child(
                    surface::symbol_button(palette, "删除所选帧", TRASH, move || {
                        state.change(tab, Change::RemoveFrame)
                    })
                    .disabled(move || blocked() || length.get().unwrap_or(0) == 0)
                    .test_id("reanim-remove-frame"),
                ),
        ))
        .child(when(
            move || length.get().is_none(),
            move || placeholder(palette, "选择或新建轨道后编辑时间轴", true),
        ))
        .child(when(
            move || length.get() == Some(0),
            move || placeholder(palette, "该轨道没有变换帧", false),
        ))
        .child(
            detail_rows(
                live_rows(
                    move || {
                        let (_, _, start, end) = slice.get();
                        end - start
                    },
                    ROW_PITCH,
                    move |offset| {
                        let (_, _, start, _) = slice.get();
                        let index = start + offset;
                        let Some((title, detail, hidden)) = tab.doc.with(|doc| {
                            let frame = doc
                                .animation
                                .tracks
                                .get(track.get())?
                                .transforms
                                .get(index)?;
                            Some((
                                model::frame_title(frame),
                                model::frame_detail(frame),
                                frame.f == Some(-1.0),
                            ))
                        }) else {
                            return view();
                        };
                        let color = if hidden { 0xdd6d7b } else { 0x6fcf97 };
                        view().px(px(8.0)).child(
                            row(
                                palette,
                                title,
                                detail,
                                index.to_string(),
                                frame.get() == index,
                                move || choose(index),
                            )
                            .label(format!("Frame {index}"))
                            .test_id("reanim-frame-row")
                            .child(
                                view()
                                    .test_id("reanim-frame-state")
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded(px(3.0))
                                    .bg(rgb(color))
                                    .flex_shrink_0(),
                            ),
                        )
                    },
                ),
                "reanim-frame-scroll",
                move || length.get().unwrap_or(0) > 0,
            )
            // Keep the virtual list mounted, but only give it layout space
            // while a track exists. The no-track hint fills the body instead.
            .style_when(move || length.get().is_none(), |style| style.hidden()),
        )
        .child(when(
            move || length.get().is_some(),
            move || {
                pagination()
                    .compact(true)
                    .page(move || u32::try_from(slice.get().0 + 1).unwrap_or(u32::MAX))
                    .total_pages(move || u32::try_from(slice.get().1 + 1).unwrap_or(u32::MAX))
                    .accessibility_label("变换帧分页")
                    .previous_accessibility_label("上一页")
                    .next_accessibility_label("下一页")
                    .item_class(format!(
                        "bg-[#{:06x}] hover:bg-[#{:06x}] disabled:opacity-[0.38]",
                        palette.control, palette.control_hover
                    ))
                    .item_style(move |style| {
                        style
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(px(9.0))
                            .flex_shrink_0()
                            .border_1()
                            .border_color(rgb(palette.border))
                            .items_center()
                            .justify_center()
                            .cursor(Cursor::Pointer)
                    })
                    .render_item(move |item: &PaginationItemState| {
                        let (id, glyph) = if item.kind == PaginationItemKind::Previous {
                            ("reanim-prev-page", PREV)
                        } else {
                            ("reanim-next-page", NEXT)
                        };
                        view()
                            .test_id(id)
                            .w_full()
                            .h_full()
                            .items_center()
                            .justify_center()
                            .child(icon(glyph, palette.ink, 13.0))
                    })
                    .on_change(move |&page: &u32| {
                        choose((page.saturating_sub(1) as usize) * FRAMES_PER_PAGE)
                    })
                    .test_id("reanim-frame-pagination")
                    .h(px(43.0))
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .px(px(9.0))
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    .child(dynamic(move || {
                        let (page, final_page, _, _) = slice.get();
                        label(
                            format!("{} / {}", page + 1, final_page + 1),
                            8.0,
                            750,
                            palette.muted,
                        )
                        .test_id("reanim-frame-page-label")
                        .min_w(px(55.0))
                        .text_center()
                    }))
            },
        ))
}

fn inspector(
    state: ReanimWorkspace,
    tab: ReanimTab,
    palette: Palette,
    layout: Memo<ReanimLayout>,
) -> View {
    const NUMBERS: [(&str, Numeric); 8] = [
        ("X", Numeric::X),
        ("Y", Numeric::Y),
        ("Skew X", Numeric::Kx),
        ("Skew Y", Numeric::Ky),
        ("Scale X", Numeric::Sx),
        ("Scale Y", Numeric::Sy),
        ("Frame", Numeric::Frame),
        ("Alpha", Numeric::Alpha),
    ];
    const CONTENT: [(&str, Text); 6] = [
        ("Image / Symbol", Text::Image),
        ("Resource", Text::Resource),
        ("Image 2", Text::Image2),
        ("Resource 2", Text::Resource2),
        ("Font", Text::Font),
        ("Text", Text::Label),
    ];
    let blocked = move || state.blocked(tab);
    detail_panel(palette)
        .test_id("reanim-inspector")
        .child(dynamic(move || {
            let selected = tab.selection.get();
            tab.form_epoch.get();
            let frame = tab.doc.with_untracked(|doc| {
                doc.animation
                    .tracks
                    .get(selected.main)
                    .and_then(|track| track.transforms.get(selected.frame))
                    .cloned()
            });
            view()
                .flex_1()
                .min_h(px(0.0))
                .child(panel_heading(
                    palette,
                    "INSPECTOR",
                    "帧属性",
                    view().child(frame.as_ref().map(|_| {
                        label(format!("Frame {}", selected.frame), 8.0, 400, palette.muted)
                    })),
                ))
                .child(if let Some(frame) = frame {
                    view().flex_1().min_h(px(0.0)).child(
                        scroll()
                            .test_id("reanim-inspector-scroll")
                            .flex_1()
                            .min_h(px(0.0))
                            .child(
                                view()
                                    .p(px(12.0))
                                    .gap(px(16.0))
                                    .child(
                                        view()
                                            .gap(px(10.0))
                                            .child(section_heading("TRANSFORM", palette))
                                            .child(
                                                view()
                                                    .test_id("reanim-transform-fields")
                                                    .grid()
                                                    .grid_cols(move || layout.get().fields())
                                                    .gap(px(9.0))
                                                    .children(NUMBERS.into_iter().map(
                                                        |(name, number)| {
                                                            let value = number
                                                                .get(&frame)
                                                                .map(|value| value.to_string())
                                                                .unwrap_or_default();
                                                            field(
                                                                palette,
                                                                name,
                                                                "unset",
                                                                value,
                                                                blocked,
                                                                move |value| {
                                                                    state.set_number(
                                                                        tab, name, number, value,
                                                                    );
                                                                },
                                                            )
                                                        },
                                                    )),
                                            ),
                                    )
                                    .child(
                                        view()
                                            .pt(px(14.0))
                                            .gap(px(10.0))
                                            .border_t_1()
                                            .border_color(rgb(palette.border))
                                            .child(section_heading("CONTENT", palette))
                                            .child(view().gap(px(9.0)).children(
                                                CONTENT.into_iter().map(|(name, item)| {
                                                    let value = item
                                                        .get(&frame)
                                                        .unwrap_or_default()
                                                        .to_owned();
                                                    field(
                                                        palette,
                                                        name,
                                                        "unset",
                                                        value,
                                                        blocked,
                                                        move |value| {
                                                            let value = (!value.is_empty())
                                                                .then(|| value.to_owned());
                                                            state.change(
                                                                tab,
                                                                Change::Content(item, value),
                                                            );
                                                        },
                                                    )
                                                }),
                                            )),
                                    ),
                            ),
                    )
                } else {
                    placeholder(palette, "选择一个变换帧以检查属性", true)
                })
        }))
}

fn section_heading(title: &'static str, palette: Palette) -> nsh_core::element::Text {
    label(title, 9.0, 650, palette.muted)
        .line_height(px(11.0))
        .letter_spacing(px(0.72))
}

fn placeholder(palette: Palette, message: &'static str, fills_panel: bool) -> View {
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
            label(message, 9.0, 400, palette.muted)
                .line_height(px(13.0))
                .text_center(),
        )
}

fn row(
    palette: Palette,
    title: String,
    detail: String,
    index: String,
    selected: bool,
    action: impl Fn() + 'static,
) -> View {
    let face = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    let active_border = if palette.dark { 0x316864 } else { 0xa2d8d4 };
    button(SharedString::from(title.clone()), action)
        .focusable(true)
        .flex_row()
        .w_full()
        .h(px(ROW_HEIGHT))
        .gap(px(9.0))
        .items_center()
        .justify_start()
        .px(px(9.0))
        .rounded(px(11.0))
        .border_1()
        .border_color(if selected {
            rgb(active_border).alpha(1.0)
        } else {
            rgba(0)
        })
        .bg(if selected {
            rgb(palette.accent_soft).alpha(1.0)
        } else {
            rgba(0)
        })
        .hover(move |style| {
            style.bg(if selected {
                rgb(palette.accent_soft).alpha(1.0)
            } else {
                rgb(face).alpha(0.72)
            })
        })
        .child(
            view()
                .test_id("reanim-row-index")
                .w(px(27.0))
                .h(px(27.0))
                .rounded(px(9.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .bg(rgb(face))
                .child(
                    label(index, 8.0, 400, palette.muted)
                        .font_family("ui-monospace, SFMono-Regular, Menlo, monospace"),
                ),
        )
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(3.0))
                .child(label(title, 9.0, 700, palette.ink).number_of_lines(1))
                .child(label(detail, 8.0, 400, palette.muted).number_of_lines(1)),
        )
}

fn field(
    palette: Palette,
    name: &'static str,
    placeholder: &'static str,
    initial: String,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(&str) + 'static,
) -> View {
    let text = signal(initial);
    view()
        .min_w(px(0.0))
        .gap(px(6.0))
        .flex_shrink_0()
        .child(
            label(name, 8.0, 750, palette.muted)
                .line_height(px(10.0))
                .number_of_lines(1),
        )
        .child(
            input()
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
                .min_w(px(0.0))
                .w_full()
                .h(px(40.0))
                .px(px(10.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(rgb(palette.faint))
                .focus(move |style| {
                    style.shadow([BoxShadow {
                        spread: px(3.0),
                        color: rgb(palette.accent_soft).into(),
                        ..Default::default()
                    }])
                })
                .focus_visible(move |style| {
                    style
                        .outline(px(2.0))
                        .outline_offset(px(1.0))
                        .outline_color(rgb(if palette.dark {
                            palette.accent
                        } else {
                            palette.accent_text
                        }))
                })
                .bg(rgb(palette.card))
                .text_color(rgb(palette.ink))
                .text_size(px(10.0)),
        )
}

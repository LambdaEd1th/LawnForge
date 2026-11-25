use std::collections::HashSet;

use nsh_base::{PaginationItemKind, PaginationItemState, input, pagination};
use nsh_core::prelude::*;
use reanim_tool::model::{self, FRAMES_PER_PAGE};

use crate::{
    animation_page::{self as surface, IMAGE, NEXT, PLUS, PREV, TRASH, VERSIONS},
    animation_workspace::Selection,
    converter::{self as ui, CODE, DOWNLOAD, FILE, FOLDER},
    reanim_workspace::{Change, Numeric, ReanimTab, ReanimWorkspace, Text},
    rsb_page::live_rows,
    ui::{Palette, button, icon, label},
};

const TRACKS: &str = "M4 6h16M4 12h16M4 18h16M9 4v4m6 2v4m-4 2v4";
const FRAMES: &str = "M3 6h18v12H3zM9 6v12m6-12v12";
const XFL_IN: &str = "M3 5h7l2 2h9v12H3zM12 9v8M8 13h8";
const XFL_OUT: &str = "M3 5h7l2 2h9v12H3zM9 13h7m-3-3 3 3-3 3";
const SCALES: [(&str, &str); 3] = [("none", "未设置"), ("0", "关闭"), ("1", "开启")];

pub(super) fn page(state: ReanimWorkspace, shown: Memo<bool>, width: Memo<f32>) -> View {
    surface::page(
        state,
        shown,
        width,
        surface::Page {
            test_id: "reanim-workspace",
            drop_hint: "松开以打开 REANIM",
            status_id: "reanim-status",
            discard_id: "reanim-discard",
            empty,
            loaded,
        },
    )
}

fn empty(state: ReanimWorkspace, palette: Palette) -> View {
    view().flex_1().min_h(px(0.0)).justify_center().items_center()
        .child(scroll().w_full().max_h(percentage(1.0)).child(
            view().w_full().items_center().p(px(18.0)).gap(px(10.0))
                .child(surface::empty_mark(palette, TRACKS))
                .child(ui::kicker(palette, "REANIM WORKSPACE"))
                .child(label("编辑 PopCap REANIM 时间轴", 23.0, 720, palette.ink).text_center())
                .child(label("打开 compiled 或结构化文本，检查轨道和逐帧变换，调整属性并导出目标平台格式。", 12.0, 530, palette.muted)
                    .text_center().max_w(px(540.0)))
                .child(view().flex_row().flex_wrap().justify_center().gap(px(7.0))
                    .child(ui::action(palette, "选择文件", Some(FOLDER), true, move || state.choose())
                        .disabled(move || state.io.busy.get()).test_id("reanim-open"))
                    .child(ui::action(palette, "导入 XFL", Some(XFL_IN), false, move || state.import_xfl())
                        .disabled(move || state.io.busy.get() || cfg!(target_arch = "wasm32")).test_id("reanim-import-xfl"))
                    .child(ui::action(palette, "新建 REANIM", None, false, move || state.blank())
                        .disabled(move || state.io.busy.get()).test_id("reanim-new")))
                .child(label("支持 PC、32/64 位移动端 compiled、JSON/YAML/TOML；XFL 目录由桌面版处理", 10.0, 530, palette.faint).text_center()),
        ))
}

fn loaded(state: ReanimWorkspace, tab: ReanimTab, narrow: Memo<bool>) -> View {
    view().flex_1().min_h(px(0.0)).child(
        scroll().flex_1().min_h(px(0.0)).w_full().child(
            view()
                .min_w(px(0.0))
                .gap(px(10.0))
                .p(move || px(if narrow.get() { 14.0 } else { 15.0 }))
                .pt(px(18.0))
                .child(dynamic(move || {
                    header(state, tab, Palette::current(), narrow.get())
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
                    surface::metrics(
                        Palette::current(),
                        narrow.get(),
                        [
                            ("轨道", tracks.len().to_string(), TRACKS),
                            ("变换帧", frames.count().to_string(), FRAMES),
                            ("图像引用", image_count.to_string(), IMAGE),
                            ("输出布局", model::version_label(doc.version).into(), FILE),
                        ],
                    )
                }))
                .child(dynamic(move || {
                    settings(state, tab, Palette::current(), narrow.get())
                }))
                .child(dynamic(move || {
                    let palette = Palette::current();
                    let phone = narrow.get();
                    view()
                        .gap(px(10.0))
                        .when(!phone, |v| {
                            v.flex_row()
                                .h(move || px((window().height.0 - 380.0).clamp(370.0, 780.0)))
                        })
                        .child(
                            track_panel(state, tab, palette)
                                .when(phone, |v| v.h(px(257.0)))
                                .when(!phone, |v| {
                                    v.w(percentage(0.25)).min_w(px(152.0)).flex_shrink_0()
                                }),
                        )
                        .child(
                            frame_panel(state, tab, palette)
                                .when(phone, |v| v.h(px(293.0)))
                                .when(!phone, |v| v.flex_1()),
                        )
                        .child(
                            inspector(state, tab, palette)
                                .when(phone, |v| v.h(px(440.0)))
                                .when(!phone, |v| {
                                    v.w(percentage(0.378)).min_w(px(235.0)).flex_shrink_0()
                                }),
                        )
                }))
                .child(surface::source(
                    state,
                    tab,
                    narrow,
                    surface::Source {
                        id: "reanim-source",
                        label: "REANIM JSON 编辑器",
                        language: "json",
                        title: "JSON 源数据",
                        hint: "可以编辑全部 REANIM 字段；应用后会同步结构化面板。",
                        apply: "应用",
                        revert: true,
                    },
                ))
                .child(view().h(px(10.0))),
        ),
    )
}

fn header(state: ReanimWorkspace, tab: ReanimTab, palette: Palette, phone: bool) -> View {
    let doc = tab.doc.get();
    let tracks = &doc.animation.tracks;
    let frames: usize = tracks.iter().map(|track| track.transforms.len()).sum();
    let origin = if tab.source_size == 0 {
        "新建或导入文档".into()
    } else {
        format!("源文件 {}", ui::units(tab.source_size as u64))
    };
    view()
        .gap(px(7.0))
        .min_w(px(0.0))
        .when(!phone, |v| v.flex_row().items_center().justify_between())
        .child(
            surface::identity(
                palette,
                "REANIM",
                tab.name.with(|name| name.to_string()),
                format!("{origin} · {} 条轨道 · {frames} 个变换", tracks.len()),
                phone,
            )
            .when(!phone, |v| v.flex_1()),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(6.0))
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
    ui::action(
        palette,
        if phone { "" } else { title },
        Some(glyph),
        primary,
        run,
    )
    .when(phone, |v| {
        v.w(px(40.0)).px(px(0.0)).gap(px(0.0)).label(title)
    })
}

fn settings(state: ReanimWorkspace, tab: ReanimTab, palette: Palette, phone: bool) -> View {
    let blocked = move || state.blocked(tab);
    surface::panel(palette, 12.0)
        .p(px(12.0))
        .gap(px(10.0))
        .when(!phone, |v| v.flex_row())
        .child(
            view()
                .gap(px(4.0))
                .when(!phone, |v| v.w(percentage(0.229)).flex_shrink_0())
                .child(dynamic(move || {
                    tab.form_epoch.get();
                    let fps = tab.doc.with_untracked(|doc| doc.animation.fps.to_string());
                    field(palette, "帧率", "", fps, blocked, move |value| {
                        state.set_fps(tab, value)
                    })
                })),
        )
        .child(
            surface::select_field(
                palette,
                "DoScale",
                &SCALES,
                move || {
                    tab.doc
                        .with(|doc| model::do_scale_code(doc.animation.do_scale))
                },
                blocked,
                move |value| state.change(tab, Change::Scale(value.parse().ok())),
            )
            .when(!phone, |v| v.w(percentage(0.261)).flex_shrink_0()),
        )
        .child(
            surface::select_field(
                palette,
                "Compiled 输出布局",
                &VERSIONS,
                move || tab.doc.with(|doc| model::version_code(doc.version)),
                blocked,
                move |value| state.change(tab, Change::Version(model::parse_version(value))),
            )
            .when(!phone, |v| v.flex_1()),
        )
}

fn track_panel(state: ReanimWorkspace, tab: ReanimTab, palette: Palette) -> View {
    let blocked = move || state.blocked(tab);
    let count = computed(move || tab.doc.with(|doc| doc.animation.tracks.len()));
    let selected = computed(move || tab.selection.with(|selection| selection.main));
    surface::panel(palette, 13.0)
        .test_id("reanim-tracks")
        .child(surface::heading(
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
            move || placeholder(palette, "没有轨道"),
        ))
        .child(live_rows(count, 49.0, move |index| {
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
            view().px(px(8.0)).pt(px(4.0)).child(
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
        }))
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
                    .p(px(9.0))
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
    surface::panel(palette, 13.0)
        .test_id("reanim-frames")
        .child(surface::heading(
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
            move || placeholder(palette, "选择或新建轨道后编辑时间轴"),
        ))
        .child(when(
            move || length.get() == Some(0),
            move || placeholder(palette, "该轨道没有变换帧"),
        ))
        .child(live_rows(
            move || {
                let (_, _, start, end) = slice.get();
                end - start
            },
            49.0,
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
                let color = if hidden {
                    palette.warning
                } else {
                    palette.accent
                };
                view().px(px(8.0)).pt(px(4.0)).child(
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
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded(px(3.0))
                            .bg(rgb(color))
                            .flex_shrink_0(),
                    ),
                )
            },
        ))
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
                            .w(px(29.0))
                            .h(px(29.0))
                            .rounded(px(8.0))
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
                    .gap(px(16.0))
                    .px(px(9.0))
                    .child(dynamic(move || {
                        let (page, final_page, _, _) = slice.get();
                        label(
                            format!("{} / {}", page + 1, final_page + 1),
                            10.0,
                            650,
                            palette.muted,
                        )
                    }))
            },
        ))
}

fn inspector(state: ReanimWorkspace, tab: ReanimTab, palette: Palette) -> View {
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
    surface::panel(palette, 13.0)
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
                .child(surface::heading(
                    palette,
                    "INSPECTOR",
                    "帧属性",
                    view().child(frame.as_ref().map(|_| {
                        label(
                            format!("Frame {}", selected.frame),
                            10.0,
                            640,
                            palette.muted,
                        )
                    })),
                ))
                .child(if let Some(frame) = frame {
                    view().flex_1().min_h(px(0.0)).child(
                        scroll().flex_1().min_h(px(0.0)).child(
                            view()
                                .gap(px(8.0))
                                .pt(px(8.0))
                                .px(px(12.0))
                                .pb(px(10.0))
                                .child(label("TRANSFORM", 10.0, 660, palette.muted))
                                .children(NUMBERS.as_chunks::<2>().0.iter().map(|pair| {
                                    view().flex_row().gap(px(7.0)).children(pair.iter().map(
                                        |&(name, number)| {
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
                                                    state.set_number(tab, name, number, value);
                                                },
                                            )
                                            .flex_1()
                                        },
                                    ))
                                }))
                                .child(label("CONTENT", 10.0, 660, palette.muted).mt(px(6.0)))
                                .children(CONTENT.into_iter().map(|(name, item)| {
                                    let value = item.get(&frame).unwrap_or_default().to_owned();
                                    field(palette, name, "unset", value, blocked, move |value| {
                                        let value = (!value.is_empty()).then(|| value.to_owned());
                                        state.change(tab, Change::Content(item, value));
                                    })
                                })),
                        ),
                    )
                } else {
                    placeholder(palette, "选择一个变换帧以检查属性")
                })
        }))
}

fn placeholder(palette: Palette, message: &'static str) -> View {
    view()
        .min_h(px(40.0))
        .justify_center()
        .items_center()
        .p(px(9.0))
        .child(label(message, 11.0, 550, palette.faint).text_center())
}

fn row(
    palette: Palette,
    title: String,
    detail: String,
    index: String,
    selected: bool,
    action: impl Fn() + 'static,
) -> View {
    button(SharedString::from(title.clone()), action)
        .focusable(true)
        .flex_row()
        .w_full()
        .h(px(44.0))
        .gap(px(7.0))
        .items_center()
        .justify_start()
        .px(px(7.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(if selected {
            rgba((palette.accent << 8) | 0x65)
        } else {
            rgba(0)
        })
        .bg(rgb(if selected {
            palette.accent_soft
        } else {
            palette.surface
        }))
        .hover(move |style| {
            style.bg(rgb(if selected {
                palette.accent_soft
            } else {
                palette.control_hover
            }))
        })
        .child(
            view()
                .w(px(27.0))
                .h(px(27.0))
                .rounded(px(8.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .bg(rgb(palette.control))
                .child(label(index, 9.0, 650, palette.muted)),
        )
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(2.0))
                .child(label(title, 11.0, 690, palette.ink).number_of_lines(1))
                .child(label(detail, 9.0, 540, palette.muted).number_of_lines(1)),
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
        .gap(px(4.0))
        .flex_shrink_0()
        .child(label(name, 10.0, 620, palette.muted).number_of_lines(1))
        .child(
            input()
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
                .h(px(39.0))
                .px(px(8.0))
                .rounded(px(11.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.card))
                .text_color(rgb(palette.ink))
                .text_size(px(11.0)),
        )
}

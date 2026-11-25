use nsh_core::prelude::*;
use particle_codec::{ParticlesEmitter, trail::Trail};
use particle_tool::model::{self, ParticleDocument, TrackSummary};

use crate::{
    animation_page::{self as surface, IMAGE, PLUS, TRASH, VERSIONS},
    animation_workspace::{Model, Selection, Tab, Workspace},
    file_io::Tone,
    ui::workspace::{self as ui, CODE, DOWNLOAD, FILE, FOLDER},
    ui::{Palette, button, card, label, list::live_rows},
};

const EMITTER: &str = "M12 3v5m0 8v5M3 12h5m8 0h5M5.5 5.5 9 9m6 6 3.5 3.5m0-13L15 9m-6 6-3.5 3.5";
const CURVE: &str = "M4 17c4-10 8-10 10-4s4 4 6-6M4 17h5";
const SPARK: &str = "M12 3l1.5 5.5L19 10l-5.5 1.5L12 17l-1.5-5.5L5 10l5.5-1.5z";

pub(super) type ParticleWorkspace = Workspace<ParticleDocument>;
type DocumentTab = Tab<ParticleDocument>;

impl Model for ParticleDocument {
    const TITLE: &'static str = "Particle";
    const LOG: &'static str = "PARTICLE";
    const FORMAT: &'static str = "XML";
    const ACCEPT: &'static str =
        ".particle,.trail,.compiled,.xml,text/xml,application/xml,application/octet-stream";

    fn decode(name: &str, bytes: &[u8]) -> Result<Self, String> {
        model::decode_document(name, bytes)
    }
    fn apply(&self, draft: &str) -> Result<Self, String> {
        self.parse_edit(draft)
    }
    fn source(&self) -> Result<String, String> {
        self.normalized_xml()
    }
    fn encode(&self) -> Result<Vec<u8>, String> {
        ParticleDocument::encode(self)
    }
    fn output_name(&self, source_name: &str, compiled: bool) -> String {
        ParticleDocument::output_name(self, source_name, compiled)
    }

    fn clamp(&self, selected: Selection) -> Selection {
        let main = match self {
            Self::Particle { particles, .. } => selected
                .main
                .min(particles.emitters.len().saturating_sub(1)),
            Self::Trail(_) => 0,
        };
        Selection { main, frame: 0 }
    }
}

pub(super) fn page(state: ParticleWorkspace, shown: Memo<bool>, width: Memo<f32>) -> View {
    surface::page(
        state,
        shown,
        width,
        surface::Page {
            test_id: "particle-workspace",
            drop_hint: "松开以打开 Particle、Trail 或 XML",
            status_id: "particle-status",
            discard_id: "particle-discard",
            empty,
            loaded,
        },
    )
}

fn empty(state: ParticleWorkspace, palette: Palette) -> View {
    view().flex_1().min_h(px(0.0)).justify_center().items_center()
        .child(scroll().w_full().max_h(percentage(1.0)).child(
            view().w_full().items_center().p(px(18.0)).gap(px(10.0))
                .child(surface::empty_mark(palette, EMITTER))
                .child(ui::kicker(palette, "PARTICLE WORKSPACE"))
                .child(label("编辑 PopCap Particle 与 Trail", 23.0, 720, palette.ink).text_center())
                .child(label("打开 compiled 或 XML，检查发射器和轨道，在源视图中编辑全部属性，再导出目标平台格式。", 12.0, 530, palette.muted)
                    .text_center().max_w(px(540.0)))
                .child(view().flex_row().flex_wrap().justify_center().gap(px(7.0))
                    .child(ui::action(palette, "选择文件", Some(FOLDER), true, move || state.choose())
                        .disabled(move || state.io.busy.get()).test_id("particle-open"))
                    .child(ui::action(palette, "新建 Particle", None, false, move || {
                        state.new_document("untitled.particle.xml", ParticleDocument::blank_particle(), "已新建 Particle。");
                    }).disabled(move || state.io.busy.get()).test_id("particle-new"))
                    .child(ui::action(palette, "新建 Trail", None, false, move || {
                        state.new_document("untitled.trail.xml", ParticleDocument::blank_trail(), "已新建 Trail。");
                    }).disabled(move || state.io.busy.get()).test_id("trail-new")))
                .child(label("支持 PC、32/64 位移动端 compiled，以及 Particle/Trail XML", 10.0, 530, palette.faint).text_center()),
        ))
}

fn loaded(state: ParticleWorkspace, tab: DocumentTab, narrow: Memo<bool>) -> View {
    view().flex_1().min_h(px(0.0)).child(
        scroll().flex_1().min_h(px(0.0)).w_full().child(
            view()
                .min_w(px(0.0))
                .gap(px(10.0))
                .p(move || px(if narrow.get() { 14.0 } else { 15.0 }))
                .pt(px(17.0))
                .child(dynamic(move || {
                    header(state, tab, Palette::current(), narrow.get())
                }))
                .child(dynamic(move || {
                    let palette = Palette::current();
                    let doc = tab.doc.get();
                    let stats = model::document_summary(&doc);
                    surface::metrics(
                        palette,
                        narrow.get(),
                        [
                            (stats.primary_label, stats.primary_value, EMITTER),
                            ("轨道节点", stats.track_nodes.to_string(), CURVE),
                            ("图像引用", stats.images.to_string(), IMAGE),
                            ("输出布局", stats.format_label, FILE),
                        ],
                    )
                }))
                .child(dynamic(move || {
                    let palette = Palette::current();
                    let phone = narrow.get();
                    let model = tab.doc.get();
                    let grid = view()
                        .gap(px(9.0))
                        .when(!phone, |v| v.flex_row().h(px(278.0)));
                    match model.as_ref() {
                        ParticleDocument::Particle { version, .. } => grid
                            .child(
                                emitter_list(state, tab, palette, *version)
                                    .when(phone, |v| v.h(px(259.0)))
                                    .when(!phone, |v| {
                                        v.w(percentage(0.263)).min_w(px(225.0)).flex_shrink_0()
                                    }),
                            )
                            .child(
                                emitter_inspector(tab, palette, phone)
                                    .when(phone, |v| v.h(px(315.0)))
                                    .when(!phone, |v| v.flex_1()),
                            ),
                        ParticleDocument::Trail(trail) => grid
                            .child(
                                trail_overview(trail, palette)
                                    .when(phone, |v| v.h(px(222.0)))
                                    .when(!phone, |v| {
                                        v.w(percentage(0.263)).min_w(px(233.0)).flex_shrink_0()
                                    }),
                            )
                            .child(
                                curves(palette, trail)
                                    .when(phone, |v| v.h(px(254.0)))
                                    .when(!phone, |v| v.flex_1()),
                            ),
                    }
                }))
                .child(surface::source(
                    state,
                    tab,
                    narrow,
                    surface::Source {
                        id: "particle-source",
                        label: "Particle XML 编辑器",
                        language: "xml",
                        title: "XML 源视图",
                        hint: "可编辑全部发射器、字段、轨道和曲线属性",
                        apply: "应用并校验",
                        revert: false,
                    },
                ))
                .child(view().h(px(10.0))),
        ),
    )
}

fn header(state: ParticleWorkspace, tab: DocumentTab, palette: Palette, narrow: bool) -> View {
    let doc = tab.doc.get();
    let name = tab.name.with(|name| name.to_string());
    let origin = if tab.source_size == 0 {
        "新建文档".into()
    } else {
        format!("源文件 {}", ui::units(tab.source_size as u64))
    };
    let blocked = move || state.blocked(tab);
    view()
        .gap(px(7.0))
        .min_w(px(0.0))
        .when(!narrow, |v| v.flex_row().items_center().justify_between())
        .child(
            surface::identity(
                palette,
                doc.kind_label(),
                name,
                format!("{origin} · {}", model::document_summary(&doc).subtitle),
                narrow,
            )
            .when(!narrow, |v| v.flex_1()),
        )
        .child(
            view()
                .flex_row()
                .gap(px(7.0))
                .flex_shrink_0()
                .child(
                    ui::action(palette, "XML", Some(CODE), false, move || {
                        state.export(tab, false)
                    })
                    .disabled(blocked)
                    .when(narrow, |v| v.flex_1())
                    .test_id("particle-export-xml"),
                )
                .child(
                    ui::action(palette, "Compiled", Some(DOWNLOAD), true, move || {
                        state.export(tab, true)
                    })
                    .disabled(blocked)
                    .when(narrow, |v| v.flex_1())
                    .test_id("particle-export-compiled"),
                ),
        )
}

fn emitter_list(
    state: ParticleWorkspace,
    tab: DocumentTab,
    palette: Palette,
    version: particle_codec::ParticlesVersion,
) -> View {
    let blocked = move || state.blocked(tab);
    let count = computed(move || {
        tab.doc.with(|doc| match doc.as_ref() {
            ParticleDocument::Particle { particles, .. } => particles.emitters.len(),
            _ => 0,
        })
    });
    surface::panel(palette, 16.0)
        .p(px(10.0))
        .gap(px(6.0))
        .test_id("particle-emitters")
        .child(
            surface::heading(
                palette,
                "STRUCTURE",
                "发射器",
                ui::badge(palette, EMITTER, 29.0),
            )
            .p(px(0.0)),
        )
        .child(
            view()
                .flex_row()
                .justify_between()
                .items_center()
                .gap(px(6.0))
                .child(dynamic(move || {
                    label(format!("{} items", count.get()), 10.0, 620, palette.muted)
                }))
                .child(
                    view()
                        .flex_row()
                        .gap(px(4.0))
                        .child(
                            surface::symbol_button(
                                palette,
                                "添加空发射器",
                                PLUS,
                                move || {
                                    if state.edit(tab, true, true, |doc, selected| {
                                        let ParticleDocument::Particle { particles, .. } = doc
                                        else {
                                            return false;
                                        };
                                        selected.main = particles.emitters.len();
                                        particles.emitters.push(ParticlesEmitter {
                                            name: Some(format!("Emitter {}", selected.main + 1)),
                                            ..Default::default()
                                        });
                                        true
                                    }) {
                                        state.io.notice("已添加空发射器。", Tone::Normal);
                                    }
                                },
                            )
                            .disabled(blocked),
                        )
                        .child(
                            surface::symbol_button(
                                palette,
                                "删除当前发射器",
                                TRASH,
                                move || {
                                    if state.edit(tab, true, true, |doc, selected| {
                                        let ParticleDocument::Particle { particles, .. } = doc
                                        else {
                                            return false;
                                        };
                                        if selected.main >= particles.emitters.len() {
                                            return false;
                                        }
                                        particles.emitters.remove(selected.main);
                                        true
                                    }) {
                                        state.io.notice("已删除发射器。", Tone::Warning);
                                    }
                                },
                            )
                            .disabled(move || blocked() || count.get() == 0),
                        ),
                ),
        )
        .child(when(
            move || count.get() == 0,
            move || empty_list(palette, "当前文档没有发射器"),
        ))
        .child(when(
            move || count.get() > 0,
            move || {
                live_rows(count, 42.0, move |index| {
                    let row = tab.doc.with(|doc| match doc.as_ref() {
                        ParticleDocument::Particle { particles, .. } => {
                            particles.emitters.get(index).map(|emitter| {
                                (
                                    model::emitter_name(emitter, index),
                                    model::emitter_image_label(emitter).to_owned(),
                                    model::emitter_track_count(emitter),
                                )
                            })
                        }
                        _ => None,
                    });
                    let Some((name, image, tracks)) = row else {
                        return view();
                    };
                    view().h_full().py(px(2.0)).child(
                        button(name.clone(), move || {
                            tab.selection.set(Selection {
                                main: index,
                                frame: 0,
                            })
                        })
                        .test_id("particle-emitter-row")
                        .h_full()
                        .focusable(true)
                        .justify_start()
                        .rounded(px(9.0))
                        .px(px(8.0))
                        .bg(move || {
                            rgb(if tab.selection.get().main == index {
                                palette.accent_soft
                            } else {
                                palette.card
                            })
                        })
                        .child(label(
                            format!("{}", index + 1),
                            10.0,
                            700,
                            palette.accent_text,
                        ))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(2.0))
                                .child(label(name, 11.0, 675, palette.ink).number_of_lines(1))
                                .child(label(image, 10.0, 520, palette.muted).number_of_lines(1)),
                        )
                        .child(label(
                            tracks.to_string(),
                            10.0,
                            600,
                            palette.muted,
                        )),
                    )
                })
            },
        ))
        .child(surface::select_field(
            palette,
            "Compiled 输出布局",
            &VERSIONS,
            move || model::version_code(version),
            blocked,
            move |code| {
                let next = model::parse_version(code);
                if state.edit(tab, false, false, |doc, _| {
                    if let ParticleDocument::Particle { version, .. } = doc
                        && *version != next
                    {
                        *version = next;
                        true
                    } else {
                        false
                    }
                }) {
                    state.io.notice(
                        format!("输出布局已改为 {}。", model::version_label(next)),
                        Tone::Normal,
                    );
                }
            },
        ))
}

fn emitter_inspector(tab: DocumentTab, palette: Palette, narrow: bool) -> View {
    surface::panel(palette, 16.0)
        .p(px(10.0))
        .gap(px(6.0))
        .test_id("particle-inspector")
        .child(dynamic(move || {
            let doc = tab.doc.get();
            let index = tab.selection.get().main;
            let ParticleDocument::Particle { particles, .. } = doc.as_ref() else {
                return view();
            };
            let Some(emitter) = particles.emitters.get(index) else {
                return view()
                    .flex_1()
                    .min_h(px(0.0))
                    .justify_center()
                    .items_center()
                    .gap(px(7.0))
                    .child(ui::badge(palette, EMITTER, 35.0))
                    .child(label("选择或添加发射器", 13.0, 690, palette.ink))
                    .child(label(
                        "完整属性可在下方 XML 源视图中编辑。",
                        11.0,
                        530,
                        palette.muted,
                    ));
            };
            let tracks = model::emitter_tracks(emitter);
            view()
                .flex_1()
                .min_h(px(0.0))
                .gap(px(8.0))
                .child(
                    surface::heading(
                        palette,
                        "EMITTER",
                        model::emitter_name(emitter, index),
                        ui::badge(palette, SPARK, 29.0),
                    )
                    .p(px(0.0)),
                )
                .child(properties(
                    palette,
                    if narrow { 2 } else { 3 },
                    [
                        (
                            "Image",
                            emitter
                                .image
                                .clone()
                                .or_else(|| emitter.image_path.clone())
                                .unwrap_or_else(|| "—".into()),
                        ),
                        ("Frames", emitter.image_frames.unwrap_or(1).to_string()),
                        (
                            "Emitter type",
                            emitter.emitter_type.unwrap_or(1).to_string(),
                        ),
                        ("Flags", format!("0x{:08X}", emitter.particle_flags)),
                        (
                            "Fields",
                            emitter.field.as_ref().map_or(0, Vec::len).to_string(),
                        ),
                        (
                            "System fields",
                            emitter
                                .system_field
                                .as_ref()
                                .map_or(0, Vec::len)
                                .to_string(),
                        ),
                    ],
                ))
                .child(
                    view()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(ui::kicker(palette, "ACTIVE TRACKS"))
                        .child(label(
                            tracks.len().to_string(),
                            10.0,
                            680,
                            palette.accent_text,
                        )),
                )
                .child(track_list(palette, tracks, "该发射器没有轨道节点"))
        }))
}

fn trail_overview(trail: &Trail, palette: Palette) -> View {
    surface::panel(palette, 16.0)
        .p(px(10.0))
        .gap(px(8.0))
        .test_id("trail-properties")
        .child(
            surface::heading(
                palette,
                "TRAIL",
                "轨迹属性",
                ui::badge(palette, CURVE, 29.0),
            )
            .p(px(0.0)),
        )
        .child(properties(
            palette,
            2,
            [
                ("Image", trail.image.clone().unwrap_or_else(|| "—".into())),
                ("Max points", trail.max_points.to_string()),
                (
                    "Min distance",
                    model::format_float(trail.min_point_distance),
                ),
                ("Flags", format!("0x{:08X}", trail.trail_flags)),
            ],
        ))
        .child(label(
            "Trail compiled 使用固定布局；在 XML 中修改属性并应用后即可重新编码。",
            10.0,
            535,
            palette.muted,
        ))
}

fn curves(palette: Palette, trail: &Trail) -> View {
    surface::panel(palette, 16.0)
        .p(px(10.0))
        .gap(px(8.0))
        .test_id("trail-curves")
        .child(
            surface::heading(
                palette,
                "CURVES",
                "轨迹曲线",
                ui::badge(palette, CURVE, 29.0),
            )
            .p(px(0.0)),
        )
        .child(track_list(
            palette,
            model::trail_tracks(trail),
            "当前 Trail 没有曲线节点",
        ))
}

fn properties<const N: usize>(
    palette: Palette,
    columns: usize,
    items: [(&'static str, String); N],
) -> View {
    view()
        .gap(px(5.0))
        .children(items.chunks(columns).map(|part| {
            view()
                .flex_row()
                .gap(px(5.0))
                .children(part.iter().map(|(name, value)| {
                    card(palette, 8.0)
                        .min_w(px(0.0))
                        .flex_1()
                        .bg(rgb(palette.control))
                        .px(px(7.0))
                        .py(px(5.0))
                        .child(label(*name, 9.0, 535, palette.muted).number_of_lines(1))
                        .child(label(value.clone(), 10.0, 650, palette.ink).number_of_lines(1))
                }))
        }))
}

fn track_list(palette: Palette, tracks: Vec<TrackSummary>, missing: &'static str) -> View {
    if tracks.is_empty() {
        return empty_list(palette, missing);
    }
    view().flex_1().min_h(px(0.0)).child(
        scroll()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .child(
                view()
                    .gap(px(4.0))
                    .children(tracks.into_iter().map(|track| {
                        card(palette, 8.0)
                            .px(px(6.0))
                            .py(px(4.0))
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .gap(px(2.0))
                                    .child(label(track.name, 10.0, 660, palette.ink))
                                    .child(
                                        label(track.preview, 10.0, 530, palette.muted)
                                            .number_of_lines(2),
                                    ),
                            )
                            .child(label(
                                track.nodes.to_string(),
                                10.0,
                                590,
                                palette.accent_text,
                            ))
                    })),
            ),
    )
}

fn empty_list(palette: Palette, text: &'static str) -> View {
    view()
        .items_center()
        .justify_center()
        .flex_1()
        .min_h(px(0.0))
        .p(px(5.0))
        .child(label(text, 11.0, 530, palette.faint).text_center())
}

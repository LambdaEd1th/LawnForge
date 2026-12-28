use crate::ui::sections::Sections;
use nsh_base::{EditorApi, EditorPosition, EditorSelection, SelectItem, SelectValue};
use nsh_core::{element::ImageSrc, prelude::*};
use particle_codec::{ParticlesEmitter, trail::Trail};
use particle_tool::model::{self, ParticleDocument, TrackSummary};

use crate::{
    animation_page::{self as surface, CODE, DOWNLOAD, PLUS, TRASH, VERSIONS},
    animation_workspace::{Model, Selection, Tab, Workspace},
    file_io::Tone,
    ui::workspace as ui,
    ui::{
        Palette, button, icon, label,
        list::live_rows,
        select::{SelectAppearance, select_control, select_trigger},
        studio,
    },
};

const EMITTER: &str = "M12 4v4M12 16v4M4 12h4M16 12h4M6.3 6.3l2.8 2.8M14.9 14.9l2.8 2.8M17.7 6.3l-2.8 2.8M9.1 14.9l-2.8 2.8M12 9a3 3 0 1 1 0 6 3 3 0 1 1 0-6";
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
    surface::page_in_frame(
        state,
        shown,
        width,
        surface::Page {
            test_id: "particle-workspace",
            drop_hint: "松开以打开 Particle、Trail 或 XML",
            status_id: "particle-status",
            discard_id: "particle-discard",
            empty,
            loaded: move |state, tab, sections| loaded(state, tab, width, sections),
        },
    )
}

impl ParticleWorkspace {
    pub(crate) fn blank(self, trail: bool) {
        if trail {
            self.new_document(
                "untitled.trail.xml",
                ParticleDocument::blank_trail(),
                "已新建 Trail。",
            );
        } else {
            self.new_document(
                "untitled.particle.xml",
                ParticleDocument::blank_particle(),
                "已新建 Particle。",
            );
        }
    }
}

fn empty(state: ParticleWorkspace, palette: Palette) -> View {
    use crate::ui::launch::{self, AppRoute};
    let busy = move || state.io.busy.get();
    let open = launch::action(
        palette,
        "选择文件",
        Some(ui::OPEN_FOLDER),
        true,
        move || state.choose(),
    )
    .disabled(busy)
    .test_id("particle-open");
    let particle = launch::action(palette, "新建 Particle", None, false, move || {
        state.blank(false);
    })
    .disabled(busy)
    .test_id("particle-new");
    let trail = launch::action(palette, "新建 Trail", None, false, move || {
        state.blank(true);
    })
    .disabled(busy)
    .test_id("trail-new");
    let caption =
        "打开 compiled 或 XML，检查发射器和轨道，在源视图中编辑全部属性，再导出目标平台格式。";
    let actions = launch::actions()
        .test_id("particle-hero-actions")
        .child(open)
        .child(particle)
        .child(trail);
    launch::landing(
        palette,
        AppRoute::Particle,
        "particle-hero-mark",
        view()
            .child(
                launch::title(palette, "编辑 PopCap Particle 与 Trail")
                    .test_id("particle-hero-title"),
            )
            .child(launch::description(palette, caption))
            .child(actions)
            .child(launch::note(
                palette,
                "支持 PC、32/64 位移动端 compiled，以及 Particle/Trail XML",
            )),
    )
}

fn loaded(
    state: ParticleWorkspace,
    tab: DocumentTab,
    width: Memo<f32>,
    sections: Sections,
) -> View {
    let height = signal(0.0);
    let trail = computed(move || {
        tab.doc
            .with(|doc| matches!(doc.as_ref(), ParticleDocument::Trail(_)))
    });
    let split = computed(move || width.get() >= 955.0 && sections.all());
    let vertical = computed(move || split.get() || width.get() < 650.0);
    let compact = computed(move || width.get() < 650.0);
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap(px(9.0))
        .child(
            scroll()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .w_full()
                .on_layout(move |b: &Bounds<Points>| height.set(b.size.height.0))
                .child(dynamic(move || {
                    header(state, tab, Palette::current()).mb(px(9.0))
                }))
                .child(
                    view()
                        .test_id("particle-document")
                        .w_full()
                        .grid()
                        .gap(px(9.0))
                        .grid_template_columns(move || {
                            SharedString::from(if split.get() {
                                "minmax(395px,0.88fr) minmax(0px,1.12fr)"
                            } else {
                                "minmax(0px,1fr)"
                            })
                        })
                        .grid_template_rows(move || {
                            SharedString::from(if sections.all() && !split.get() {
                                if vertical.get() {
                                    "710px minmax(470px,1fr)"
                                } else {
                                    "425px minmax(470px,1fr)"
                                }
                            } else {
                                "minmax(0px,1fr)"
                            })
                        })
                        .h(move || {
                            px((height.get()
                                - if window().width.0 <= 720.0 {
                                    131.0
                                } else {
                                    79.0
                                })
                            .max(if sections.secondary() {
                                400.0
                            } else if sections.all() && !split.get() {
                                if vertical.get() { 1189.0 } else { 904.0 }
                            } else if vertical.get() {
                                if compact.get() { 710.0 } else { 625.0 }
                            } else {
                                405.0
                            }))
                        })
                        .child(dynamic(move || {
                            let p = Palette::current();
                            let grid = view()
                                .test_id("particle-main-grid")
                                .grid()
                                .gap(px(9.0))
                                .min_w(px(0.0))
                                .min_h(px(0.0))
                                .style_when(move || sections.secondary(), |s| s.hidden())
                                .grid_template_columns(move || {
                                    SharedString::from(if vertical.get() {
                                        "minmax(0px,1fr)"
                                    } else {
                                        "minmax(230px,0.65fr) minmax(0px,1.35fr)"
                                    })
                                })
                                .grid_template_rows(move || {
                                    SharedString::from(if vertical.get() {
                                        "minmax(255px,0.88fr) minmax(340px,1.12fr)"
                                    } else {
                                        "minmax(0px,1fr)"
                                    })
                                });
                            if trail.get() {
                                grid.child(dynamic(move || {
                                    tab.doc.with(|doc| match doc.as_ref() {
                                        ParticleDocument::Trail(t) => Some(trail_overview(t, p)),
                                        _ => None,
                                    })
                                }))
                                .child(dynamic(move || {
                                    tab.doc.with(|doc| match doc.as_ref() {
                                        ParticleDocument::Trail(t) => {
                                            Some(curves(p, tab, sections, t))
                                        }
                                        _ => None,
                                    })
                                }))
                            } else {
                                grid.child(emitter_list(state, tab, p))
                                    .child(emitter_inspector(tab, sections, p, compact))
                            }
                        }))
                        .child(
                            surface::source(
                                state,
                                tab,
                                surface::Source {
                                    id: "particle-source",
                                    label: "Particle XML 编辑器",
                                    language: "xml",
                                    title: "XML 源视图",
                                    hint: "可编辑全部发射器、字段、轨道和曲线属性",
                                    apply: "应用并校验",
                                },
                            )
                            .style_when(move || sections.primary(), |s| s.hidden()),
                        ),
                ),
        )
}

fn header(state: ParticleWorkspace, tab: DocumentTab, p: Palette) -> View {
    let stats = tab.doc.with(|doc| model::document_summary(doc));
    let subtitle = format!(
        "{} · {} · {} 个节点 · {} 个图像引用",
        stats.format_label, stats.subtitle, stats.track_nodes, stats.images
    );
    let blocked = move || state.blocked(tab);
    let narrow = window().width.0 <= 720.0;
    studio::bar(p)
        .test_id("particle-header")
        .child(
            studio::identity(
                p,
                crate::navigation::AppRoute::Particle,
                "particle-document-title",
                tab.name.with(|n| n.to_string()),
                subtitle,
            )
            .when(!narrow, |v| v.flex_1()),
        )
        .child(
            view()
                .test_id("particle-header-actions")
                .flex_row()
                .gap(px(7.0))
                .flex_shrink_0()
                .child(
                    studio::action(p, "XML", CODE, false, move || state.export(tab, false))
                        .disabled(blocked)
                        .when(narrow, |v| v.flex_1())
                        .test_id("particle-export-xml"),
                )
                .child(
                    studio::action(p, "Compiled", DOWNLOAD, true, move || {
                        state.export(tab, true)
                    })
                    .disabled(blocked)
                    .when(narrow, |v| v.flex_1())
                    .test_id("particle-export-compiled"),
                ),
        )
}

fn panel(p: Palette) -> View {
    studio::surface(p).overflow_hidden().p(px(14.0))
}

fn emitter_list(state: ParticleWorkspace, tab: DocumentTab, palette: Palette) -> View {
    let blocked = move || state.blocked(tab);
    let count = computed(move || {
        tab.doc.with(|doc| match doc.as_ref() {
            ParticleDocument::Particle { particles, .. } => particles.emitters.len(),
            _ => 0,
        })
    });
    let version = computed(move || {
        tab.doc.with(|doc| match doc.as_ref() {
            ParticleDocument::Particle { version, .. } => *version,
            ParticleDocument::Trail(_) => model::parse_version("pc"),
        })
    });
    panel(palette)
        .test_id("particle-emitters")
        .child(
            view()
                .test_id("particle-emitter-tools")
                .h(px(36.0))
                .flex_shrink_0()
                .flex_row()
                .justify_between()
                .items_center()
                .gap(px(6.0))
                .child(dynamic(move || {
                    studio::heading(palette, EMITTER, "发射器")
                        .child(studio::badge(palette, count.get().to_string()))
                }))
                .child(
                    view()
                        .flex_row()
                        .gap(px(4.0))
                        .child(
                            studio::icon_action(palette, "添加空发射器", PLUS, move || {
                                if state.edit(tab, true, true, |doc, selected| {
                                    let ParticleDocument::Particle { particles, .. } = doc else {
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
                            })
                            .disabled(blocked),
                        )
                        .child(
                            studio::icon_action(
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
                live_rows(count, 56.0, move |index| {
                    tab.form_epoch.get();
                    let row = tab.doc.with_untracked(|doc| match doc.as_ref() {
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
                    view().h_full().pt(px(2.0)).child(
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
                        .rounded(px(11.0))
                        .px(px(8.0))
                        .gap(px(9.0))
                        .bg(move || {
                            if tab.selection.get().main == index {
                                rgb(palette.accent_soft)
                            } else {
                                rgba(0)
                            }
                        })
                        .hover(move |s| s.bg(rgb(palette.accent_soft)))
                        .child(
                            view()
                                .size(px(32.0))
                                .rounded(px(8.0))
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .bg(rgb(palette.accent_soft))
                                .child(label(
                                    format!("{}", index + 1),
                                    12.0,
                                    630,
                                    palette.accent_text,
                                )),
                        )
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(3.0))
                                .child(label(name, 13.0, 630, palette.ink).number_of_lines(1))
                                .child(label(image, 12.0, 430, palette.muted).number_of_lines(1)),
                        )
                        .child(label(
                            tracks.to_string(),
                            11.0,
                            400,
                            palette.faint,
                        )),
                    )
                })
                .test_id("particle-emitter-scroll")
                .mt(px(8.0))
                .mb(px(9.0))
            },
        ))
        .child(
            view()
                .test_id("particle-version")
                .gap(px(6.0))
                .flex_shrink_0()
                .child(label("Compiled 输出布局", 11.0, 650, palette.muted).line_height(px(14.0)))
                .child(
                    select_control(palette)
                        .accessibility_label("Compiled 输出布局")
                        .items(
                            VERSIONS
                                .into_iter()
                                .map(|(id, label)| SelectItem::new(id, label))
                                .collect::<Vec<_>>(),
                        )
                        .value(move || SelectValue::from(model::version_code(version.get())))
                        .disabled(blocked)
                        .trigger(select_trigger(palette, SelectAppearance::Form, move || {
                            model::version_label(version.get()).into()
                        }))
                        .on_change(move |value: &Option<SharedString>| {
                            let Some(code) = value else { return };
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
                        }),
                ),
        )
}

fn emitter_inspector(
    tab: DocumentTab,
    sections: Sections,
    palette: Palette,
    narrow: Memo<bool>,
) -> View {
    let selected = computed(move || tab.selection.with(|selection| selection.main));
    panel(palette)
        .test_id("particle-inspector")
        .child(dynamic(move || {
            tab.form_epoch.get();
            let doc = tab.doc.get_untracked();
            let index = selected.get();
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
                        "完整属性可在 XML 源视图中编辑。",
                        11.0,
                        530,
                        palette.muted,
                    ));
            };
            let tracks = model::emitter_tracks(emitter);
            view()
                .flex_1()
                .min_h(px(0.0))
                .child(studio::heading(
                    palette,
                    SPARK,
                    model::emitter_name(emitter, index),
                ))
                .child(properties(
                    palette,
                    if narrow.get() { 2 } else { 3 },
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
                        .test_id("particle-track-heading")
                        .mt(px(13.0))
                        .mb(px(6.0))
                        .mx(px(1.0))
                        .h(px(30.0))
                        .flex_shrink_0()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(studio::heading(
                            palette,
                            CURVE,
                            nsh_core::t!("studio-active-tracks"),
                        ))
                        .child(studio::badge(palette, tracks.len().to_string())),
                )
                .child(track_list(
                    palette,
                    tab,
                    sections,
                    Some(index),
                    tracks,
                    "该发射器没有轨道节点",
                ))
        }))
}

fn trail_overview(trail: &Trail, palette: Palette) -> View {
    panel(palette)
        .test_id("trail-properties")
        .child(studio::heading(palette, CURVE, "轨迹属性"))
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
        .child(
            label(
                "Trail compiled 使用固定布局；在 XML 中修改属性并应用后即可重新编码。",
                11.0,
                400,
                palette.muted,
            )
            .mt(px(14.0))
            .line_height(px(14.85)),
        )
}

fn curves(palette: Palette, tab: DocumentTab, sections: Sections, trail: &Trail) -> View {
    panel(palette)
        .test_id("trail-curves")
        .child(studio::heading(palette, CURVE, "轨迹曲线"))
        .child(
            track_list(
                palette,
                tab,
                sections,
                None,
                model::trail_tracks(trail),
                "当前 Trail 没有曲线节点",
            )
            .mt(px(12.0)),
        )
}

fn properties<const N: usize>(
    palette: Palette,
    columns: usize,
    items: [(&'static str, String); N],
) -> View {
    view()
        .test_id("particle-properties")
        .grid()
        .grid_cols(columns as u16)
        .gap(px(7.0))
        .mt(px(12.0))
        .flex_shrink_0()
        .children(items.into_iter().map(|(name, value)| {
            view()
                .test_id("particle-property")
                .rounded(px(10.0))
                .min_w(px(0.0))
                .h(px(50.0))
                .bg(rgb(palette.control))
                .px(px(9.0))
                .py(px(8.0))
                .gap(px(4.0))
                .child(
                    label(name, 11.0, 480, palette.muted)
                        .line_height(px(14.0))
                        .number_of_lines(1),
                )
                .child(
                    label(value, 13.0, 600, palette.ink)
                        .line_height(px(14.0))
                        .number_of_lines(1),
                )
        }))
}

fn track_list(
    p: Palette,
    tab: DocumentTab,
    sections: Sections,
    emitter: Option<usize>,
    tracks: Vec<TrackSummary<'_>>,
    missing: &'static str,
) -> View {
    if tracks.is_empty() {
        return empty_list(p, missing);
    }
    view().flex_1().min_h(px(0.0)).child(
        scroll()
            .test_id("particle-track-scroll")
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .child(
                view()
                    .gap(px(4.0))
                    .children(tracks.into_iter().map(|track| {
                        let name = track.name;
                        button(name, move || {
                            let source = tab.draft.get_untracked();
                            let Some(range) = track_range(&source, emitter, name) else {
                                return;
                            };
                            if sections.primary() || untracked(window).width.0 < 955.0 {
                                sections.show_source();
                            }
                            after_answer(move || {
                                if let Some(api) = tab.editor.api::<EditorApi>() {
                                    api.focus();
                                    api.set_selections(vec![range]);
                                    api.reveal_position(range.head, true);
                                }
                            });
                        })
                        .test_id("particle-track")
                        .focusable(true)
                        .disabled(move || tab.draft_changed())
                        .tooltip(crate::ui::tooltip(nsh_core::t!("studio-edit-xml")))
                        .h(px(62.0))
                        .min_w(px(0.0))
                        .px(px(10.0))
                        .gap(px(9.0))
                        .rounded(px(14.0))
                        .bg(rgb(p.control))
                        .hover(move |s| s.bg(rgb(p.accent_soft)))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(4.0))
                                .child(label(name, 13.0, 620, p.ink).truncate())
                                .child(
                                    label(track.preview.clone(), 12.0, 460, p.muted)
                                        .font_family(
                                            "ui-monospace, SFMono-Regular, Menlo, monospace",
                                        )
                                        .truncate(),
                                ),
                        )
                        .child(node_plot(p, &track))
                        .child(studio::badge(p, track.nodes.to_string()))
                        .child(icon(CODE, p.accent_text, 17.0))
                    })),
            ),
    )
}

/// A marker is a decoded node at its real time and value. A vertical line
/// denotes a value range. No linear interpolation is assumed between nodes.
fn node_plot(p: Palette, track: &TrackSummary<'_>) -> Option<Svg> {
    use std::fmt::Write;
    if track.nodes < 2 {
        return None;
    }
    let points = track.points.iter().filter_map(|point| {
        let low = point.low_value.unwrap_or(0.0);
        let high = point.high_value.unwrap_or(0.0);
        (point.time.is_finite() && low.is_finite() && high.is_finite()).then_some((
            point.time as f64,
            low as f64,
            high as f64,
        ))
    });
    let (min, max) = points.clone().fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(min, max), (_, a, b)| (min.min(a).min(b), max.max(a).max(b)),
    );
    if min > max {
        return None;
    }
    let y = |v: f64| {
        if min == max {
            18.0
        } else {
            31.0 - 26.0 * (v - min) / (max - min)
        }
    };
    let mut path = String::new();
    for (time, low, high) in points.step_by(track.nodes.div_ceil(64)) {
        let x = 4.0 + 76.0 * time.clamp(0.0, 1.0);
        let _ = write!(path, "M{x:.2} {:.2}V{:.2}", y(low) + 0.1, y(high));
    }
    let image = ImageSrc::svg_markup(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 84 36"><path d="M3 34h78" stroke="currentColor" opacity=".3"/><path d="{path}" stroke="currentColor" stroke-width="4" stroke-linecap="round"/></svg>"#
    ));
    Some(
        svg(image)
            .test_id("particle-node-plot")
            .text_color(rgb(p.accent_text))
            .w(px(84.0))
            .h(px(36.0))
            .flex_shrink_0(),
    )
}

// Only normalized, applied source is eligible. The codec writes each track
// on its own line, and an emitter can repeat the same tag as another emitter.
fn track_range(source: &str, emitter: Option<usize>, tag: &str) -> Option<EditorSelection> {
    let mut current = None;
    let prefix = format!("<{tag}>");
    for (line, text) in source.lines().enumerate() {
        let body = text.trim_start();
        if body == "<Emitter>" {
            current = Some(current.map_or(0, |n| n + 1));
        }
        if current == emitter
            && let Some(value) = body.strip_prefix(&prefix)
        {
            let start = text.len() - value.len();
            let end = start + value.find('<')?;
            let line = u32::try_from(line).ok()?;
            let point = |idx| EditorPosition::new(line, text[..idx].encode_utf16().count() as u32);
            return Some(EditorSelection::new(point(start), point(end)));
        }
    }
    None
}

fn empty_list(palette: Palette, text: &'static str) -> View {
    view()
        .items_center()
        .justify_center()
        .flex_1()
        .min_h(px(0.0))
        .p(px(5.0))
        .child(label(text, 11.0, 400, palette.faint).text_center())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locate_only_the_selected_emitters_track() {
        let xml = "<Emitter>\n  <SpawnRate>9</SpawnRate>\n</Emitter>\n<Emitter>\n  <SpawnRate>12</SpawnRate>\n</Emitter>";
        let range = track_range(xml, Some(1), "SpawnRate").unwrap();
        assert_eq!(range.anchor, EditorPosition::new(4, 13));
        assert_eq!(range.head, EditorPosition::new(4, 15));
        assert!(track_range(xml, Some(2), "SpawnRate").is_none());
        assert!(track_range("<WidthOverLife>0</WidthOverLife>", None, "WidthOverLife").is_some());
    }
}

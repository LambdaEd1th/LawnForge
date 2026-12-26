use nsh_base::{SelectItem, SelectValue};
use nsh_core::prelude::*;
use particle_codec::{ParticlesEmitter, trail::Trail};
use particle_tool::model::{self, ParticleDocument, TrackSummary};

use crate::{
    animation_page::{self as surface, CODE, DOWNLOAD, FORMAT, IMAGE, PLUS, TRASH, VERSIONS},
    animation_workspace::{Model, Selection, Tab, Workspace},
    file_io::Tone,
    ui::workspace as ui,
    ui::{
        Palette, button, card, icon, label,
        list::live_rows,
        mix,
        select::{SelectAppearance, select_control, select_trigger},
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

pub(super) fn page(
    state: ParticleWorkspace,
    shown: Memo<bool>,
    width: Memo<f32>,
    viewport: Memo<f32>,
    height: Memo<f32>,
) -> View {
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
            loaded: move |state, tab, _| loaded(state, tab, viewport, height),
        },
    )
}

fn empty(state: ParticleWorkspace, palette: Palette) -> View {
    let blocked = move || state.io.busy.get();
    let title_size = move || (window().width.0 * 0.03).clamp(20.0, 30.0);
    ui::centered_landing(view().p(px(34.0))
                .child(orbits(palette))
                .child(surface::particle_eyebrow(palette, "PARTICLE WORKSPACE"))
                .child(label("编辑 PopCap Particle 与 Trail", 20.0, 600, palette.ink).text_center()
                    .test_id("particle-hero-title")
                    .mt(px(8.0)).mb(px(8.0))
                    .text_size(move || px(title_size()))
                    .line_height(move || px((title_size() * 1.4).round()))
                    .letter_spacing(move || px(-0.04 * title_size())))
                .child(label("打开 compiled 或 XML，检查发射器和轨道，在源视图中编辑全部属性，再导出目标平台格式。", 11.0, 400, palette.muted)
                    .line_height(px(19.25)).text_center().max_w(px(580.0)))
                .child(view().test_id("particle-hero-actions").flex_row().flex_wrap().justify_center()
                    .gap(px(8.0)).mt(px(22.0)).mb(px(13.0))
                    .child(surface::particle_action(palette, "选择文件", Some(ui::OPEN_FOLDER), || true, move || state.choose())
                        .disabled(blocked).test_id("particle-open"))
                    .child(surface::particle_action(palette, "新建 Particle", None, || false, move || {
                        state.new_document("untitled.particle.xml", ParticleDocument::blank_particle(), "已新建 Particle。");
                    }).disabled(blocked).test_id("particle-new"))
                    .child(surface::particle_action(palette, "新建 Trail", None, || false, move || {
                        state.new_document("untitled.trail.xml", ParticleDocument::blank_trail(), "已新建 Trail。");
                    }).disabled(blocked).test_id("trail-new")))
                .child(label("支持 PC、32/64 位移动端 compiled，以及 Particle/Trail XML", 9.0, 400, palette.faint)
                    .line_height(px(13.0)).text_center()),
        )
}

fn orbits(palette: Palette) -> View {
    let orbit = |angle, y| {
        view()
            .absolute()
            .inset(px(14.0))
            .rounded_full()
            .border_1()
            .border_color(rgb(mix(palette.border, palette.accent, 36)))
            .rotate(deg(angle))
            .scale_y(y)
    };
    let dot = |size, x, y| {
        view()
            .absolute()
            .left(px(x))
            .top(px(y))
            .size(px(size))
            .rounded_full()
            .bg(rgb(palette.accent_text))
    };
    view()
        .test_id("particle-orbits")
        .size(px(112.0))
        .flex_shrink_0()
        .mb(px(22.0))
        .relative()
        .accessibility_elements_hidden(true)
        .pointer_events(PointerEvents::None)
        .child(orbit(28.0, 0.5))
        .child(orbit(-34.0, 0.52))
        .child(
            view()
                .absolute()
                .left(px(43.0))
                .top(px(43.0))
                .size(px(26.0))
                .rounded_full()
                .bg(rgb(palette.accent))
                .shadow([BoxShadow {
                    blur: px(28.0),
                    color: rgb(palette.accent).alpha(0.52).into(),
                    ..Default::default()
                }]),
        )
        .child(dot(8.0, 28.0, 23.0))
        .child(dot(6.0, 88.0, 71.0))
        .child(dot(5.0, 37.0, 92.0))
}

fn doc_rows(viewport: f32) -> &'static str {
    if viewport <= 620.0 {
        "96px 112px 550px minmax(300px, 1fr)"
    } else if viewport <= 900.0 {
        "44px 112px 550px minmax(300px, 1fr)"
    } else {
        "44px 52px minmax(190px, 0.9fr) minmax(240px, 1.15fr)"
    }
}

fn doc_height(width: f32, height: f32) -> f32 {
    let reserved = if width <= 720.0 { 159.0 } else { 170.0 };
    // When the legacy minimum tracks no longer fit, keep each editor and
    // panel at its minimum and scroll the workspace rather than crushing rows.
    let minimum = if width <= 620.0 {
        1110.0
    } else if width <= 900.0 {
        1066.0
    } else {
        586.0
    };
    (height - reserved).max(minimum)
}

fn loaded(
    state: ParticleWorkspace,
    tab: DocumentTab,
    viewport: Memo<f32>,
    height: Memo<f32>,
) -> View {
    let compact = computed(move || viewport.get() <= 620.0);
    let stacked = computed(move || viewport.get() <= 900.0);
    let is_trail = computed(move || {
        tab.doc
            .with(|model| matches!(model.as_ref(), ParticleDocument::Trail(_)))
    });
    view().flex_1().min_h(px(0.0)).child(
        scroll().flex_1().min_h(px(0.0)).w_full().child(
            view()
                .test_id("particle-document")
                .grid()
                .grid_template_columns("minmax(0px, 1fr)")
                .grid_template_rows(move || SharedString::from(doc_rows(viewport.get())))
                .min_w(px(0.0))
                .w_full()
                .h(move || px(doc_height(viewport.get(), height.get())))
                .gap(px(10.0))
                .p(move || px(if compact.get() { 11.0 } else { 15.0 }))
                .child(dynamic(move || {
                    header(state, tab, Palette::current(), compact.get())
                }))
                .child(dynamic(move || {
                    let palette = Palette::current();
                    let doc = tab.doc.get();
                    let stats = model::document_summary(&doc);
                    metrics(
                        palette,
                        stacked.get(),
                        [
                            (stats.primary_label, stats.primary_value, EMITTER),
                            ("轨道节点", stats.track_nodes.to_string(), CURVE),
                            ("图像引用", stats.images.to_string(), IMAGE),
                            ("输出布局", stats.format_label, FORMAT),
                        ],
                    )
                }))
                .child(dynamic(move || {
                    let palette = Palette::current();
                    let trail = is_trail.get();
                    let grid = view()
                        .test_id("particle-main-grid")
                        .grid()
                        .min_h(px(0.0))
                        .min_w(px(0.0))
                        .gap(px(10.0))
                        .grid_template_columns(move || {
                            SharedString::from(if stacked.get() {
                                "minmax(0px, 1fr)"
                            } else if trail {
                                "minmax(270px, 0.46fr) minmax(0px, 1fr)"
                            } else {
                                "minmax(220px, 0.36fr) minmax(0px, 1fr)"
                            })
                        })
                        .grid_template_rows(move || {
                            SharedString::from(if stacked.get() {
                                "260px 280px"
                            } else {
                                "minmax(0px, 1fr)"
                            })
                        });
                    if trail {
                        grid.child(dynamic(move || {
                            tab.doc.with(|model| match model.as_ref() {
                                ParticleDocument::Trail(trail) => {
                                    Some(trail_overview(trail, palette))
                                }
                                _ => None,
                            })
                        }))
                        .child(dynamic(move || {
                            tab.doc.with(|model| match model.as_ref() {
                                ParticleDocument::Trail(trail) => Some(curves(palette, trail)),
                                _ => None,
                            })
                        }))
                    } else {
                        // Changing only the compiled output layout must not
                        // replace either of the user's scrolled panes.
                        grid.child(emitter_list(state, tab, palette))
                            .child(emitter_inspector(tab, palette, compact))
                    }
                }))
                .child(surface::source(
                    state,
                    tab,
                    compact,
                    surface::Source {
                        id: "particle-source",
                        label: "Particle XML 编辑器",
                        language: "xml",
                        title: "XML 源视图",
                        hint: "可编辑全部发射器、字段、轨道和曲线属性",
                        apply: "应用并校验",
                        revert: false,
                    },
                )),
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
        .test_id("particle-header")
        .px(px(2.0))
        .pt(px(2.0))
        .gap(px(18.0))
        .min_w(px(0.0))
        .when(!narrow, |v| v.flex_row().items_center().justify_between())
        .child(
            view()
                .flex_row()
                .min_w(px(0.0))
                .items_center()
                .gap(px(12.0))
                .when(!narrow, |v| v.flex_1())
                .child(
                    card(palette, 14.0)
                        .test_id("particle-kind-badge")
                        .h(px(42.0))
                        .min_w(px(42.0))
                        .px(px(8.0))
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .bg(rgb(palette.accent_soft))
                        .border_color(rgb(mix(palette.border, palette.accent, 35)))
                        .child(
                            label(doc.kind_label(), 7.0, 900, palette.accent_text)
                                .letter_spacing(px(0.35)),
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(4.0))
                        .child(
                            label(name, 15.0, 600, palette.ink)
                                .test_id("particle-document-title")
                                .line_height(px(18.0))
                                .number_of_lines(1),
                        )
                        .child(
                            label(
                                format!("{origin} · {}", model::document_summary(&doc).subtitle),
                                9.0,
                                400,
                                palette.muted,
                            )
                            .line_height(px(11.0))
                            .number_of_lines(1),
                        ),
                ),
        )
        .child(
            view()
                .test_id("particle-header-actions")
                .flex_row()
                .gap(px(7.0))
                .flex_shrink_0()
                .child(
                    surface::particle_action(
                        palette,
                        "XML",
                        Some(CODE),
                        || false,
                        move || state.export(tab, false),
                    )
                    .disabled(blocked)
                    .when(narrow, |v| v.flex_1())
                    .test_id("particle-export-xml"),
                )
                .child(
                    surface::particle_action(
                        palette,
                        "Compiled",
                        Some(DOWNLOAD),
                        || true,
                        move || state.export(tab, true),
                    )
                    .disabled(blocked)
                    .when(narrow, |v| v.flex_1())
                    .test_id("particle-export-compiled"),
                ),
        )
}

fn metrics(
    palette: Palette,
    stacked: bool,
    values: [(&'static str, String, &'static str); 4],
) -> View {
    view()
        .test_id("particle-metrics")
        .grid()
        .grid_cols(if stacked { 2 } else { 4 })
        .gap(px(8.0))
        .children(values.into_iter().map(|(title, value, path)| {
            card(palette, 13.0)
                .test_id("particle-metric")
                .bg(rgb(palette.strong_surface()).alpha(0.68))
                .h(px(52.0))
                .px(px(12.0))
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(particle_glyph(palette, path, 15.0))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(label(title, 8.0, 400, palette.faint).number_of_lines(1))
                        .child(label(value, 11.0, 700, palette.ink).number_of_lines(1)),
                )
        }))
}

fn particle_glyph(palette: Palette, path: &str, size: f32) -> View {
    view()
        .size(px(30.0))
        .rounded(px(10.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .bg(rgb(palette.accent_soft))
        .child(icon(path, palette.accent_text, size))
}

fn panel(palette: Palette) -> View {
    surface::panel(palette, 15.0)
        .bg(rgb(palette.strong_surface()).alpha(0.68))
        .p(px(13.0))
}

fn panel_heading(
    palette: Palette,
    eyebrow: &'static str,
    title: impl Into<SharedString>,
    path: &str,
) -> View {
    view()
        .test_id("particle-panel-heading")
        .h(px(36.0))
        .flex_shrink_0()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(surface::particle_eyebrow(palette, eyebrow))
                .child(label(title, 12.0, 600, palette.ink).number_of_lines(1)),
        )
        .child(particle_glyph(palette, path, 17.0))
}

fn list_action(
    palette: Palette,
    title: &'static str,
    path: &'static str,
    press: impl Fn() + 'static,
) -> View {
    button(title, press)
        .focusable(true)
        .size(px(26.0))
        .rounded(px(8.0))
        .flex_shrink_0()
        .hover(move |s| s.bg(rgb(palette.accent_soft)))
        .disabled_style(|style| style.opacity(0.35))
        .child(icon(path, palette.muted, 14.0))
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
        .child(panel_heading(palette, "STRUCTURE", "发射器", EMITTER))
        .child(
            view()
                .test_id("particle-emitter-tools")
                .mt(px(12.0))
                .h(px(26.0))
                .flex_shrink_0()
                .flex_row()
                .justify_between()
                .items_center()
                .gap(px(6.0))
                .child(dynamic(move || {
                    label(format!("{} items", count.get()), 8.0, 800, palette.faint)
                        .letter_spacing(px(0.64))
                }))
                .child(
                    view()
                        .flex_row()
                        .gap(px(4.0))
                        .child(
                            list_action(palette, "添加空发射器", PLUS, move || {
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
                            list_action(palette, "删除当前发射器", TRASH, move || {
                                if state.edit(tab, true, true, |doc, selected| {
                                    let ParticleDocument::Particle { particles, .. } = doc else {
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
                            })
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
                live_rows(count, 43.0, move |index| {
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
                                .size(px(25.0))
                                .rounded(px(8.0))
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .bg(rgb(palette.accent_soft).alpha(0.75))
                                .child(label(
                                    format!("{}", index + 1),
                                    8.0,
                                    850,
                                    palette.accent_text,
                                )),
                        )
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(3.0))
                                .child(label(name, 9.0, 700, palette.ink).number_of_lines(1))
                                .child(label(image, 8.0, 400, palette.faint).number_of_lines(1)),
                        )
                        .child(label(
                            tracks.to_string(),
                            8.0,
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
                .child(label("Compiled 输出布局", 8.0, 750, palette.muted).line_height(px(11.0)))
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

fn emitter_inspector(tab: DocumentTab, palette: Palette, narrow: Memo<bool>) -> View {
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
                .child(panel_heading(
                    palette,
                    "EMITTER",
                    model::emitter_name(emitter, index),
                    SPARK,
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
                        .h(px(10.0))
                        .flex_shrink_0()
                        .flex_row()
                        .justify_between()
                        .items_center()
                        .child(
                            label("ACTIVE TRACKS", 8.0, 800, palette.faint)
                                .line_height(px(10.0))
                                .letter_spacing(px(0.64)),
                        )
                        .child(label(
                            tracks.len().to_string(),
                            8.0,
                            800,
                            palette.accent_text,
                        )),
                )
                .child(track_list(palette, tracks, "该发射器没有轨道节点"))
        }))
}

fn trail_overview(trail: &Trail, palette: Palette) -> View {
    panel(palette)
        .test_id("trail-properties")
        .child(panel_heading(palette, "TRAIL", "轨迹属性", CURVE))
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
                9.0,
                400,
                palette.muted,
            )
            .mt(px(14.0))
            .line_height(px(14.85)),
        )
}

fn curves(palette: Palette, trail: &Trail) -> View {
    panel(palette)
        .test_id("trail-curves")
        .child(panel_heading(palette, "CURVES", "轨迹曲线", CURVE))
        .child(
            track_list(
                palette,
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
                .h(px(41.0))
                .bg(rgb(palette.strong_surface()).alpha(0.78))
                .px(px(9.0))
                .py(px(8.0))
                .gap(px(4.0))
                .child(
                    label(name, 8.0, 400, palette.faint)
                        .line_height(px(10.0))
                        .number_of_lines(1),
                )
                .child(
                    label(value, 9.0, 730, palette.ink)
                        .line_height(px(11.0))
                        .number_of_lines(1),
                )
        }))
}

fn track_list(palette: Palette, tracks: Vec<TrackSummary>, missing: &'static str) -> View {
    if tracks.is_empty() {
        return empty_list(palette, missing);
    }
    view().flex_1().min_h(px(0.0)).child(
        scroll()
            .test_id("particle-track-scroll")
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .child(view().children(tracks.into_iter().map(|track| {
                view()
                    .test_id("particle-track")
                    .h(px(41.0))
                    .min_w(px(0.0))
                    .px(px(9.0))
                    .border_b_1()
                    .border_color(rgb(palette.border).alpha(0.65))
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(3.0))
                            .child(label(track.name, 9.0, 700, palette.ink).number_of_lines(1))
                            .child(
                                label(track.preview, 8.0, 400, palette.faint)
                                    .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                                    .number_of_lines(1),
                            ),
                    )
                    .child(
                        view()
                            .min_w(px(24.0))
                            .h(px(18.0))
                            .px(px(6.0))
                            .rounded_full()
                            .items_center()
                            .justify_center()
                            .bg(rgb(palette.accent_soft))
                            .child(label(
                                track.nodes.to_string(),
                                8.0,
                                800,
                                palette.accent_text,
                            )),
                    )
            }))),
    )
}

fn empty_list(palette: Palette, text: &'static str) -> View {
    view()
        .items_center()
        .justify_center()
        .flex_1()
        .min_h(px(0.0))
        .p(px(5.0))
        .child(label(text, 9.0, 400, palette.faint).text_center())
}

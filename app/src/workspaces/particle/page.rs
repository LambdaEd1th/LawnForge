use lawnforge_handoff::ToolKind;
mod emitters;
mod properties;

use emitters::emitter_list;
use properties::{curves, emitter_inspector, emitter_name, trail_overview};

use super::workspace::{DocumentTab, ParticleWorkspace};
use crate::ui::sections::Sections;
use nsh_base::{EditorApi, EditorPosition, EditorSelection, SelectItem, SelectValue};
use nsh_core::{element::ImageSrc, prelude::*};
use particle_codec::{ParticlesEmitter, trail::Trail};
use particle_tool::model::{self, ParticleDocument, TrackSummary};

use crate::{
    file_io::Tone,
    ui::workspace as ui,
    ui::{
        Palette, button, icon, label,
        list::live_rows,
        select::{SelectAppearance, select_control, select_trigger},
        studio,
    },
    workspaces::animation::page::{self as surface, CODE, DOWNLOAD, PLUS, TRASH, VERSIONS},
    workspaces::animation::workspace::Selection,
};

const EMITTER: &str = "M12 4v4M12 16v4M4 12h4M16 12h4M6.3 6.3l2.8 2.8M14.9 14.9l2.8 2.8M17.7 6.3l-2.8 2.8M9.1 14.9l-2.8 2.8M12 9a3 3 0 1 1 0 6 3 3 0 1 1 0-6";
const CURVE: &str = "M4 17c4-10 8-10 10-4s4 4 6-6M4 17h5";
const SPARK: &str = "M12 3l1.5 5.5L19 10l-5.5 1.5L12 17l-1.5-5.5L5 10l5.5-1.5z";

pub(crate) fn page(state: ParticleWorkspace, shown: Memo<bool>, width: Memo<f32>) -> View {
    surface::page_in_frame(
        state,
        shown,
        width,
        surface::Page {
            test_id: "particle-workspace",
            drop_hint_key: "launch.particle-drop",
            status_id: "particle-status",
            discard_id: "particle-discard",
            empty,
            loaded: move |state, tab, sections| loaded(state, tab, width, sections),
        },
    )
}

fn empty(state: ParticleWorkspace, palette: Palette) -> View {
    use crate::ui::launch;
    let busy = move || state.io.busy.get();
    let open = launch::action(
        palette,
        nsh_core::t!("launch.choose"),
        Some(ui::OPEN_FOLDER),
        true,
        move || state.choose(),
    )
    .disabled(busy)
    .test_id("particle-open");
    let particle = launch::action(
        palette,
        nsh_core::t!("launch.particle-new"),
        None,
        false,
        move || {
            state.blank(false);
        },
    )
    .disabled(busy)
    .test_id("particle-new");
    let trail = launch::action(
        palette,
        nsh_core::t!("launch.trail-new"),
        None,
        false,
        move || {
            state.blank(true);
        },
    )
    .disabled(busy)
    .test_id("trail-new");
    let caption = nsh_core::t!("launch.particle-intro");
    let actions = launch::actions()
        .test_id("particle-hero-actions")
        .child(open)
        .child(particle)
        .child(trail);
    launch::landing(
        palette,
        ToolKind::Particle,
        "particle-hero-mark",
        view()
            .child(
                launch::title(palette, nsh_core::t!("launch.particle-title"))
                    .test_id("particle-hero-title"),
            )
            .child(launch::description(palette, caption))
            .child(actions)
            .child(launch::note(palette, nsh_core::t!("launch.particle-hint"))),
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
            .with(|doc| matches!(doc.as_ref(), ParticleDocument::Trail { .. }))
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
                                        ParticleDocument::Trail { trail, .. } => {
                                            Some(trail_overview(trail, p).child(
                                                layout_selector(state, tab, p, true).mt(px(10.0)),
                                            ))
                                        }
                                        _ => None,
                                    })
                                }))
                                .child(dynamic(move || {
                                    tab.doc.with(|doc| match doc.as_ref() {
                                        ParticleDocument::Trail { trail: t, .. } => {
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
                                    label: nsh_core::t!("animation.particle-editor"),
                                    language: "xml",
                                    title: nsh_core::t!("animation.xml"),
                                    hint: nsh_core::t!("animation.xml-hint"),
                                    apply: nsh_core::t!("animation.apply"),
                                },
                            )
                            .style_when(move || sections.primary(), |s| s.hidden()),
                        ),
                ),
        )
}

fn header(state: ParticleWorkspace, tab: DocumentTab, p: Palette) -> View {
    let stats = tab.doc.with(|doc| model::document_summary(doc));
    let subtitle = nsh_core::t!(
        "animation.particle-summary",
        kind = stats.format_label,
        summary = nsh_core::t!(stats.subtitle_key, count = stats.count),
        nodes = stats.track_nodes,
        images = stats.images
    );
    let blocked = move || state.blocked(tab);
    let narrow = window().width.0 <= 720.0;
    studio::bar(p)
        .test_id("particle-header")
        .child(
            studio::identity(
                p,
                ToolKind::Particle,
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

fn layout_selector(
    state: ParticleWorkspace,
    tab: DocumentTab,
    palette: Palette,
    trail: bool,
) -> View {
    let blocked = move || state.blocked(tab);
    let version = computed(move || tab.doc.with(|doc| doc.version()));
    view()
        .test_id("particle-version")
        .gap(px(6.0))
        .flex_shrink_0()
        .child(
            label(nsh_core::t!("animation.layout"), 11.0, 650, palette.muted).line_height(px(14.0)),
        )
        .child(
            select_control(palette)
                .accessibility_label(nsh_core::t!("animation.layout"))
                .items(
                    VERSIONS
                        .into_iter()
                        .filter(|(id, _)| !trail || matches!(*id, "pc" | "console"))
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
                    if state.edit(tab, false, false, |doc, _| doc.set_version(next)) {
                        state.io.notice(
                            nsh_core::t!("animation.changed", layout = model::version_label(next)),
                            Tone::Normal,
                        );
                    }
                }),
        )
}

fn panel(p: Palette) -> View {
    studio::surface(p).overflow_hidden().p(px(14.0))
}

fn empty_list(palette: Palette, text: impl Into<SharedString>) -> View {
    view()
        .items_center()
        .justify_center()
        .flex_1()
        .min_h(px(0.0))
        .p(px(5.0))
        .child(label(text, 11.0, 400, palette.muted).text_center())
}

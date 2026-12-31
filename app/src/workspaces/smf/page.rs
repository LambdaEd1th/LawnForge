use lawnforge_handoff::ToolKind;
mod preview;
mod settings;

use preview::preview;
use settings::settings;

use super::workspace::{Output, SmfWorkspace, Tab};
use crate::ui::{sections::Sections, studio};
use crate::{
    file_io::with_drop,
    ui::workspace as ui,
    ui::{Palette, card, label},
};
use nsh_base::SelectItem;
use nsh_core::prelude::*;
use smf_tool::model::SmfTab;
use smf_tool::processing::{HeaderVariant, SourceKind};

const ARCHIVE: &str = "M4 5h16v4H4zM5 9h14v11H5zM10 13h4";
const DOWNLOAD: &str = "M12 3v12M7 10l5 5 5-5M5 20h14";
const SHIELD: &str = "M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6zM9 12l2 2 4-5";
const SETTINGS: &str = "M4 7h10M18 7h2M4 17h2M10 17h10M14 4v6M6 14v6";
const REFRESH: &str =
    "M20 7v5h-5M4 17v-5h5M6.1 9a7 7 0 0 1 11.8-2L20 10M4 14l2.1 3A7 7 0 0 0 18 15";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SmfLayout {
    Wide,
    Stacked,
    Compact,
    Phone,
}

impl SmfLayout {
    fn at(width: f32) -> Self {
        if width <= 520.0 {
            Self::Phone
        } else if width <= 720.0 {
            Self::Compact
        } else if width <= 920.0 {
            Self::Stacked
        } else {
            Self::Wide
        }
    }

    #[cfg(test)]
    fn phone(self) -> bool {
        self == Self::Phone
    }

    fn compact(self) -> bool {
        matches!(self, Self::Phone | Self::Compact)
    }

    fn stacked(self) -> bool {
        self != Self::Wide
    }
}

pub(crate) fn page(
    state: SmfWorkspace,
    shown: Memo<bool>,
    viewport: Memo<f32>,
    _viewport_height: Memo<f32>,
) -> View {
    let sections = Sections::new();
    let layout = computed(move || SmfLayout::at(viewport.get()));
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
        .child(when(
            move || state.tabs.with(|tabs| !tabs.is_empty()),
            move || {
                dynamic(move || {
                    tabs(state, Palette::current(), viewport)
                        .child(sections.converter(Palette::current()))
                })
            },
        ))
        .child(
            ui::workspace_card(Palette::current(), state.io, "launch.smf-drop")
                .test_id("smf-card")
                .relative()
                .rounded(px(0.0))
                .border(px(0.0))
                .bg(|| rgb(Palette::current().background))
                .child(dynamic(move || {
                    state.active.get().map_or_else(
                        || empty(state, Palette::current()).into_element(),
                        |tab| {
                            document(sections, state, tab, Palette::current(), layout)
                                .into_element()
                        },
                    )
                }))
                .child(dynamic(move || {
                    view()
                        .test_id("smf-status")
                        .flex_shrink_0()
                        .child(ui::board_status(
                            state.io,
                            Palette::current(),
                            "smf-message",
                        ))
                }))
                .child(when(
                    move || shown.get() && state.io.busy.get(),
                    move || dynamic(move || busy_notice(Palette::current())),
                )),
        );
    with_drop(page, "smf-workspace", state.io, move |files| {
        if shown.get_untracked() {
            state.load(files);
        }
    })
}

fn busy_notice(palette: Palette) -> View {
    let duration = if reduce_motion() { 1_400.0 } else { 700.0 };
    card(palette, 12.0)
        .test_id("smf-busy")
        .role(AccessibilityRole::Summary)
        .absolute()
        .top(px(12.0))
        .right(px(14.0))
        .z_index(14)
        .pointer_events(PointerEvents::None)
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .py(px(8.0))
        .px(px(11.0))
        .bg(rgb(palette.control))
        .shadow(ui::document_shadow(palette.dark))
        .child(
            view()
                .size(px(10.0))
                .rounded_full()
                .border_2()
                .border_color(rgb(palette.accent).alpha(0.28))
                .border_t_color(rgb(palette.accent))
                .animation(KeyframeAnimation::new(Keyframes::Spin).duration(duration)),
        )
        .child(label(
            nsh_core::t!("converter.smf-busy"),
            11.0,
            400,
            palette.muted,
        ))
}

fn tabs(state: SmfWorkspace, palette: Palette, viewport: Memo<f32>) -> View {
    let tab_layout = crate::ui::document_tabs::Layout::new(viewport);
    ui::tab_row(
        palette,
        tab_layout,
        each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let tab = tab.get_untracked();
                dynamic(move || {
                    tab.model.with(|model| {
                        ui::file_tab(
                            palette,
                            tab_layout,
                            model.document.name.clone(),
                            state.active.get() == Some(tab),
                            model.dirty().then_some(ui::TabChange::Pending),
                            move || state.activate(tab),
                            move || state.close(tab),
                        )
                    })
                })
            },
        ),
        ui::add_tab(palette, move || state.choose())
            .test_id("smf-open-tab")
            .ml(px(3.0))
            .disabled(move || state.io.busy.get()),
    )
}

fn empty(state: SmfWorkspace, palette: Palette) -> View {
    use crate::ui::launch;
    launch::landing(
        palette,
        ToolKind::Smf,
        "smf-empty-visual",
        view()
            .test_id("smf-empty")
            .child(
                launch::title(palette, nsh_core::t!("launch.smf-title"))
                    .test_id("smf-empty-heading"),
            )
            .child(
                launch::description(palette, nsh_core::t!("launch.smf-intro"))
                    .test_id("smf-empty-caption"),
            )
            .child(
                launch::action(
                    palette,
                    nsh_core::t!("launch.choose"),
                    Some(ui::OPEN_FOLDER),
                    true,
                    move || state.choose(),
                )
                .mt(px(12.0))
                .test_id("smf-open")
                .disabled(move || state.io.busy.get()),
            )
            .child(
                launch::note(palette, nsh_core::t!("launch.smf-hint"))
                    .test_id("smf-empty-footnote"),
            ),
    )
}

fn document(
    sections: Sections,
    state: SmfWorkspace,
    tab: Tab,
    p: Palette,
    layout: Memo<SmfLayout>,
) -> View {
    // Keep export and the active file in reach even at the end of a long preview.
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(document_header(state, tab, p, layout))
        .child(
            scroll()
                .test_id("smf-document")
                .flex_1()
                .min_h(px(0.0))
                .child(
                    view()
                        .test_id("smf-main")
                        .min_w(px(0.0))
                        .gap(px(10.0))
                        .style_when(
                            move || sections.all() && !layout.get().stacked(),
                            |s| s.flex_row(),
                        )
                        .child(
                            view()
                                .min_w(px(0.0))
                                .gap(px(10.0))
                                .style_when(
                                    move || !sections.primary() && !layout.get().stacked(),
                                    |s| s.flex_1(),
                                )
                                .style_when(move || sections.primary(), |s| s.hidden())
                                .child(dynamic(move || {
                                    comparison(p, tab)
                                        .style_when(move || sections.secondary(), |s| s.hidden())
                                }))
                                .child(preview(p, tab, sections)),
                        )
                        .child(
                            view()
                                .min_w(px(0.0))
                                .gap(px(10.0))
                                .style_when(
                                    move || sections.all() && !layout.get().stacked(),
                                    |s| {
                                        s.w(percentage(0.33))
                                            .max_w(px(460.0))
                                            .min_w(px(300.0))
                                            .flex_shrink_0()
                                    },
                                )
                                .style_when(
                                    move || sections.primary(),
                                    |s| s.w_full().max_w(px(690.0)).self_center(),
                                )
                                .style_when(move || sections.secondary(), |s| s.hidden())
                                .child(settings(state, tab, p))
                                .child(dynamic(move || files(p, tab))),
                        ),
                ),
        )
}

fn document_header(state: SmfWorkspace, tab: Tab, p: Palette, layout: Memo<SmfLayout>) -> View {
    let busy = move || state.io.busy.get();
    let stale = move || busy() || tab.model.with(SmfTab::dirty);
    let export = move |id, title, glyph, primary, output| {
        studio::action(p, title, glyph, primary, move || state.export(tab, output))
            .test_id(id)
            .style_when(move || layout.get().compact(), |s| s.flex_1().px(px(7.0)))
    };
    studio::bar(p)
        .test_id("smf-document-header")
        .child(dynamic(move || {
            tab.model.with(|model| {
                let doc = &model.document;
                let source = match doc.source_kind {
                    SourceKind::Smf => "SMF",
                    SourceKind::Raw => "Raw",
                };
                studio::identity(
                    p,
                    ToolKind::Smf,
                    "smf-file-name",
                    doc.name.clone(),
                    format!(
                        "{source}  ·  {}  ·  {}",
                        doc.payload_kind,
                        doc.metadata.variant.label()
                    ),
                )
                .style_when(move || !layout.get().compact(), |s| s.flex_1())
            })
        }))
        .child(
            view()
                .test_id("smf-export-actions")
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .flex_shrink_0()
                .child(
                    export(
                        "smf-save-payload",
                        nsh_core::t!("converter.raw"),
                        DOWNLOAD,
                        false,
                        Output::Payload,
                    )
                    .disabled(busy),
                )
                .child(
                    studio::icon_action(
                        p,
                        nsh_core::t!("converter.export-tag"),
                        SHIELD,
                        move || state.export(tab, Output::Tag),
                    )
                    .test_id("smf-save-tag")
                    .disabled(stale),
                )
                .child(
                    export(
                        "smf-save-container",
                        "SMF".to_owned(),
                        ARCHIVE,
                        true,
                        Output::Smf,
                    )
                    .disabled(stale),
                ),
        )
}

fn comparison(p: Palette, tab: Tab) -> View {
    tab.model.with(|model| {
        let meta = &model.document.metadata;
        let scale = meta.uncompressed_size.max(meta.total_size);
        let ratio = if meta.uncompressed_size == 0 {
            "—".to_owned()
        } else {
            format!(
                "{:.1}%",
                100.0 * meta.compressed_size as f64 / meta.uncompressed_size as f64
            )
        };
        let row = |title, value, color| {
            view()
                .gap(px(6.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(label(title, 13.0, 570, p.muted))
                        .child(label(ui::units(value), 15.0, 620, p.ink)),
                )
                .child(studio::meter(p, value, scale, color))
        };
        studio::panel(p)
            .test_id("smf-comparison")
            .gap(px(14.0))
            .child(
                studio::heading(p, studio::STATS, nsh_core::t!("studio-sizes"))
                    .child(view().flex_1())
                    .child(studio::badge(p, format!("zlib  {ratio}"))),
            )
            .child(row(
                nsh_core::t!("archive-raw-size"),
                meta.uncompressed_size,
                p.muted,
            ))
            .child(row(
                nsh_core::t!("converter.smf-size"),
                meta.total_size,
                p.accent,
            ))
            .child(
                label(
                    format!(
                        "{}  ·  zlib {}  ·  {}",
                        meta.variant.label(),
                        model.built_level,
                        if model.dirty() {
                            nsh_core::t!("studio-last-build")
                        } else {
                            nsh_core::t!("studio-built")
                        }
                    ),
                    12.0,
                    510,
                    if model.dirty() { p.warning } else { p.muted },
                )
                .test_id("smf-built-state"),
            )
    })
}

fn files(p: Palette, tab: Tab) -> View {
    tab.model.with(|model| {
        let doc = &model.document;
        studio::panel(p)
            .test_id("smf-files")
            .child(studio::heading(p, ARCHIVE, nsh_core::t!("studio-files")).mb(px(9.0)))
            .child(studio::fact(
                p,
                nsh_core::t!("converter.payload-file"),
                doc.payload_name.clone(),
            ))
            .child(studio::fact(
                p,
                nsh_core::t!("converter.container"),
                doc.smf_name.clone(),
            ))
            .child(studio::fact(
                p,
                nsh_core::t!("converter.tag-file"),
                doc.tag_name.clone(),
            ))
            .child(label("MD5", 12.0, 520, p.muted).mt(px(8.0)))
            .child(
                label(doc.metadata.md5.clone(), 12.0, 520, p.ink)
                    .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                    .selectable(true)
                    .mt(px(4.0)),
            )
    })
}

#[cfg(test)]
mod layout_tests {
    use super::SmfLayout;

    #[test]
    fn comparison_stacks_before_the_inspector_can_squeeze_the_hex_preview() {
        assert!(!SmfLayout::at(921.0).stacked());
        assert!(SmfLayout::at(920.0).stacked());
        assert!(SmfLayout::at(721.0).stacked());
        assert!(!SmfLayout::at(721.0).compact());
        assert!(SmfLayout::at(720.0).compact());
        assert!(!SmfLayout::at(521.0).phone());
        assert!(SmfLayout::at(520.0).phone());
        assert!(SmfLayout::at(390.0).compact());
    }
}

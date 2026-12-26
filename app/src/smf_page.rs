use std::sync::Arc;

use lawnforge_handoff::ToolFile;
use nsh_base::SelectItem;
use nsh_core::{element::create_root, prelude::*};
use smf_tool::{model::SmfTab, processing};
use smf_worker::{HeaderVariant, PrepareRequest, RebuildRequest, SourceKind};

use crate::{
    app_logs::push_application_log,
    file_io::{ExportOutcome, FileIo, Tone, log_file_name, with_drop},
    platform::files::{Input, SelectedFile},
    ui::workspace as ui,
    ui::{Palette, button, card, icon, label},
};

const LOG: &str = "SMF";
const FILE: &str = "M6 3h8l4 4v14H6zM14 3v5h5";
const ARCHIVE: &str = "M4 5h16v4H4zM5 9h14v11H5zM10 13h4";
const DOWNLOAD: &str = "M12 3v12M7 10l5 5 5-5M5 20h14";
const SHIELD: &str = "M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6zM9 12l2 2 4-5";
const COMPRESS: &str = "M8 3v6H2M16 3v6h6M8 21v-6H2M16 21v-6h6";
const HEADER: &str = "M4 5h16v14H4zM4 9h16M8 5v4";
const SETTINGS: &str = "M4 7h10M18 7h2M4 17h2M10 17h10M14 4v6M6 14v6";
const REFRESH: &str =
    "M20 7v5h-5M4 17v-5h5M6.1 9a7 7 0 0 1 11.8-2L20 10M4 14l2.1 3A7 7 0 0 0 18 15";

#[derive(Clone, Copy, PartialEq)]
struct Tab {
    id: u64,
    owner: Owner,
    model: Signal<SmfTab>,
}

#[derive(Clone, Copy)]
pub struct SmfWorkspace {
    io: FileIo,
    owner: Owner,
    tabs: Signal<Vec<Tab>>,
    active: Signal<Option<Tab>>,
    next: Signal<u64>,
}

impl SmfWorkspace {
    pub fn new() -> Self {
        let tabs = signal(Vec::<Tab>::new());
        cleanup(move || {
            for tab in tabs.get_untracked() {
                tab.owner.dispose();
            }
        });
        Self {
            io: FileIo::new(),
            owner: Owner::current(),
            tabs,
            active: signal(None),
            next: signal(1),
        }
    }

    fn choose(self) {
        self.io.pick("", move |files| self.load(files));
    }

    fn load(self, files: Vec<SelectedFile>) {
        self.load_inputs(files.into_iter().map(Input::Selected).collect());
    }

    pub(crate) fn handoff_blocked(self) -> bool {
        self.io.busy.get()
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        self.load_inputs(files.into_iter().map(Input::Extracted).collect());
    }

    fn load_inputs(self, files: Vec<Input>) {
        if files.is_empty() || !self.io.begin("正在打开文件…") {
            return;
        }
        self.io.task(async move {
            let mut opened = 0;
            let mut failures = Vec::new();
            for file in files {
                let file = match file.bytes().await {
                    Ok(file) => file,
                    Err(error) => {
                        push_application_log(LOG, "ERROR", "OPEN", "Could not read file");
                        failures.push(error);
                        continue;
                    }
                };
                let name = file.name;
                let logged = log_file_name(&name);
                match processing::prepare_document(PrepareRequest {
                    name: name.clone(),
                    data: file.bytes,
                })
                .await
                {
                    Ok(document) => {
                        push_application_log(
                            LOG,
                            "INFO",
                            "OPEN",
                            format!("Opened {logged} ({})", document.payload_kind),
                        );
                        let id = self.next.get_untracked();
                        self.next.set(id + 1);
                        let (_, tab) = self.owner.run(|| {
                            create_root(|| Tab {
                                id,
                                owner: Owner::current(),
                                model: signal(SmfTab::new(id, document)),
                            })
                        });
                        batch(|| {
                            self.tabs.update(|tabs| tabs.push(tab));
                            self.active.set(Some(tab));
                        });
                        opened += 1;
                    }
                    Err(error) => {
                        push_application_log(LOG, "ERROR", "OPEN", format!("Open {logged} failed"));
                        failures.push(format!("{name}：{error}"));
                    }
                }
            }
            batch(|| {
                self.io.busy.set(false);
                let summary = format!("已打开 {opened} 个文件。");
                if failures.is_empty() {
                    self.io.notice(summary, Tone::Normal);
                } else {
                    self.io.notice(
                        format!("{summary} {}", failures.join("；")),
                        if opened == 0 {
                            Tone::Error
                        } else {
                            Tone::Warning
                        },
                    );
                }
            });
        });
    }

    fn close(self, tab: Tab) {
        if self.io.busy.get_untracked() {
            return;
        }
        batch(|| {
            let mut successor = None;
            self.tabs.update(|tabs| {
                if let Some(index) = tabs.iter().position(|other| *other == tab) {
                    tabs.remove(index);
                    successor = tabs.get(index).or_else(|| tabs.last()).copied();
                }
            });
            if self.active.get_untracked() == Some(tab) {
                self.active.set(successor);
            }
            self.io.status.set(None);
        });
        after_answer(move || tab.owner.dispose());
    }

    fn rebuild(self, tab: Tab) {
        if !self.io.begin("正在重新压缩 SMF…") {
            return;
        }
        let snapshot = tab.model.get_untracked();
        let name = log_file_name(&snapshot.document.smf_name);
        self.io.task(async move {
            let result = processing::rebuild_document(RebuildRequest {
                payload: snapshot.document.payload.to_vec(),
                variant: snapshot.variant,
                compression_level: snapshot.compression_level,
            })
            .await;
            batch(|| {
                self.io.busy.set(false);
                match result {
                    Ok(rebuilt) => {
                        push_application_log(LOG, "INFO", "ENCODE", format!("Rebuilt {name}"));
                        tab.model.update(|model| {
                            let doc = Arc::make_mut(&mut model.document);
                            doc.encoded = rebuilt.encoded.into();
                            doc.metadata = rebuilt.metadata;
                            model.built_variant = snapshot.variant;
                            model.built_level = snapshot.compression_level;
                        });
                        self.io.notice("SMF 已重新压缩，可以导出。", Tone::Normal);
                    }
                    Err(error) => {
                        push_application_log(
                            LOG,
                            "ERROR",
                            "ENCODE",
                            format!("Rebuild {name} failed"),
                        );
                        self.io.notice(error, Tone::Error);
                    }
                }
            });
        });
    }

    fn export(self, tab: Tab, what: Output) {
        let tab = tab.model.get_untracked();
        if tab.dirty() && !matches!(what, Output::Payload) {
            return;
        }
        let doc = &tab.document;
        let (name, title, extensions, data, kind) = match what {
            Output::Payload => (
                doc.payload_name.clone(),
                "原始文件",
                &[][..],
                doc.payload.clone(),
                "PAYLOAD",
            ),
            Output::Smf => (
                doc.smf_name.clone(),
                "SMF 文件",
                &["smf"][..],
                doc.encoded.clone(),
                "SMF",
            ),
            Output::Tag => (
                doc.tag_name.clone(),
                "SMF Tag",
                &["smf"][..],
                Arc::from(format!("{}\r\n", doc.metadata.md5).into_bytes()),
                "TAG",
            ),
        };
        let logged = log_file_name(&name);
        self.io.export_observed(
            name,
            title,
            extensions,
            data,
            move |outcome| match outcome {
                ExportOutcome::Saved => push_application_log(
                    LOG,
                    "INFO",
                    "EXPORT",
                    format!("Exported {logged} ({kind})"),
                ),
                ExportOutcome::Failed => {
                    push_application_log(LOG, "ERROR", "EXPORT", format!("Export {logged} failed"))
                }
            },
        );
    }
}

#[derive(Clone, Copy)]
enum Output {
    Payload,
    Smf,
    Tag,
}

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

    fn phone(self) -> bool {
        self == Self::Phone
    }

    fn compact(self) -> bool {
        matches!(self, Self::Phone | Self::Compact)
    }

    fn stacked(self) -> bool {
        self != Self::Wide
    }

    fn metric_columns(self) -> u16 {
        if self.compact() { 2 } else { 4 }
    }
}

pub(super) fn page(
    state: SmfWorkspace,
    shown: Memo<bool>,
    viewport: Memo<f32>,
    viewport_height: Memo<f32>,
) -> View {
    let layout = computed(move || SmfLayout::at(viewport.get()));
    let page = ui::drawerless_frame()
        .style_with(move |style| {
            if shown.get() {
                style.flex().flex_col()
            } else {
                style.hidden()
            }
        })
        .child(when(
            move || state.tabs.with(|tabs| !tabs.is_empty()),
            move || dynamic(move || tabs(state, Palette::current(), viewport)),
        ))
        .child(
            ui::workspace_card(Palette::current(), state.io, "松开以打开 SMF 或待压缩文件")
                .test_id("smf-card")
                .relative()
                .rounded(px(24.0))
                .bg(|| rgb(Palette::current().card))
                .border_color(|| rgb(Palette::current().border))
                .child(dynamic(move || {
                    state.active.get().map_or_else(
                        || empty(state, Palette::current(), layout).into_element(),
                        |tab| {
                            document(state, tab, Palette::current(), layout, viewport_height)
                                .into_element()
                        },
                    )
                }))
                .child(dynamic(move || {
                    ui::status(state.io, Palette::current())
                        .test_id("smf-status")
                        .absolute()
                        .right(px(1.0))
                        .bottom(px(9.0))
                        .max_w(move || px((viewport.get() - 52.0).clamp(0.0, 520.0)))
                        .z_index(6)
                        .pointer_events(PointerEvents::None)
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
        .child(label("正在后台处理 SMF…", 8.0, 400, palette.muted))
}

fn tabs(state: SmfWorkspace, palette: Palette, viewport: Memo<f32>) -> View {
    ui::tab_row(palette, |row| {
        row.child(each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let tab = tab.get_untracked();
                dynamic(move || {
                    tab.model.with(|model| {
                        ui::file_tab(
                            palette,
                            viewport.get(),
                            model.document.name.clone(),
                            state.active.get() == Some(tab),
                            model.dirty().then_some(ui::TabChange::Pending),
                            move || {
                                if !state.io.busy.get_untracked() {
                                    batch(|| {
                                        state.active.set(Some(tab));
                                        state.io.status.set(None);
                                    });
                                }
                            },
                            move || state.close(tab),
                        )
                    })
                })
            },
        ))
        .child(
            ui::add_tab(palette, move || state.choose())
                .test_id("smf-open-tab")
                .ml(px(3.0))
                .disabled(move || state.io.busy.get()),
        )
    })
}

fn empty(state: SmfWorkspace, palette: Palette, layout: Memo<SmfLayout>) -> View {
    const INPUT_FILE: &str = "M6 3h8l4 4v14H6zM14 3v5h5";
    const OUTPUT_FILE: &str = "M4 5h16v4H4zM5 9h14v11H5zM10 13h4";
    const OPEN_FOLDER: &str = "M3 7h6l2 2h10v10H3zM3 7V5h7l2 2";
    const MONO: &str = "ui-monospace, SFMono-Regular, Menlo, monospace";

    // The 58/66/58 visual stays the same size even on phones in Dioxus.
    let heading_size = move || {
        if layout.get().phone() {
            18.0
        } else {
            (window().width.0 * 0.024).clamp(18.0, 25.0)
        }
    };
    let badge = |id: &'static str, width, accent: bool| {
        card(palette, 19.0)
            .test_id(id)
            .w(px(width))
            .h(px(58.0))
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .border_color(if accent {
                smf_accent_border(palette, 38)
            } else {
                rgb(palette.border)
            })
            .bg(if accent {
                rgb(palette.accent_soft)
            } else {
                rgb(palette.strong_surface()).alpha(0.82)
            })
    };
    let arrow = || label("→", 16.0, 400, palette.faint).line_height(px(18.0));
    let hover_fill = if palette.dark { 0x81f9ea } else { 0x249086 };

    view()
        .test_id("smf-empty")
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .items_center()
        .justify_center()
        .p(px(34.0))
        .child(
            view()
                .test_id("smf-empty-visual")
                .accessible(false)
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .mb(px(24.0))
                .child(badge("smf-empty-input", 58.0, false).child(icon(
                    INPUT_FILE,
                    palette.muted,
                    24.0,
                )))
                .child(arrow())
                .child(
                    badge("smf-empty-codec", 66.0, true).child(
                        label("zlib", 11.0, 800, palette.accent_text)
                            .font_family(MONO)
                            .letter_spacing(px(0.55))
                            .line_height(px(11.0)),
                    ),
                )
                .child(arrow())
                .child(badge("smf-empty-output", 58.0, true).child(icon(
                    OUTPUT_FILE,
                    palette.accent_text,
                    24.0,
                ))),
        )
        .child(
            label("SMF CONTAINER", 9.0, 800, palette.accent_text)
                .test_id("smf-empty-kicker")
                .font_family(MONO)
                .letter_spacing(px(1.44))
                .line_height(px(10.8))
                .text_center(),
        )
        .child(
            label("压缩或解开 PopCap SMF", 18.0, 600, palette.ink)
                .test_id("smf-empty-heading")
                .role(AccessibilityRole::Header)
                .accessibility_level(2)
                .text_size(move || px(heading_size()))
                .line_height(move || px((heading_size() * 1.4).round()))
                .mt(px(9.0))
                .mb(px(8.0))
                .text_center(),
        )
        .child(
            label(
                "拖入任意文件可封装为 SMF；拖入现成 SMF 会自动识别 8/16 字节头并解压负载。",
                11.0,
                400,
                palette.muted,
            )
            .test_id("smf-empty-caption")
            .max_w(px(580.0))
            .line_height(px(19.25))
            .mb(px(22.0))
            .text_center(),
        )
        .child(
            crate::ui::button("选择文件", move || state.choose())
                .test_id("smf-open")
                .focusable(true)
                .h(px(38.0))
                .px(px(16.0))
                .gap(px(9.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(rgb(palette.accent).alpha(0.62))
                .bg(rgb(palette.accent_text))
                .hover(move |style| {
                    style
                        .border_color(smf_accent_border(palette, 54))
                        .bg(rgb(hover_fill))
                })
                .focus_visible(move |style| {
                    style
                        .inset_ring(px(2.0))
                        .inset_ring_color(rgb(palette.accent))
                })
                .disabled_style(|style| style.opacity(0.38).cursor(Cursor::Default))
                .disabled(move || state.io.busy.get())
                .child(icon(OPEN_FOLDER, 0x2c101f, 17.0))
                .child(label("选择文件", 10.0, 800, 0x2c101f).line_height(px(14.0))),
        )
        .child(
            label(
                "支持原始文件、.smf 与多文件批量打开",
                9.0,
                400,
                palette.faint,
            )
            .test_id("smf-empty-footnote")
            .line_height(px(13.0))
            .mt(px(12.0))
            .text_center(),
        )
}

fn document(
    state: SmfWorkspace,
    tab: Tab,
    palette: Palette,
    layout: Memo<SmfLayout>,
    viewport_height: Memo<f32>,
) -> Scroll {
    scroll()
        .test_id("smf-document")
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .child(
            view()
                .min_w(px(0.0))
                .p(move || px(if layout.get().phone() { 7.0 } else { 11.0 }))
                .gap(px(10.0))
                // Fill the workspace after the shell, tab rail and borders,
                // but leave every panel reachable when its contents are taller.
                .min_h(move || {
                    let frame = if layout.get().compact() { 159.0 } else { 170.0 };
                    px((viewport_height.get() - frame).max(0.0))
                })
                .child(document_header(state, tab, palette, layout))
                .child(dynamic(move || summary(tab, palette, layout)))
                .child(
                    view()
                        .test_id("smf-main")
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(9.0))
                        .child(
                            view()
                                .grid()
                                .min_w(px(0.0))
                                .gap(px(9.0))
                                .grid_template_columns(move || {
                                    SharedString::from(if layout.get().stacked() {
                                        "minmax(0px, 1fr)"
                                    } else {
                                        "minmax(0px, 1.18fr) minmax(280px, 0.82fr)"
                                    })
                                })
                                .child(dynamic(move || flow(tab, palette, layout)))
                                .child(settings(state, tab, palette)),
                        )
                        .child(
                            view()
                                .flex_1()
                                .min_h(px(220.0))
                                .min_w(px(0.0))
                                .child(dynamic(move || preview(tab, palette, layout))),
                        ),
                ),
        )
}

fn document_header(
    state: SmfWorkspace,
    tab: Tab,
    palette: Palette,
    layout: Memo<SmfLayout>,
) -> View {
    let busy = move || state.io.busy.get();
    let stale = move || busy() || tab.model.with(SmfTab::dirty);
    view()
        .test_id("smf-document-header")
        .min_w(px(0.0))
        .h(move || px(if layout.get().compact() { 114.0 } else { 62.0 }))
        .flex_shrink_0()
        .px(px(4.0))
        .py(px(2.0))
        .gap(px(18.0))
        .style_with(move |style| {
            if layout.get().compact() {
                style.flex_col().items_stretch()
            } else {
                style.flex_row().items_center().justify_between()
            }
        })
        .child(dynamic(move || {
            tab.model.with(|model| {
                let doc = &model.document;
                let source = match doc.source_kind {
                    SourceKind::Smf => "SMF 输入",
                    SourceKind::Raw => "原始输入",
                };
                ui::converter_heading(
                    palette,
                    "SMF WORKSPACE",
                    "smf-file-name",
                    doc.name.clone(),
                    format!("{source} · {}", doc.payload_kind),
                )
            })
        }))
        .child(
            view()
                .test_id("smf-export-actions")
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .flex_shrink_0()
                .child(export_button(state, tab, palette, layout, Output::Payload).disabled(busy))
                .child(export_button(state, tab, palette, layout, Output::Smf).disabled(stale))
                .child(export_button(state, tab, palette, layout, Output::Tag).disabled(stale)),
        )
}

fn export_button(
    state: SmfWorkspace,
    tab: Tab,
    palette: Palette,
    layout: Memo<SmfLayout>,
    output: Output,
) -> View {
    let (name, glyph, width, id) = match output {
        Output::Payload => ("原始文件", DOWNLOAD, 84.0, "smf-save-payload"),
        Output::Smf => ("SMF", ARCHIVE, 68.0, "smf-save-container"),
        Output::Tag => ("导出 Tag", SHIELD, 34.0, "smf-save-tag"),
    };
    let primary = matches!(output, Output::Smf);
    let tag = matches!(output, Output::Tag);
    let ink = if primary {
        palette.accent_text
    } else {
        palette.muted
    };
    button(name, move || state.export(tab, output))
        .test_id(id)
        .focusable(true)
        .h(px(34.0))
        .min_w(px(0.0))
        .gap(px(7.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(if primary {
            smf_accent_border(palette, 48)
        } else {
            rgb(palette.border)
        })
        .bg(if primary {
            rgb(palette.accent_soft)
        } else {
            rgb(palette.strong_surface()).alpha(0.76)
        })
        .style_with(move |style| {
            if !tag && layout.get().compact() {
                style.flex_1()
            } else {
                style.w(px(width)).flex_shrink_0()
            }
        })
        .hover(move |style| style.bg(rgb(palette.accent_soft)))
        .focus_visible(move |style| {
            style
                .inset_ring(px(2.0))
                .inset_ring_color(rgb(palette.accent))
        })
        .disabled_style(|style| style.opacity(0.38).cursor(Cursor::Default))
        .child(icon(glyph, ink, 17.0))
        .child(when(
            move || !tag && !layout.get().phone(),
            move || label(name, 9.0, 750, ink).line_height(px(12.0)).truncate(),
        ))
}

fn summary(tab: Tab, palette: Palette, layout: Memo<SmfLayout>) -> View {
    tab.model.with(|model| {
        let meta = &model.document.metadata;
        let ratio = if meta.uncompressed_size == 0 {
            0.0
        } else {
            meta.compressed_size as f64 / meta.uncompressed_size as f64 * 100.0
        };
        view()
            .test_id("smf-metrics")
            .grid()
            .grid_cols(move || layout.get().metric_columns())
            .gap(px(8.0))
            .children(
                [
                    ("原始大小", ui::units(meta.uncompressed_size), FILE),
                    ("SMF 大小", ui::units(meta.total_size), ARCHIVE),
                    ("压缩率", format!("{ratio:.1}%"), COMPRESS),
                    ("头部", meta.variant.label().into(), HEADER),
                ]
                .map(|(title, value, glyph)| {
                    card(palette, 15.0)
                        .test_id("smf-metric")
                        .flex_row()
                        .items_center()
                        .h(move || px(if layout.get().phone() { 49.0 } else { 53.0 }))
                        .px(move || px(if layout.get().phone() { 8.0 } else { 12.0 }))
                        .gap(px(10.0))
                        .bg(rgb(palette.tool_surface()).alpha(0.82))
                        .child(
                            view()
                                .w(px(31.0))
                                .h(px(31.0))
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .rounded(px(10.0))
                                .bg(rgb(palette.accent_soft))
                                .child(icon(glyph, palette.accent_text, 17.0)),
                        )
                        .child(
                            view()
                                .min_w(px(0.0))
                                .gap(px(3.0))
                                .child(
                                    label(title, 8.0, 400, palette.faint)
                                        .line_height(px(11.0))
                                        .truncate(),
                                )
                                .child(
                                    label(value, 11.0, 700, palette.ink)
                                        .line_height(px(14.0))
                                        .truncate(),
                                ),
                        )
                }),
            )
    })
}

fn flow(tab: Tab, palette: Palette, layout: Memo<SmfLayout>) -> View {
    const FLOW_ARCHIVE: &str = "M4 5h16v4H4zM5 9h14v11H5zM10 13h4";
    const FLOW_COMPRESS: &str = "M8 3v6H2M16 3v6h6M8 21v-6H2M16 21v-6h6";
    let phone = layout.get().phone();
    tab.model.with(|model| {
        let doc = &model.document;
        smf_legacy_panel(palette)
            .test_id("smf-flow")
            .flex_1()
            .child(smf_legacy_panel_heading(
                palette,
                "CONTAINER",
                "文件流",
                FLOW_ARCHIVE,
            ))
            .child(
                view()
                    .test_id("smf-flow-stages")
                    .when(!phone, |view| view.flex_row())
                    .items_center()
                    .gap(px(8.0))
                    .mb(px(13.0))
                    .child(smf_flow_stage(
                        palette,
                        phone,
                        "smf-flow-stage-payload",
                        FILE,
                        "Payload",
                        doc.payload_kind.clone(),
                        false,
                    ))
                    .child(smf_flow_arrow(palette, phone))
                    .child(smf_flow_stage(
                        palette,
                        phone,
                        "smf-flow-stage-zlib",
                        FLOW_COMPRESS,
                        "zlib",
                        format!("Level {}", model.compression_level),
                        true,
                    ))
                    .child(smf_flow_arrow(palette, phone))
                    .child(smf_flow_stage(
                        palette,
                        phone,
                        "smf-flow-stage-container",
                        FLOW_ARCHIVE,
                        "SMF",
                        model.variant.label().to_owned(),
                        false,
                    )),
            )
            .child(
                view().test_id("smf-flow-facts").children(
                    [
                        ("负载文件", doc.payload_name.clone()),
                        ("容器文件", doc.smf_name.clone()),
                        ("Tag 文件", doc.tag_name.clone()),
                        ("MD5", doc.metadata.md5.clone()),
                    ]
                    .map(|(key, value)| smf_file_fact(palette, key, value)),
                ),
            )
    })
}

fn settings(state: SmfWorkspace, tab: Tab, palette: Palette) -> View {
    let busy = move || state.io.busy.get();
    let change_level = move |level| tab.model.update(|model| model.compression_level = level);
    smf_legacy_panel(palette)
        .test_id("smf-settings")
        .child(smf_legacy_panel_heading(
            palette,
            "ENCODING",
            "压缩设置",
            SETTINGS,
        ))
        .child(smf_header_layout(tab, palette, busy))
        .child(smf_compression_level(
            palette,
            move || tab.model.with(|model| model.compression_level),
            busy,
            change_level,
        ))
        .child(
            view()
                .test_id("smf-presets")
                .flex_row()
                .gap(px(6.0))
                .mb(px(11.0))
                .children(
                    [("快速", 1), ("平衡", 6), ("最小", 9)].map(|(name, level)| {
                        smf_setting_action(palette, name, false, move || change_level(level))
                            .flex_1()
                            .h(px(30.0))
                            .disabled(busy)
                            .child(label(name, 8.0, 400, palette.muted))
                    }),
                ),
        )
        .child(dynamic(move || {
            let dirty = tab.model.with(SmfTab::dirty);
            let title = if dirty {
                "应用压缩设置"
            } else {
                "重新压缩"
            };
            let ink = if dirty {
                palette.accent_text
            } else {
                palette.muted
            };
            smf_setting_action(palette, title, dirty, move || state.rebuild(tab))
                .test_id("smf-rebuild")
                .min_h(px(36.0))
                .w_full()
                .disabled(busy)
                .child(icon(REFRESH, ink, 17.0).flex_shrink_0())
                .child(label(title, 9.0, 750, ink).number_of_lines(1))
        }))
        .child(dynamic(move || {
            let (message, color) = if tab.model.with(SmfTab::dirty) {
                (
                    "设置已修改；应用后才能导出新的 SMF 与 Tag。",
                    if palette.dark {
                        0xddb56c
                    } else {
                        palette.warning
                    },
                )
            } else {
                (
                    "压缩在后台线程或 Web Worker 中执行，不阻塞界面。",
                    palette.faint,
                )
            };
            label(message, 7.0, 400, color)
                .line_height(px(10.85))
                .mt(px(9.0))
                .mx(px(2.0))
        }))
}

fn smf_legacy_panel(palette: Palette) -> View {
    card(palette, 17.0)
        .p(px(13.0))
        .bg(rgb(palette.tool_surface()).alpha(0.84))
}

fn smf_legacy_panel_heading(
    palette: Palette,
    eyebrow: &'static str,
    title: &'static str,
    glyph: &'static str,
) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .flex_shrink_0()
        // Chromium and WebKit differ by two pixels on the legacy CJK
        // title line; keep the panel on the same baseline across NSH hosts.
        .h(px(40.0))
        .mb(px(13.0))
        .gap(px(12.0))
        .child(
            view()
                .pt(px(4.0))
                .gap(px(4.0))
                .child(
                    label(eyebrow, 9.0, 800, palette.accent_text)
                        .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                        .line_height(px(10.8))
                        .letter_spacing(px(1.44)),
                )
                .child(label(title, 13.0, 600, palette.ink)),
        )
        .child(
            view()
                .w(px(30.0))
                .h(px(30.0))
                .rounded(px(10.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .child(icon(glyph, palette.accent_text, 17.0)),
        )
}

fn smf_flow_stage(
    palette: Palette,
    phone: bool,
    id: &'static str,
    glyph: &'static str,
    title: &'static str,
    description: String,
    codec: bool,
) -> View {
    card(palette, 14.0)
        .test_id(id)
        .h(px(82.0))
        .when(phone, |view| view.w_full().flex_shrink_0())
        .when(!phone, |view| view.flex_1().basis(px(0.0)))
        .p(px(8.0))
        .gap(px(5.0))
        .items_center()
        .justify_center()
        .border_color(if codec {
            smf_accent_border(palette, 34)
        } else {
            rgb(palette.border)
        })
        .bg(if codec {
            rgb(palette.accent_soft)
        } else {
            rgb(palette.strong_surface()).alpha(0.68)
        })
        .child(icon(glyph, palette.accent_text, 17.0))
        .child(label(title, 10.0, 700, palette.ink))
        .child(
            label(description, 7.0, 400, palette.faint)
                .max_w(percentage(1.0))
                .truncate(),
        )
}

fn smf_flow_arrow(palette: Palette, phone: bool) -> View {
    let glyph = if phone {
        "M12 5v14m-5-5 5 5 5-5"
    } else {
        "M5 12h14m-5-5 5 5-5 5"
    };
    view()
        .test_id("smf-flow-arrow")
        .w(px(14.0))
        .h(px(18.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .child(icon(glyph, palette.faint, 14.0))
}

fn smf_file_fact(palette: Palette, key: &'static str, value: String) -> View {
    let digest = key == "MD5";
    view()
        .flex_row()
        .items_center()
        .border_t_1()
        .border_color(rgb(palette.border))
        .gap(px(12.0))
        .px(px(2.0))
        .py(px(7.0))
        .child(
            label(key, 8.0, 400, palette.faint)
                .line_height(px(10.0))
                .w(px(88.0))
                .flex_shrink_0(),
        )
        .child(
            label(value, if digest { 7.0 } else { 8.0 }, 400, palette.muted)
                .when(digest, |text| {
                    text.font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                })
                .line_height(px(10.0))
                .flex_1()
                .text_right()
                .truncate(),
        )
}

fn smf_header_layout(tab: Tab, palette: Palette, busy: impl Fn() -> bool + 'static) -> View {
    use crate::ui::select::{SelectAppearance, select_control, select_trigger};

    const CAPTION: &str = "头部布局";
    const COMPACT: &str = "32-bit · 8-byte header";
    const EXTENDED: &str = "64-bit · 16-byte header";
    let extended = move || {
        tab.model
            .with(|model| model.variant == HeaderVariant::Extended64)
    };
    view()
        .test_id("smf-header-layout")
        .gap(px(7.0))
        .mb(px(12.0))
        .child(label(CAPTION, 9.0, 700, palette.muted).line_height(px(11.0)))
        .child(
            select_control(palette)
                .accessibility_label(CAPTION)
                .items(vec![
                    SelectItem::new("compact", COMPACT),
                    SelectItem::new("extended", EXTENDED),
                ])
                .value(move || {
                    nsh_base::SelectValue::from(if extended() { "extended" } else { "compact" })
                })
                .disabled(busy)
                .trigger(
                    select_trigger(palette, SelectAppearance::Form, move || {
                        SharedString::from(if extended() { EXTENDED } else { COMPACT })
                    })
                    .w_full()
                    .h(px(38.0))
                    .px(px(10.0)),
                )
                .on_change(move |selected: &Option<SharedString>| {
                    if let Some(selected) = selected {
                        tab.model.update(|model| {
                            model.variant = if selected.as_ref() == "extended" {
                                HeaderVariant::Extended64
                            } else {
                                HeaderVariant::Compact32
                            };
                        });
                    }
                }),
        )
}

fn smf_compression_level(
    palette: Palette,
    value: impl Fn() -> u32 + Copy + 'static,
    disabled: impl Fn() -> bool + 'static,
    changed: impl Fn(u32) + 'static,
) -> View {
    const CAPTION: &str = "zlib 级别";
    view()
        .test_id("smf-zlib")
        .gap(px(7.0))
        .mb(px(12.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(label(CAPTION, 9.0, 700, palette.muted).line_height(px(11.0)))
                .child(dynamic(move || {
                    label(value().to_string(), 9.0, 700, palette.accent_text)
                        .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                        .line_height(px(11.0))
                })),
        )
        .child(
            nsh_base::slider()
                .min(0.0)
                .max(9.0)
                .step(1.0)
                .value(move || nsh_base::SliderValue::Single(value() as f64))
                .accessibility_label(CAPTION)
                .disabled(disabled)
                .track_style(|style| style.h(px(20.0)).px(px(3.0)).justify_center())
                .indicator_style(move |style| {
                    style
                        .h(px(8.0))
                        .rounded(px(4.0))
                        .bg(rgb(palette.control_hover))
                })
                .range_style(move |style| style.rounded(px(4.0)).bg(rgb(palette.accent)))
                .thumb_style(move |style| {
                    style.size(px(14.0)).rounded_full().bg(rgb(palette.accent))
                })
                .on_change(move |current: &nsh_base::SliderValue| {
                    if let nsh_base::SliderValue::Single(level) = current {
                        changed(level.round().clamp(0.0, 9.0) as u32);
                    }
                }),
        )
        .child(
            view().flex_row().justify_between().children(
                ["Store", "Balanced", "Best"]
                    .map(|name| label(name, 7.0, 500, palette.faint).line_height(px(9.0))),
            ),
        )
}

fn smf_setting_action(
    palette: Palette,
    title: &'static str,
    highlighted: bool,
    action: impl Fn() + 'static,
) -> View {
    crate::ui::button(title, action)
        .focusable(true)
        .px(px(8.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(if highlighted {
            smf_accent_border(palette, 54)
        } else {
            rgb(palette.border)
        })
        .bg(if highlighted {
            rgb(palette.accent_soft)
        } else {
            rgb(palette.strong_surface()).alpha(0.76)
        })
        .hover(move |style| {
            style
                .border_color(smf_accent_border(palette, 54))
                .bg(rgb(palette.accent_soft))
        })
        .focus_visible(move |style| {
            style
                .inset_ring(px(2.0))
                .inset_ring_color(rgb(palette.accent_text))
        })
        .disabled_style(|style| style.opacity(0.38))
}

fn smf_accent_border(palette: Palette, proportion: u32) -> Rgba {
    rgb(crate::ui::mix(palette.border, palette.accent, proportion))
}

fn preview(tab: Tab, palette: Palette, _layout: Memo<SmfLayout>) -> View {
    const PREVIEW_GLYPH: &str = "M8 9l-4 3 4 3M16 9l4 3-4 3M14 5l-4 14";
    let (payload, kind) = tab.model.with_untracked(|model| {
        (
            model.document.payload.clone(),
            model.document.payload_kind.clone(),
        )
    });
    let head = payload.len().min(256);
    let count = head.div_ceil(16);
    // The 92px minimum scroller gives short lists extra room between rows;
    // longer previews keep the legacy 20px row pitch.
    let row_height = if count == 0 {
        90.0
    } else {
        (74.0 / count as f32).max(20.0)
    };
    let content_height = if count == 0 {
        90.0
    } else {
        row_height * count as f32
    };
    let rows = view()
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .child((count == 0).then(|| {
            view()
                .h(px(90.0))
                .items_center()
                .justify_center()
                .child(label("负载为空", 9.0, 400, palette.faint).line_height(px(12.0)))
        }))
        .children(
            payload[..head]
                .chunks(16)
                .enumerate()
                .map(|(row, bytes)| smf_preview_line(palette, row, bytes, row_height)),
        );

    smf_legacy_panel(palette)
        .test_id("smf-preview")
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .overflow_hidden()
        .child(
            smf_legacy_panel_heading(palette, "PAYLOAD", "数据预览", PREVIEW_GLYPH)
                .test_id("smf-preview-heading"),
        )
        .child(
            view()
                .test_id("smf-preview-meta")
                .w_full()
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .mt(px(-5.0))
                .mb(px(9.0))
                .child(
                    label(
                        format!("前 {head} / {} 字节", payload.len()),
                        7.0,
                        400,
                        palette.faint,
                    )
                    .line_height(px(8.5)),
                )
                .child(label(kind, 7.0, 400, palette.accent_text).line_height(px(8.5))),
        )
        .child(
            view()
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .child(
                    // Keep the scroller out of the slot's intrinsic height:
                    // sixteen rows must scroll, not expand the whole card.
                    // The old scroller can fill into the lower card padding.
                    scroll()
                        .horizontal()
                        .test_id("smf-hex-preview")
                        .role(AccessibilityRole::Region)
                        .label("负载十六进制预览")
                        .selectable(true)
                        .absolute()
                        .inset_0()
                        .bottom(px(-13.0))
                        .max_h(px(content_height + 18.0))
                        .min_h(px(92.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.strong_surface()).alpha(0.86))
                        .child(
                            // NSH's stock Scroll is single-axis; a separate
                            // vertical viewport keeps both lanes functional.
                            scroll()
                                .test_id("smf-hex-scroll-y")
                                .w_full()
                                .h_full()
                                .min_w(px(if count == 0 { 0.0 } else { 700.0 }))
                                .flex_shrink_0()
                                .child(rows),
                        ),
                ),
        )
}

fn smf_preview_line(palette: Palette, row: usize, bytes: &[u8], height: f32) -> View {
    const MONO: &str = "ui-monospace, SFMono-Regular, Menlo, monospace";
    let hex = bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    let ascii = bytes
        .iter()
        .map(|&byte| {
            if byte.is_ascii_graphic() || byte == b' ' {
                char::from(byte)
            } else {
                '·'
            }
        })
        .collect::<String>();

    let lane = |value: String, color| {
        label(value, 8.0, 400, color)
            .font_family(MONO)
            .line_height(px(11.6))
            .number_of_lines(1)
    };
    view()
        .test_id("smf-hex-line")
        .w_full()
        .min_w(px(680.0))
        .h(px(height))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(14.0))
        .child(
            lane(format!("{:08X}", row * 16), palette.accent_text)
                .test_id("smf-hex-offset")
                .w(px(78.0))
                .flex_shrink_0(),
        )
        .child(
            lane(hex, palette.muted)
                .test_id("smf-hex-bytes")
                .flex_1()
                .min_w(px(0.0))
                .letter_spacing(px(0.32)),
        )
        .child(
            lane(ascii, palette.faint)
                .test_id("smf-hex-ascii")
                .w(px(150.0))
                .flex_shrink_0(),
        )
}

#[cfg(test)]
mod layout_tests {
    use super::SmfLayout;

    #[test]
    fn smf_layout_matches_the_legacy_media_queries() {
        assert!(!SmfLayout::at(921.0).stacked());
        assert!(SmfLayout::at(920.0).stacked());
        assert_eq!(SmfLayout::at(721.0).metric_columns(), 4);
        assert!(!SmfLayout::at(721.0).compact());
        assert!(SmfLayout::at(720.0).compact());
        assert!(!SmfLayout::at(521.0).phone());
        assert!(SmfLayout::at(520.0).phone());
        assert_eq!(SmfLayout::at(390.0).metric_columns(), 2);
    }
}

use crate::{
    navigation::AppRoute,
    ui::{sections::Sections, studio},
};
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
    ui::{Palette, card, label},
};

const LOG: &str = "SMF";
const ARCHIVE: &str = "M4 5h16v4H4zM5 9h14v11H5zM10 13h4";
const DOWNLOAD: &str = "M12 3v12M7 10l5 5 5-5M5 20h14";
const SHIELD: &str = "M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6zM9 12l2 2 4-5";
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

impl crate::session::Session for SmfWorkspace {
    fn count(&self) -> usize {
        self.tabs.with(Vec::len)
    }
    fn documents(&self) -> Vec<crate::session::Document> {
        let workspace = *self;
        self.tabs.with(|tabs| {
            crate::session::ordered(tabs, self.active.get().map(|tab| tab.id), move |tab| {
                let tab = *tab;
                crate::session::Document::new(
                    tab.id,
                    tab.model.with(|m| m.document.name.clone()),
                    tab.model.with(|m| m.dirty()),
                    move || workspace.activate(tab),
                )
            })
        })
    }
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

    fn activate(self, tab: Tab) {
        if !self.io.busy.get_untracked() {
            batch(|| {
                self.active.set(Some(tab));
                self.io.status.set(None);
            });
        }
    }

    pub(crate) fn choose(self) {
        self.io.pick("", move |files| self.load(files));
    }

    pub(crate) fn load(self, files: Vec<SelectedFile>) {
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

pub(super) fn page(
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
            ui::workspace_card(Palette::current(), state.io, "松开以打开 SMF 或待压缩文件")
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
        .child(label("正在后台处理 SMF…", 11.0, 400, palette.muted))
}

fn tabs(state: SmfWorkspace, palette: Palette, viewport: Memo<f32>) -> View {
    ui::tab_row(
        palette,
        each(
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
        AppRoute::Smf,
        "smf-empty-visual",
        view()
            .test_id("smf-empty")
            .child(launch::title(palette, "压缩或解开 PopCap SMF").test_id("smf-empty-heading"))
            .child(
                launch::description(
                    palette,
                    "拖入任意文件可封装为 SMF。拖入现成 SMF 会自动识别 8/16 字节头并解压负载。",
                )
                .test_id("smf-empty-caption"),
            )
            .child(
                launch::action(
                    palette,
                    "选择文件",
                    Some(ui::OPEN_FOLDER),
                    true,
                    move || state.choose(),
                )
                .mt(px(12.0))
                .test_id("smf-open")
                .disabled(move || state.io.busy.get()),
            )
            .child(
                launch::note(palette, "支持原始文件、.smf 与多文件批量打开")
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
                    AppRoute::Smf,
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
                        "原始文件",
                        DOWNLOAD,
                        false,
                        Output::Payload,
                    )
                    .disabled(busy),
                )
                .child(
                    studio::icon_action(p, "导出 Tag", SHIELD, move || {
                        state.export(tab, Output::Tag)
                    })
                    .test_id("smf-save-tag")
                    .disabled(stale),
                )
                .child(
                    export("smf-save-container", "SMF", ARCHIVE, true, Output::Smf).disabled(stale),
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
            .child(row("原始大小", meta.uncompressed_size, p.muted))
            .child(row("SMF 大小", meta.total_size, p.accent))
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
            .child(studio::fact(p, "负载文件", doc.payload_name.clone()))
            .child(studio::fact(p, "容器文件", doc.smf_name.clone()))
            .child(studio::fact(p, "Tag 文件", doc.tag_name.clone()))
            .child(label("MD5", 12.0, 520, p.muted).mt(px(8.0)))
            .child(
                label(doc.metadata.md5.clone(), 12.0, 520, p.ink)
                    .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                    .selectable(true)
                    .mt(px(4.0)),
            )
    })
}

fn settings(state: SmfWorkspace, tab: Tab, p: Palette) -> View {
    let busy = move || state.io.busy.get();
    let change_level = move |level| tab.model.update(|model| model.compression_level = level);
    let dirty = move || tab.model.with(SmfTab::dirty);
    studio::panel(p)
        .test_id("smf-settings")
        .child(
            studio::heading(p, SETTINGS, "压缩设置")
                .child(view().flex_1())
                .child(
                    studio::icon_action(
                        p,
                        nsh_core::t!("studio-restore"),
                        studio::UNDO,
                        move || {
                            tab.model.update(|m| {
                                m.variant = m.built_variant;
                                m.compression_level = m.built_level;
                            });
                        },
                    )
                    .test_id("smf-restore")
                    .disabled(move || busy() || !dirty()),
                )
                .mb(px(12.0)),
        )
        .child(smf_header_layout(tab, p, busy))
        .child(smf_compression_level(
            p,
            move || tab.model.with(|model| model.compression_level),
            busy,
            change_level,
        ))
        .child(
            studio::rail(p)
                .test_id("smf-presets")
                .mb(px(15.0))
                .children(
                    [("快速", 1), ("平衡", 6), ("最小", 9)].map(|(name, level)| {
                        studio::segment(
                            p,
                            name,
                            move || tab.model.with(|m| m.compression_level == level),
                            move || change_level(level),
                        )
                        .flex_1()
                        .disabled(busy)
                    }),
                ),
        )
        .child(dynamic(move || {
            studio::action(
                p,
                if dirty() {
                    "应用压缩设置"
                } else {
                    "重新压缩"
                },
                REFRESH,
                dirty(),
                move || state.rebuild(tab),
            )
            .test_id("smf-rebuild")
            .disabled(busy)
        }))
        .child(when(dirty, move || {
            label("应用设置后可导出新的 SMF 与 Tag。", 12.0, 480, p.warning).mt(px(10.0))
        }))
}

fn smf_header_layout(tab: Tab, palette: Palette, busy: impl Fn() -> bool + 'static) -> View {
    use crate::ui::select::field_select;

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
        .child(label(CAPTION, 13.0, 650, palette.muted).line_height(px(14.0)))
        .child(
            field_select(palette, 40.0, move || {
                SharedString::from(if extended() { EXTENDED } else { COMPACT })
            })
            .accessibility_label(CAPTION)
            .items(vec![
                SelectItem::new("compact", COMPACT),
                SelectItem::new("extended", EXTENDED),
            ])
            .value(move || {
                nsh_base::SelectValue::from(if extended() { "extended" } else { "compact" })
            })
            .disabled(busy)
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
                .child(label(CAPTION, 13.0, 650, palette.muted).line_height(px(14.0)))
                .child(dynamic(move || {
                    label(value().to_string(), 13.0, 700, palette.accent_text)
                        .font_family("ui-monospace, SFMono-Regular, Menlo, monospace")
                        .line_height(px(14.0))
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
                    .map(|name| label(name, 11.0, 500, palette.faint).line_height(px(14.0))),
            ),
        )
}

fn preview(p: Palette, tab: Tab, sections: Sections) -> View {
    let encoded = signal(false);
    studio::panel(p)
        .test_id("smf-preview")
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap(px(9.0))
                .justify_between()
                .child(studio::heading(p, ui::CODE, "数据预览").test_id("smf-preview-heading"))
                .child(
                    studio::rail(p).children(
                        [
                            (false, "Payload", "smf-view-payload"),
                            (true, "SMF", "smf-view-encoded"),
                        ]
                        .map(|(on, title, id)| {
                            studio::segment(
                                p,
                                title,
                                move || encoded.get() == on,
                                move || encoded.set(on),
                            )
                            .test_id(id)
                        }),
                    ),
                ),
        )
        .child(dynamic(move || {
            let container = encoded.get();
            let (data, kind) = tab.model.with(|m| {
                if container {
                    (
                        m.document.encoded.clone(),
                        if m.dirty() {
                            nsh_core::t!("studio-last-build").to_string()
                        } else {
                            "SMF".into()
                        },
                    )
                } else {
                    (m.document.payload.clone(), m.document.payload_kind.clone())
                }
            });
            let head = data.len().min(256);
            view()
                .min_w(px(0.0))
                .gap(px(10.0))
                .child(
                    view()
                        .test_id("smf-preview-meta")
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .child(label(
                            format!("前 {head} / {} 字节", data.len()),
                            12.0,
                            480,
                            p.muted,
                        ))
                        .child(label(kind, 12.0, 610, p.accent_text).truncate()),
                )
                .child(
                    scroll()
                        .horizontal()
                        .test_id("smf-hex-preview")
                        .role(AccessibilityRole::Region)
                        .label(if container {
                            "SMF 十六进制预览"
                        } else {
                            "负载十六进制预览"
                        })
                        .selectable(true)
                        .rounded(px(14.0))
                        .bg(rgb(p.background))
                        .min_w(px(0.0))
                        .w_full()
                        .h(move || {
                            px(if sections.secondary() {
                                (window().height.0 - 390.0).max(195.0)
                            } else {
                                (window().height.0 - 640.0).clamp(175.0, 288.0)
                            })
                        })
                        .child(
                            scroll()
                                .test_id("smf-hex-scroll-y")
                                .w_full()
                                .h_full()
                                .min_w(px(if head == 0 { 0.0 } else { 658.0 }))
                                .flex_shrink_0()
                                .child(
                                    view()
                                        .w_full()
                                        .px(px(12.0))
                                        .py(px(10.0))
                                        .child(
                                            (head == 0)
                                                .then(|| label("负载为空", 13.0, 480, p.muted)),
                                        )
                                        .children(data[..head].chunks(16).enumerate().map(
                                            |(row, bytes)| smf_preview_line(p, row, bytes, 26.0),
                                        )),
                                ),
                        ),
                )
        }))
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
        label(value, 12.0, 460, color)
            .font_family(MONO)
            .line_height(px(14.0))
            .number_of_lines(1)
    };
    view()
        .test_id("smf-hex-line")
        .w_full()
        .min_w(px(634.0))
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
            lane(ascii, palette.muted)
                .test_id("smf-hex-ascii")
                .w(px(150.0))
                .flex_shrink_0(),
        )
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

use std::sync::Arc;

use nsh_base::{SelectItem, SelectValue, select};
use nsh_core::{element::create_root, prelude::*};
use smf_tool::{model::SmfTab, processing};
use smf_worker::{HeaderVariant, PrepareRequest, RebuildRequest, SourceKind};
use toolkit_ui::{ToolFile, push_application_log};

const LOG: &str = "SMF";

use crate::{
    file_io::{ExportOutcome, FileIo, Tone, log_file_name, with_drop},
    platform::files::{Input, SelectedFile},
    ui::workspace::{self as ui, ARCHIVE, CODE, DOWNLOAD, FILE, FOLDER, SETTINGS, SHIELD},
    ui::{Palette, card, icon, label},
};

const COMPRESS: &str = "M10 4V10H4M14 20V14H20M10 10L5 5M14 14L19 19";
const REFRESH: &str = "M20 8A8 8 0 0 0 6 6L3 9M3 4V9H8M4 16A8 8 0 0 0 18 18L21 15M21 20V15H16";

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

pub fn page(state: SmfWorkspace, palette: Palette, width: f32) -> View {
    let narrow = width <= 750.0;
    let page = ui::frame(width, 52.0)
        .child(when(
            move || state.tabs.with(|tabs| !tabs.is_empty()),
            move || tabs(state, palette),
        ))
        .child(
            ui::workspace_card(palette, state.io, "松开以打开文件或 SMF")
                .child(dynamic(move || {
                    state.active.get().map_or_else(
                        || empty(state, palette),
                        |tab| document(state, tab, palette, narrow),
                    )
                }))
                .child(ui::status(state.io, palette).test_id("smf-status")),
        );
    with_drop(page, "smf-workspace", state.io, move |files| {
        state.load(files)
    })
}

fn tabs(state: SmfWorkspace, palette: Palette) -> View {
    ui::tab_row(palette).child(
        scroll().horizontal().w_full().h_full().child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .px(px(6.0))
                .child(each(
                    state.tabs,
                    |tab| tab.id,
                    move |tab, _| {
                        let tab = tab.get_untracked();
                        dynamic(move || {
                            tab.model.with(|model| {
                                ui::file_tab(
                                    palette,
                                    model.document.name.clone(),
                                    state.active.get() == Some(tab),
                                    model.dirty(),
                                    move || state.active.set(Some(tab)),
                                    move || state.close(tab),
                                )
                            })
                        })
                    },
                ))
                .child(
                    ui::add_tab(palette, move || state.choose())
                        .test_id("smf-open-tab")
                        .disabled(move || state.io.busy.get()),
                ),
        ),
    )
}

fn empty(state: SmfWorkspace, palette: Palette) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .p(px(20.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .mb(px(11.0))
                .child(ui::badge(palette, FILE, 56.0))
                .child(label("→", 15.0, 550, palette.muted))
                .child(
                    card(palette, 17.0)
                        .p(px(14.0))
                        .h(px(56.0))
                        .justify_center()
                        .bg(rgb(palette.accent_soft))
                        .child(ui::kicker(palette, "zlib")),
                )
                .child(label("→", 15.0, 550, palette.muted))
                .child(ui::badge(palette, ARCHIVE, 56.0)),
        )
        .child(ui::kicker(palette, "SMF CONTAINER"))
        .child(label("压缩或解开 PopCap SMF", 22.0, 740, palette.ink).text_center())
        .child(
            label(
                "拖入任意文件可封装为 SMF；拖入现成 SMF 会自动识别 8/16 字节头并解压负载。",
                11.0,
                540,
                palette.muted,
            )
            .text_center(),
        )
        .child(
            ui::action(palette, "选择文件", Some(FOLDER), true, move || {
                state.choose()
            })
            .test_id("smf-open")
            .mt(px(7.0))
            .bg(rgb(palette.accent_soft))
            .disabled(move || state.io.busy.get()),
        )
        .child(
            label(
                "支持原始文件、.smf 与多文件批量打开",
                10.0,
                520,
                palette.faint,
            )
            .text_center(),
        )
}

fn document(state: SmfWorkspace, tab: Tab, palette: Palette, narrow: bool) -> View {
    let busy = move || state.io.busy.get();
    let stale = move || busy() || tab.model.with(SmfTab::dirty);
    let mut columns = view().gap(px(9.0)).min_w(px(0.0));
    if !narrow {
        columns = columns.flex_row();
    }
    view().flex_1().min_h(px(0.0)).child(
        scroll().flex_1().min_h(px(0.0)).w_full().child(
            view()
                .min_w(px(0.0))
                .gap(px(10.0))
                .p(px(12.0))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap(px(8.0))
                        .child(dynamic(move || {
                            tab.model.with(|model| {
                                let doc = &model.document;
                                let source = match doc.source_kind {
                                    SourceKind::Smf => "SMF 输入",
                                    SourceKind::Raw => "原始输入",
                                };
                                view()
                                    .gap(px(3.0))
                                    .min_w(px(0.0))
                                    .child(ui::kicker(palette, "SMF WORKSPACE"))
                                    .child(
                                        label(doc.name.clone(), 17.0, 720, palette.ink)
                                            .number_of_lines(1),
                                    )
                                    .child(label(
                                        format!("{source} · {}", doc.payload_kind),
                                        11.0,
                                        500,
                                        palette.muted,
                                    ))
                            })
                        }))
                        .child(
                            view()
                                .flex_row()
                                .gap(px(5.0))
                                .flex_wrap()
                                .child(
                                    ui::action(
                                        palette,
                                        "原始文件",
                                        Some(DOWNLOAD),
                                        false,
                                        move || state.export(tab, Output::Payload),
                                    )
                                    .test_id("smf-save-payload")
                                    .disabled(busy),
                                )
                                .child(
                                    ui::action(palette, "SMF", Some(ARCHIVE), true, move || {
                                        state.export(tab, Output::Smf)
                                    })
                                    .test_id("smf-save-container")
                                    .disabled(stale),
                                )
                                .child(
                                    ui::action(
                                        palette,
                                        "导出 Tag",
                                        Some(SHIELD),
                                        false,
                                        move || state.export(tab, Output::Tag),
                                    )
                                    .test_id("smf-save-tag")
                                    .disabled(stale),
                                ),
                        ),
                )
                .child(dynamic(move || summary(tab, palette, narrow)))
                .child(
                    columns
                        .child(
                            view()
                                .flex_grow(if narrow { 0.0 } else { 1.42 })
                                .when(!narrow, |view| view.basis(px(0.0)))
                                .min_w(px(0.0))
                                .child(dynamic(move || flow(tab, palette, narrow))),
                        )
                        .child(settings(state, tab, palette).flex_1()),
                )
                .child(dynamic(move || preview(tab, palette))),
        ),
    )
}

fn summary(tab: Tab, palette: Palette, narrow: bool) -> View {
    tab.model.with(|model| {
        let meta = &model.document.metadata;
        let ratio = if meta.uncompressed_size == 0 {
            0.0
        } else {
            meta.compressed_size as f64 / meta.uncompressed_size as f64 * 100.0
        };
        view().flex_row().flex_wrap().gap(px(7.0)).children(
            [
                ("原始大小", ui::units(meta.uncompressed_size), FILE),
                ("SMF 大小", ui::units(meta.total_size), ARCHIVE),
                ("压缩率", format!("{ratio:.1}%"), COMPRESS),
                ("头部", meta.variant.label().into(), SETTINGS),
            ]
            .map(|(title, value, icon)| ui::metric(palette, title, value, Some(icon), narrow)),
        )
    })
}

fn flow(tab: Tab, palette: Palette, narrow: bool) -> View {
    tab.model.with(|model| {
        let doc = &model.document;
        let stage = |glyph, title, description: String, center| {
            card(palette, 14.0)
                .flex_1()
                .min_w(px(0.0))
                .h(px(83.0))
                .p(px(6.0))
                .bg(rgb(if center {
                    palette.accent_soft
                } else {
                    palette.control
                }))
                .gap(px(5.0))
                .items_center()
                .justify_center()
                .child(icon(glyph, palette.accent_text, 17.0))
                .child(label(title, 11.0, 650, palette.ink))
                .child(label(description, 10.0, 520, palette.muted).number_of_lines(1))
        };
        card(palette, 17.0)
            .flex_1()
            .min_w(px(0.0))
            .bg(rgb(palette.surface))
            .p(px(12.0))
            .gap(px(10.0))
            .child(ui::panel_heading(palette, "CONTAINER", "文件流", ARCHIVE))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(if narrow { 4.0 } else { 8.0 }))
                    .child(stage(FILE, "Payload", doc.payload_kind.clone(), false))
                    .child(label("→", 14.0, 580, palette.faint))
                    .child(stage(
                        COMPRESS,
                        "zlib",
                        format!("Level {}", model.compression_level),
                        true,
                    ))
                    .child(label("→", 14.0, 580, palette.faint))
                    .child(stage(
                        ARCHIVE,
                        "SMF",
                        doc.metadata.variant.label().to_owned(),
                        false,
                    )),
            )
            .child(
                view().children(
                    [
                        ("负载文件", doc.payload_name.clone()),
                        ("容器文件", doc.smf_name.clone()),
                        ("Tag 文件", doc.tag_name.clone()),
                        ("MD5", doc.metadata.md5.clone()),
                    ]
                    .map(|(key, value)| ui::fact(palette, key, value)),
                ),
            )
    })
}

fn settings(state: SmfWorkspace, tab: Tab, palette: Palette) -> View {
    let busy = move || state.io.busy.get();
    let variant_text = |variant| match variant {
        HeaderVariant::Compact32 => "32-bit · 8-byte header",
        HeaderVariant::Extended64 => "64-bit · 16-byte header",
    };
    let change_level = move |level| tab.model.update(|model| model.compression_level = level);
    card(palette, 17.0)
        .min_w(px(0.0))
        .bg(rgb(palette.surface))
        .p(px(12.0))
        .gap(px(9.0))
        .child(ui::panel_heading(palette, "ENCODING", "压缩设置", SETTINGS))
        .child(label("头部布局", 10.0, 550, palette.muted))
        .child(
            select()
                .items(vec![
                    SelectItem::new("compact", variant_text(HeaderVariant::Compact32)),
                    SelectItem::new("extended", variant_text(HeaderVariant::Extended64)),
                ])
                .value(move || {
                    SelectValue::from(tab.model.with(|model| {
                        if model.variant == HeaderVariant::Extended64 {
                            "extended"
                        } else {
                            "compact"
                        }
                    }))
                })
                .disabled(busy)
                .accessibility_label("头部布局")
                .trigger(
                    card(palette, 8.0)
                        .h(px(35.0))
                        .px(px(10.0))
                        .bg(rgb(palette.card))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(dynamic(move || {
                            label(
                                tab.model.with(|model| variant_text(model.variant)),
                                11.0,
                                650,
                                palette.ink,
                            )
                        }))
                        .child(label("⌄", 13.0, 650, palette.faint)),
                )
                .on_change(move |value: &Option<SharedString>| {
                    if let Some(value) = value {
                        let variant = if value.as_ref() == "extended" {
                            HeaderVariant::Extended64
                        } else {
                            HeaderVariant::Compact32
                        };
                        tab.model.update(|model| model.variant = variant);
                    }
                }),
        )
        .child(ui::level(
            palette,
            "zlib 级别",
            move || tab.model.with(|model| model.compression_level),
            busy,
            change_level,
        ))
        .child(view().flex_row().justify_between().children(
            ["Store", "Balanced", "Best"].map(|name| label(name, 9.0, 530, palette.faint)),
        ))
        .child(view().flex_row().gap(px(5.0)).children(
            [("快速", 1), ("平衡", 6), ("最小", 9)].map(|(name, level)| {
                ui::action(palette, name, None, false, move || change_level(level))
                    .flex_1()
                    .disabled(busy)
            }),
        ))
        .child(dynamic(move || {
            let dirty = tab.model.with(SmfTab::dirty);
            ui::action(
                palette,
                if dirty {
                    "应用压缩设置"
                } else {
                    "重新压缩"
                },
                Some(REFRESH),
                dirty,
                move || state.rebuild(tab),
            )
            .w_full()
            .test_id("smf-rebuild")
            .disabled(busy)
        }))
        .child(dynamic(move || {
            let (message, color) = if tab.model.with(SmfTab::dirty) {
                (
                    "设置已修改；应用后才能导出新的 SMF 与 Tag。",
                    palette.warning,
                )
            } else {
                (
                    "压缩在后台线程或 Web Worker 中执行，不阻塞界面。",
                    palette.faint,
                )
            };
            label(message, 10.0, 520, color)
        }))
}

fn preview(tab: Tab, palette: Palette) -> View {
    let payload = tab.model.with(|model| model.document.payload.clone());
    let head = payload.len().min(256);
    card(palette, 17.0)
        .min_w(px(0.0))
        .p(px(12.0))
        .gap(px(8.0))
        .bg(rgb(palette.surface))
        .child(ui::panel_heading(palette, "PAYLOAD", "数据预览", CODE))
        .child(label(
            format!("前 {head} / {} 字节", payload.len()),
            10.0,
            510,
            palette.faint,
        ))
        .child(
            card(palette, 10.0)
                .w_full()
                .p(px(8.0))
                .bg(rgb(palette.control))
                .test_id("smf-hex-preview")
                .child((head == 0).then(|| label("负载为空", 11.0, 530, palette.muted)))
                .child(
                    scroll()
                        .horizontal()
                        .w_full()
                        .child(view().gap(px(4.0)).children(
                            payload[..head].chunks(16).enumerate().map(|(row, bytes)| {
                                let hex = bytes
                                    .iter()
                                    .map(|byte| format!("{byte:02X}"))
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                let ascii = bytes
                                    .iter()
                                    .map(|&byte| {
                                        if (b' '..=b'~').contains(&byte) {
                                            byte as char
                                        } else {
                                            '·'
                                        }
                                    })
                                    .collect::<String>();
                                view()
                                    .flex_row()
                                    .gap(px(12.0))
                                    .min_w(px(480.0))
                                    .child(
                                        label(
                                            format!("{:08X}", row * 16),
                                            10.0,
                                            550,
                                            palette.accent_text,
                                        )
                                        .font_family("monospace"),
                                    )
                                    .child(
                                        label(hex, 10.0, 530, palette.ink)
                                            .w(px(318.0))
                                            .flex_shrink_0()
                                            .number_of_lines(1)
                                            .font_family("monospace"),
                                    )
                                    .child(
                                        label(ascii, 10.0, 520, palette.faint)
                                            .font_family("monospace"),
                                    )
                            }),
                        )),
                ),
        )
}

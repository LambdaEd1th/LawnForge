use crate::{
    navigation::AppRoute,
    ui::{sections::Sections, studio},
};
use crypt_data_tool::{
    model::{
        CryptTab, DEFAULT_LIMIT, PreviewLine, SourceKind, format_bytes, glyph_path,
        operation_label, output_kind, preview_lines,
    },
    platform,
};
use lawnforge_handoff::ToolFile;
use nsh_base::input;
use nsh_core::{LiveRegion, element::AutoFill, prelude::*};

use crate::{
    app_logs::push_application_log,
    file_io::log_file_name,
    ui::{Palette, card, document_tabs as tabs, icon, label},
};

const LOG: &str = "CRYPT-DATA";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Normal,
    Warning,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activity {
    Idle,
    Choosing,
    Reading,
    Transforming,
}

impl Activity {
    fn shows_feedback(self) -> bool {
        matches!(self, Self::Reading | Self::Transforming)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CryptWorkspace {
    owner: Owner,
    tabs: Signal<Vec<CryptTab>>,
    active: Signal<Option<u64>>,
    next_id: Signal<u64>,
    activity: Signal<Activity>,
    status: Signal<Option<(String, Tone)>>,
    drag_over: Signal<bool>,
}

type FileRead = Result<(String, Vec<u8>), String>;

impl crate::session::Session for CryptWorkspace {
    fn count(&self) -> usize {
        self.tabs.with(Vec::len)
    }
    fn documents(&self) -> Vec<crate::session::Document> {
        let workspace = *self;
        self.tabs.with(|tabs| {
            crate::session::ordered(tabs, self.active.get(), move |tab| {
                let id = tab.id;
                crate::session::Document::new(
                    tab.id,
                    tab.document.name.clone(),
                    tab.dirty(),
                    move || workspace.activate(id),
                )
            })
        })
    }
}

impl CryptWorkspace {
    pub(crate) fn new() -> Self {
        Self {
            owner: Owner::current(),
            tabs: signal(Vec::new()),
            active: signal(None),
            next_id: signal(1),
            activity: signal(Activity::Idle),
            status: signal(None),
            drag_over: signal(false),
        }
    }

    fn tab(self, id: u64) -> Option<CryptTab> {
        self.tabs
            .with(|tabs| tabs.iter().find(|tab| tab.id == id).cloned())
    }

    fn edit(self, id: u64, change: impl FnOnce(&mut CryptTab)) {
        if self.busy() {
            return;
        }
        self.tabs.update(|tabs| {
            if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == id) {
                change(tab);
            }
        });
    }

    fn status(self, message: impl Into<String>, tone: Tone) {
        self.status.set(Some((message.into(), tone)));
    }

    fn busy(self) -> bool {
        self.activity.get() != Activity::Idle
    }

    fn begin_read(self, count: usize) {
        if count > 0 {
            batch(|| {
                self.activity.set(Activity::Reading);
                self.status(format!("正在读取并分析 {count} 个文件…"), Tone::Normal);
            });
        }
    }

    fn append(self, files: Vec<FileRead>) {
        let mut opened = Vec::new();
        let mut errors = Vec::new();
        for result in files {
            match result {
                Ok((name, bytes)) => {
                    let id = self.next_id.get();
                    self.next_id.set(id.wrapping_add(1).max(1));
                    let tab = CryptTab::new(id, name, bytes);
                    let name = log_file_name(&tab.document.name);
                    let kind = tab.document.source_kind.label();
                    push_application_log(LOG, "INFO", "OPEN", format!("Opened {name} ({kind})"));
                    opened.push(tab);
                }
                Err(error) => {
                    push_application_log(LOG, "ERROR", "OPEN", "Could not read file");
                    errors.push(error);
                }
            }
        }
        let count = opened.len();
        batch(|| {
            if let Some(last) = opened.last() {
                self.active.set(Some(last.id));
            }
            self.tabs.update(|tabs| tabs.extend(opened));
            self.activity.set(Activity::Idle);
            match (count, errors.len()) {
                (0, 0) => {}
                (0, _) => self.status(errors.join("\n"), Tone::Error),
                (_, 0) => self.status(format!("已打开 {count} 个文件。"), Tone::Normal),
                (_, failed) => self.status(
                    format!("已打开 {count} 个文件，{failed} 个失败。"),
                    Tone::Warning,
                ),
            }
        });
    }

    pub(crate) fn handoff_blocked(self) -> bool {
        self.busy()
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        if files.is_empty() || self.activity.get_untracked() != Activity::Idle {
            return;
        }
        self.append(
            files
                .into_iter()
                .map(|file| {
                    let name = file.leaf_name().to_owned();
                    let (_, bytes) = file.into_bytes();
                    Ok((name, bytes))
                })
                .collect(),
        );
    }

    fn activate(self, id: u64) {
        if !self.busy() {
            self.active.set(Some(id));
            self.status.set(None);
        }
    }

    pub(crate) fn open_selected(self, files: Vec<crate::platform::files::SelectedFile>) {
        if self.busy() || files.is_empty() {
            return;
        }
        self.read(files);
    }

    fn read(self, files: Vec<crate::platform::files::SelectedFile>) {
        self.begin_read(files.len());
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let results = read_browser_files(files).await;
            #[cfg(not(target_arch = "wasm32"))]
            let results = read_paths(files).await;
            self.append(results);
        });
    }

    pub(crate) fn open(self) {
        if self.busy() {
            return;
        }
        self.activity.set(Activity::Choosing);
        let selection = crate::platform::files::pick_files("", true);
        self.task(async move {
            match selection.await {
                Ok(files) if files.is_empty() => self.activity.set(Activity::Idle),
                Ok(files) => self.read(files),
                Err(error) => self.append(vec![Err(error)]),
            }
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn drop_files(self, event: &FileDropEvent) {
        self.drag_over.set(false);
        self.open_selected(
            event
                .uris
                .iter()
                .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
                .collect(),
        );
    }

    fn close(self, id: u64) {
        if self.busy() {
            return;
        }
        batch(|| {
            self.tabs.update(|tabs| {
                if let Some(index) = tabs.iter().position(|tab| tab.id == id) {
                    tabs.remove(index);
                    if self.active.get() == Some(id) {
                        self.active.set(
                            tabs.get(index.min(tabs.len().saturating_sub(1)))
                                .map(|tab| tab.id),
                        );
                    }
                }
            });
            self.status.set(None);
        });
    }

    fn process(self, id: u64) {
        let Some(tab) = self.tab(id).filter(|_| !self.busy()) else {
            return;
        };
        let kind = tab.document.source_kind;
        let operation = operation_label(kind);
        let action = match kind {
            SourceKind::Raw => "ENCRYPT",
            SourceKind::Wrapped => "DECRYPT",
        };
        let name = log_file_name(&tab.document.name);
        let source_len = tab.document.source.len();
        batch(|| {
            self.activity.set(Activity::Transforming);
            self.status(
                format!("正在{operation} {}…", tab.document.name),
                Tone::Normal,
            );
        });
        self.task(async move {
            let result = tab.transform().await;
            batch(|| {
                self.activity.set(Activity::Idle);
                match result {
                    Ok(bytes) => {
                        push_application_log(
                            LOG,
                            "INFO",
                            action,
                            format!("Processed {name} ({source_len} -> {} bytes)", bytes.len()),
                        );
                        if kind == SourceKind::Raw && source_len < tab.limit {
                            self.status("输入小于加密范围，已按格式规则原样透传。", Tone::Warning);
                        } else {
                            self.status(format!("{operation}完成，可以导出结果。"), Tone::Normal);
                        }
                        self.edit(id, |current| current.set_result(bytes, tab.key, tab.limit));
                    }
                    Err(error) => {
                        push_application_log(
                            LOG,
                            "ERROR",
                            action,
                            format!("Process {name} failed"),
                        );
                        self.status(format!("{operation}失败：{error}"), Tone::Error);
                    }
                }
            });
        });
    }

    fn export(self, id: u64) {
        let Some(tab) = self.tab(id).filter(|tab| !tab.dirty() && !self.busy()) else {
            return;
        };
        let name = tab.output_name();
        let Some(bytes) = tab.result else { return };
        let (filter, extensions): (&str, &[&str]) = match tab.document.source_kind {
            SourceKind::Raw => ("Crypt-Data 文件", &["cdat"]),
            SourceKind::Wrapped => ("解密文件", &[]),
        };
        self.task(async move {
            match platform::save_bytes(&name, filter, extensions, &bytes).await {
                Ok(true) => {
                    let logged = log_file_name(&name);
                    push_application_log(LOG, "INFO", "EXPORT", format!("Exported {logged}"));
                    self.status(format!("已导出 {name}。"), Tone::Normal);
                }
                Ok(false) => {}
                Err(error) => {
                    let logged = log_file_name(&name);
                    push_application_log(LOG, "ERROR", "EXPORT", format!("Export {logged} failed"));
                    self.status(error, Tone::Error);
                }
            }
        });
    }

    fn task(self, future: impl Future<Output = ()> + 'static) {
        self.owner.run(|| {
            drop(spawn(future));
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn read_paths(paths: Vec<std::path::PathBuf>) -> Vec<FileRead> {
    blocking(move || {
        paths
            .into_iter()
            .map(|path| {
                let name = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned();
                std::fs::read(&path)
                    .map(|bytes| (name.clone(), bytes))
                    .map_err(|error| format!("{name}：无法读取文件：{error}"))
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_else(|error| vec![Err(format!("无法读取文件：{error}"))])
}

#[cfg(target_arch = "wasm32")]
async fn read_browser_files(files: Vec<web_sys::File>) -> Vec<FileRead> {
    let mut results = Vec::with_capacity(files.len());
    for file in files {
        let name = file.name();
        let result = wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await;
        results.push(match result {
            Ok(bytes) => Ok((name, js_sys::Uint8Array::new(&bytes).to_vec())),
            Err(error) => Err(format!("{name}：无法读取文件：{error:?}")),
        });
    }
    results
}

#[cfg(target_arch = "wasm32")]
fn listen_to_browser_drops(state: CryptWorkspace) {
    use crate::browser_files::{FileDrag, drops};
    use futures_util::StreamExt;

    let Ok(mut messages) = drops("[data-testid='crypt-workspace']", false) else {
        return;
    };
    drop(spawn(async move {
        while let Some(message) = messages.next().await {
            match message {
                FileDrag::Hovered(hovered) => state.drag_over.set(hovered && !state.busy()),
                FileDrag::Dropped(files) => {
                    state.drag_over.set(false);
                    state.open_selected(files.files);
                }
            }
        }
    }));
}

pub(crate) fn crypt_page(state: CryptWorkspace, palette: Palette, width: f32) -> View {
    #[cfg(target_arch = "wasm32")]
    listen_to_browser_drops(state);

    let sections = Sections::new();
    let page = crate::ui::workspace::frame()
        .style_when(
            move || state.active.get().is_none(),
            crate::ui::launch::frame,
        )
        .test_id("crypt-workspace")
        .child(when(
            move || !state.tabs.with(Vec::is_empty),
            move || tab_strip(state, palette, width).child(sections.converter(Palette::current())),
        ))
        .child(
            view()
                .bg(rgb(palette.background))
                .test_id("crypt-card")
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || match state.active.get() {
                    Some(id) => document_view(sections, state, palette, id).into_element(),
                    None => empty_view(state, palette).into_element(),
                }))
                .child(dynamic(move || {
                    state.status.get().map(|(message, tone)| {
                        let color = match tone {
                            Tone::Normal => palette.muted,
                            Tone::Warning => palette.warning,
                            Tone::Error => palette.error,
                        };
                        view()
                            .test_id("crypt-status")
                            .flex_shrink_0()
                            .min_h(px(32.0))
                            .min_w(px(0.0))
                            .bg(rgb(crate::ui::mix(palette.tool_surface(), color, 5)))
                            .rounded(px(13.0))
                            .px(px(12.0))
                            .py(px(6.0))
                            .mt(px(7.0))
                            .justify_center()
                            .tooltip(crate::ui::tooltip(message.clone()))
                            .role(if tone == Tone::Error {
                                AccessibilityRole::Alert
                            } else {
                                AccessibilityRole::Summary
                            })
                            .accessibility_live_region(move || {
                                if tone == Tone::Error {
                                    LiveRegion::Assertive
                                } else {
                                    LiveRegion::Polite
                                }
                            })
                            .child(label(message, 12.0, 500, color).number_of_lines(3))
                    })
                }))
                .child(dynamic(move || {
                    state.drag_over.get().then(|| {
                        crate::ui::workspace::drop_indicator(palette, "松开以打开原始文件或 .cdat")
                    })
                }))
                .child(when(
                    move || state.activity.with(|phase| phase.shows_feedback()),
                    move || busy_notice(palette),
                )),
        );
    #[cfg(not(target_arch = "wasm32"))]
    let page = page
        .on_file_drag_enter(move || state.drag_over.set(!state.busy()))
        .on_file_drag_leave(move || state.drag_over.set(false))
        .on_file_drop(move |event: &FileDropEvent| state.drop_files(event));
    page
}

fn busy_notice(palette: Palette) -> View {
    card(palette, 12.0)
        .test_id("crypt-busy")
        .absolute()
        .top(px(12.0))
        .right(px(14.0))
        .z_index(14)
        .pointer_events(PointerEvents::None)
        .role(AccessibilityRole::Summary)
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .py(px(8.0))
        .px(px(11.0))
        .bg(rgb(if palette.dark {
            palette.control
        } else {
            palette.card
        }))
        .shadow(crate::ui::workspace::document_shadow(palette.dark))
        .child(
            view()
                .test_id("crypt-busy-spinner")
                .size(px(10.0))
                .rounded_full()
                .border_2()
                .border_color(rgb(palette.accent).alpha(0.28))
                .border_t_color(rgb(palette.accent))
                .style_with(|style| {
                    if reduce_motion() {
                        style
                    } else {
                        style.animation(KeyframeAnimation::new(Keyframes::Spin).duration(700.0))
                    }
                }),
        )
        .child(label("正在处理 Crypt-Data…", 11.0, 400, palette.muted).line_height(px(14.0)))
}

fn tab_strip(state: CryptWorkspace, palette: Palette, width: f32) -> View {
    let width = tabs::width(width);
    tabs::strip(palette).child(tabs::with_actions(
        tabs::scroll("打开的 Crypt-Data 文件"),
        tabs::list().child(each(
            state.tabs,
            |tab| tab.id,
            move |tab, _| {
                let id = tab.with_untracked(|tab| tab.id);
                let name =
                    computed(move || tab.with(|tab| SharedString::from(tab.document.name.clone())));
                let selected = move || state.active.get() == Some(id);
                let busy = move || state.busy();
                let dirty = move || tab.with(CryptTab::dirty);
                tabs::tab(
                    palette,
                    width,
                    selected,
                    tabs::tab_label(
                        palette,
                        move || name.get(),
                        selected,
                        dirty,
                        move || state.activate(id),
                    )
                    .focusable(true)
                    .disabled(busy)
                    .child(when(dirty, move || {
                        tabs::pending_dot().test_id("crypt-tab-unsaved")
                    })),
                    tabs::close_button(
                        palette,
                        move || SharedString::from(format!("关闭 {}", name.get())),
                        selected,
                        move || state.close(id),
                    )
                    .disabled(busy),
                )
            },
        )),
        tabs::add_button(palette, "添加文件", move || state.open())
            .test_id("crypt-open-tab")
            .disabled(move || state.busy()),
    ))
}

fn empty_view(state: CryptWorkspace, palette: Palette) -> View {
    use crate::ui::{
        launch::{self, AppRoute},
        workspace,
    };
    launch::landing(
        palette,
        AppRoute::CryptData,
        "crypt-empty-visual",
        view()
            .test_id("crypt-empty")
            .child(
                launch::title(palette, "加密或解密 PopCap Crypt-Data").test_id("crypt-empty-title"),
            )
            .child(launch::description(
                palette,
                "打开任意原始文件可生成 .cdat。打开带 CRYPT_RES 头部的文件会自动切换为解密流程。",
            ))
            .child(
                launch::action(
                    palette,
                    "选择文件",
                    Some(workspace::OPEN_FOLDER),
                    true,
                    move || state.open(),
                )
                .mt(px(12.0))
                .test_id("crypt-open")
                .disabled(move || state.busy()),
            )
            .child(launch::note(
                palette,
                "支持任意原始文件、.cdat、多文件标签页与拖拽打开",
            )),
    )
}

fn document_view(sections: Sections, state: CryptWorkspace, p: Palette, id: u64) -> View {
    let Some(tab) = untracked(|| state.tab(id)) else {
        return view();
    };
    let doc = tab.document;
    let operation = operation_label(doc.source_kind);
    let wide = || window().width.0 >= 930.0;
    let ready = move || state.tab(id).is_some_and(|tab| !tab.dirty());
    view()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(10.0))
        .child(
            studio::bar(p)
                .test_id("crypt-document-header")
                .child(
                    studio::identity(
                        p,
                        AppRoute::CryptData,
                        "crypt-file-name",
                        doc.name.clone(),
                        format!(
                            "{}  ·  {}  ·  {operation}",
                            doc.source_kind.label(),
                            format_bytes(doc.source.len())
                        ),
                    )
                    .style_when(|| window().width.0 > 720.0, |s| s.flex_1()),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(10.0))
                        .items_center()
                        .justify_between()
                        .flex_shrink_0()
                        .child(dynamic(move || {
                            state.tab(id).map(|tab| {
                                let text = if !tab.dirty() {
                                    nsh_core::t!("studio-built")
                                } else if tab.result.is_some() {
                                    nsh_core::t!("desk-changed")
                                } else {
                                    nsh_core::t!("studio-pending")
                                };
                                label(
                                    text,
                                    13.0,
                                    570,
                                    if tab.dirty() { p.muted } else { p.accent_text },
                                )
                                .test_id("crypt-output-state")
                                .truncate()
                            })
                        }))
                        .child(dynamic(move || {
                            studio::action(
                                p,
                                "导出结果",
                                glyph_path("download"),
                                ready(),
                                move || state.export(id),
                            )
                            .test_id("crypt-export")
                            .disabled(move || state.busy() || !ready())
                            .flex_shrink_0()
                        })),
                ),
        )
        .child(
            scroll()
                .test_id("crypt-document")
                .flex_1()
                .min_h(px(0.0))
                .child(
                    view()
                        .test_id("crypt-main")
                        .min_w(px(0.0))
                        .gap(px(10.0))
                        .style_when(move || wide() && sections.all(), |s| s.flex_row())
                        .child(
                            view()
                                .min_w(px(0.0))
                                .gap(px(10.0))
                                .style_when(move || sections.secondary(), |s| s.hidden())
                                .style_when(
                                    move || sections.primary(),
                                    |s| s.w_full().max_w(px(640.0)).self_center(),
                                )
                                .style_when(
                                    move || wide() && sections.all(),
                                    |s| s.w(percentage(0.32)).max_w(px(445.0)).min_w(px(305.0)),
                                )
                                .child(settings(state, p, id, operation))
                                .child(dynamic(move || state.tab(id).map(|tab| flow(p, &tab)))),
                        )
                        .child(
                            view()
                                .min_w(px(0.0))
                                .style_when(wide, |s| s.flex_1())
                                .style_when(move || sections.primary(), |s| s.hidden())
                                .child(dynamic(move || {
                                    state.tab(id).map(|tab| previews(p, &tab, sections))
                                })),
                        ),
                ),
        )
}

fn flow(p: Palette, tab: &CryptTab) -> View {
    let doc = &tab.document;
    let wrapped = doc.source_kind == SourceKind::Wrapped;
    let kind = output_kind(tab);
    let size = tab
        .result
        .as_deref()
        .map(|data| format_bytes(data.len()))
        .unwrap_or_else(|| "—".to_string());
    studio::panel(p)
        .test_id("crypt-flow")
        .child(studio::heading(p, glyph_path("output"), nsh_core::t!("studio-output")).mb(px(10.0)))
        .child(
            label(tab.output_name(), 15.0, 640, p.ink)
                .test_id("crypt-output-file")
                .number_of_lines(2)
                .tooltip(crate::ui::tooltip(tab.output_name()))
                .mb(px(6.0)),
        )
        .child(studio::fact(p, "输出大小", size))
        .child(studio::fact(p, "输出类型", kind))
        .child(studio::fact(
            p,
            "声明原始大小",
            doc.declared_raw_size
                .map_or_else(|| "—".to_string(), format_bytes),
        ))
        .child(studio::fact(
            p,
            "格式头部",
            if wrapped { r"CRYPT_RES\n\0" } else { "—" },
        ))
}

// Show the actual affected prefix of the payload. A short raw file is
// passed through. The wrapper itself is not part of the prefix.
fn scope(p: Palette, tab: &CryptTab) -> View {
    let doc = &tab.document;
    let len = doc.declared_raw_size.unwrap_or(doc.source.len());
    let affected = if doc.source_kind == SourceKind::Raw && len < tab.limit {
        0
    } else {
        len.min(tab.limit)
    };
    view()
        .test_id("crypt-scope")
        .gap(px(6.0))
        .mb(px(16.0))
        .child(studio::fact(
            p,
            nsh_core::t!("studio-prefix"),
            format!("{} / {}", format_bytes(affected), format_bytes(len)),
        ))
        .child(studio::meter(p, affected as u64, len as u64, p.accent))
}

fn settings(state: CryptWorkspace, palette: Palette, id: u64, operation: &'static str) -> View {
    let busy = move || state.busy();
    studio::panel(palette)
        .test_id("crypt-settings")
        .child(
            studio::heading(palette, glyph_path("settings"), "转换设置")
                .test_id("crypt-settings-heading")
                .mb(px(18.0)),
        )
        .child(parameter_row(
            palette,
            "密钥",
            label("UTF-8", 11.0, 600, palette.faint).test_id("crypt-key-encoding"),
            field(palette, "密钥")
                .test_id("crypt-key-field")
                .masked(true)
                .auto_fill(AutoFill::Off)
                .auto_correct(false)
                .value(move || state.tab(id).map_or_else(String::new, |tab| tab.key))
                .disabled(busy)
                .on_change(move |value: &str| state.edit(id, |tab| tab.key = value.to_owned())),
        ))
        .child(parameter_row(
            palette,
            "加密范围",
            text(move || {
                state.tab(id).map_or_else(SharedString::default, |tab| {
                    SharedString::from(format!("{} bytes", tab.limit))
                })
            })
            .test_id("crypt-range-bytes")
            .text_size(px(11.0))
            .font_weight(FontWeight(700))
            .font_family(PREVIEW_MONO)
            .text_color(rgb(palette.accent_text)),
            field(palette, "加密范围")
                .test_id("crypt-range-field")
                .keyboard_type(KeyboardType::Number)
                .value(move || {
                    state
                        .tab(id)
                        .map_or_else(String::new, |tab| tab.limit.to_string())
                })
                .disabled(busy)
                .on_change(move |value: &str| match value.parse::<usize>() {
                    Ok(limit) => {
                        state.edit(id, |tab| tab.limit = limit);
                        state.status.set(None);
                    }
                    Err(_) => state.status("加密范围必须是非负整数。", Tone::Error),
                }),
        ))
        .child(
            studio::rail(palette)
                .test_id("crypt-presets")
                .mb(px(9.0))
                .children([64, 128, DEFAULT_LIMIT].map(|limit| {
                    studio::segment(
                        palette,
                        limit.to_string(),
                        move || state.tab(id).is_some_and(|tab| tab.limit == limit),
                        move || {
                            state.edit(id, |tab| tab.limit = limit);
                            state.status.set(None);
                        },
                    )
                    .test_id("crypt-preset")
                    .disabled(busy)
                    .flex_1()
                })),
        )
        .child(dynamic(move || {
            state.tab(id).map(|tab| scope(palette, &tab))
        }))
        .child(dynamic(move || {
            state.tab(id).map(|tab| {
                let dirty = tab.dirty();
                let action = if tab.result.is_none() {
                    format!("开始{operation}")
                } else if dirty {
                    format!("应用并重新{operation}")
                } else {
                    format!("重新{operation}")
                };
                process_button(
                    state,
                    palette,
                    id,
                    action,
                    tab.document.source_kind == SourceKind::Wrapped,
                    dirty,
                )
            })
        }))
        .child(dynamic(move || {
            state.tab(id).map(|tab| {
                let (message, color) = if tab.document.source_kind == SourceKind::Wrapped {
                    (
                        "Crypt-Data 没有密钥校验码；错误密钥仍会产生输出，请结合文件内容确认。",
                        palette.warning,
                    )
                } else if tab.document.source.len() < tab.limit {
                    (
                        "输入小于加密范围，将按格式规则原样透传；降低范围可强制生成 CRYPT_RES。",
                        palette.warning,
                    )
                } else {
                    (
                        "桌面版在线程池处理大文件；密钥仅保存在当前本地标签页中。",
                        palette.faint,
                    )
                };
                label(message, 12.0, 450, color)
                    .test_id("crypt-settings-note")
                    .mx(px(2.0))
                    .mt(px(11.0))
                    .line_height(px(18.0))
            })
        }))
}

fn parameter_row(
    palette: Palette,
    name: &'static str,
    hint: impl IntoElement,
    control: Input,
) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(7.0))
        .mb(px(12.0))
        .child(
            view()
                .test_id("crypt-setting-caption")
                .flex_row()
                .h(px(18.0))
                .items_center()
                .justify_between()
                .child(label(name, 13.0, 580, palette.ink))
                .child(hint),
        )
        .child(control)
}

fn process_button(
    state: CryptWorkspace,
    palette: Palette,
    id: u64,
    action: String,
    decrypt: bool,
    dirty: bool,
) -> View {
    studio::action(
        palette,
        action,
        glyph_path(if decrypt { "unlock" } else { "lock" }),
        dirty,
        move || state.process(id),
    )
    .test_id("crypt-process")
    .disabled(move || state.busy())
    .w_full()
}

const PREVIEW_MONO: &str = "ui-monospace, SFMono-Regular, Menlo, monospace";

fn previews(p: Palette, tab: &CryptTab, sections: Sections) -> View {
    studio::panel(p)
        .test_id("crypt-preview")
        .gap(px(16.0))
        .child(
            studio::heading(p, glyph_path("code"), nsh_core::t!("studio-compare"))
                .test_id("crypt-preview-heading")
                .child(view().flex_1())
                .child(studio::badge(p, "HEX")),
        )
        .child(
            view()
                .test_id("crypt-preview-grid")
                .min_w(px(0.0))
                .gap(px(16.0))
                .style_when(
                    move || sections.secondary() && window().width.0 >= 1240.0,
                    |s| s.flex_row(),
                )
                .child(
                    hex_preview(
                        p,
                        "输入",
                        tab.document.source_kind.label(),
                        &tab.document.source,
                    )
                    .style_when(
                        move || sections.secondary() && window().width.0 >= 1240.0,
                        |s| s.flex_1(),
                    ),
                )
                .child(
                    match tab.result.as_deref() {
                        Some(bytes) => hex_preview(
                            p,
                            "输出",
                            if tab.dirty() {
                                "上次生成"
                            } else {
                                output_kind(tab)
                            },
                            bytes,
                        ),
                        None => card(p, 18.0)
                            .test_id("crypt-preview-pending")
                            .min_h(px(172.0))
                            .border_dashed()
                            .bg(rgb(p.surface))
                            .items_center()
                            .justify_center()
                            .p(px(16.0))
                            .gap(px(8.0))
                            .child(glyph("output", p.accent_text, 26.0))
                            .child(label("输出待生成", 15.0, 620, p.ink))
                            .child(
                                label("应用转换参数后可比较输入与输出字节", 13.0, 440, p.muted)
                                    .text_center(),
                            ),
                    }
                    .style_when(
                        move || sections.secondary() && window().width.0 >= 1240.0,
                        |s| s.flex_1(),
                    ),
                ),
        )
}

// A complete row needs space for eight offset digits, 47 monospaced hex
// characters with tracking, 16 ASCII characters, and two 10px gutters.
const PREVIEW_ROW_WIDTH: f32 = 536.0;
const PREVIEW_ROW_PADDING: f32 = 10.0;

fn hex_preview(palette: Palette, name: &'static str, kind: &'static str, bytes: &[u8]) -> View {
    const META_HEIGHT: f32 = 16.0;
    const FRAME: f32 = 18.0;
    const MIN_HEIGHT: f32 = 92.0;
    let lines = preview_lines(bytes);
    let count = lines.len();
    let row_height = 26.0;
    let scroller_height = ((count as f32) * row_height + FRAME).clamp(MIN_HEIGHT, 168.0);
    let column_height = scroller_height + META_HEIGHT + 8.0;
    let rows = view()
        .w_full()
        .px(px(PREVIEW_ROW_PADDING))
        .py(px(8.0))
        .child((count == 0).then(|| {
            view()
                .h(px(MIN_HEIGHT - FRAME))
                .items_center()
                .justify_center()
                .child(label("文件为空", 11.0, 400, palette.faint))
        }))
        .children(
            lines
                .into_iter()
                .map(|line| preview_row(palette, line, row_height)),
        );

    view()
        .test_id("crypt-preview-column")
        .relative()
        .min_w(px(0.0))
        .min_h(px(column_height))
        .child(
            view()
                .test_id("crypt-preview-meta")
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .top_0()
                .h(px(META_HEIGHT))
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    label(
                        format!(
                            "{name} · 前 {} / {} 字节",
                            bytes.len().min(128),
                            bytes.len()
                        ),
                        11.0,
                        400,
                        palette.muted,
                    )
                    .truncate(),
                )
                .child(label(kind, 11.0, 400, palette.accent_text).flex_shrink_0()),
        )
        .child(
            // Paint outside Scroll so the outline stays around the viewport.
            card(palette, 12.0)
                .test_id("crypt-hex-frame")
                .w_full()
                .h(px(scroller_height))
                .mt(px(META_HEIGHT + 6.0))
                .overflow_hidden()
                .bg(rgb(palette.strong_surface()))
                .child(
                    scroll()
                        .horizontal()
                        .test_id("crypt-hex-preview")
                        .role(AccessibilityRole::Region)
                        .label(format!("{name}十六进制预览"))
                        .selectable(true)
                        .w_full()
                        .h_full()
                        .min_w(px(0.0))
                        .child(
                            // NSH Scroll is single-axis. These paired native
                            // views give each preview its own X and Y axes.
                            scroll()
                                .test_id("crypt-hex-scroll-y")
                                .w_full()
                                .h_full()
                                .min_w(px(if count == 0 {
                                    0.0
                                } else {
                                    PREVIEW_ROW_WIDTH + 2.0 * PREVIEW_ROW_PADDING
                                }))
                                .flex_shrink_0()
                                .child(rows),
                        ),
                ),
        )
}

fn preview_row(palette: Palette, line: PreviewLine, height: f32) -> View {
    let lane = |value: String, color| {
        label(value, 11.0, 400, color)
            .font_family(PREVIEW_MONO)
            .line_height(px(14.0))
            .number_of_lines(1)
    };
    view()
        .test_id("crypt-hex-line")
        .w_full()
        .min_w(px(PREVIEW_ROW_WIDTH))
        .h(px(height))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .child(
            lane(line.offset, palette.accent_text)
                .test_id("crypt-hex-offset")
                .w(px(62.0))
                .flex_shrink_0(),
        )
        .child(
            lane(line.bytes, palette.muted)
                .test_id("crypt-hex-bytes")
                .flex_1()
                .min_w(px(0.0))
                .letter_spacing(px(0.32)),
        )
        .child(
            lane(line.ascii, palette.faint)
                .test_id("crypt-hex-ascii")
                .w(px(114.0))
                .flex_shrink_0(),
        )
}

fn field(palette: Palette, name: &'static str) -> Input {
    input()
        .label(name)
        .h(px(40.0))
        .min_w(px(0.0))
        .w_full()
        .rounded(px(12.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.surface))
        .text_color(rgb(palette.ink))
        .text_size(px(14.0))
        .font_weight(FontWeight(510))
        .px(px(11.0))
        .focus_visible(move |style| {
            let ink = if palette.dark {
                palette.accent
            } else {
                palette.accent_text
            };
            style
                .outline(px(2.0))
                .outline_offset(px(1.0))
                .outline_color(rgb(ink))
        })
}

fn glyph(name: &str, color: u32, size: f32) -> Svg {
    icon(glyph_path(name), color, size)
}

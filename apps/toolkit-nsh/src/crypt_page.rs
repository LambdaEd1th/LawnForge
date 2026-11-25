use crypt_data_tool::{
    model::{
        CryptTab, DEFAULT_LIMIT, SourceKind, format_bytes, glyph_path, operation_label,
        output_kind, preview_lines,
    },
    platform,
};
use nsh_base::input;
use nsh_core::prelude::*;
use toolkit_handoff::ToolFile;

use crate::{
    app_logs::push_application_log,
    file_io::log_file_name,
    ui::{Palette, button, card, document_tabs as tabs, icon, label},
};

const LOG: &str = "CRYPT-DATA";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Normal,
    Warning,
    Error,
}

#[derive(Clone, Copy)]
pub(crate) struct CryptWorkspace {
    owner: Owner,
    tabs: Signal<Vec<CryptTab>>,
    active: Signal<Option<u64>>,
    next_id: Signal<u64>,
    busy: Signal<bool>,
    status: Signal<Option<(String, Tone)>>,
    drag_over: Signal<bool>,
}

type FileRead = Result<(String, Vec<u8>), String>;

impl CryptWorkspace {
    pub(crate) fn new() -> Self {
        Self {
            owner: Owner::current(),
            tabs: signal(Vec::new()),
            active: signal(None),
            next_id: signal(1),
            busy: signal(false),
            status: signal(None),
            drag_over: signal(false),
        }
    }

    fn tab(self, id: u64) -> Option<CryptTab> {
        self.tabs
            .with(|tabs| tabs.iter().find(|tab| tab.id == id).cloned())
    }

    fn edit(self, id: u64, change: impl FnOnce(&mut CryptTab)) {
        if self.busy.get() {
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
            self.busy.set(false);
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
        self.busy.get()
    }

    pub(crate) fn open_extracted(self, files: Vec<ToolFile>) {
        if files.is_empty() || self.busy.get_untracked() {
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

    fn open(self) {
        if self.busy.get() {
            return;
        }
        self.busy.set(true);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let pick = pick_paths(nsh_core::file_dialog::OpenDialog::files().multiple(true));
            self.task(async move {
                match pick.await {
                    Ok(Some(paths)) => self.append(read_paths(paths).await),
                    Ok(None) => self.busy.set(false),
                    Err(error) => self.append(vec![Err(error)]),
                }
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            match crate::browser_files::pick() {
                Ok(pick) => self.task(async move {
                    self.append(read_browser_files(pick.await).await);
                }),
                Err(error) => self.append(vec![Err(error)]),
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn drop_files(self, event: &FileDropEvent) {
        self.drag_over.set(false);
        if self.busy.get() {
            return;
        }
        let paths = event
            .uris
            .iter()
            .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
            .collect::<Vec<_>>();
        if !paths.is_empty() {
            self.busy.set(true);
            self.task(async move {
                self.append(read_paths(paths).await);
            });
        }
    }

    fn close(self, id: u64) {
        if self.busy.get() {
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
        let Some(tab) = self.tab(id).filter(|_| !self.busy.get()) else {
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
        self.busy.set(true);
        self.status(
            format!("正在{operation} {}…", tab.document.name),
            Tone::Normal,
        );
        self.task(async move {
            let result = tab.transform().await;
            batch(|| {
                self.busy.set(false);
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
        let Some(tab) = self.tab(id).filter(|tab| !tab.dirty() && !self.busy.get()) else {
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
                FileDrag::Hovered(hovered) => state.drag_over.set(hovered && !state.busy.get()),
                FileDrag::Dropped(files) if !state.busy.get() => {
                    state.busy.set(true);
                    state.task(async move {
                        state.append(read_browser_files(files.files).await);
                    });
                }
                FileDrag::Dropped(_) => {}
            }
        }
    }));
}

pub(crate) fn crypt_page(state: CryptWorkspace, palette: Palette, width: f32) -> View {
    #[cfg(target_arch = "wasm32")]
    listen_to_browser_drops(state);

    let page = view()
        .test_id("crypt-workspace")
        .flex_1()
        .min_h(px(0.0))
        .p(px(12.0))
        .gap(px(10.0))
        .child(when(
            move || !state.tabs.with(Vec::is_empty),
            move || tab_strip(state, palette, width),
        ))
        .child(
            card(palette, 24.0)
                .flex_1()
                .min_h(px(0.0))
                .child(dynamic(move || match state.active.get() {
                    Some(id) => document_view(state, palette, width, id).into_element(),
                    None => empty_view(state, palette).into_element(),
                }))
                .child(dynamic(move || {
                    state.status.get().map(|(message, tone)| {
                        let color = match tone {
                            Tone::Normal => palette.muted,
                            Tone::Warning => palette.warning,
                            Tone::Error => palette.error,
                        };
                        label(message, 12.0, 600, color)
                            .p(px(12.0))
                            .role(AccessibilityRole::Alert)
                    })
                }))
                .child(dynamic(move || {
                    state.drag_over.get().then(|| {
                        view()
                            .absolute()
                            .inset_0()
                            .rounded(px(24.0))
                            .bg(rgba((palette.card << 8) | 0xee))
                            .items_center()
                            .justify_center()
                            .child(label(
                                "松开以打开原始文件或 .cdat",
                                18.0,
                                750,
                                palette.accent_text,
                            ))
                    })
                })),
        );
    #[cfg(not(target_arch = "wasm32"))]
    let page = page
        .on_file_drag_enter(move || state.drag_over.set(!state.busy.get()))
        .on_file_drag_leave(move || state.drag_over.set(false))
        .on_file_drop(move |event: &FileDropEvent| state.drop_files(event));
    page
}

fn tab_strip(state: CryptWorkspace, palette: Palette, width: f32) -> View {
    let width = tabs::width(width);
    tabs::strip(palette).child(
        tabs::scroll("打开的 Crypt-Data 文件").child(
            tabs::list()
                .child(each(
                    state.tabs,
                    |tab| tab.id,
                    move |tab, _| {
                        let id = tab.with_untracked(|tab| tab.id);
                        let name = computed(move || {
                            tab.with(|tab| SharedString::from(tab.document.name.clone()))
                        });
                        let selected = move || state.active.get() == Some(id);
                        let busy = move || state.busy.get();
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
                                move || {
                                    if !state.busy.get() {
                                        state.active.set(Some(id));
                                        state.status.set(None);
                                    }
                                },
                            )
                            .focusable(true)
                            .disabled(busy)
                            .child(when(dirty, move || {
                                tabs::unsaved_dot(palette).test_id("crypt-tab-unsaved")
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
                ))
                .child(
                    tabs::add_button(palette, "添加文件", move || state.open())
                        .disabled(move || state.busy.get()),
                ),
        ),
    )
}

fn empty_view(state: CryptWorkspace, palette: Palette) -> View {
    view()
        .flex_1()
        .min_h(px(0.0))
        .p(px(20.0))
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .mb(px(9.0))
                .child(badge(palette, "file", false))
                .child(label("→", 18.0, 500, palette.faint))
                .child(badge(palette, "key", true))
                .child(label("→", 18.0, 500, palette.faint))
                .child(badge(palette, "lock", true)),
        )
        .child(label("CRYPT-DATA WORKSPACE", 9.0, 850, palette.accent_text))
        .child(label("加密或解密 PopCap Crypt-Data", 24.0, 750, palette.ink).text_center())
        .child(
            label(
                "打开任意原始文件可生成 .cdat；打开带 CRYPT_RES 头部的文件会自动切换为解密流程。",
                12.0,
                450,
                palette.muted,
            )
            .text_center(),
        )
        .child(
            primary(palette, "选择文件", "open", move || state.open())
                .mt(px(9.0))
                .disabled(move || state.busy.get()),
        )
        .child(
            label(
                "支持任意原始文件、.cdat、多文件标签页与拖拽打开",
                10.0,
                450,
                palette.faint,
            )
            .text_center(),
        )
}

fn badge(palette: Palette, name: &str, accent: bool) -> View {
    card(palette, 18.0)
        .w(px(58.0))
        .h(px(58.0))
        .items_center()
        .justify_center()
        .bg(rgb(if accent {
            palette.accent_soft
        } else {
            palette.surface
        }))
        .child(glyph(
            name,
            if accent {
                palette.accent_text
            } else {
                palette.muted
            },
            24.0,
        ))
}

fn document_view(state: CryptWorkspace, palette: Palette, width: f32, id: u64) -> Scroll {
    let Some(tab) = untracked(|| state.tab(id)) else {
        return scroll();
    };
    let document = tab.document;
    let operation = operation_label(document.source_kind);
    let compact = width <= 720.0;
    let stacked = width <= 920.0;
    let icon_only = width <= 520.0;
    scroll()
        .flex_1()
        .min_h(px(0.0))
        .p(px(if icon_only { 7.0 } else { 14.0 }))
        .gap(px(9.0))
        .child(
            view()
                .when(!compact, |s| s.flex_row().items_center().justify_between())
                .gap(px(12.0))
                .child(
                    view()
                        .min_w(px(0.0))
                        .gap(px(5.0))
                        .child(label("CRYPT-DATA WORKSPACE", 9.0, 850, palette.accent_text))
                        .child(label(document.name.clone(), 25.0, 750, palette.ink))
                        .child(label(
                            format!("{} · 自动选择{operation}流程", document.source_kind.label()),
                            12.0,
                            500,
                            palette.muted,
                        )),
                )
                .child(
                    button("导出结果", move || state.export(id))
                        .h(px(34.0))
                        .flex_shrink_0()
                        .when(compact, |v| v.w_full())
                        .rounded(px(12.0))
                        .px(px(11.0))
                        .border_1()
                        .border_color(rgb(palette.accent))
                        .bg(rgb(palette.accent_soft))
                        .child(glyph("download", palette.accent_text, 16.0))
                        .child(
                            (!icon_only).then(|| label("导出结果", 10.0, 750, palette.accent_text)),
                        )
                        .disabled_style(|style| style.opacity(0.38))
                        .test_id("crypt-export")
                        .disabled(move || {
                            state.busy.get() || state.tab(id).is_none_or(|tab| tab.dirty())
                        }),
                ),
        )
        .child(dynamic(move || {
            state
                .tab(id)
                .map(|tab| summary(palette, &tab, compact, icon_only))
        }))
        .child(
            view()
                .when(!stacked, |s| s.flex_row())
                .gap(px(9.0))
                .child(dynamic(move || {
                    state.tab(id).map(|tab| flow(palette, &tab, icon_only))
                }))
                .child(
                    settings(state, palette, id, operation).when(!stacked, |v| v.min_w(px(280.0))),
                ),
        )
        .child(dynamic(move || {
            state.tab(id).map(|tab| previews(palette, &tab, stacked))
        }))
}

fn summary(palette: Palette, tab: &CryptTab, compact: bool, dense: bool) -> View {
    let values = [
        ("file", "输入大小", format_bytes(tab.document.source.len())),
        (
            "output",
            "输出大小",
            tab.result
                .as_ref()
                .map_or_else(|| "待处理".to_owned(), |bytes| format_bytes(bytes.len())),
        ),
        (
            "type",
            "输入类型",
            tab.document.source_kind.label().to_owned(),
        ),
        ("limit", "加密范围", format!("{} bytes", tab.limit)),
    ];
    view().gap(px(8.0)).test_id("crypt-summary").children(
        values.chunks(if compact { 2 } else { 4 }).map(|items| {
            view().flex_row().gap(px(8.0)).children(items.iter().map(
                |(glyph_name, name, value)| {
                    card(palette, 15.0)
                        .flex_1()
                        .min_w(px(0.0))
                        .bg(rgb(palette.surface))
                        .px(px(if dense { 8.0 } else { 12.0 }))
                        .py(px(if dense { 8.0 } else { 10.0 }))
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .test_id("crypt-summary-card")
                        .child(
                            view()
                                .w(px(31.0))
                                .h(px(31.0))
                                .flex_shrink_0()
                                .rounded(px(10.0))
                                .items_center()
                                .justify_center()
                                .bg(rgb(palette.accent_soft))
                                .child(glyph(glyph_name, palette.accent_text, 16.0)),
                        )
                        .child(
                            view()
                                .min_w(px(0.0))
                                .gap(px(3.0))
                                .child(label(*name, 9.0, 550, palette.muted).number_of_lines(1))
                                .child(
                                    label(value.clone(), 12.0, 750, palette.ink).number_of_lines(1),
                                ),
                        )
                },
            ))
        }),
    )
}

fn flow(palette: Palette, tab: &CryptTab, vertical: bool) -> View {
    let document = &tab.document;
    let is_wrapped = document.source_kind == SourceKind::Wrapped;
    let step = |glyph_name, title: &'static str, summary: String, codec| {
        card(palette, 14.0)
            .when(vertical, |v| v.w_full())
            .when(!vertical, |v| v.flex_1())
            .min_w(px(0.0))
            .min_h(px(82.0))
            .p(px(8.0))
            .gap(px(4.0))
            .items_center()
            .justify_center()
            .bg(rgb(if codec {
                palette.accent_soft
            } else {
                palette.surface
            }))
            .test_id("crypt-flow-step")
            .child(glyph(glyph_name, palette.accent_text, 16.0))
            .child(label(title, 11.0, 700, palette.ink).number_of_lines(1))
            .child(label(summary, 9.0, 500, palette.muted).number_of_lines(1))
    };
    let arrow = || label(if vertical { "↓" } else { "→" }, 14.0, 500, palette.faint);
    card(palette, 16.0)
        .flex_grow(1.18)
        .min_w(px(0.0))
        .p(px(13.0))
        .gap(px(10.0))
        .child(panel_heading(palette, "TRANSFORM", "文件流", "swap"))
        .child(
            view()
                .when(!vertical, |v| v.flex_row())
                .items_center()
                .gap(px(8.0))
                .child(step(
                    "file",
                    document.source_kind.label(),
                    format_bytes(document.source.len()),
                    false,
                ))
                .child(arrow())
                .child(step("key", "XOR", format!("前 {} bytes", tab.limit), true))
                .child(arrow())
                .child(step("output", output_kind(tab), tab.output_name(), false)),
        )
        .children(
            [
                ("输入文件", document.name.clone()),
                ("输出文件", tab.output_name()),
                (
                    "声明原始大小",
                    document
                        .declared_raw_size
                        .map_or_else(|| "—".to_owned(), format_bytes),
                ),
                (
                    "格式头部",
                    if is_wrapped { "CRYPT_RES\\n\\0" } else { "无" }.to_owned(),
                ),
            ]
            .into_iter()
            .map(|(title, value)| {
                view()
                    .flex_row()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(6.0))
                    .child(label(title, 11.0, 500, palette.muted))
                    .child(label(value, 11.0, 650, palette.ink))
            }),
        )
}

fn settings(state: CryptWorkspace, palette: Palette, id: u64, operation: &'static str) -> View {
    card(palette, 16.0)
        .flex_grow(0.82)
        .p(px(13.0))
        .gap(px(10.0))
        .child(panel_heading(palette, "PARAMETERS", "转换设置", "settings"))
        .child(label("密钥 · UTF-8", 12.0, 650, palette.muted))
        .child(
            field(palette, "密钥")
                .masked(true)
                .auto_correct(false)
                .value(move || state.tab(id).map_or_else(String::new, |tab| tab.key))
                .disabled(move || state.busy.get())
                .on_change(move |value: &str| state.edit(id, |tab| tab.key = value.to_owned())),
        )
        .child(label("加密范围", 12.0, 650, palette.muted))
        .child(
            field(palette, "加密范围")
                .keyboard_type(KeyboardType::Number)
                .value(move || {
                    state
                        .tab(id)
                        .map_or_else(String::new, |tab| tab.limit.to_string())
                })
                .disabled(move || state.busy.get())
                .on_change(move |value: &str| match value.parse::<usize>() {
                    Ok(limit) => {
                        state.edit(id, |tab| tab.limit = limit);
                        state.status.set(None);
                    }
                    Err(_) => state.status("加密范围必须是非负整数。", Tone::Error),
                }),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .children([64, 128, DEFAULT_LIMIT].map(|limit| {
                    button(limit.to_string(), move || {
                        state.edit(id, |tab| tab.limit = limit)
                    })
                    .disabled(move || state.busy.get())
                    .rounded(px(7.0))
                    .px(px(12.0))
                    .h(px(28.0))
                    .bg(rgb(palette.control))
                    .child(label(limit.to_string(), 12.0, 650, palette.ink))
                })),
        )
        .child(dynamic(move || {
            state.tab(id).map(|tab| {
                let action = if tab.result.is_none() {
                    format!("开始{operation}")
                } else if tab.dirty() {
                    format!("应用并重新{operation}")
                } else {
                    format!("重新{operation}")
                };
                primary(
                    palette,
                    action,
                    if operation == "解密" {
                        "unlock"
                    } else {
                        "lock"
                    },
                    move || state.process(id),
                )
                .disabled(move || state.busy.get())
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
                        palette.muted,
                    )
                };
                label(message, 11.0, 500, color)
            })
        }))
}

fn previews(palette: Palette, tab: &CryptTab, compact: bool) -> View {
    card(palette, 16.0)
        .p(px(16.0))
        .gap(px(12.0))
        .child(panel_heading(palette, "BYTES", "数据预览", "code"))
        .child(
            view()
                .when(!compact, |s| s.flex_row())
                .gap(px(12.0))
                .child(hex_preview(
                    palette,
                    "输入",
                    tab.document.source_kind.label(),
                    &tab.document.source,
                ))
                .child(match tab.result.as_deref() {
                    Some(bytes) => hex_preview(palette, "输出", output_kind(tab), bytes),
                    None => card(palette, 12.0)
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .p(px(14.0))
                        .gap(px(6.0))
                        .child(glyph("output", palette.muted, 21.0))
                        .child(label("输出待生成", 12.0, 750, palette.ink))
                        .child(
                            label(
                                "应用转换参数后可比较输入与输出字节",
                                11.0,
                                500,
                                palette.muted,
                            )
                            .text_center(),
                        ),
                }),
        )
}

fn hex_preview(palette: Palette, name: &str, kind: &str, bytes: &[u8]) -> View {
    let count = bytes.len();
    card(palette, 12.0)
        .flex_1()
        .bg(rgb(palette.surface))
        .p(px(10.0))
        .gap(px(5.0))
        .child(label(
            format!("{name} · 前 {} / {count} 字节 · {kind}", count.min(128)),
            11.0,
            650,
            palette.muted,
        ))
        .children(preview_lines(bytes).into_iter().map(|line| {
            label(
                format!("{}  {}  {}", line.offset, line.bytes, line.ascii),
                10.0,
                500,
                palette.ink,
            )
            .font_family("monospace")
        }))
        .child((count == 0).then(|| label("文件为空", 12.0, 500, palette.muted)))
}

fn panel_heading(palette: Palette, eyebrow: &'static str, title: &'static str, name: &str) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            view()
                .gap(px(3.0))
                .child(label(eyebrow, 9.0, 850, palette.accent_text))
                .child(label(title, 15.0, 750, palette.ink)),
        )
        .child(glyph(name, palette.accent_text, 17.0))
}

fn field(palette: Palette, name: &'static str) -> Input {
    input()
        .label(name)
        .h(px(36.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.surface))
        .text_color(rgb(palette.ink))
        .text_size(px(13.0))
        .px(px(10.0))
}

fn primary(
    palette: Palette,
    title: impl Into<String>,
    name: &str,
    action: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), action)
        .h(px(38.0))
        .rounded(px(12.0))
        .px(px(17.0))
        .bg(rgb(if palette.dark { 0x6cf8e6 } else { 0x33ccbb }))
        .child(glyph(name, 0x17181a, 17.0))
        .child(label(title, 11.0, 700, 0x17181a))
}

fn glyph(name: &str, color: u32, size: f32) -> Svg {
    icon(glyph_path(name), color, size)
}

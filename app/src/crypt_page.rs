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
    ui::{Palette, button, card, document_tabs as tabs, icon, label},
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

    fn open(self) {
        if self.busy() {
            return;
        }
        self.activity.set(Activity::Choosing);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let pick = FileDialog::new().open_files();
            self.task(async move {
                match pick.await {
                    Ok(paths) if paths.is_empty() => self.activity.set(Activity::Idle),
                    Ok(paths) => {
                        self.begin_read(paths.len());
                        self.append(read_paths(paths).await);
                    }
                    Err(error) => self.append(vec![Err(error)]),
                }
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            match crate::browser_files::pick() {
                Ok(pick) => self.task(async move {
                    let files = pick.await;
                    self.begin_read(files.len());
                    self.append(read_browser_files(files).await);
                }),
                Err(error) => self.append(vec![Err(error)]),
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn drop_files(self, event: &FileDropEvent) {
        self.drag_over.set(false);
        if self.busy() {
            return;
        }
        let paths = event
            .uris
            .iter()
            .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
            .collect::<Vec<_>>();
        if !paths.is_empty() {
            self.begin_read(paths.len());
            self.task(async move {
                self.append(read_paths(paths).await);
            });
        }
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
                FileDrag::Dropped(files) if !state.busy() => {
                    state.begin_read(files.files.len());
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

    let page = crate::ui::workspace::drawerless_frame()
        .test_id("crypt-workspace")
        .child(when(
            move || !state.tabs.with(Vec::is_empty),
            move || tab_strip(state, palette, width),
        ))
        .child(
            card(palette, 24.0)
                .test_id("crypt-card")
                .relative()
                .flex_1()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || match state.active.get() {
                    Some(id) => document_view(state, palette, id).into_element(),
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
                            .absolute()
                            .right(px(14.0))
                            .bottom(px(11.0))
                            .z_index(12)
                            .min_h(px(30.0))
                            .max_w(px((width - 52.0).clamp(0.0, 520.0)))
                            .justify_center()
                            .pointer_events(PointerEvents::None)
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
                            .child(label(message, 11.0, 400, color).line_height(px(15.0)))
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
        .child(label("正在处理 Crypt-Data…", 8.0, 400, palette.muted).line_height(px(11.0)))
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
                                move || {
                                    if !state.busy() {
                                        state.active.set(Some(id));
                                        state.status.set(None);
                                    }
                                },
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
                ))
                .child(
                    tabs::add_button(palette, "添加文件", move || state.open())
                        .disabled(move || state.busy()),
                ),
        ),
    )
}

fn empty_view(state: CryptWorkspace, palette: Palette) -> View {
    let title_size = || (window().width.0 * 0.024).clamp(18.0, 25.0);
    let arrow = || {
        label("→", 16.0, 400, palette.faint)
            .w(px(14.0))
            .text_center()
    };
    view()
        .test_id("crypt-empty")
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .px(|| px(if window().width.0 < 360.0 { 16.0 } else { 34.0 }))
        .py(px(34.0))
        .items_center()
        .justify_center()
        .child(
            view()
                .test_id("crypt-empty-visual")
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .mb(px(24.0))
                .accessibility_elements_hidden(true)
                .child(badge(palette, "file", false))
                .child(arrow())
                .child(badge(palette, "key", true))
                .child(arrow())
                .child(badge(palette, "lock", true)),
        )
        .child(eyebrow(palette, "CRYPT-DATA WORKSPACE"))
        .child(
            label("加密或解密 PopCap Crypt-Data", 25.0, 600, palette.ink)
                .test_id("crypt-empty-title")
                .text_size(move || px(title_size()))
                .line_height(move || px((title_size() * 1.4).round()))
                .mt(px(9.0))
                .mb(px(8.0))
                .text_center(),
        )
        .child(
            label(
                "打开任意原始文件可生成 .cdat；打开带 CRYPT_RES 头部的文件会自动切换为解密流程。",
                11.0,
                400,
                palette.muted,
            )
            .max_w(px(580.0))
            .line_height(px(19.25))
            .mb(px(22.0))
            .text_center(),
        )
        .child(
            primary(palette, "选择文件", "open", move || state.open())
                .disabled(move || state.busy()),
        )
        .child(
            label(
                "支持任意原始文件、.cdat、多文件标签页与拖拽打开",
                9.0,
                400,
                palette.faint,
            )
            .mt(px(12.0))
            .line_height(px(13.0))
            .text_center(),
        )
}

fn badge(palette: Palette, name: &str, accent: bool) -> View {
    let codec = name == "key";
    card(palette, 19.0)
        .test_id("crypt-empty-badge")
        .w(px(if codec { 66.0 } else { 58.0 }))
        .h(px(58.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .border_color(rgb(if accent {
            mix_border(palette, 38)
        } else {
            palette.border
        }))
        .bg(if accent {
            rgb(palette.accent_soft)
        } else {
            rgb(palette.strong_surface()).alpha(0.82)
        })
        .child(glyph(
            name,
            if accent {
                palette.accent_text
            } else {
                palette.muted
            },
            if codec { 25.0 } else { 24.0 },
        ))
}

fn document_view(state: CryptWorkspace, palette: Palette, id: u64) -> Scroll {
    let Some(tab) = untracked(|| state.tab(id)) else {
        return scroll();
    };
    let document = tab.document;
    let operation = operation_label(document.source_kind);
    let width = window().width.0;
    let compact = width <= 720.0;
    let stacked = width <= 920.0;
    let icon_only = width <= 520.0;
    let viewport_height = signal(px(0.0));
    // Like the legacy document grid, the wide preview fills the unused
    // viewport under the settings. A minimum (not a fixed height) keeps
    // the entire document scrollable in short windows. Stacked previews
    // size naturally so the second column remains reachable on phones.
    let body = view()
        .w_full()
        .flex_shrink_0()
        .min_h(move || {
            if stacked {
                px(0.0)
            } else {
                viewport_height.get()
            }
        })
        .p(px(if icon_only { 7.0 } else { 11.0 }))
        .gap(px(10.0))
        .child(
            view()
                .test_id("crypt-document-header")
                .h(px(if compact { 114.0 } else { 62.0 }))
                .min_w(px(0.0))
                .flex_shrink_0()
                .px(px(4.0))
                .py(px(2.0))
                .when(!compact, |s| s.flex_row().items_center().justify_between())
                .gap(px(18.0))
                .child(crate::ui::workspace::converter_heading(
                    palette,
                    "CRYPT-DATA WORKSPACE",
                    "crypt-file-name",
                    document.name.clone(),
                    format!("{} · 自动选择{operation}流程", document.source_kind.label()),
                ))
                .child(
                    button("导出结果", move || state.export(id))
                        .h(px(34.0))
                        .flex_shrink_0()
                        .focusable(true)
                        .when(compact, |v| v.w_full())
                        .rounded(px(12.0))
                        .px(px(11.0))
                        .gap(px(7.0))
                        .border_1()
                        .border_color(rgb(mix_border(palette, 48)))
                        .bg(rgb(palette.accent_soft))
                        .child(glyph("download", palette.accent_text, 16.0))
                        .child(
                            (!icon_only).then(|| label("导出结果", 9.0, 750, palette.accent_text)),
                        )
                        .disabled_style(|style| style.opacity(0.38))
                        .test_id("crypt-export")
                        .disabled(move || {
                            state.busy() || state.tab(id).is_none_or(|tab| tab.dirty())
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
                .test_id("crypt-main")
                .grid()
                .min_w(px(0.0))
                .grid_template_columns(if stacked {
                    "minmax(0px, 1fr)"
                } else {
                    "minmax(0px, 1.18fr) minmax(280px, 0.82fr)"
                })
                .gap(px(9.0))
                .child(dynamic(move || {
                    state.tab(id).map(|tab| flow(palette, &tab, icon_only))
                }))
                .child(settings(state, palette, id, operation)),
        )
        .child(dynamic(move || {
            state.tab(id).map(|tab| previews(palette, &tab, stacked))
        }));
    scroll()
        .test_id("crypt-document")
        .flex_1()
        .min_h(px(0.0))
        .when(!stacked, |viewport| {
            viewport.on_layout(move |bounds: &Bounds<Points>| {
                let height = bounds.size.height;
                if height != viewport_height.get_untracked() {
                    viewport_height.set(height);
                }
            })
        })
        .child(body)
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
                        .bg(rgb(palette.tool_surface()).alpha(0.82))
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
                                .child(label(*name, 8.0, 400, palette.faint).number_of_lines(1))
                                .child(
                                    label(value.clone(), 11.0, 700, palette.ink).number_of_lines(1),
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
            .gap(px(5.0))
            .items_center()
            .justify_center()
            .border_color(rgb(if codec {
                mix_border(palette, 34)
            } else {
                palette.border
            }))
            .bg(if codec {
                rgb(palette.accent_soft)
            } else {
                rgb(palette.strong_surface()).alpha(0.68)
            })
            .test_id("crypt-flow-step")
            .child(glyph(glyph_name, palette.accent_text, 17.0))
            .child(label(title, 10.0, 700, palette.ink).truncate())
            .child(label(summary, 7.0, 400, palette.faint).truncate())
    };
    let arrow = || {
        label(if vertical { "↓" } else { "→" }, 16.0, 400, palette.faint)
            .w(px(14.0))
            .h(px(18.0))
            .flex_shrink_0()
            .text_center()
    };
    section_card(palette)
        .test_id("crypt-flow")
        .child(panel_heading(palette, "TRANSFORM", "文件流", "swap"))
        .child(
            view()
                .test_id("crypt-flow-stages")
                .when(!vertical, |v| v.flex_row())
                .items_center()
                .gap(px(8.0))
                .mb(px(13.0))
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
                    .min_w(px(0.0))
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    .px(px(2.0))
                    .py(px(7.0))
                    .gap(px(12.0))
                    .child(
                        label(title, 8.0, 400, palette.faint)
                            .line_height(px(10.5))
                            .w(px(88.0))
                            .flex_shrink_0(),
                    )
                    .child(
                        label(value, 8.0, 400, palette.muted)
                            .line_height(px(10.5))
                            .flex_1()
                            .text_right()
                            .truncate(),
                    )
            }),
        )
}

fn settings(state: CryptWorkspace, palette: Palette, id: u64, operation: &'static str) -> View {
    let busy = move || state.busy();
    section_card(palette)
        .test_id("crypt-settings")
        .child(
            panel_heading(palette, "PARAMETERS", "转换设置", "settings")
                .test_id("crypt-settings-heading"),
        )
        .child(parameter_row(
            palette,
            "密钥",
            label("UTF-8", 7.0, 600, palette.faint).test_id("crypt-key-encoding"),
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
            .text_size(px(9.0))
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
            view()
                .test_id("crypt-presets")
                .flex_row()
                .min_w(px(0.0))
                .gap(px(6.0))
                .mb(px(11.0))
                .children([64, 128, DEFAULT_LIMIT].map(|limit| {
                    button(limit.to_string(), move || {
                        state.edit(id, |tab| tab.limit = limit)
                    })
                    .test_id("crypt-preset")
                    .focusable(true)
                    .disabled(busy)
                    .disabled_style(|s| s.opacity(0.38))
                    .flex_1()
                    .min_w(px(0.0))
                    .rounded(px(12.0))
                    .px(px(6.0))
                    .h(px(30.0))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.strong_surface()).alpha(0.76))
                    .hover(move |s| {
                        s.border_color(rgb(mix_border(palette, 54)))
                            .bg(rgb(palette.accent_soft))
                    })
                    .child(label(limit.to_string(), 8.0, 400, palette.muted))
                })),
        )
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
                        note_warning(palette),
                    )
                } else if tab.document.source.len() < tab.limit {
                    (
                        "输入小于加密范围，将按格式规则原样透传；降低范围可强制生成 CRYPT_RES。",
                        note_warning(palette),
                    )
                } else {
                    (
                        "桌面版在线程池处理大文件；密钥仅保存在当前本地标签页中。",
                        palette.faint,
                    )
                };
                label(message, 7.0, 400, color)
                    .test_id("crypt-settings-note")
                    .mx(px(2.0))
                    .mt(px(9.0))
                    .line_height(px(10.85))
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
                .h(px(12.0))
                .items_center()
                .justify_between()
                .child(label(name, 9.0, 700, palette.muted))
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
    let ink = if dirty {
        palette.accent_text
    } else {
        palette.muted
    };
    button(action.clone(), move || state.process(id))
        .test_id("crypt-process")
        .focusable(true)
        .disabled(move || state.busy())
        .disabled_style(|s| s.opacity(0.38))
        .h(px(36.0))
        .w_full()
        .gap(px(8.0))
        .px(px(6.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(rgb(if dirty {
            mix_border(palette, 54)
        } else {
            palette.border
        }))
        .bg(if dirty {
            rgb(palette.accent_soft)
        } else {
            rgb(palette.strong_surface()).alpha(0.76)
        })
        .text_color(rgb(ink))
        .hover(move |s| {
            s.border_color(rgb(mix_border(palette, 54)))
                .bg(rgb(palette.accent_soft))
                .text_color(rgb(palette.accent_text))
        })
        .child(glyph(if decrypt { "unlock" } else { "lock" }, ink, 17.0))
        .child(label(action, 9.0, 750, ink))
}

fn note_warning(palette: Palette) -> u32 {
    if palette.dark {
        0xddb56c
    } else {
        palette.warning
    }
}

const PREVIEW_MONO: &str = "ui-monospace, SFMono-Regular, Menlo, monospace";

fn previews(palette: Palette, tab: &CryptTab, stacked: bool) -> View {
    card(palette, 17.0)
        .test_id("crypt-preview")
        .min_h(px(220.0))
        .flex_shrink_0()
        .when(!stacked, |preview| preview.flex_grow(1.0))
        .bg(rgb(palette.surface).alpha(0.84))
        .p(px(13.0))
        .gap(px(13.0))
        .child(
            view()
                .test_id("crypt-preview-heading")
                .h(px(40.0))
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .gap(px(4.0))
                        .child(
                            label("BYTES", 8.0, 850, palette.accent_text)
                                .font_family(PREVIEW_MONO)
                                .line_height(px(11.0))
                                .letter_spacing(px(1.28)),
                        )
                        .child(label("数据预览", 13.0, 600, palette.ink)),
                )
                .child(
                    view()
                        .size(px(30.0))
                        .rounded(px(10.0))
                        .items_center()
                        .justify_center()
                        .bg(rgb(palette.accent_soft))
                        .child(glyph("code", palette.accent_text, 17.0)),
                ),
        )
        .child(
            // Let both stacked columns contribute their natural heights.
            // Dioxus clips the second column in its fixed 220px phone card.
            view()
                .test_id("crypt-preview-grid")
                .grid()
                .min_w(px(0.0))
                .grid_template_columns(if stacked {
                    "minmax(0px, 1fr)"
                } else {
                    "minmax(0px, 1fr) minmax(0px, 1fr)"
                })
                .gap(px(9.0))
                .child(hex_preview(
                    palette,
                    "输入",
                    tab.document.source_kind.label(),
                    &tab.document.source,
                ))
                .child(match tab.result.as_deref() {
                    Some(bytes) => hex_preview(palette, "输出", output_kind(tab), bytes),
                    None => card(palette, 12.0)
                        .test_id("crypt-preview-pending")
                        .min_h(px(150.0))
                        .border_dashed()
                        .bg(rgba(0x00000000))
                        .items_center()
                        .justify_center()
                        .p(px(14.0))
                        .gap(px(7.0))
                        .child(glyph("output", palette.accent_text, 24.0))
                        .child(label("输出待生成", 9.0, 700, palette.muted))
                        .child(
                            label(
                                "应用转换参数后可比较输入与输出字节",
                                7.0,
                                400,
                                palette.faint,
                            )
                            .text_center(),
                        ),
                }),
        )
}

fn hex_preview(palette: Palette, name: &'static str, kind: &'static str, bytes: &[u8]) -> View {
    const TOP: f32 = 13.0;
    const FRAME: f32 = 18.0;
    const MIN_HEIGHT: f32 = 92.0;
    let lines = preview_lines(bytes);
    let count = lines.len();
    let row_height = (74.0 / count.max(1) as f32).max(20.0);
    let content_height = if count == 0 {
        90.0
    } else {
        row_height * count as f32
    } + FRAME;
    let column_height = TOP + content_height;
    // Match Dioxus's 92px minimum and normal 143px shown for eight rows,
    // without growing the scroll viewport with its overflowing contents.
    let scroller_height = MIN_HEIGHT.max(column_height - 48.0);
    let rows = view()
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .child((count == 0).then(|| {
            view()
                .h(px(MIN_HEIGHT - FRAME))
                .items_center()
                .justify_center()
                .child(label("文件为空", 9.0, 400, palette.faint))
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
                .top(px(-5.0))
                .h(px(9.0))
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
                        7.0,
                        400,
                        palette.faint,
                    )
                    .truncate(),
                )
                .child(label(kind, 7.0, 400, palette.accent_text).flex_shrink_0()),
        )
        .child(
            // Paint outside Scroll so the outline stays around the viewport.
            card(palette, 12.0)
                .test_id("crypt-hex-frame")
                .w_full()
                .h(px(scroller_height))
                .mt(px(TOP))
                .overflow_hidden()
                .bg(rgb(if palette.dark {
                    palette.control
                } else {
                    palette.card
                })
                .alpha(0.86))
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
                                .min_w(px(if count == 0 { 0.0 } else { 490.0 }))
                                .flex_shrink_0()
                                .child(rows),
                        ),
                ),
        )
}

fn preview_row(palette: Palette, line: PreviewLine, height: f32) -> View {
    let lane = |value: String, color| {
        label(value, 8.0, 400, color)
            .font_family(PREVIEW_MONO)
            .line_height(px(11.6))
            .number_of_lines(1)
    };
    view()
        .test_id("crypt-hex-line")
        .w_full()
        .min_w(px(470.0))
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
                .w(px(105.0))
                .flex_shrink_0(),
        )
}

fn section_card(palette: Palette) -> View {
    card(palette, 17.0)
        .p(px(13.0))
        .bg(rgb(palette.tool_surface()).alpha(0.84))
}

fn mix_border(palette: Palette, accent: u32) -> u32 {
    crate::ui::mix(palette.border, palette.accent, accent)
}

fn eyebrow(palette: Palette, title: &'static str) -> Text {
    label(title, 9.0, 800, palette.accent_text)
        .line_height(px(11.0))
        .font_family(PREVIEW_MONO)
        .letter_spacing(px(1.44))
}

fn panel_heading(palette: Palette, kicker: &'static str, title: &'static str, name: &str) -> View {
    view()
        .h(px(39.0))
        .flex_shrink_0()
        .mb(px(13.0))
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            view()
                .gap(px(4.0))
                .child(eyebrow(palette, kicker))
                .child(label(title, 13.0, 600, palette.ink)),
        )
        .child(
            view()
                .size(px(30.0))
                .rounded(px(10.0))
                .items_center()
                .justify_center()
                .bg(rgb(palette.accent_soft))
                .child(glyph(name, palette.accent_text, 17.0)),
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
        .border_color(rgb(palette.faint))
        .bg(rgb(palette.card))
        .text_color(rgb(palette.ink))
        .text_size(px(9.0))
        .font_weight(FontWeight(700))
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

fn primary(
    palette: Palette,
    title: impl Into<String>,
    name: &str,
    action: impl Fn() + 'static,
) -> View {
    let title = title.into();
    button(title.clone(), action)
        .focusable(true)
        .h(px(38.0))
        .rounded(px(12.0))
        .px(px(16.0))
        .gap(px(9.0))
        .border_1()
        .border_color(rgb(palette.accent).alpha(0.62))
        .bg(rgb(if palette.dark { 0x6cf8e6 } else { 0x33ccbb }))
        .child(glyph(name, 0x071b24, 17.0))
        .child(label(title, 10.0, 800, 0x071b24))
}

fn glyph(name: &str, color: u32, size: f32) -> Svg {
    icon(glyph_path(name), color, size)
}

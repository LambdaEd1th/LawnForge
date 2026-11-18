use std::sync::Arc;

use crypt_data::DEFAULT_LIMIT;
use dioxus::prelude::*;
use dioxus_html::{FileData, HasFileData};
use toolkit_ui::{DropIndicator, InlineNotice, ToolPage, WorkspaceCard, push_application_log};

use crate::{
    model::{
        CryptTab, PreviewLine, SourceKind, format_bytes, glyph_path, operation_label, output_kind,
        preview_lines,
    },
    platform,
};

const CRYPT_DATA_PAGE_CSS: Asset = asset!("/assets/crypt-data/page.css");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum StatusTone {
    #[default]
    Neutral,
    Success,
    Warning,
    Error,
}

impl StatusTone {
    const fn class(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct AppStatus {
    message: String,
    tone: StatusTone,
}

impl AppStatus {
    fn new(message: impl Into<String>, tone: StatusTone) -> Self {
        Self {
            message: message.into(),
            tone,
        }
    }
}

#[component]
pub fn CryptDataPage() -> Element {
    let tabs = use_signal(Vec::<CryptTab>::new);
    let mut active_tab_id = use_signal(|| None::<u64>);
    let next_tab_id = use_signal(|| 1_u64);
    let busy = use_signal(|| false);
    let mut dragging = use_signal(|| false);
    let mut status = use_signal(AppStatus::default);

    toolkit_ui::use_tool_open(toolkit_ui::ToolKind::CryptData, busy, move |files| {
        let files = files
            .into_iter()
            .map(toolkit_ui::ToolFile::into_file_data)
            .collect();
        load_files(files, tabs, active_tab_id, next_tab_id, busy, status);
    });
    let tabs_snapshot = tabs();
    let active_id = active_tab_id();
    let active_tab = active_id
        .and_then(|id| tabs_snapshot.iter().find(|tab| tab.id == id))
        .cloned();
    let status_snapshot = status();

    rsx! {
        document::Stylesheet { href: CRYPT_DATA_PAGE_CSS }
        div {
            class: if dragging() { "crypt-page-host is-dragging" } else { "crypt-page-host" },
            ondragenter: move |event| {
                event.prevent_default();
                if !event.files().is_empty() { dragging.set(true); }
            },
            ondragover: move |event| {
                event.prevent_default();
                if !event.files().is_empty() { dragging.set(true); }
            },
            ondragleave: move |_| dragging.set(false),
            ondrop: move |event| {
                event.prevent_default();
                dragging.set(false);
                let files = event.files();
                if !files.is_empty() {
                    load_files(files, tabs, active_tab_id, next_tab_id, busy, status);
                }
            },
            ToolPage {
                namespace: "crypt-data",
                class: if tabs_snapshot.is_empty() { "crypt-page is-empty" } else { "crypt-page" },
                if !tabs_snapshot.is_empty() {
                    TabStrip {
                        tabs: tabs_snapshot.clone(),
                        active_tab_id: active_id,
                        busy: busy(),
                        on_activate: move |id| {
                            active_tab_id.set(Some(id));
                            status.set(AppStatus::default());
                        },
                        on_close: move |id| close_tab(tabs, active_tab_id, id, status),
                        on_files: move |files| load_files(files, tabs, active_tab_id, next_tab_id, busy, status),
                    }
                }
                WorkspaceCard { class: "crypt-workspace-card", aria_label: "Crypt-Data",
                    if let Some(tab) = active_tab {
                        DocumentWorkspace { tab, tabs, busy, status }
                    } else {
                        EmptyWorkspace {
                            busy: busy(),
                            on_files: move |files| load_files(files, tabs, active_tab_id, next_tab_id, busy, status),
                        }
                    }
                    if !status_snapshot.message.is_empty() {
                        InlineNotice {
                            class: "crypt-status",
                            tone: status_snapshot.tone.class().to_string(),
                            "{status_snapshot.message}"
                        }
                    }
                    if dragging() {
                        DropIndicator { title: "松开以打开原始文件或 .cdat" }
                    }
                    if busy() {
                        div { class: "crypt-busy", role: "status",
                            span {}
                            "正在处理 Crypt-Data…"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn TabStrip(
    tabs: Vec<CryptTab>,
    active_tab_id: Option<u64>,
    busy: bool,
    on_activate: EventHandler<u64>,
    on_close: EventHandler<u64>,
    on_files: EventHandler<Vec<FileData>>,
) -> Element {
    rsx! {
        nav { class: "crypt-tab-strip ui-document-tab-strip",
            div { class: "crypt-tab-list ui-document-tab-list", role: "tablist", aria_label: "打开的 Crypt-Data 文件",
                for tab in tabs {
                    div {
                        key: "{tab.id}",
                        class: if Some(tab.id) == active_tab_id { "crypt-tab ui-document-tab is-active" } else { "crypt-tab ui-document-tab" },
                        button {
                            class: "crypt-tab-select ui-document-tab-label",
                            role: "tab",
                            aria_selected: Some(tab.id) == active_tab_id,
                            title: "{tab.document.name}",
                            disabled: busy,
                            onclick: move |_| on_activate.call(tab.id),
                            span { class: "crypt-tab-dot ui-document-tab-dot" }
                            span { class: "crypt-tab-name ui-document-tab-name", "{tab.document.name}" }
                            if tab.dirty() { span { class: "crypt-tab-unsaved", title: "转换参数尚未应用" } }
                        }
                        button {
                            class: "crypt-tab-close ui-document-tab-close",
                            title: "关闭 {tab.document.name}",
                            aria_label: "关闭 {tab.document.name}",
                            disabled: busy,
                            onclick: move |_| on_close.call(tab.id),
                            Glyph { name: "close" }
                        }
                    }
                }
                label {
                    class: if busy { "crypt-tab-add ui-document-new-tab is-disabled" } else { "crypt-tab-add ui-document-new-tab" },
                    title: "添加文件",
                    aria_label: "添加文件",
                    Glyph { name: "add" }
                    input {
                        class: "crypt-file-input",
                        r#type: "file",
                        multiple: true,
                        disabled: busy,
                        onchange: move |event| {
                            let files = event.files();
                            if !files.is_empty() { on_files.call(files); }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn EmptyWorkspace(busy: bool, on_files: EventHandler<Vec<FileData>>) -> Element {
    rsx! {
        section { class: "crypt-empty",
            div { class: "crypt-empty-visual", aria_hidden: "true",
                span { class: "crypt-empty-file", Glyph { name: "file" } }
                i { class: "crypt-empty-arrow", "→" }
                span { class: "crypt-empty-codec", Glyph { name: "key" } }
                i { class: "crypt-empty-arrow", "→" }
                span { class: "crypt-empty-file is-wrapped", Glyph { name: "lock" } }
            }
            span { class: "crypt-eyebrow", "CRYPT-DATA WORKSPACE" }
            h2 { "加密或解密 PopCap Crypt-Data" }
            p { "打开任意原始文件可生成 .cdat；打开带 CRYPT_RES 头部的文件会自动切换为解密流程。" }
            label { class: if busy { "crypt-primary is-disabled" } else { "crypt-primary" },
                Glyph { name: "open" }
                "选择文件"
                input {
                    class: "crypt-file-input",
                    r#type: "file",
                    multiple: true,
                    disabled: busy,
                    onchange: move |event| {
                        let files = event.files();
                        if !files.is_empty() { on_files.call(files); }
                    }
                }
            }
            small { "支持任意原始文件、.cdat、多文件标签页与拖拽打开" }
        }
    }
}

#[component]
fn DocumentWorkspace(
    tab: CryptTab,
    tabs: Signal<Vec<CryptTab>>,
    busy: Signal<bool>,
    status: Signal<AppStatus>,
) -> Element {
    let dirty = tab.dirty();
    let result_size = tab
        .result
        .as_ref()
        .map_or_else(|| "待处理".to_string(), |bytes| format_bytes(bytes.len()));
    let output_kind = output_kind(&tab);
    let operation = operation_label(tab.document.source_kind);
    let tab_for_process = tab.clone();
    let tab_for_export = tab.clone();
    rsx! {
        div { class: "crypt-document",
            header { class: "crypt-document-header",
                div {
                    span { class: "crypt-eyebrow", "CRYPT-DATA WORKSPACE" }
                    h2 { "{tab.document.name}" }
                    p { "{tab.document.source_kind.label()} · 自动选择{operation}流程" }
                }
                div { class: "crypt-header-actions",
                    button {
                        class: "crypt-action primary",
                        title: if dirty { "请先应用转换参数" } else { "导出转换结果" },
                        disabled: busy() || dirty,
                        onclick: move |_| export_result(tab_for_export.clone(), status),
                        Glyph { name: "download" }
                        "导出结果"
                    }
                }
            }

            div { class: "crypt-summary-grid",
                SummaryCard { glyph: "file", label: "输入大小", value: format_bytes(tab.document.source.len()) }
                SummaryCard { glyph: "output", label: "输出大小", value: result_size }
                SummaryCard { glyph: "type", label: "输入类型", value: tab.document.source_kind.label().to_string() }
                SummaryCard { glyph: "limit", label: "加密范围", value: format!("{} bytes", tab.limit) }
            }

            div { class: "crypt-main-grid",
                FlowCard { tab: tab.clone() }
                SettingsCard {
                    key: "settings-{tab.id}",
                    tab: tab_for_process,
                    tabs,
                    busy,
                    status,
                }
                PreviewCard {
                    source: tab.document.source.clone(),
                    result: tab.result.clone(),
                    source_label: tab.document.source_kind.label(),
                    result_label: output_kind,
                }
            }
        }
    }
}

#[component]
fn SummaryCard(glyph: &'static str, label: &'static str, value: String) -> Element {
    rsx! {
        article { class: "crypt-summary-card",
            span { Glyph { name: glyph } }
            div { small { "{label}" } strong { "{value}" } }
        }
    }
}

#[component]
fn FlowCard(tab: CryptTab) -> Element {
    let output = output_kind(&tab);
    let declared = tab
        .document
        .declared_raw_size
        .map_or_else(|| "—".to_string(), format_bytes);
    rsx! {
        section { class: "crypt-card crypt-flow-card",
            PanelHeading { eyebrow: "TRANSFORM", title: "文件流", glyph: "swap" }
            div { class: "crypt-flow",
                div { span { Glyph { name: "file" } } strong { "{tab.document.source_kind.label()}" } small { "{format_bytes(tab.document.source.len())}" } }
                i { "→" }
                div { class: "is-codec", span { Glyph { name: "key" } } strong { "XOR" } small { "前 {tab.limit} bytes" } }
                i { "→" }
                div { span { Glyph { name: "output" } } strong { "{output}" } small { "{tab.output_name()}" } }
            }
            dl { class: "crypt-file-pair",
                div { dt { "输入文件" } dd { "{tab.document.name}" } }
                div { dt { "输出文件" } dd { "{tab.output_name()}" } }
                div { dt { "声明原始大小" } dd { "{declared}" } }
                div { dt { "格式头部" } dd { if tab.document.source_kind == SourceKind::Wrapped { "CRYPT_RES\\n\\0" } else { "无" } } }
            }
        }
    }
}

#[component]
fn SettingsCard(
    tab: CryptTab,
    tabs: Signal<Vec<CryptTab>>,
    busy: Signal<bool>,
    status: Signal<AppStatus>,
) -> Element {
    let dirty = tab.dirty();
    let operation = operation_label(tab.document.source_kind);
    rsx! {
        section { class: "crypt-card crypt-settings-card",
            PanelHeading { eyebrow: "PARAMETERS", title: "转换设置", glyph: "settings" }
            label { class: "crypt-field",
                span { "密钥" small { "UTF-8" } }
                input {
                    r#type: "password",
                    value: "{tab.key}",
                    disabled: busy(),
                    autocomplete: "off",
                    oninput: move |event| update_settings(tab.id, tabs, Some(event.value()), None),
                }
            }
            label { class: "crypt-field",
                span { "加密范围" output { "{tab.limit} bytes" } }
                input {
                    r#type: "number",
                    min: "0",
                    step: "1",
                    value: "{tab.limit}",
                    disabled: busy(),
                    oninput: move |event| update_limit(tab.id, tabs, status, &event.value()),
                }
            }
            div { class: "crypt-presets",
                button { disabled: busy(), onclick: move |_| update_settings(tab.id, tabs, None, Some(64)), "64" }
                button { disabled: busy(), onclick: move |_| update_settings(tab.id, tabs, None, Some(128)), "128" }
                button { disabled: busy(), onclick: move |_| update_settings(tab.id, tabs, None, Some(DEFAULT_LIMIT)), "256" }
            }
            button {
                class: if dirty { "crypt-rebuild is-dirty" } else { "crypt-rebuild" },
                disabled: busy(),
                onclick: move |_| process_tab(tab.clone(), tabs, busy, status),
                Glyph { name: if tab.document.source_kind == SourceKind::Wrapped { "unlock" } else { "lock" } }
                if tab.result.is_none() {
                    "开始{operation}"
                } else if dirty {
                    "应用并重新{operation}"
                } else {
                    "重新{operation}"
                }
            }
            if tab.document.source_kind == SourceKind::Wrapped {
                p { class: "crypt-setting-note warning", "Crypt-Data 没有密钥校验码；错误密钥仍会产生输出，请结合文件内容确认。" }
            } else if tab.document.source.len() < tab.limit {
                p { class: "crypt-setting-note warning", "输入小于加密范围，将按格式规则原样透传；降低范围可强制生成 CRYPT_RES。" }
            } else {
                p { class: "crypt-setting-note", "桌面版在线程池处理大文件；密钥仅保存在当前本地标签页中。" }
            }
        }
    }
}

#[component]
fn PreviewCard(
    source: Arc<[u8]>,
    result: Option<Arc<[u8]>>,
    source_label: &'static str,
    result_label: &'static str,
) -> Element {
    let source_lines = preview_lines(&source);
    let result_lines = result.as_deref().map(preview_lines);
    rsx! {
        section { class: "crypt-card crypt-preview-card",
            PanelHeading { eyebrow: "BYTES", title: "数据预览", glyph: "code" }
            div { class: "crypt-preview-grid",
                HexPreview { label: "输入", kind: source_label, total: source.len(), lines: source_lines }
                if let Some(lines) = result_lines {
                    HexPreview { label: "输出", kind: result_label, total: result.as_ref().map_or(0, |bytes| bytes.len()), lines }
                } else {
                    div { class: "crypt-preview-pending",
                        Glyph { name: "output" }
                        strong { "输出待生成" }
                        small { "应用转换参数后可比较输入与输出字节" }
                    }
                }
            }
        }
    }
}

#[component]
fn HexPreview(
    label: &'static str,
    kind: &'static str,
    total: usize,
    lines: Vec<PreviewLine>,
) -> Element {
    rsx! {
        div { class: "crypt-preview-column",
            div { class: "crypt-preview-meta", span { "{label} · 前 {total.min(128)} / {total} 字节" } span { "{kind}" } }
            div { class: "crypt-hex", role: "region", aria_label: "{label}十六进制预览",
                for line in lines {
                    div { class: "crypt-hex-line",
                        code { class: "offset", "{line.offset}" }
                        code { class: "bytes", "{line.bytes}" }
                        code { class: "ascii", "{line.ascii}" }
                    }
                }
                if total == 0 { div { class: "crypt-hex-empty", "文件为空" } }
            }
        }
    }
}

#[component]
fn PanelHeading(eyebrow: &'static str, title: &'static str, glyph: &'static str) -> Element {
    rsx! {
        div { class: "crypt-panel-heading",
            div { span { class: "crypt-eyebrow", "{eyebrow}" } h3 { "{title}" } }
            span { Glyph { name: glyph } }
        }
    }
}

fn load_files(
    files: Vec<FileData>,
    mut tabs: Signal<Vec<CryptTab>>,
    mut active_tab_id: Signal<Option<u64>>,
    mut next_tab_id: Signal<u64>,
    mut busy: Signal<bool>,
    mut status: Signal<AppStatus>,
) {
    if files.is_empty() || busy() {
        return;
    }
    let pending = files
        .into_iter()
        .map(|file| {
            let id = next_tab_id();
            next_tab_id.set(id.wrapping_add(1).max(1));
            (id, file)
        })
        .collect::<Vec<_>>();
    let count = pending.len();
    busy.set(true);
    status.set(AppStatus::new(
        format!("正在读取并分析 {count} 个文件…"),
        StatusTone::Neutral,
    ));
    spawn(async move {
        let mut opened = Vec::new();
        let mut errors = Vec::new();
        for (id, file) in pending {
            let name = file.name();
            match file.read_bytes().await {
                Ok(bytes) => {
                    let tab = CryptTab::new(id, name.clone(), bytes.to_vec());
                    push_application_log(
                        "CRYPT-DATA",
                        "INFO",
                        "OPEN",
                        format!("Opened {name} ({})", tab.document.source_kind.label()),
                    );
                    opened.push(tab);
                }
                Err(error) => {
                    push_application_log(
                        "CRYPT-DATA",
                        "ERROR",
                        "OPEN",
                        format!("Open {name} failed: {error}"),
                    );
                    errors.push(format!("{name}：无法读取文件：{error}"));
                }
            }
        }
        busy.set(false);
        if let Some(last) = opened.last() {
            active_tab_id.set(Some(last.id));
        }
        let opened_count = opened.len();
        tabs.write().extend(opened);
        status.set(if errors.is_empty() {
            AppStatus::new(
                format!("已打开 {opened_count} 个文件。"),
                StatusTone::Success,
            )
        } else if opened_count == 0 {
            AppStatus::new(errors.join("；"), StatusTone::Error)
        } else {
            AppStatus::new(
                format!("已打开 {opened_count} 个文件；{} 个失败。", errors.len()),
                StatusTone::Warning,
            )
        });
    });
}

fn close_tab(
    mut tabs: Signal<Vec<CryptTab>>,
    mut active_tab_id: Signal<Option<u64>>,
    id: u64,
    mut status: Signal<AppStatus>,
) {
    let mut tabs_write = tabs.write();
    let Some(index) = tabs_write.iter().position(|tab| tab.id == id) else {
        return;
    };
    let was_active = active_tab_id() == Some(id);
    tabs_write.remove(index);
    if was_active {
        let next = index.min(tabs_write.len().saturating_sub(1));
        active_tab_id.set(tabs_write.get(next).map(|tab| tab.id));
    }
    drop(tabs_write);
    status.set(AppStatus::default());
}

fn update_settings(
    tab_id: u64,
    mut tabs: Signal<Vec<CryptTab>>,
    key: Option<String>,
    limit: Option<usize>,
) {
    if let Some(tab) = tabs.write().iter_mut().find(|tab| tab.id == tab_id) {
        if let Some(key) = key {
            tab.key = key;
        }
        if let Some(limit) = limit {
            tab.limit = limit;
        }
    }
}

fn update_limit(
    tab_id: u64,
    tabs: Signal<Vec<CryptTab>>,
    mut status: Signal<AppStatus>,
    value: &str,
) {
    match value.parse::<usize>() {
        Ok(limit) => {
            update_settings(tab_id, tabs, None, Some(limit));
            status.set(AppStatus::default());
        }
        Err(_) => status.set(AppStatus::new(
            "加密范围必须是非负整数。",
            StatusTone::Error,
        )),
    }
}

fn process_tab(
    tab: CryptTab,
    mut tabs: Signal<Vec<CryptTab>>,
    mut busy: Signal<bool>,
    mut status: Signal<AppStatus>,
) {
    if busy() {
        return;
    }
    let id = tab.id;
    let operation = operation_label(tab.document.source_kind);
    let key_snapshot = tab.key.clone();
    let limit = tab.limit;
    let source_len = tab.document.source.len();
    let source_kind = tab.document.source_kind;
    let name = tab.document.name.clone();
    busy.set(true);
    status.set(AppStatus::new(
        format!("正在{operation} {name}…"),
        StatusTone::Neutral,
    ));
    spawn(async move {
        let result = tab.transform().await;
        busy.set(false);
        match result {
            Ok(bytes) => {
                let output_size = bytes.len();
                if let Some(current) = tabs.write().iter_mut().find(|tab| tab.id == id) {
                    current.set_result(bytes, key_snapshot, limit);
                }
                push_application_log(
                    "CRYPT-DATA",
                    "INFO",
                    if source_kind == SourceKind::Wrapped {
                        "DECRYPT"
                    } else {
                        "ENCRYPT"
                    },
                    format!("Processed {name} ({source_len} -> {output_size} bytes)"),
                );
                status.set(if source_kind == SourceKind::Raw && source_len < limit {
                    AppStatus::new(
                        "输入小于加密范围，已按格式规则原样透传。",
                        StatusTone::Warning,
                    )
                } else {
                    AppStatus::new(
                        format!("{operation}完成，可以导出结果。"),
                        StatusTone::Success,
                    )
                });
            }
            Err(error) => {
                push_application_log(
                    "CRYPT-DATA",
                    "ERROR",
                    if source_kind == SourceKind::Wrapped {
                        "DECRYPT"
                    } else {
                        "ENCRYPT"
                    },
                    format!("Process {name} failed: {error}"),
                );
                status.set(AppStatus::new(
                    format!("{operation}失败：{error}"),
                    StatusTone::Error,
                ));
            }
        }
    });
}

fn export_result(tab: CryptTab, mut status: Signal<AppStatus>) {
    let Some(result) = tab.result.clone() else {
        return;
    };
    let name = tab.output_name();
    let source_kind = tab.document.source_kind;
    spawn(async move {
        let (filter, extensions) = if source_kind == SourceKind::Raw {
            ("Crypt-Data 文件", vec!["cdat"])
        } else {
            ("解密文件", Vec::new())
        };
        match platform::save_bytes(&name, filter, &extensions, &result).await {
            Ok(true) => {
                push_application_log("CRYPT-DATA", "INFO", "EXPORT", format!("Exported {name}"));
                status.set(AppStatus::new(
                    format!("已导出 {name}。"),
                    StatusTone::Success,
                ));
            }
            Ok(false) => {}
            Err(error) => {
                push_application_log(
                    "CRYPT-DATA",
                    "ERROR",
                    "EXPORT",
                    format!("Export {name} failed: {error}"),
                );
                status.set(AppStatus::new(error, StatusTone::Error));
            }
        }
    });
}

#[component]
fn Glyph(#[props(into)] name: String) -> Element {
    let path = glyph_path(&name);
    rsx! {
        svg { class: "crypt-glyph", view_box: "0 0 24 24",
            path { d: path, fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round" }
        }
    }
}

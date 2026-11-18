use dioxus::prelude::*;
use dioxus_html::{FileData, HasFileData};
use particle_codec::{Particles, ParticlesEmitter, ParticlesVersion, trail::Trail};
use toolkit_ui::{
    DropIndicator, InlineNotice, Select, SelectOption, ToolPage, WorkspaceCard,
    push_application_log,
};

use crate::{model::*, platform};

const PARTICLE_PAGE_CSS: Asset = asset!("/assets/particle/page.css");

#[derive(Clone)]
struct ParticleTab {
    id: u64,
    name: String,
    source_size: usize,
    document: ParticleDocument,
    applied_xml: String,
    draft_xml: String,
    dirty: bool,
    selected_emitter: usize,
}

impl PartialEq for ParticleTab {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.name == other.name
            && self.source_size == other.source_size
            && self.applied_xml == other.applied_xml
            && self.draft_xml == other.draft_xml
            && self.dirty == other.dirty
            && self.selected_emitter == other.selected_emitter
    }
}

impl ParticleTab {
    fn new(
        id: u64,
        name: String,
        source_size: usize,
        document: ParticleDocument,
        dirty: bool,
    ) -> Result<Self, String> {
        let xml = document.normalized_xml()?;
        Ok(Self {
            id,
            name,
            source_size,
            document,
            applied_xml: xml.clone(),
            draft_xml: xml,
            dirty,
            selected_emitter: 0,
        })
    }

    fn draft_changed(&self) -> bool {
        self.draft_xml != self.applied_xml
    }

    fn unsaved(&self) -> bool {
        self.dirty || self.draft_changed()
    }
}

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

#[derive(Clone, Copy, PartialEq)]
struct WorkspaceSignals {
    tabs: Signal<Vec<ParticleTab>>,
    active_tab_id: Signal<Option<u64>>,
    next_tab_id: Signal<u64>,
    busy: Signal<bool>,
    status: Signal<AppStatus>,
}

#[component]
pub fn ParticlePage() -> Element {
    let tabs = use_signal(Vec::<ParticleTab>::new);
    let mut active_tab_id = use_signal(|| None::<u64>);
    let next_tab_id = use_signal(|| 1_u64);
    let busy = use_signal(|| false);
    let mut dragging = use_signal(|| false);
    let mut status = use_signal(AppStatus::default);
    let signals = WorkspaceSignals {
        tabs,
        active_tab_id,
        next_tab_id,
        busy,
        status,
    };
    toolkit_ui::use_tool_open(toolkit_ui::ToolKind::Particle, busy, move |files| {
        let files = files
            .into_iter()
            .map(toolkit_ui::ToolFile::into_file_data)
            .collect();
        open_files(files, signals);
    });
    let tabs_snapshot = tabs();
    let active_id = active_tab_id();
    let active_tab = active_id
        .and_then(|id| tabs_snapshot.iter().find(|tab| tab.id == id))
        .cloned();
    let status_snapshot = status();

    rsx! {
        document::Stylesheet { href: PARTICLE_PAGE_CSS }
        div {
            class: if dragging() { "particle-page-host is-dragging" } else { "particle-page-host" },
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
                if !files.is_empty() { open_files(files, signals); }
            },
            ToolPage {
                namespace: "particle",
                class: if tabs_snapshot.is_empty() { "particle-page is-empty" } else { "particle-page" },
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
                        on_files: move |files| open_files(files, signals),
                    }
                }
                WorkspaceCard { class: "particle-workspace-card", aria_label: "Particle Editor",
                    if let Some(tab) = active_tab {
                        DocumentWorkspace { tab, signals }
                    } else {
                        EmptyWorkspace {
                            busy: busy(),
                            on_files: move |files| open_files(files, signals),
                            on_new_particle: move |_| create_particle(signals),
                            on_new_trail: move |_| create_trail(signals),
                        }
                    }
                    if !status_snapshot.message.is_empty() {
                        InlineNotice {
                            class: "particle-status",
                            tone: status_snapshot.tone.class().to_string(),
                            "{status_snapshot.message}"
                        }
                    }
                    if dragging() {
                        DropIndicator { title: "松开以打开 Particle、Trail 或 XML" }
                    }
                    if busy() {
                        div { class: "particle-busy", role: "status",
                            span {}
                            "正在处理 Particle…"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn TabStrip(
    tabs: Vec<ParticleTab>,
    active_tab_id: Option<u64>,
    busy: bool,
    on_activate: EventHandler<u64>,
    on_close: EventHandler<u64>,
    on_files: EventHandler<Vec<FileData>>,
) -> Element {
    rsx! {
        nav { class: "particle-tab-strip ui-document-tab-strip",
            div { class: "particle-tab-list ui-document-tab-list", role: "tablist", aria_label: "打开的 Particle 文件",
                for tab in tabs {
                    div {
                        key: "{tab.id}",
                        class: if Some(tab.id) == active_tab_id { "particle-tab ui-document-tab is-active" } else { "particle-tab ui-document-tab" },
                        button {
                            class: "particle-tab-select ui-document-tab-label",
                            role: "tab",
                            aria_selected: Some(tab.id) == active_tab_id,
                            title: "{tab.name}",
                            disabled: busy,
                            onclick: move |_| on_activate.call(tab.id),
                            span { class: "particle-tab-dot ui-document-tab-dot" }
                            span { class: "particle-tab-name ui-document-tab-name", "{tab.name}" }
                            if tab.unsaved() { span { class: "particle-tab-unsaved", title: "存在未导出的更改" } }
                        }
                        button {
                            class: "particle-tab-close ui-document-tab-close",
                            title: "关闭 {tab.name}",
                            aria_label: "关闭 {tab.name}",
                            disabled: busy,
                            onclick: move |_| on_close.call(tab.id),
                            Glyph { name: "close" }
                        }
                    }
                }
                label {
                    class: if busy { "particle-tab-add ui-document-new-tab is-disabled" } else { "particle-tab-add ui-document-new-tab" },
                    title: "添加文件",
                    aria_label: "添加文件",
                    Glyph { name: "add" }
                    input {
                        class: "particle-file-input",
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
fn EmptyWorkspace(
    busy: bool,
    on_files: EventHandler<Vec<FileData>>,
    on_new_particle: EventHandler<MouseEvent>,
    on_new_trail: EventHandler<MouseEvent>,
) -> Element {
    rsx! {
        section { class: "particle-empty",
            div { class: "particle-empty-visual", aria_hidden: "true",
                span { class: "particle-empty-orbit orbit-a" }
                span { class: "particle-empty-orbit orbit-b" }
                span { class: "particle-empty-core" }
                span { class: "particle-empty-dot dot-a" }
                span { class: "particle-empty-dot dot-b" }
                span { class: "particle-empty-dot dot-c" }
            }
            span { class: "particle-eyebrow", "PARTICLE WORKSPACE" }
            h2 { "编辑 PopCap Particle 与 Trail" }
            p { "打开 compiled 或 XML，检查发射器和轨道，在源视图中编辑全部属性，再导出目标平台格式。" }
            div { class: "particle-empty-actions",
                label { class: if busy { "particle-primary is-disabled" } else { "particle-primary" },
                    Glyph { name: "open" }
                    "选择文件"
                    input {
                        class: "particle-file-input",
                        r#type: "file",
                        multiple: true,
                        disabled: busy,
                        onchange: move |event| {
                            let files = event.files();
                            if !files.is_empty() { on_files.call(files); }
                        }
                    }
                }
                button { class: "particle-secondary", disabled: busy, onclick: move |event| on_new_particle.call(event), "新建 Particle" }
                button { class: "particle-secondary", disabled: busy, onclick: move |event| on_new_trail.call(event), "新建 Trail" }
            }
            small { "支持 PC、32/64 位移动端 compiled，以及 Particle/Trail XML" }
        }
    }
}

#[component]
fn DocumentWorkspace(tab: ParticleTab, signals: WorkspaceSignals) -> Element {
    let draft_changed = tab.draft_changed();
    let tab_for_xml = tab.clone();
    let tab_for_binary = tab.clone();
    let source_label = if tab.source_size == 0 {
        "新建文档".to_string()
    } else {
        format!("源文件 {}", format_bytes(tab.source_size))
    };
    let summary = document_summary(&tab.document);

    rsx! {
        div { class: "particle-document",
            header { class: "particle-document-header",
                div { class: "particle-document-title",
                    span { class: "particle-kind-badge", "{tab.document.kind_label()}" }
                    div {
                        h2 { "{tab.name}" }
                        p { "{source_label} · {summary.subtitle}" }
                    }
                }
                div { class: "particle-header-actions",
                    button {
                        class: "particle-action",
                        disabled: (signals.busy)() || draft_changed,
                        title: if draft_changed { "请先应用 XML 更改" } else { "导出 XML" },
                        onclick: move |_| export_xml(tab_for_xml.clone(), signals.tabs, signals.status),
                        Glyph { name: "code" }
                        "XML"
                    }
                    button {
                        class: "particle-action primary",
                        disabled: (signals.busy)() || draft_changed,
                        title: if draft_changed { "请先应用 XML 更改" } else { "导出 compiled" },
                        onclick: move |_| export_binary(tab_for_binary.clone(), signals.tabs, signals.status),
                        Glyph { name: "download" }
                        "Compiled"
                    }
                }
            }

            div { class: "particle-summary-grid",
                SummaryCard { glyph: "emitters", label: summary.primary_label, value: summary.primary_value }
                SummaryCard { glyph: "track", label: "轨道节点", value: summary.track_nodes.to_string() }
                SummaryCard { glyph: "image", label: "图像引用", value: summary.images.to_string() }
                SummaryCard { glyph: "format", label: "输出布局", value: summary.format_label }
            }

            match tab.document.clone() {
                ParticleDocument::Particle { particles, version } => rsx! {
                    ParticleWorkspace {
                        tab_id: tab.id,
                        particles,
                        version,
                        selected_emitter: tab.selected_emitter,
                        signals,
                    }
                },
                ParticleDocument::Trail(_) => rsx! {
                    TrailWorkspace { tab: tab.clone() }
                },
            }

            XmlEditor {
                tab_id: tab.id,
                draft: tab.draft_xml,
                changed: draft_changed,
                busy: (signals.busy)(),
                signals,
            }
        }
    }
}

#[component]
fn SummaryCard(glyph: &'static str, label: &'static str, value: String) -> Element {
    rsx! {
        article { class: "particle-summary-card",
            span { Glyph { name: glyph } }
            div { small { "{label}" } strong { "{value}" } }
        }
    }
}

#[component]
fn ParticleWorkspace(
    tab_id: u64,
    particles: Particles,
    version: ParticlesVersion,
    selected_emitter: usize,
    signals: WorkspaceSignals,
) -> Element {
    let selected = particles.emitters.get(selected_emitter).cloned();
    rsx! {
        div { class: "particle-main-grid",
            section { class: "particle-card particle-emitter-card",
                PanelHeading { eyebrow: "STRUCTURE", title: "发射器", glyph: "emitters" }
                div { class: "particle-emitter-tools",
                    span { "{particles.emitters.len()} items" }
                    div {
                        button { title: "添加空发射器", onclick: move |_| add_emitter(tab_id, signals), Glyph { name: "add" } }
                        button { title: "删除当前发射器", disabled: particles.emitters.is_empty(), onclick: move |_| remove_emitter(tab_id, signals), Glyph { name: "trash" } }
                    }
                }
                div { class: "particle-emitter-list",
                    for (index, emitter) in particles.emitters.iter().enumerate() {
                        button {
                            key: "{index}",
                            class: if index == selected_emitter { "particle-emitter-row is-active" } else { "particle-emitter-row" },
                            onclick: move |_| select_emitter(tab_id, index, signals.tabs),
                            span { class: "particle-emitter-index", "{index + 1}" }
                            div {
                                strong { "{emitter_name(emitter, index)}" }
                                small { "{emitter_image_label(emitter)}" }
                            }
                            span { "{emitter_track_count(emitter)}" }
                        }
                    }
                    if particles.emitters.is_empty() {
                        div { class: "particle-list-empty", "当前文档没有发射器" }
                    }
                }
                label { class: "particle-version-field",
                    span { "Compiled 输出布局" }
                    Select {
                        value: version_code(version).to_string(),
                        onchange: move |value: String| set_version(tab_id, &value, signals),
                        options: vec![
                            SelectOption::new("pc", "PC · 32-bit"),
                            SelectOption::new("phone32", "Mobile · 32-bit"),
                            SelectOption::new("phone64", "Mobile · 64-bit"),
                        ],
                    }
                }
            }

            section { class: "particle-card particle-inspector-card",
                if let Some(emitter) = selected {
                    PanelHeading { eyebrow: "EMITTER", title: emitter_name(&emitter, selected_emitter), glyph: "spark" }
                    dl { class: "particle-property-grid",
                        Property { label: "Image", value: emitter.image.clone().or(emitter.image_path.clone()).unwrap_or_else(|| "—".to_string()) }
                        Property { label: "Frames", value: emitter.image_frames.unwrap_or(1).to_string() }
                        Property { label: "Emitter type", value: emitter.emitter_type.unwrap_or(1).to_string() }
                        Property { label: "Flags", value: format!("0x{:08X}", emitter.particle_flags) }
                        Property { label: "Fields", value: emitter.field.as_ref().map_or(0, Vec::len).to_string() }
                        Property { label: "System fields", value: emitter.system_field.as_ref().map_or(0, Vec::len).to_string() }
                    }
                    div { class: "particle-track-heading",
                        span { "ACTIVE TRACKS" }
                        b { "{emitter_track_count(&emitter)}" }
                    }
                    div { class: "particle-track-list",
                        for track in emitter_tracks(&emitter) {
                            div { class: "particle-track-row",
                                div { strong { "{track.name}" } small { "{track.preview}" } }
                                span { "{track.nodes}" }
                            }
                        }
                        if emitter_track_count(&emitter) == 0 {
                            div { class: "particle-list-empty", "该发射器没有轨道节点" }
                        }
                    }
                } else {
                    div { class: "particle-inspector-empty",
                        Glyph { name: "emitters" }
                        strong { "选择或添加发射器" }
                        p { "完整属性可在下方 XML 源视图中编辑。" }
                    }
                }
            }
        }
    }
}

#[component]
fn TrailWorkspace(tab: ParticleTab) -> Element {
    let ParticleDocument::Trail(trail) = tab.document else {
        return rsx! {};
    };
    rsx! {
        div { class: "particle-main-grid is-trail",
            section { class: "particle-card particle-trail-overview",
                PanelHeading { eyebrow: "TRAIL", title: "轨迹属性", glyph: "trail" }
                dl { class: "particle-property-grid trail",
                    Property { label: "Image", value: trail.image.clone().unwrap_or_else(|| "—".to_string()) }
                    Property { label: "Max points", value: trail.max_points.to_string() }
                    Property { label: "Min distance", value: format_float(trail.min_point_distance) }
                    Property { label: "Flags", value: format!("0x{:08X}", trail.trail_flags) }
                }
                p { class: "particle-card-note", "Trail compiled 使用固定布局；在 XML 中修改属性并应用后即可重新编码。" }
            }
            section { class: "particle-card particle-inspector-card",
                PanelHeading { eyebrow: "CURVES", title: "轨迹曲线", glyph: "track" }
                div { class: "particle-track-list trail",
                    for track in trail_tracks(&trail) {
                        div { class: "particle-track-row",
                            div { strong { "{track.name}" } small { "{track.preview}" } }
                            span { "{track.nodes}" }
                        }
                    }
                    if trail_track_node_count(&trail) == 0 {
                        div { class: "particle-list-empty", "当前 Trail 没有曲线节点" }
                    }
                }
            }
        }
    }
}

#[component]
fn PanelHeading(eyebrow: &'static str, title: String, glyph: &'static str) -> Element {
    rsx! {
        div { class: "particle-panel-heading",
            div { span { class: "particle-eyebrow", "{eyebrow}" } h3 { "{title}" } }
            span { Glyph { name: glyph } }
        }
    }
}

#[component]
fn Property(label: &'static str, value: String) -> Element {
    rsx! { div { dt { "{label}" } dd { "{value}" } } }
}

#[component]
fn XmlEditor(
    tab_id: u64,
    draft: String,
    changed: bool,
    busy: bool,
    signals: WorkspaceSignals,
) -> Element {
    rsx! {
        section { class: "particle-card particle-xml-card",
            div { class: "particle-xml-heading",
                div {
                    span { class: "particle-eyebrow", "SOURCE" }
                    h3 { "XML 源视图" }
                    p { "可编辑全部发射器、字段、轨道和曲线属性" }
                }
                div {
                    if changed { span { class: "particle-source-dirty", "未应用" } }
                    button {
                        class: if changed { "particle-apply is-dirty" } else { "particle-apply" },
                        disabled: busy || !changed,
                        onclick: move |_| apply_xml(tab_id, signals),
                        Glyph { name: "check" }
                        "应用并校验"
                    }
                }
            }
            textarea {
                class: "particle-xml-editor",
                "data-text-selectable": "true",
                aria_label: "Particle XML 编辑器",
                spellcheck: false,
                disabled: busy,
                value: "{draft}",
                oninput: move |event| update_draft(tab_id, event.value(), signals.tabs),
            }
        }
    }
}

fn open_files(files: Vec<FileData>, signals: WorkspaceSignals) {
    if files.is_empty() || (signals.busy)() {
        return;
    }
    let pending = files
        .into_iter()
        .map(|file| {
            let id = (signals.next_tab_id)();
            let mut next = signals.next_tab_id;
            next.set(id.wrapping_add(1).max(1));
            (id, file)
        })
        .collect::<Vec<_>>();
    let count = pending.len();
    let mut busy = signals.busy;
    let mut status = signals.status;
    let mut tabs = signals.tabs;
    let mut active_tab_id = signals.active_tab_id;
    busy.set(true);
    status.set(AppStatus::new(
        format!("正在读取并解析 {count} 个文件…"),
        StatusTone::Neutral,
    ));
    spawn(async move {
        let mut opened = Vec::new();
        let mut errors = Vec::new();
        for (id, file) in pending {
            let name = file.name();
            match file.read_bytes().await {
                Ok(bytes) => match decode_document(&name, &bytes) {
                    Ok(document) => {
                        match ParticleTab::new(id, name.clone(), bytes.len(), document, false) {
                            Ok(tab) => {
                                push_application_log(
                                    "PARTICLE",
                                    "INFO",
                                    "OPEN",
                                    format!("Opened {name}"),
                                );
                                opened.push(tab);
                            }
                            Err(error) => errors.push(format!("{name}：{error}")),
                        }
                    }
                    Err(error) => {
                        push_application_log(
                            "PARTICLE",
                            "ERROR",
                            "OPEN",
                            format!("Open {name} failed: {error}"),
                        );
                        errors.push(format!("{name}：{error}"));
                    }
                },
                Err(error) => errors.push(format!("{name}：无法读取文件：{error}")),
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

fn create_particle(mut signals: WorkspaceSignals) {
    let id = (signals.next_tab_id)();
    signals.next_tab_id.set(id.wrapping_add(1).max(1));
    let document = ParticleDocument::Particle {
        particles: Particles {
            emitters: vec![ParticlesEmitter {
                name: Some("Emitter 1".to_string()),
                ..Default::default()
            }],
        },
        version: ParticlesVersion::PC,
    };
    match ParticleTab::new(id, "untitled.particle.xml".to_string(), 0, document, true) {
        Ok(tab) => {
            signals.tabs.write().push(tab);
            signals.active_tab_id.set(Some(id));
            signals
                .status
                .set(AppStatus::new("已新建 Particle。", StatusTone::Success));
        }
        Err(error) => signals.status.set(AppStatus::new(error, StatusTone::Error)),
    }
}

fn create_trail(mut signals: WorkspaceSignals) {
    let id = (signals.next_tab_id)();
    signals.next_tab_id.set(id.wrapping_add(1).max(1));
    let document = ParticleDocument::Trail(Trail {
        max_points: 20,
        min_point_distance: 1.0,
        trail_flags: 0,
        image: None,
        width_over_length: None,
        width_over_life: None,
        alpha_over_length: None,
        alpha_over_life: None,
    });
    match ParticleTab::new(id, "untitled.trail.xml".to_string(), 0, document, true) {
        Ok(tab) => {
            signals.tabs.write().push(tab);
            signals.active_tab_id.set(Some(id));
            signals
                .status
                .set(AppStatus::new("已新建 Trail。", StatusTone::Success));
        }
        Err(error) => signals.status.set(AppStatus::new(error, StatusTone::Error)),
    }
}

fn close_tab(
    mut tabs: Signal<Vec<ParticleTab>>,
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

fn select_emitter(tab_id: u64, index: usize, mut tabs: Signal<Vec<ParticleTab>>) {
    if let Some(tab) = tabs.write().iter_mut().find(|tab| tab.id == tab_id) {
        tab.selected_emitter = index;
    }
}

fn update_draft(tab_id: u64, value: String, mut tabs: Signal<Vec<ParticleTab>>) {
    if let Some(tab) = tabs.write().iter_mut().find(|tab| tab.id == tab_id) {
        tab.draft_xml = value;
    }
}

fn apply_xml(tab_id: u64, mut signals: WorkspaceSignals) {
    let Some(tab) = (signals.tabs)()
        .iter()
        .find(|tab| tab.id == tab_id)
        .cloned()
    else {
        return;
    };
    let parsed = tab.document.parse_edit(&tab.draft_xml);
    match parsed {
        Ok(document) => match document.normalized_xml() {
            Ok(normalized) => {
                if let Some(current) = signals.tabs.write().iter_mut().find(|tab| tab.id == tab_id)
                {
                    current.document = document;
                    current.applied_xml = normalized.clone();
                    current.draft_xml = normalized;
                    current.dirty = true;
                    if let ParticleDocument::Particle { particles, .. } = &current.document {
                        current.selected_emitter = current
                            .selected_emitter
                            .min(particles.emitters.len().saturating_sub(1));
                    }
                }
                push_application_log(
                    "PARTICLE",
                    "INFO",
                    "APPLY",
                    format!("Applied XML for {}", tab.name),
                );
                signals.status.set(AppStatus::new(
                    "XML 已通过校验并应用。",
                    StatusTone::Success,
                ));
            }
            Err(error) => signals.status.set(AppStatus::new(error, StatusTone::Error)),
        },
        Err(error) => {
            let message = format!("XML 无法解析：{error}");
            push_application_log("PARTICLE", "ERROR", "APPLY", message.clone());
            signals
                .status
                .set(AppStatus::new(message, StatusTone::Error));
        }
    }
}

fn add_emitter(tab_id: u64, mut signals: WorkspaceSignals) {
    let mut applied = None;
    if let Some(tab) = signals.tabs.write().iter_mut().find(|tab| tab.id == tab_id)
        && let ParticleDocument::Particle { particles, .. } = &mut tab.document
    {
        let index = particles.emitters.len();
        particles.emitters.push(ParticlesEmitter {
            name: Some(format!("Emitter {}", index + 1)),
            ..Default::default()
        });
        tab.selected_emitter = index;
        tab.dirty = true;
        applied = tab.document.normalized_xml().ok();
    }
    if let Some(xml) = applied
        && let Some(tab) = signals.tabs.write().iter_mut().find(|tab| tab.id == tab_id)
    {
        tab.applied_xml = xml.clone();
        tab.draft_xml = xml;
        signals
            .status
            .set(AppStatus::new("已添加空发射器。", StatusTone::Success));
    }
}

fn remove_emitter(tab_id: u64, mut signals: WorkspaceSignals) {
    let mut applied = None;
    if let Some(tab) = signals.tabs.write().iter_mut().find(|tab| tab.id == tab_id)
        && let ParticleDocument::Particle { particles, .. } = &mut tab.document
        && !particles.emitters.is_empty()
    {
        let index = tab.selected_emitter.min(particles.emitters.len() - 1);
        particles.emitters.remove(index);
        tab.selected_emitter = index.min(particles.emitters.len().saturating_sub(1));
        tab.dirty = true;
        applied = tab.document.normalized_xml().ok();
    }
    if let Some(xml) = applied
        && let Some(tab) = signals.tabs.write().iter_mut().find(|tab| tab.id == tab_id)
    {
        tab.applied_xml = xml.clone();
        tab.draft_xml = xml;
        signals
            .status
            .set(AppStatus::new("已删除发射器。", StatusTone::Warning));
    }
}

fn set_version(tab_id: u64, value: &str, mut signals: WorkspaceSignals) {
    let version = match value {
        "phone32" => ParticlesVersion::Phone32,
        "phone64" => ParticlesVersion::Phone64,
        _ => ParticlesVersion::PC,
    };
    if let Some(tab) = signals.tabs.write().iter_mut().find(|tab| tab.id == tab_id)
        && let ParticleDocument::Particle {
            version: current, ..
        } = &mut tab.document
    {
        *current = version;
        tab.dirty = true;
        signals.status.set(AppStatus::new(
            format!("输出布局已改为 {}。", version_label(version)),
            StatusTone::Success,
        ));
    }
}

fn export_xml(tab: ParticleTab, mut tabs: Signal<Vec<ParticleTab>>, mut status: Signal<AppStatus>) {
    spawn(async move {
        let name = xml_output_name(&tab);
        if export_bytes(
            &name,
            "Particle XML",
            &["xml"],
            tab.applied_xml.as_bytes(),
            "XML",
            &mut status,
        )
        .await
        {
            mark_exported(tab.id, &mut tabs);
        }
    });
}

fn export_binary(
    tab: ParticleTab,
    mut tabs: Signal<Vec<ParticleTab>>,
    mut status: Signal<AppStatus>,
) {
    spawn(async move {
        match tab.document.encode() {
            Ok(bytes) => {
                let name = binary_output_name(&tab);
                if export_bytes(
                    &name,
                    "Particle compiled",
                    &["compiled"],
                    &bytes,
                    "COMPILED",
                    &mut status,
                )
                .await
                {
                    mark_exported(tab.id, &mut tabs);
                }
            }
            Err(error) => status.set(AppStatus::new(
                format!("无法编码 compiled：{error}"),
                StatusTone::Error,
            )),
        }
    });
}

async fn export_bytes(
    name: &str,
    filter: &str,
    extensions: &[&str],
    bytes: &[u8],
    kind: &str,
    status: &mut Signal<AppStatus>,
) -> bool {
    match platform::save_bytes(name, filter, extensions, bytes).await {
        Ok(true) => {
            push_application_log(
                "PARTICLE",
                "INFO",
                "EXPORT",
                format!("Exported {name} ({kind})"),
            );
            status.set(AppStatus::new(
                format!("已导出 {name}。"),
                StatusTone::Success,
            ));
            true
        }
        Ok(false) => false,
        Err(error) => {
            push_application_log(
                "PARTICLE",
                "ERROR",
                "EXPORT",
                format!("Export {name} failed: {error}"),
            );
            status.set(AppStatus::new(error, StatusTone::Error));
            false
        }
    }
}

fn mark_exported(id: u64, tabs: &mut Signal<Vec<ParticleTab>>) {
    if let Some(tab) = tabs.write().iter_mut().find(|tab| tab.id == id) {
        tab.dirty = false;
    }
}

fn xml_output_name(tab: &ParticleTab) -> String {
    let stem = document_stem(&tab.name);
    match tab.document {
        ParticleDocument::Particle { .. } => format!("{stem}.particle.xml"),
        ParticleDocument::Trail(_) => format!("{stem}.trail.xml"),
    }
}

fn binary_output_name(tab: &ParticleTab) -> String {
    let stem = document_stem(&tab.name);
    match tab.document {
        ParticleDocument::Particle { .. } => format!("{stem}.particle.compiled"),
        ParticleDocument::Trail(_) => format!("{stem}.trail.compiled"),
    }
}

fn format_bytes(bytes: usize) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[component]
fn Glyph(name: &'static str) -> Element {
    let path = match name {
        "open" => "M3 7h6l2 2h10v10H3zM3 7V5h7l2 2",
        "add" => "M12 5v14M5 12h14",
        "close" => "M7 7l10 10M17 7L7 17",
        "download" => "M12 3v12M7 10l5 5 5-5M5 20h14",
        "code" => "M8 9l-4 3 4 3M16 9l4 3-4 3M14 5l-4 14",
        "emitters" => {
            "M12 4v4M12 16v4M4 12h4M16 12h4M6.3 6.3l2.8 2.8M14.9 14.9l2.8 2.8M17.7 6.3l-2.8 2.8M9.1 14.9l-2.8 2.8M12 9a3 3 0 1 1 0 6 3 3 0 0 1 0-6"
        }
        "track" => "M4 17c3-8 6-8 8-2s5 4 8-8M4 17h4M16 7h4",
        "image" => "M4 5h16v14H4zM8 10a2 2 0 1 0 0-4M4 16l5-5 4 4 2-2 5 5",
        "format" => "M5 4h14v16H5zM8 8h8M8 12h8M8 16h5",
        "spark" => "M12 3l1.5 5.5L19 10l-5.5 1.5L12 17l-1.5-5.5L5 10l5.5-1.5z",
        "trail" => "M4 17c4-10 8-10 10-4s4 4 6-6M4 17h5",
        "trash" => "M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13M10 11v5M14 11v5",
        "check" => "M5 12l4 4L19 6",
        _ => "M4 12h16",
    };
    rsx! {
        svg { class: "particle-glyph", view_box: "0 0 24 24",
            path { d: path, fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round" }
        }
    }
}

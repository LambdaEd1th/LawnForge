//! Shared NSH file operations and visual primitives for document converters.
use std::{future::Future, sync::Arc};

use nsh_base::{SliderValue, slider};
use nsh_core::prelude::*;

use crate::{
    tool_drawer::ToolDrawer,
    ui::{Palette, button, card, icon, label},
};

pub const FILE: &str = "M6 3h8l4 4v14H6V3Zm8 0v5h4";
pub const FOLDER: &str = "M3 7V5h7l2 2h9v12H3V7Z";
pub const ARCHIVE: &str = "M4 7h16v13H4V7Zm-1-3h18v3H3V4Zm6 7h6";
pub const DOWNLOAD: &str = "M12 3v12m0 0 5-5m-5 5-5-5M4 19h16";
pub const SETTINGS: &str = "M4 7h16M4 17h16M8 4v6m8 4v6";
pub const CODE: &str = "M9 6L3 12L9 18M15 6L21 12L15 18M14 4L10 20";
pub const SHIELD: &str = "M12 3 5 6v6c0 5 7 9 7 9s7-4 7-9V6l-7-3Zm-3 9 2 2 4-4";
pub const TEXT: &str = "M5 3h14v18H5V3Zm3 5h8m-8 4h8m-8 4h5";
const PLUS: &str = "M12 5v14M5 12h14";
const CLOSE: &str = "m6 6 12 12M18 6 6 18";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Warning,
    Error,
}

pub(super) fn log_file_name(name: &str) -> String {
    name.rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or("unnamed file")
        .chars()
        .filter(|character| !character.is_control())
        .take(160)
        .collect()
}

pub(super) enum ExportOutcome {
    Saved,
    Failed,
}

#[derive(Clone, Copy)]
pub struct FileIo {
    owner: Owner,
    pub busy: Signal<bool>,
    pub drag_over: Signal<bool>,
    pub status: Signal<Option<(String, Tone)>>,
}

impl FileIo {
    pub fn new() -> Self {
        Self {
            owner: Owner::current(),
            busy: signal(false),
            drag_over: signal(false),
            status: signal(None),
        }
    }

    pub fn task(self, future: impl Future<Output = ()> + 'static) {
        self.owner.run(|| drop(spawn(future)));
    }

    pub fn begin(self, status: impl Into<String>) -> bool {
        if self.busy.get_untracked() {
            return false;
        }
        batch(|| {
            self.busy.set(true);
            self.notice(status, Tone::Normal);
        });
        true
    }

    pub fn notice(self, message: impl Into<String>, tone: Tone) {
        self.status.set(Some((message.into(), tone)));
    }

    pub fn pick(self, accept: &'static str, opened: impl Fn(Vec<SelectedFile>) + 'static) {
        self.pick_files(accept, true, opened);
    }

    pub fn pick_one(self, accept: &'static str, opened: impl Fn(SelectedFile) + 'static) {
        self.pick_files(accept, false, move |files| {
            if let Some(file) = files.into_iter().next() {
                opened(file);
            }
        });
    }

    fn pick_files(
        self,
        accept: &'static str,
        multiple: bool,
        opened: impl Fn(Vec<SelectedFile>) + 'static,
    ) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        // Opening the web picker must happen in the original press event.
        #[cfg(target_arch = "wasm32")]
        let selection = crate::browser_files::pick_selection(accept, false, multiple);
        #[cfg(not(target_arch = "wasm32"))]
        let selection = {
            let _ = accept;
            pick_paths(nsh_core::file_dialog::OpenDialog::files().multiple(multiple))
        };
        self.task(async move {
            #[cfg(target_arch = "wasm32")]
            let selection = match selection {
                Ok(pick) => Ok(pick.await),
                Err(error) => Err(error),
            };
            #[cfg(not(target_arch = "wasm32"))]
            let selection = selection.await.map(Option::unwrap_or_default);
            batch(|| {
                self.busy.set(false);
                match selection {
                    Ok(files) if !files.is_empty() => opened(files),
                    Ok(_) => {}
                    Err(error) => self.notice(error, Tone::Error),
                }
            });
        });
    }

    pub fn export(
        self,
        name: String,
        filter: &'static str,
        extensions: &'static [&'static str],
        data: Arc<[u8]>,
        saved: impl FnOnce() + 'static,
    ) {
        self.export_observed(name, filter, extensions, data, move |outcome| {
            if matches!(outcome, ExportOutcome::Saved) {
                saved();
            }
        });
    }

    pub(super) fn export_observed(
        self,
        name: String,
        filter: &'static str,
        extensions: &'static [&'static str],
        data: Arc<[u8]>,
        finished: impl FnOnce(ExportOutcome) + 'static,
    ) {
        if !self.begin("正在导出…") {
            return;
        }
        self.task(async move {
            let result = save_file(&name, filter, extensions, data).await;
            batch(|| {
                self.busy.set(false);
                match result {
                    Ok(true) => {
                        finished(ExportOutcome::Saved);
                        self.notice(format!("已导出 {name}。"), Tone::Normal);
                    }
                    Ok(false) => self.status.set(None),
                    Err(error) => {
                        finished(ExportOutcome::Failed);
                        self.notice(error, Tone::Error);
                    }
                }
            });
        });
    }
}

#[cfg(target_arch = "wasm32")]
pub type SelectedFile = web_sys::File;
#[cfg(not(target_arch = "wasm32"))]
pub type SelectedFile = std::path::PathBuf;

#[cfg(target_arch = "wasm32")]
pub async fn read_file(file: SelectedFile) -> Result<(String, Vec<u8>), String> {
    const MAX_INPUT_BYTES: f64 = 512.0 * 1024.0 * 1024.0;
    let name = file.name();
    if file.size() > MAX_INPUT_BYTES {
        return Err(format!("{name} 超过浏览器的 512 MiB 输入限制"));
    }
    let buffer = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
        .await
        .map_err(crate::browser_files::js_error)?;
    Ok((name, js_sys::Uint8Array::new(&buffer).to_vec()))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn read_file(path: SelectedFile) -> Result<(String, Vec<u8>), String> {
    blocking(move || {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let data = std::fs::read(path).map_err(|error| format!("读取 {name} 失败：{error}"))?;
        Ok((name, data))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(target_arch = "wasm32")]
pub async fn save_file(name: &str, _: &str, _: &[&str], data: Arc<[u8]>) -> Result<bool, String> {
    crate::browser_files::download(name, &data).map(|()| true)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn save_file(
    name: &str,
    title: &str,
    extensions: &[&str],
    data: Arc<[u8]>,
) -> Result<bool, String> {
    use nsh_core::file_dialog::{FileFilter, SaveDialog};
    let mut dialog = SaveDialog::new().file_name(name);
    if !extensions.is_empty() {
        dialog = dialog.filter(FileFilter::new(title, extensions.iter().copied()));
    }
    let Some(path) = pick_save_path(dialog).await? else {
        return Ok(false);
    };
    blocking(move || std::fs::write(path, &data))
        .await
        .map_err(|error| error.to_string())?
        .map(|()| true)
        .map_err(|error| error.to_string())
}

pub fn with_drop(
    page: View,
    test_id: &'static str,
    io: FileIo,
    opened: impl Fn(Vec<SelectedFile>) + 'static,
) -> View {
    #[cfg(target_arch = "wasm32")]
    {
        use crate::browser_files::{FileDrag, drops};
        use futures_util::StreamExt;
        let selector = match test_id {
            "smf-workspace" => "[data-testid='smf-workspace']",
            "compiled-workspace" => "[data-testid='compiled-workspace']",
            "rsb-patch-workspace" => "[data-testid='rsb-patch-workspace']",
            "pak-workspace" => "[data-testid='pak-workspace']",
            "dzip-workspace" => "[data-testid='dzip-workspace']",
            "wem-workspace" => "[data-testid='wem-workspace']",
            "bnk-workspace" => "[data-testid='bnk-workspace']",
            "newton-workspace" => "[data-testid='newton-workspace']",
            "particle-workspace" => "[data-testid='particle-workspace']",
            "reanim-workspace" => "[data-testid='reanim-workspace']",
            _ => unreachable!("unregistered converter workspace"),
        };
        if let Ok(mut events) = drops(selector, false) {
            drop(spawn(async move {
                while let Some(event) = events.next().await {
                    match event {
                        FileDrag::Hovered(hovered) => io.drag_over.set(hovered && !io.busy.get()),
                        FileDrag::Dropped(files) => {
                            io.drag_over.set(false);
                            opened(files.files);
                        }
                    }
                }
            }));
        }
        page.test_id(test_id)
    }
    #[cfg(not(target_arch = "wasm32"))]
    page.test_id(test_id)
        .on_file_drag_enter(move || io.drag_over.set(!io.busy.get()))
        .on_file_drag_leave(move || io.drag_over.set(false))
        .on_file_drop(move |event: &FileDropEvent| {
            io.drag_over.set(false);
            opened(
                event
                    .uris
                    .iter()
                    .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
                    .collect(),
            );
        })
}

pub fn frame(width: f32, inset: f32) -> View {
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .pl(px(if width < 720.0 { 8.0 } else { inset }))
        .pr(px(if width < 720.0 { 8.0 } else { 12.0 }))
        .py(px(10.0))
        .gap(px(9.0))
}

pub fn drawer_frame(width: f32, inset: f32, drawer: ToolDrawer) -> View {
    let resting = if width < 720.0 { 8.0 } else { inset };
    // These pages mount the drawer 12 points left of the padded frame.
    frame(width, inset)
        .element_ref(&drawer.content_ref())
        .pl(move || drawer.content_padding(width, resting, -12.0))
}

pub fn workspace_card(palette: Palette, io: FileIo, prompt: &'static str) -> View {
    card(palette, 23.0)
        .flex_1()
        .min_h(px(0.0))
        .overflow_hidden()
        .child(when(
            move || io.drag_over.get(),
            move || {
                view()
                    .absolute()
                    .inset_0()
                    .z_index(10)
                    .pointer_events(PointerEvents::None)
                    .bg(rgba((palette.card << 8) | 0xee))
                    .items_center()
                    .justify_center()
                    .child(icon(FOLDER, palette.accent_text, 30.0))
                    .child(label(prompt, 15.0, 720, palette.accent_text).text_center())
            },
        ))
}

pub fn status(io: FileIo, palette: Palette) -> View {
    view().px(px(12.0)).flex_shrink_0().child(dynamic(move || {
        io.status.get().map(|(message, tone)| {
            let color = match tone {
                Tone::Normal => palette.muted,
                Tone::Warning => palette.warning,
                Tone::Error => palette.error,
            };
            label(message, 11.0, 580, color)
                .py(px(7.0))
                .number_of_lines(2)
                .role(if tone == Tone::Error {
                    AccessibilityRole::Alert
                } else {
                    AccessibilityRole::Summary
                })
        })
    }))
}

pub fn tab_row(palette: Palette) -> View {
    view()
        .flex_row()
        .gap(px(4.0))
        .h(px(34.0))
        .items_center()
        .border_b_1()
        .border_color(rgb(palette.border))
        .role(AccessibilityRole::Tablist)
}

pub fn file_tab(
    palette: Palette,
    name: String,
    selected: bool,
    dirty: bool,
    activate: impl Fn() + 'static,
    close: impl Fn() + 'static,
) -> View {
    let close_name = format!("关闭 {name}");
    card(palette, 8.0)
        .w(px(240.0))
        .h(px(31.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .px(px(8.0))
        .bg(rgb(if selected {
            palette.control_hover
        } else {
            palette.control
        }))
        .child(
            button(name.clone(), activate)
                .role(AccessibilityRole::Tab)
                .focusable(true)
                .accessibility_state(AccessibilityState {
                    selected,
                    ..Default::default()
                })
                .h_full()
                .flex_1()
                .min_w(px(0.0))
                .justify_start()
                .child(dot(if selected {
                    palette.accent
                } else {
                    palette.faint
                }))
                .child(label(name, 11.0, 650, palette.ink).number_of_lines(1))
                .child(dirty.then(|| dot(palette.warning))),
        )
        .child(
            button(close_name, close)
                .h_full()
                .w(px(22.0))
                .focusable(true)
                .child(icon(CLOSE, palette.muted, 11.0)),
        )
        .child(selected.then(|| {
            view()
                .absolute()
                .left(px(8.0))
                .right(px(8.0))
                .bottom(px(0.0))
                .h(px(2.0))
                .rounded(px(1.0))
                .bg(rgb(palette.accent))
                .pointer_events(PointerEvents::None)
        }))
}

fn dot(color: u32) -> View {
    view()
        .w(px(6.0))
        .h(px(6.0))
        .rounded(px(3.0))
        .flex_shrink_0()
        .bg(rgb(color))
}

pub fn add_tab(palette: Palette, select_file: impl Fn() + 'static) -> View {
    button("打开文件", select_file)
        .h(px(30.0))
        .w(px(30.0))
        .focusable(true)
        .rounded(px(9.0))
        .bg(rgb(palette.control))
        .child(icon(PLUS, palette.muted, 15.0))
}

pub fn action(
    palette: Palette,
    title: &'static str,
    glyph: Option<&'static str>,
    strong: bool,
    action: impl Fn() + 'static,
) -> View {
    let ink = if strong {
        if palette.dark {
            palette.accent_text
        } else {
            0x00584e
        }
    } else {
        palette.ink
    };
    button(title, action)
        .h(px(34.0))
        .px(px(10.0))
        .gap(px(6.0))
        .focusable(true)
        .rounded(px(10.0))
        .border_1()
        .border_color(rgb(if strong {
            palette.accent
        } else {
            palette.border
        }))
        .bg(rgb(if strong {
            palette.accent_soft
        } else {
            palette.control
        }))
        .hover(|s| s.opacity(0.85))
        .disabled_style(|s| s.opacity(0.45))
        .child(glyph.map(|glyph| icon(glyph, ink, 14.0)))
        .child(label(title, 11.0, 650, ink).number_of_lines(1))
}

pub fn segment(
    palette: Palette,
    title: &'static str,
    selected: bool,
    action: impl Fn() + 'static,
) -> View {
    button(title, action)
        .h(px(30.0))
        .min_w(px(0.0))
        .flex_1()
        .focusable(true)
        .rounded(px(8.0))
        .px(px(6.0))
        .bg(rgb(if selected {
            palette.accent_soft
        } else {
            palette.control
        }))
        .child(
            label(
                title,
                11.0,
                650,
                if selected {
                    palette.accent_text
                } else {
                    palette.muted
                },
            )
            .number_of_lines(1),
        )
}

pub fn badge(palette: Palette, glyph: &'static str, size: f32) -> View {
    view()
        .h(px(size))
        .w(px(size))
        .flex_shrink_0()
        .rounded(px(size * 0.31))
        .items_center()
        .justify_center()
        .bg(rgb(palette.accent_soft))
        .child(icon(glyph, palette.accent_text, size * 0.46))
}

pub fn panel_heading(
    palette: Palette,
    eyebrow: &'static str,
    title: &'static str,
    glyph: &'static str,
) -> View {
    view()
        .flex_row()
        .gap(px(6.0))
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .child(
            view()
                .gap(px(3.0))
                .child(kicker(palette, eyebrow))
                .child(label(title, 13.0, 700, palette.ink)),
        )
        .child(badge(palette, glyph, 30.0))
}

pub fn kicker(palette: Palette, title: &'static str) -> Text {
    label(title, 9.0, 760, palette.accent_text).letter_spacing(px(1.4))
}

pub fn metric(
    palette: Palette,
    name: &'static str,
    value: String,
    glyph: Option<&'static str>,
    narrow: bool,
) -> View {
    card(palette, 14.0)
        .bg(rgb(palette.surface))
        .h(px(53.0))
        .flex_1()
        .min_w(px(if narrow { 103.0 } else { 0.0 }))
        .px(px(10.0))
        .flex_row()
        .items_center()
        .gap(px(9.0))
        .child(glyph.map(|glyph| badge(palette, glyph, 30.0)))
        .child(
            view()
                .min_w(px(0.0))
                .gap(px(1.0))
                .child(label(name, 10.0, 540, palette.muted))
                .child(label(value, 12.0, 710, palette.ink).number_of_lines(1)),
        )
}

pub fn fact(palette: Palette, key: &'static str, value: String) -> View {
    view()
        .flex_row()
        .justify_between()
        .items_center()
        .gap(px(6.0))
        .py(px(5.0))
        .border_t_1()
        .border_color(rgb(palette.border))
        .child(label(key, 10.0, 520, palette.muted).flex_shrink_0())
        .child(
            label(value, 10.0, 560, palette.muted)
                .min_w(px(0.0))
                .text_right()
                .number_of_lines(1),
        )
}

pub fn level(
    palette: Palette,
    title: &'static str,
    value: impl Fn() -> u32 + Copy + 'static,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(u32) + 'static,
) -> View {
    view()
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .justify_between()
                .child(label(title, 11.0, 590, palette.muted))
                .child(dynamic(move || {
                    label(value().to_string(), 11.0, 680, palette.accent_text)
                })),
        )
        .child(
            slider()
                .min(0.0)
                .max(9.0)
                .step(1.0)
                .value(move || SliderValue::Single(value() as f64))
                .disabled(disabled)
                .accessibility_label(title)
                .track_style(|style| style.h(px(20.0)).px(px(2.0)).justify_center())
                .indicator_style(|style| {
                    style
                        .h(px(7.0))
                        .rounded(px(4.0))
                        .bg(rgb(palette.control_hover))
                })
                .range_style(|style| style.rounded(px(4.0)).bg(rgb(palette.accent)))
                .thumb_style(|style| {
                    style
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded(px(7.0))
                        .bg(rgb(palette.accent))
                })
                .on_change(move |value: &SliderValue| {
                    if let SliderValue::Single(number) = value {
                        change(number.round().clamp(0.0, 9.0) as u32);
                    }
                }),
        )
}

pub fn units(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::log_file_name;

    #[test]
    fn operation_logs_keep_only_bounded_single_line_file_names() {
        assert_eq!(
            log_file_name("/private/user/folder/example.smf"),
            "example.smf"
        );
        assert_eq!(log_file_name("C:\\private\\pa\ny\rload.bin"), "payload.bin");
        assert_eq!(log_file_name(&"長".repeat(300)).chars().count(), 160);
    }
}

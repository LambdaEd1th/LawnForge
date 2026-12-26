use dzip::Compression;
use nsh_base::{SelectItem, SelectValue, checkbox, input};
use nsh_core::{keymap::Keystroke, prelude::*};
use pak_archive::EncodeOptions;
use pak_tool::model as pak;

use crate::ui::{
    Palette, button, card,
    dialog::toolbar_shade,
    icon, label,
    select::{SelectAppearance, select_caret, select_control, select_trigger_frame},
};

use super::{
    model::{Data, DzipOptions, Kind, compression_label, parse_compression},
    workspace::{Dialog, Tab, Workspace},
};

const CLOSE: &str = "m6 6 12 12M18 6 6 18";
const TRASH: &str = "M3 6h18M8 6V4h8v2m3 0-1 15H6L5 6m5 4v7m4-7v7";
const WARNING: &str =
    "M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0ZM12 9v4m0 4h.01";

struct DialogChrome {
    title: &'static str,
    submit: &'static str,
    danger: bool,
    focus: Option<ElementRef>,
}

impl DialogChrome {
    fn new(title: &'static str, submit: &'static str) -> Self {
        Self {
            title,
            submit,
            danger: false,
            focus: None,
        }
    }

    fn warning(title: &'static str, submit: &'static str) -> Self {
        Self {
            danger: true,
            ..Self::new(title, submit)
        }
    }

    fn autofocus(self, focus: ElementRef) -> Self {
        Self {
            focus: Some(focus),
            ..self
        }
    }
}

pub(super) fn dialog(
    state: Workspace,
    dialog: Dialog,
    palette: Palette,
    viewport_width: f32,
) -> nsh_core::element::Dialog {
    let kind = state.kind;
    match dialog {
        Dialog::Folder(tab) => {
            let value = signal(String::new());
            let focus = element_ref();
            sheet(
                state,
                palette,
                DialogChrome::new("新建文件夹", "创建").autofocus(focus),
                view()
                    .gap(px(13.0))
                    .child(text_field(
                        kind,
                        palette,
                        "文件夹名称",
                        value,
                        |field| field.placeholder("New Folder").element_ref(&focus),
                    ))
                    .when(kind == Kind::Pak, |v| {
                        v.child(hint(
                            kind,
                            palette,
                            "TV ZIP 会保存显式目录；Flat PAK 只有文件路径，无法保存空目录。",
                        ))
                    }),
                move || state.folder(tab, value.get_untracked()),
            )
        }
        Dialog::Rename(tab, target, name) => {
            let value = signal(name);
            let focus = element_ref();
            sheet(
                state,
                palette,
                DialogChrome::new("重命名", "应用").autofocus(focus),
                view()
                    .gap(px(13.0))
                    .child(text_field(kind, palette, "新名称", value, |field| {
                        field.element_ref(&focus)
                    }))
                    .when(kind == Kind::Dzip, |v| {
                        v.child(hint(
                            kind,
                            palette,
                            "名称不能包含路径分隔符；目录重命名会更新其全部子文件路径。",
                        ))
                    }),
                move || state.rename(tab, &target, value.get_untracked()),
            )
        }
        Dialog::Delete(tab, target, label_text) => sheet(
            state,
            palette,
            DialogChrome::warning("删除项目", "删除"),
            warning(
                kind,
                palette,
                TRASH,
                format!(
                    "确定删除 {label_text}？目录中的全部{}也会被删除。",
                    if kind == Kind::Pak {
                        "条目"
                    } else {
                        "文件"
                    }
                ),
            ),
            move || state.delete(tab, &target),
        ),
        Dialog::Close(tab) => {
            let name = tab.doc.with_untracked(|doc| doc.name.clone());
            sheet(
                state,
                palette,
                DialogChrome::warning("尚未保存", "放弃更改"),
                warning(
                    kind,
                    palette,
                    WARNING,
                    if kind == Kind::Pak {
                        format!("{name} 包含尚未保存的更改。关闭后这些更改将丢失。")
                    } else {
                        format!("{name} 包含尚未保存的更改，关闭后无法恢复。")
                    },
                ),
                move || state.close(tab),
            )
        }
        Dialog::Properties(tab) => match tab.doc.with_untracked(|doc| doc.data.clone()) {
            Data::Pak(archive) => {
                pak_properties(state, tab, palette, archive.options(), viewport_width)
            }
            Data::Dzip(draft) => {
                dzip_properties(state, tab, palette, draft.options, viewport_width)
            }
        },
    }
}

fn sheet(
    state: Workspace,
    palette: Palette,
    chrome: DialogChrome,
    body: impl IntoElement + 'static,
    confirm: impl Fn() + 'static,
) -> nsh_core::element::Dialog {
    let pak = state.kind == Kind::Pak;
    let outer_pad = if pak { 18.0 } else { 20.0 };
    let edge_x = if pak { 17.0 } else { 15.0 };
    let edge_y = if pak { 14.0 } else { 13.0 };
    let body_pad = if pak { 18.0 } else { 15.0 };
    let header_height = 44.0 + edge_y * 2.0 + 1.0;
    let footer_height = if pak { 40.0 } else { 34.0 } + edge_y * 2.0 + 1.0;
    let close = element_ref();
    let submit = element_ref();
    let initial_focus = chrome.focus;
    let cancel = move || {
        if !state.io.busy.get_untracked() {
            state.cancel_dialog();
        }
    };
    let scrim_ink = rgb(if pak { palette.background } else { 0x03080e });
    let scrim = scrim_ink.alpha(0.62);
    let toolbar_tint = scrim_ink.alpha(match (pak, palette.dark) {
        (true, true) => 0.2,
        (true, false) => 0.0,
        (false, _) => 0.14,
    });
    nsh_core::element::modal()
        .animation(ModalAnimation::None)
        .pointer_events(PointerEvents::Auto)
        .role(AccessibilityRole::Dialog)
        .label(chrome.title)
        .close_on_escape(true)
        .close_on_backdrop_press(false)
        .on_cancel(cancel)
        // NSH already focuses Close, the first control. Re-focusing it on
        // Open can steal a quick Tab back from the first form field.
        .auto_focus(initial_focus.is_none())
        .on_open(move || {
            if let Some(field) = initial_focus {
                field.focus();
            }
        })
        .child(
            view()
                .absolute()
                .inset_0()
                .p(px(outer_pad))
                .items_center()
                .justify_center()
                .child(
                    view()
                        .test_id("archive-dialog-backdrop")
                        .absolute()
                        .inset_0()
                        .focusable(false)
                        .on_press(cancel)
                        // The old shell stays sharp above the modal scrim;
                        // this paint never gives it pointer or keyboard input.
                        .child(
                            view()
                                .test_id("archive-dialog-scrim")
                                .absolute()
                                .inset_0()
                                .top(move || px(crate::shell::topbar_bottom(window().width.0)))
                                .pointer_events(PointerEvents::None)
                                .bg(scrim)
                                .backdrop_blur(px(if pak { 12.0 } else { 7.0 })),
                        )
                        .child(toolbar_shade(scrim, toolbar_tint)),
                )
                .child(
                    card(palette, 28.0)
                        .test_id("archive-edit-dialog")
                        .w_full()
                        .max_w(px(if pak { 470.0 } else { 460.0 }))
                        .max_h(move || px((window().height.0 - outer_pad * 2.0).max(0.0)))
                        .overflow_hidden()
                        .shadow(panel_shadow(palette.dark))
                        .child(
                            view()
                                .test_id("archive-dialog-header")
                                .flex_row()
                                .flex_shrink_0()
                                .justify_between()
                                .items_center()
                                .px(px(edge_x))
                                .py(px(edge_y))
                                .border_b_1()
                                .border_color(rgb(palette.border))
                                .child(
                                    view()
                                        .gap(px(3.0))
                                        .child(
                                            label(
                                                if pak { "PAK ARCHIVE" } else { "DZIP ARCHIVE" },
                                                11.0,
                                                600,
                                                palette.muted,
                                            )
                                            .font_family(
                                                "ui-monospace, SFMono-Regular, Menlo, monospace",
                                            )
                                            .line_height(px(11.0))
                                            .letter_spacing(px(0.88)),
                                        )
                                        .child(
                                            label(chrome.title, 20.0, 600, palette.ink)
                                                .line_height(px(30.0))
                                                .letter_spacing(px(-0.2)),
                                        ),
                                )
                                .child(
                                    focus_ring(button("关闭", cancel), palette)
                                        .test_id("archive-dialog-close")
                                        .element_ref(&close)
                                        .capture_keys(KeyCapture::keys(
                                            Keystroke::parse_with("shift+tab", false).ok(),
                                        ))
                                        .on_key_down(move |event: &KeyEvent| {
                                            if event.key == "Tab" && event.modifiers.shift {
                                                submit.focus();
                                            }
                                        })
                                        .focusable(true)
                                        .disabled(move || state.io.busy.get())
                                        .disabled_style(|style| style.opacity(0.4))
                                        .w(px(if pak { 34.0 } else { 32.0 }))
                                        .h(px(40.0))
                                        .rounded_full()
                                        .when(pak, |v| {
                                            v.border_1()
                                                .border_color(rgb(palette.border))
                                                .bg(rgb(palette.control).alpha(0.90))
                                        })
                                        .hover(move |style| style.bg(rgb(palette.control_hover)))
                                        .child(icon(CLOSE, palette.muted, 14.0)),
                                ),
                        )
                        .child(
                            scroll()
                                .test_id("archive-dialog-scroll")
                                .min_h(px(0.0))
                                // Constrain the native scroll itself, not only the
                                // frame: otherwise it keeps its natural height and
                                // pushes the fixed footer under the card's clip.
                                .flex_shrink(1.0)
                                .max_h(move || {
                                    px((window().height.0
                                        - outer_pad * 2.0
                                        - 2.0
                                        - header_height
                                        - footer_height)
                                        .max(0.0))
                                })
                                .child(
                                    view()
                                        .test_id("archive-dialog-body")
                                        .p(px(body_pad))
                                        .gap(px(13.0))
                                        .child(body)
                                        .child(dynamic(move || {
                                            state.dialog_error.get().map(|error| {
                                                label(error, 11.0, 620, palette.error)
                                                    .role(AccessibilityRole::Alert)
                                            })
                                        })),
                                ),
                        )
                        .child(
                            view()
                                .test_id("archive-dialog-footer")
                                .flex_row()
                                .flex_shrink_0()
                                .justify_end()
                                .gap(px(8.0))
                                .px(px(edge_x))
                                .py(px(edge_y))
                                .border_t_1()
                                .border_color(rgb(palette.border))
                                .child(
                                    action_button(state, palette, "取消", false, false, cancel)
                                        .test_id("archive-dialog-cancel"),
                                )
                                .child(
                                    action_button(
                                        state,
                                        palette,
                                        chrome.submit,
                                        true,
                                        chrome.danger,
                                        confirm,
                                    )
                                    .test_id("archive-dialog-submit")
                                    .element_ref(&submit)
                                    .capture_keys(KeyCapture::keys(
                                        Keystroke::parse_with("tab", false).ok(),
                                    ))
                                    .on_key_down(
                                        move |event: &KeyEvent| {
                                            if event.key == "Tab" && !event.modifiers.shift {
                                                close.focus();
                                            }
                                        },
                                    ),
                                ),
                        ),
                ),
        )
}

fn panel_shadow(dark: bool) -> [BoxShadow; 3] {
    let ink = rgb(if dark { 0x000000 } else { 0x141a26 });
    [
        BoxShadow {
            spread: px(1.0),
            color: rgb(if dark { 0xffffff } else { 0x141a26 })
                .alpha(if dark { 0.08 } else { 0.06 })
                .into(),
            ..Default::default()
        },
        BoxShadow {
            offset_y: px(4.0),
            blur: px(8.0),
            spread: px(-2.0),
            color: ink.alpha(if dark { 0.35 } else { 0.10 }).into(),
            ..Default::default()
        },
        BoxShadow {
            offset_y: px(16.0),
            blur: px(32.0),
            spread: px(-10.0),
            color: ink.alpha(if dark { 0.45 } else { 0.22 }).into(),
            ..Default::default()
        },
    ]
}

fn focus_ring<T: nsh_core::element::Interactive>(element: T, palette: Palette) -> T {
    element.focus_visible(move |style| {
        style
            .outline(px(2.0))
            .outline_offset(px(1.0))
            .outline_color(
                rgb(if palette.dark {
                    0x62e0d3
                } else {
                    palette.accent
                })
                .alpha(if palette.dark { 0.4 } else { 0.28 }),
            )
    })
}

fn action_button(
    state: Workspace,
    palette: Palette,
    caption: &'static str,
    primary: bool,
    danger: bool,
    press: impl Fn() + 'static,
) -> View {
    let pak = state.kind == Kind::Pak;
    let ink = match (pak, danger, primary) {
        (true, true, _) => 0xfff2f3,
        (false, true, _) => 0xffffff,
        (true, false, true) => 0x052d34,
        (false, false, true) => 0x17181a,
        _ => palette.muted,
    };
    focus_ring(button(caption, press), palette)
        .focusable(true)
        .flex_shrink_0()
        .rounded_full()
        .h(px(if pak { 40.0 } else { 34.0 }))
        .when(pak, |v| v.min_w(px(88.0)))
        .px(px(if pak { 16.0 } else { 13.0 }))
        .border_1()
        .border_color(rgb(palette.border))
        .bg(rgb(palette.control).alpha(if pak { 0.90 } else { 1.0 }))
        .when(primary && !danger && pak, |v| {
            v.border_color(rgb(palette.accent).alpha(0.64))
                .bg_linear(deg(135.0))
                .gradient_from(rgb(0x54d4c6))
                .gradient_to(rgb(if palette.dark { 0x6cf8e6 } else { 0x007e72 }))
        })
        .when(primary && !danger && !pak, |v| {
            v.border_color(rgb(palette.accent)).bg(rgb(palette.accent))
        })
        .when(danger, |v| {
            let fill = rgb(if pak { 0xa84856 } else { 0xc65058 });
            v.border_color(fill).bg(fill)
        })
        .when(!primary, |v| {
            v.hover(move |style| style.bg(rgb(palette.control_hover)))
        })
        .disabled(move || state.io.busy.get())
        .disabled_style(|style| style.opacity(0.4).cursor(Cursor::Default))
        .child(
            label(caption, 12.0, if primary && pak { 800 } else { 600 }, ink).line_height(px(16.0)),
        )
}

fn warning(kind: Kind, palette: Palette, glyph: &str, message: String) -> View {
    let pak = kind == Kind::Pak;
    let (fill, stroke, ink) = if pak {
        (
            rgb(if palette.dark { 0x4c3332 } else { 0xf5dfdf }).alpha(1.0),
            rgb(palette.error).alpha(0.28),
            if palette.dark { 0xfaa59d } else { 0x8c191a },
        )
    } else {
        (
            rgb(0x8b2730).alpha(0.16),
            rgb(if palette.dark { 0x6b464a } else { 0xe1bbbf }).alpha(1.0),
            if palette.dark { 0xf0b0b3 } else { 0x8c3038 },
        )
    };
    view()
        .test_id("archive-dialog-warning")
        .flex_row()
        .items_start()
        .rounded(px(if pak { 13.0 } else { 12.0 }))
        .p(px(if pak { 13.0 } else { 11.0 }))
        .gap(px(if pak { 12.0 } else { 10.0 }))
        .border_1()
        .border_color(stroke)
        .bg(fill)
        .child(
            icon(
                glyph,
                if pak { palette.error } else { ink },
                if pak { 20.0 } else { 18.0 },
            )
            .flex_shrink_0(),
        )
        .child(
            label(message, 10.0, 400, ink)
                .line_height(px(if pak { 16.5 } else { 15.5 }))
                .flex_shrink(1.0),
        )
}

fn hint(kind: Kind, palette: Palette, caption: &'static str) -> Text {
    label(
        caption,
        9.0,
        400,
        if kind == Kind::Pak {
            palette.muted
        } else {
            palette.faint
        },
    )
    .line_height(px(if kind == Kind::Pak { 14.4 } else { 13.95 }))
}

fn field_label(kind: Kind, palette: Palette, title: &'static str) -> View {
    let pak = kind == Kind::Pak;
    view()
        .min_w(px(0.0))
        .gap(px(if pak { 7.0 } else { 6.0 }))
        .child(
            label(
                title,
                if pak { 10.0 } else { 9.0 },
                if pak { 400 } else { 700 },
                palette.muted,
            )
            .line_height(px(if pak { 12.0 } else { 11.0 })),
        )
}

fn text_field(
    kind: Kind,
    palette: Palette,
    title: &'static str,
    value: Signal<String>,
    customize: impl FnOnce(Input) -> Input,
) -> View {
    let pak = kind == Kind::Pak;
    field_label(kind, palette, title).child(customize(
        input()
            .test_id("archive-dialog-input")
            .label(title)
            .value(move || value.get())
            .on_change(move |text: &str| value.set(text.to_owned()))
            .w_full()
            .min_w(px(0.0))
            .h(px(40.0))
            .px(px(if pak { 11.0 } else { 9.0 }))
            .rounded(px(12.0))
            .border_1()
            .border_color(rgb(palette.faint))
            .bg(rgb(palette.card))
            .text_color(rgb(palette.ink))
            .text_size(px(if pak { 10.0 } else { 9.0 }))
            .font_weight(FontWeight(if pak { 400 } else { 700 }))
            .focus_visible(move |style| {
                style
                    .outline(px(2.0))
                    .outline_offset(px(1.0))
                    .outline_color(rgb(if palette.dark {
                        palette.accent
                    } else {
                        palette.accent_text
                    }))
            }),
    ))
}

fn select_field(
    kind: Kind,
    palette: Palette,
    title: &'static str,
    height: f32,
    value: Signal<String>,
    items: Vec<SelectItem>,
) -> View {
    let titles = items
        .iter()
        .map(|item| (item.value.clone(), item.title.clone()))
        .collect::<Vec<_>>();
    field_label(kind, palette, title).child(
        select_control(palette)
            .accessibility_label(title)
            .items(items)
            .value(move || SelectValue::from(value.get()))
            .trigger(
                focus_ring(
                    select_trigger_frame(palette, SelectAppearance::Form),
                    palette,
                )
                .test_id("archive-dialog-select")
                .h(px(height))
                .px(px(14.0))
                .rounded_full()
                .child(dynamic(move || {
                    let selected = value.get();
                    label(
                        titles
                            .iter()
                            .find(|(code, _)| code.as_ref() == selected)
                            .map_or_else(
                                || SharedString::from(selected),
                                |(_, label)| label.clone(),
                            ),
                        12.0,
                        600,
                        palette.ink,
                    )
                    .line_height(px(14.4))
                    .flex_grow(1.0)
                    .flex_shrink(1.0)
                    .truncate()
                }))
                .child(select_caret(palette)),
            )
            .on_change(move |selected: &Option<SharedString>| {
                if let Some(selected) = selected {
                    value.set(selected.to_string());
                }
            }),
    )
}

fn pak_properties(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    current: EncodeOptions,
    width: f32,
) -> nsh_core::element::Dialog {
    let kind = Kind::Pak;
    let split = width > 680.0;
    let format = signal(pak::format_code(current.format).to_owned());
    let level = signal(pak::compression_level_code(current.compression_level).to_owned());
    let separator = signal(pak::separator_code(current.path_separator).to_owned());
    let formats = [
        "pc-raw",
        "pc-zlib",
        "plain-raw",
        "plain-zlib",
        "xbox-raw",
        "xbox-zlib",
        "tv-store",
        "tv-deflate",
    ]
    .into_iter()
    .filter_map(|value| {
        pak::parse_format(value).map(|format| SelectItem::new(value, pak::format_label(format)))
    })
    .collect();
    sheet(
        state,
        palette,
        DialogChrome::new("归档属性", "应用"),
        view()
            .gap(px(13.0))
            .child(select_field(
                kind,
                palette,
                "输出格式",
                40.0,
                format,
                formats,
            ))
            .child(
                view()
                    .test_id("archive-dialog-form-grid")
                    .when(split, |v| v.flex_row())
                    .gap(px(10.0))
                    .child(
                        select_field(
                            kind,
                            palette,
                            "压缩级别",
                            40.0,
                            level,
                            options([("fast", "快速"), ("default", "默认"), ("best", "最佳")]),
                        )
                        .when(split, |v| v.flex_1()),
                    )
                    .child(
                        select_field(
                            kind,
                            palette,
                            "路径分隔符",
                            40.0,
                            separator,
                            options([("preserve", "保留"), ("forward", "/"), ("backward", "\\")]),
                        )
                        .when(split, |v| v.flex_1()),
                    ),
            )
            .child(hint(
                kind,
                palette,
                "为防止静默丢失时间戳、目录或 ZIP 元数据，跨容器转换会先执行无损兼容性校验。",
            )),
        move || {
            if let Some(format) = format.with_untracked(|value| pak::parse_format(value)) {
                state.pak_properties(
                    tab,
                    EncodeOptions {
                        format,
                        compression_level: level
                            .with_untracked(|value| pak::parse_compression_level(value)),
                        path_separator: separator
                            .with_untracked(|value| pak::parse_separator(value)),
                        preserve_zip_metadata: true,
                    },
                );
            }
        },
    )
}

fn dzip_properties(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    current: DzipOptions,
    width: f32,
) -> nsh_core::element::Dialog {
    let kind = Kind::Dzip;
    let split = width > 560.0;
    let name = signal(tab.doc.with_untracked(|doc| doc.name.clone()));
    let alignment = signal(current.alignment.to_string());
    let volumes = signal(current.volumes.to_string());
    let compression = signal(current.compression.name().to_owned());
    let common = signal(current.common_buffer);
    sheet(
        state,
        palette,
        DialogChrome::new("归档设置", "应用"),
        view()
            .gap(px(13.0))
            .child(text_field(kind, palette, "归档文件名", name, |v| {
                v.placeholder("archive.dz")
            }))
            .child(
                view()
                    .test_id("archive-dialog-form-grid")
                    .when(split, |v| v.flex_row().items_end())
                    .gap(px(9.0))
                    .child(
                        select_field(
                            kind,
                            palette,
                            "数据对齐",
                            if split { 38.0 } else { 36.0 },
                            alignment,
                            options([
                                ("0", "无"),
                                ("512", "512 B"),
                                ("2048", "2048 B"),
                                ("4096", "4096 B"),
                            ]),
                        )
                        .when(split, |v| v.flex_1()),
                    )
                    .child(
                        text_field(kind, palette, "分卷数量", volumes, |v| {
                            v.keyboard_type(KeyboardType::Number)
                        })
                        .when(split, |v| v.flex_1()),
                    ),
            )
            .child(select_field(
                kind,
                palette,
                "新增文件默认算法",
                36.0,
                compression,
                compression_options(),
            ))
            .child(
                checkbox()
                    .test_id("archive-dialog-common-buffer")
                    .checked(move || common.get())
                    .on_change(move |&checked: &bool| common.set(checked))
                    .accessibility_label(SharedString::from("DZ Common Buffer"))
                    .flex_row_reverse()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .px(px(11.0))
                    .py(px(9.0))
                    .min_h(px(48.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.control))
                    .indicator(
                        view()
                            .w(px(34.0))
                            .h(px(19.0))
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .child(
                                view()
                                    .w(px(19.0))
                                    .h(px(19.0))
                                    .rounded(px(3.0))
                                    .border_1()
                                    .border_color(rgb(palette.faint))
                                    .bg(move || {
                                        rgb(if common.get() {
                                            palette.accent
                                        } else {
                                            palette.card
                                        })
                                    })
                                    .items_center()
                                    .justify_center()
                                    .child(when(
                                        move || common.get(),
                                        move || icon("m5 12 4 4L19 6", 0x17181a, 11.0),
                                    )),
                            ),
                    )
                    .child(
                        view()
                            .min_w(px(0.0))
                            .gap(px(3.0))
                            .child(
                                label("DZ Common Buffer", 9.0, 700, palette.muted)
                                    .line_height(px(11.0)),
                            )
                            .child(
                                label(
                                    "让多个 DZ 文件共享参考数据；更慢但可能提高整体压缩率。",
                                    7.5,
                                    500,
                                    palette.faint,
                                )
                                .line_height(px(10.875)),
                            ),
                    ),
            )
            .child(hint(
                kind,
                palette,
                "调整文件压缩算法或分卷后，该文件原有的多数据块布局会在重建时合并。",
            )),
        move || {
            let parsed = (|| {
                Ok(DzipOptions {
                    alignment: alignment
                        .with_untracked(|value| value.parse())
                        .map_err(|_| "无效的数据对齐值")?,
                    volumes: volumes
                        .with_untracked(|value| value.trim().parse())
                        .map_err(|_| "无效的分卷数量")?,
                    compression: compression
                        .with_untracked(|value| parse_compression(value))
                        .ok_or("无效的压缩算法")?,
                    common_buffer: common.get_untracked(),
                })
            })();
            state.dzip_properties(tab, name.get_untracked(), parsed)
        },
    )
}

pub(super) fn compression_options() -> Vec<SelectItem> {
    Compression::ALL
        .into_iter()
        .map(|compression| SelectItem::new(compression.name(), compression_label(compression)))
        .collect()
}

fn options<const N: usize>(values: [(&'static str, &'static str); N]) -> Vec<SelectItem> {
    values
        .into_iter()
        .map(|(value, title)| SelectItem::new(value, title))
        .collect()
}

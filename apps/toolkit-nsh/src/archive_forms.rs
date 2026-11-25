use dzip::Compression;
use nsh_base::{SelectItem, SelectValue, checkbox, select};
use nsh_core::prelude::*;
use pak_archive::EncodeOptions;
use pak_tool::model as pak;

use crate::{
    archive_model::{Data, DzipOptions, Kind, compression_label, parse_compression},
    archive_workspace::{Dialog, Tab, Workspace},
    converter as ui,
    rsb_page::{dialog_layer, input_field},
    ui::{Palette, button, card, icon, label},
};

const CLOSE: &str = "m6 6 12 12M18 6 6 18";

pub(super) fn dialog(state: Workspace, dialog: Dialog, palette: Palette, width: f32) -> Modal {
    match dialog {
        Dialog::Folder(tab) => {
            let value = signal(String::new());
            sheet(
                state,
                palette,
                "新建文件夹",
                "创建",
                false,
                text_field(palette, "文件夹名称", value),
                move || state.folder(tab, value.get_untracked()),
            )
        }
        Dialog::Rename(tab, target, name) => {
            let value = signal(name);
            sheet(
                state,
                palette,
                "重命名",
                "应用",
                false,
                view()
                    .gap(px(8.0))
                    .child(text_field(palette, "新名称", value))
                    .child(hint(
                        palette,
                        "名称不能包含路径分隔符；目录重命名会更新其全部子文件路径。",
                    )),
                move || state.rename(tab, &target, value.get_untracked()),
            )
        }
        Dialog::Delete(tab, target, label_text) => sheet(
            state,
            palette,
            "删除项目",
            "删除",
            true,
            label(
                format!("确定删除 {label_text}？目录中的全部内容也会被删除。"),
                12.0,
                540,
                palette.ink,
            ),
            move || state.delete(tab, &target),
        ),
        Dialog::Close(tab) => {
            let name = tab.doc.with_untracked(|doc| doc.name.clone());
            sheet(
                state,
                palette,
                "尚未保存",
                "放弃更改",
                true,
                label(
                    format!("{name} 包含尚未保存的更改，关闭后无法恢复。"),
                    12.0,
                    540,
                    palette.ink,
                ),
                move || state.close(tab),
            )
        }
        Dialog::Properties(tab) => match tab.doc.with_untracked(|doc| doc.data.clone()) {
            Data::Pak(archive) => pak_properties(state, tab, palette, archive.options(), width),
            Data::Dzip(draft) => dzip_properties(state, tab, palette, draft.options, width),
        },
    }
}

fn sheet(
    state: Workspace,
    palette: Palette,
    title: &'static str,
    submit: &'static str,
    danger: bool,
    body: impl IntoElement + 'static,
    confirm: impl Fn() + 'static,
) -> Modal {
    let accent = if danger {
        palette.error
    } else {
        palette.accent_text
    };
    dialog_layer(title, move || state.cancel_dialog()).child(
        card(palette, 19.0)
            .w_full()
            .max_w(px(535.0))
            .max_h(percentage(0.90))
            .test_id("archive-edit-dialog")
            .p(px(15.0))
            .gap(px(12.0))
            .child(
                view()
                    .flex_row()
                    .flex_shrink_0()
                    .justify_between()
                    .items_center()
                    .child(
                        view()
                            .gap(px(4.0))
                            .child(ui::kicker(
                                palette,
                                if state.kind == Kind::Pak {
                                    "POPCAP PAK"
                                } else {
                                    "DZIP ARCHIVE"
                                },
                            ))
                            .child(label(title, 19.0, 720, palette.ink)),
                    )
                    .child(
                        button("关闭", move || state.cancel_dialog())
                            .w(px(30.0))
                            .h(px(30.0))
                            .focusable(true)
                            .child(icon(CLOSE, palette.muted, 14.0)),
                    ),
            )
            .child(scroll().min_h(px(0.0)).child(body))
            .child(dynamic(move || {
                state.dialog_error.get().map(|error| {
                    label(error, 11.0, 620, palette.error).role(AccessibilityRole::Alert)
                })
            }))
            .child(
                view()
                    .flex_row()
                    .flex_shrink_0()
                    .justify_end()
                    .gap(px(8.0))
                    .child(ui::action(palette, "取消", None, false, move || {
                        state.cancel_dialog()
                    }))
                    .child(
                        ui::action(palette, submit, None, true, confirm)
                            .border_color(rgb(accent))
                            .when(danger, |v| v.bg(rgba((accent << 8) | 0x26)))
                            .disabled(move || state.io.busy.get()),
                    ),
            ),
    )
}

fn hint(palette: Palette, text: &'static str) -> Text {
    label(text, 11.0, 540, palette.muted)
}

fn text_field(palette: Palette, title: &'static str, value: Signal<String>) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(4.0))
        .child(label(title, 11.0, 640, palette.muted))
        .child(input_field(palette, title, value, || {}).w_full())
}

fn pak_properties(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    current: EncodeOptions,
    width: f32,
) -> Modal {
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
        "归档属性",
        "应用",
        false,
        view()
            .gap(px(10.0))
            .child(field(
                palette,
                "输出格式",
                move || format.get(),
                formats,
                move |next| format.set(next),
            ))
            .child(
                view()
                    .when(width > 560.0, |v| v.flex_row())
                    .gap(px(8.0))
                    .child(
                        field(
                            palette,
                            "压缩级别",
                            move || level.get(),
                            options([("fast", "快速"), ("default", "默认"), ("best", "最佳")]),
                            move |next| level.set(next),
                        )
                        .when(width > 560.0, |v| v.flex_1()),
                    )
                    .child(
                        field(
                            palette,
                            "路径分隔符",
                            move || separator.get(),
                            options([("preserve", "保留"), ("forward", "/"), ("backward", "\\")]),
                            move |next| separator.set(next),
                        )
                        .when(width > 560.0, |v| v.flex_1()),
                    ),
            )
            .child(hint(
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
) -> Modal {
    let name = signal(tab.doc.with_untracked(|doc| doc.name.clone()));
    let alignment = signal(current.alignment.to_string());
    let volumes = signal(current.volumes.to_string());
    let compression = signal(current.compression.name().to_owned());
    let common = signal(current.common_buffer);
    sheet(
        state,
        palette,
        "归档设置",
        "应用",
        false,
        view()
            .gap(px(10.0))
            .child(text_field(palette, "归档文件名", name))
            .child(
                view()
                    .when(width > 560.0, |v| v.flex_row())
                    .gap(px(8.0))
                    .child(
                        field(
                            palette,
                            "数据对齐",
                            move || alignment.get(),
                            options([
                                ("0", "无"),
                                ("512", "512 B"),
                                ("2048", "2048 B"),
                                ("4096", "4096 B"),
                            ]),
                            move |next| alignment.set(next),
                        )
                        .when(width > 560.0, |v| v.flex_1()),
                    )
                    .child(
                        text_field(palette, "分卷数量", volumes)
                            .when(width > 560.0, |v| v.flex_1()),
                    ),
            )
            .child(field(
                palette,
                "新增文件默认算法",
                move || compression.get(),
                compression_options(),
                move |next| compression.set(next),
            ))
            .child(
                checkbox()
                    .checked(move || common.get())
                    .on_change(move |&checked: &bool| common.set(checked))
                    .accessibility_label(SharedString::from("DZ Common Buffer"))
                    .flex_row()
                    .items_center()
                    .justify_start()
                    .gap(px(8.0))
                    .indicator(
                        view()
                            .w(px(16.0))
                            .h(px(16.0))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(rgb(palette.border))
                            .bg(move || {
                                rgb(if common.get() {
                                    palette.accent_soft
                                } else {
                                    palette.surface
                                })
                            })
                            .items_center()
                            .justify_center()
                            .child(when(
                                move || common.get(),
                                move || label("✓", 11.0, 700, palette.accent_text),
                            )),
                    )
                    .child(label("DZ Common Buffer", 11.0, 650, palette.ink)),
            )
            .child(hint(
                palette,
                "让多个 DZ 文件共享参考数据；更慢但可能提高整体压缩率。",
            ))
            .child(hint(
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

pub(super) fn field(
    palette: Palette,
    title: &'static str,
    value: impl Fn() -> String + Clone + 'static,
    items: Vec<SelectItem>,
    change: impl Fn(String) + 'static,
) -> View {
    field_with_disabled(palette, title, value, items, || false, change)
}

pub(super) fn field_with_disabled(
    palette: Palette,
    title: &'static str,
    value: impl Fn() -> String + Clone + 'static,
    items: Vec<SelectItem>,
    disabled: impl Fn() -> bool + 'static,
    change: impl Fn(String) + 'static,
) -> View {
    let caption = value.clone();
    let titles = items
        .iter()
        .map(|item| (item.value.clone(), item.title.clone()))
        .collect::<Vec<_>>();
    view()
        .min_w(px(0.0))
        .gap(px(4.0))
        .child(label(title, 11.0, 620, palette.muted))
        .child(
            select()
                .accessibility_label(title)
                .items(items)
                .value(move || SelectValue::from(value()))
                .disabled(disabled)
                .trigger(
                    card(palette, 8.0)
                        .min_w(px(0.0))
                        .h(px(33.0))
                        .px(px(8.0))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(6.0))
                        .bg(rgb(palette.surface))
                        .disabled_style(|style| style.opacity(0.50))
                        .child(dynamic(move || {
                            let current = caption();
                            let title = titles
                                .iter()
                                .find(|(value, _)| value.as_ref() == current)
                                .map_or_else(
                                    || SharedString::from(current),
                                    |(_, label)| label.clone(),
                                );
                            label(title, 11.0, 590, palette.ink).number_of_lines(1)
                        }))
                        .child(label("⌄", 13.0, 630, palette.muted)),
                )
                .on_change(move |selected: &Option<SharedString>| {
                    if let Some(selected) = selected {
                        change(selected.to_string());
                    }
                }),
        )
}

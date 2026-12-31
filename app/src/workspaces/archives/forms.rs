use dzip::Compression;
use lawnforge_handoff::ToolKind;
use nsh_base::{SelectItem, SelectValue};
use nsh_core::{keymap::Keystroke, prelude::*};
use pak_archive::{EncodeOptions, PakCompression, PakFormat};
use pak_tool::model as pak;

use crate::ui::{
    Palette, button,
    dialog::{self, Action},
    expressive::{self, Edge},
    icon, icons, label, mix,
    select::field_select,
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
    title: SharedString,
    submit: SharedString,
    danger: bool,
    focus: Option<ElementRef>,
}

impl DialogChrome {
    fn new(title: impl Into<SharedString>, submit: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            submit: submit.into(),
            danger: false,
            focus: None,
        }
    }

    fn warning(title: impl Into<SharedString>, submit: impl Into<SharedString>) -> Self {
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
    viewport_width: Memo<f32>,
) -> nsh_core::element::Dialog {
    let kind = state.kind;
    match dialog {
        Dialog::Rename(tab, target, name) => {
            let value = signal(name);
            let focus = element_ref();
            sheet(
                state,
                palette,
                DialogChrome::new(nsh_core::t!("archive-rename"), nsh_core::t!("common.apply"))
                    .autofocus(focus),
                view()
                    .gap(px(13.0))
                    .child(text_field(
                        palette,
                        nsh_core::t!("archive.new-name"),
                        value,
                        |field| field.element_ref(&focus),
                    ))
                    .when(kind == Kind::Dzip, |v| {
                        v.child(hint(palette, nsh_core::t!("archive.rename-info")))
                    }),
                move || state.rename(tab, &target, value.get_untracked()),
            )
        }
        Dialog::Delete(tab, selection, prompt) => sheet(
            state,
            palette,
            DialogChrome::warning(
                nsh_core::t!("archive-delete-title"),
                nsh_core::t!("archive-delete"),
            ),
            warning(palette, TRASH, prompt),
            move || state.delete(tab, &selection),
        ),
        Dialog::Close(tab) => {
            let name = tab.doc.with_untracked(|doc| doc.name.clone());
            sheet(
                state,
                palette,
                DialogChrome::warning(
                    nsh_core::t!("archive.unsaved"),
                    nsh_core::t!("archive.discard"),
                ),
                warning(
                    palette,
                    WARNING,
                    if kind == Kind::Pak {
                        nsh_core::t!("archive.discard-confirm", name = name)
                    } else {
                        nsh_core::t!("archive.discard-warning", name = name)
                    },
                ),
                move || state.close(tab),
            )
        }
        Dialog::Properties(tab) => sheet(
            state,
            palette,
            DialogChrome::new(tab.settings.title(), nsh_core::t!("common.apply")),
            {
                let split = computed(move || {
                    viewport_width.get() > if kind == Kind::Pak { 680.0 } else { 560.0 }
                });
                tab.settings.body(state, palette, Some(split))
            },
            move || tab.settings.apply(state, tab),
        ),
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
    let outer_pad = 16.0;
    let edge_x = 20.0;
    let edge_y = 16.0;
    let header_height = 44.0 + edge_y * 2.0;
    let footer_height = 40.0 + edge_y * 2.0;
    let close = element_ref();
    let submit = element_ref();
    let initial_focus = chrome.focus;
    let cancel = move || {
        if !state.io.busy.get_untracked() {
            state.cancel_dialog();
        }
    };
    crate::ui::dialog::workspace_modal()
        .animation(ModalAnimation::None)
        .pointer_events(PointerEvents::Auto)
        .role(AccessibilityRole::Dialog)
        .label(chrome.title.clone())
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
                        .child(dialog::workspace_scrim().test_id("archive-dialog-scrim"))
                        .child(dialog::toolbar_shade()),
                )
                .child(
                    dialog::panel(palette)
                        .test_id("archive-edit-dialog")
                        .w_full()
                        .max_w(px(510.0))
                        .max_h(move || px((window().height.0 - outer_pad * 2.0).max(0.0)))
                        .overflow_hidden()
                        .child(
                            view()
                                .test_id("archive-dialog-header")
                                .flex_row()
                                .flex_shrink_0()
                                .justify_between()
                                .items_center()
                                .px(px(edge_x))
                                .py(px(edge_y))
                                .gap(px(12.0))
                                .child(
                                    view()
                                        .size(px(44.0))
                                        .flex_shrink_0()
                                        .rounded(px(16.0))
                                        .bg(rgb(palette.accent_soft))
                                        .items_center()
                                        .justify_center()
                                        .child(icon(
                                            icons::tool(if pak {
                                                ToolKind::Pak
                                            } else {
                                                ToolKind::Dzip
                                            }),
                                            palette.on_soft,
                                            23.0,
                                        )),
                                )
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .child(
                                            label(
                                                if pak { "PAK Archive" } else { "DZip Archive" },
                                                12.0,
                                                560,
                                                palette.muted,
                                            )
                                            .line_height(px(16.0))
                                            .truncate(),
                                        )
                                        .child(
                                            label(chrome.title, 21.0, 660, palette.ink)
                                                .line_height(px(28.0))
                                                .role(AccessibilityRole::Header)
                                                .truncate(),
                                        ),
                                )
                                .child(
                                    button(nsh_core::t!("studio-close"), cancel)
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
                                        .size(px(40.0))
                                        .rounded_full()
                                        .hover(move |style| style.bg(rgb(palette.control_hover)))
                                        .focus_visible(move |s| {
                                            s.outline(px(0.0)).bg(rgb(palette.control_hover))
                                        })
                                        .child(icon(CLOSE, palette.muted, 20.0)),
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
                                        .px(px(edge_x))
                                        .py(px(4.0))
                                        .gap(px(13.0))
                                        .child(body)
                                        .child(dynamic(move || {
                                            state.dialog_error.get().map(|error| {
                                                label(error, 13.0, 560, palette.error)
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
                                .child(
                                    action_button(
                                        state,
                                        palette,
                                        nsh_core::t!("studio-cancel"),
                                        Action::Cancel,
                                        cancel,
                                    )
                                    .test_id("archive-dialog-cancel"),
                                )
                                .child(
                                    action_button(
                                        state,
                                        palette,
                                        chrome.submit,
                                        if chrome.danger {
                                            Action::Destructive
                                        } else {
                                            Action::Confirm
                                        },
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

fn action_button(
    state: Workspace,
    palette: Palette,
    caption: impl Into<SharedString>,
    role: Action,
    press: impl Fn() + 'static,
) -> View {
    dialog::action(palette, caption, role, press)
        .min_w(px(88.0))
        .disabled(move || state.io.busy.get())
}

fn warning(p: Palette, glyph: &str, message: String) -> View {
    view()
        .test_id("archive-dialog-warning")
        .flex_row()
        .items_start()
        .rounded(px(18.0))
        .p(px(14.0))
        .gap(px(10.0))
        .bg(rgb(mix(p.tool_surface(), p.error, 10)))
        .child(icon(glyph, p.error, 20.0).flex_shrink_0())
        .child(
            label(message, 13.0, 500, p.ink)
                .line_height(px(20.0))
                .flex_1(),
        )
}

fn hint(p: Palette, caption: String) -> View {
    view()
        .flex_row()
        .items_start()
        .gap(px(9.0))
        .rounded(px(16.0))
        .p(px(12.0))
        .bg(rgb(p.accent_soft))
        .child(
            icon(
                "M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20Zm0 9v6m0-10v.3",
                p.on_soft,
                18.0,
            )
            .flex_shrink_0(),
        )
        .child(
            label(caption, 12.0, 500, p.on_soft)
                .line_height(px(18.0))
                .flex_1(),
        )
}

fn field_label(p: Palette, title: String) -> View {
    view()
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(label(title, 13.0, 590, p.ink).line_height(px(18.0)))
}

fn text_field(
    palette: Palette,
    title: String,
    value: Signal<String>,
    customize: impl FnOnce(Input) -> Input,
) -> View {
    field_label(palette, title.clone()).child(customize(
        crate::ui::form::text_input(palette)
            .test_id("archive-dialog-input")
            .label(title)
            .value(move || value.get())
            .on_change(move |text: &str| value.set(text.to_owned()))
            .w_full()
            .min_w(px(0.0))
            .h(px(40.0))
            .px(px(12.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(rgb(mix(palette.border, palette.muted, 35)))
            .bg(rgb(palette.control))
            .text_color(rgb(palette.ink))
            .text_size(px(14.0))
            .font_weight(FontWeight(500))
            .focus_visible(move |style| {
                style
                    .outline(px(2.0))
                    .outline_offset(px(1.0))
                    .outline_color(rgb(palette.accent_text))
            }),
    ))
}

fn select_field(
    palette: Palette,
    title: String,
    value: Signal<String>,
    items: Vec<SelectItem>,
) -> View {
    let titles = items
        .iter()
        .map(|item| (item.value.clone(), item.title.clone()))
        .collect::<Vec<_>>();
    field_label(palette, title.clone()).child(
        field_select(palette, 40.0, move || {
            let selected = value.get();
            titles
                .iter()
                .find(|(code, _)| code.as_ref() == selected)
                .map_or_else(|| SharedString::from(selected), |(_, label)| label.clone())
        })
        .test_id("archive-dialog-select")
        .accessibility_label(title)
        .items(items)
        .value(move || SelectValue::from(value.get()))
        .on_change(move |selected: &Option<SharedString>| {
            if let Some(selected) = selected {
                value.set(selected.to_string());
            }
        }),
    )
}

fn options_row<const N: usize>(
    p: Palette,
    title: String,
    value: Signal<String>,
    values: [(&'static str, String); N],
) -> View {
    let count = values.len();
    field_label(p, title.clone()).child(
        expressive::connected()
            .role(AccessibilityRole::Group)
            .label(title)
            .children(
                values
                    .into_iter()
                    .enumerate()
                    .map(move |(index, (code, name))| {
                        expressive::choice(
                            p,
                            name,
                            Edge::at(index, count),
                            move || value.with(|v| v == code),
                            move || value.set(code.to_owned()),
                        )
                        .px(px(5.0))
                        .flex_1()
                    }),
            ),
    )
}

// Drafts belong to a tab. Reflowing the workspace or looking at an entry
// does not apply the draft, and another archive never reads its values.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Settings {
    fields: Fields,
    pending: Signal<bool>,
    pub shown: Signal<bool>,
    pub error: Signal<Option<String>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Fields {
    Pak {
        format: Signal<String>,
        ps3_default: Signal<String>,
        console_separator: Signal<String>,
        xctd_level: Signal<String>,
        level: Signal<String>,
        separator: Signal<String>,
    },
    Dzip {
        name: Signal<String>,
        alignment: Signal<String>,
        volumes: Signal<String>,
        compression: Signal<String>,
        common: Signal<bool>,
    },
}

impl Settings {
    pub fn new(kind: Kind) -> Self {
        let text = || signal(String::new());
        let fields = match kind {
            Kind::Pak => Fields::Pak {
                format: text(),
                ps3_default: text(),
                console_separator: text(),
                xctd_level: text(),
                level: text(),
                separator: text(),
            },
            Kind::Dzip => Fields::Dzip {
                name: text(),
                alignment: text(),
                volumes: text(),
                compression: text(),
                common: signal(false),
            },
        };
        Self {
            fields,
            pending: signal(false),
            shown: signal(false),
            error: signal(None),
        }
    }

    fn title(self) -> String {
        match self.fields {
            Fields::Pak { .. } => nsh_core::t!("archive.properties"),
            Fields::Dzip { .. } => nsh_core::t!("studio-archive-settings"),
        }
    }

    pub fn toggle(self, state: Workspace, tab: Tab, compact: bool) {
        if state.io.busy.get_untracked() {
            return;
        }
        batch(|| {
            if !self.pending.get_untracked() {
                tab.doc
                    .with_untracked(|doc| match (self.fields, &doc.data) {
                        (
                            Fields::Pak {
                                format,
                                ps3_default,
                                console_separator,
                                xctd_level,
                                level,
                                separator,
                            },
                            Data::Pak(archive),
                        ) => {
                            let options = archive.options();
                            format.set(pak::format_code(options.format).into());
                            let default = pak::ps3_default(options.format);
                            ps3_default.set(
                                pak::storage_label(default.unwrap_or(PakCompression::Zlib)).into(),
                            );
                            // Both consoles look up backslash paths. Keep the other
                            // draft intact if the user switches formats and back.
                            let paths = pak::separator_code(options.path_separator);
                            console_separator.set(
                                if pak::uses_console_paths(options.format) {
                                    paths
                                } else {
                                    "backward"
                                }
                                .into(),
                            );
                            let effort = pak::compression_level_code(options.compression_level);
                            level.set(effort.into());
                            xctd_level
                                .set(if effort == "fast" { "fast" } else { "default" }.into());
                            separator.set(paths.into());
                        }
                        (
                            Fields::Dzip {
                                name,
                                alignment,
                                volumes,
                                compression,
                                common,
                            },
                            Data::Dzip(draft),
                        ) => {
                            name.set(doc.name.clone());
                            alignment.set(draft.options.alignment.to_string());
                            volumes.set(draft.options.volumes.to_string());
                            compression.set(draft.options.compression.name().into());
                            common.set(draft.options.common_buffer);
                        }
                        _ => unreachable!("archive kind is fixed for a tab"),
                    });
                self.pending.set(true);
            }
            if compact {
                self.shown.set(false);
                state.show(Dialog::Properties(tab));
            } else {
                let collapse = state.inspector.get_untracked() && self.shown.get_untracked();
                self.shown.set(true);
                state.inspector.set(!collapse);
            }
        });
    }

    pub fn reset(self) {
        batch(|| {
            self.shown.set(false);
            self.pending.set(false);
            self.error.set(None);
        });
    }

    fn body(self, state: Workspace, palette: Palette, modal_split: Option<Memo<bool>>) -> View {
        let split = move || modal_split.is_some_and(|split| split.get());
        match self.fields {
            Fields::Pak {
                format,
                ps3_default,
                console_separator,
                xctd_level,
                level,
                separator,
            } => {
                let formats = pak::OUTPUT_FORMATS
                    .into_iter()
                    .map(|f| SelectItem::new(pak::format_code(f), pak::format_label(f)))
                    .collect();
                let selected = move || format.with(|code| pak::parse_format(code));
                let ps3 = move || selected().and_then(pak::ps3_default).is_some();
                let xctd = move || selected() == Some(PakFormat::Xbox360Xctd);
                let xbox_raw = move || selected() == Some(PakFormat::xbox360(PakCompression::None));
                view()
                    .gap(px(13.0))
                    .child(select_field(
                        palette,
                        nsh_core::t!("common.output-format"),
                        format,
                        formats,
                    ))
                    .child(when(ps3, move || {
                        options_row(
                            palette,
                            nsh_core::t!("archive.default-compression"),
                            ps3_default,
                            [("Raw", "Raw".into()), ("zlib", "zlib".into())],
                        )
                        .test_id("pak-ps3-default")
                    }))
                    .child(
                        view()
                            .test_id("archive-dialog-form-grid")
                            .style_when(split, |v| v.flex_row())
                            .gap(px(12.0))
                            .child(dynamic(move || {
                                if xbox_raw() {
                                    return None;
                                }
                                let title = nsh_core::t!("archive.level");
                                let fast = ("fast", nsh_core::t!("common.fast"));
                                let default = ("default", nsh_core::t!("common.default"));
                                let choices = if xctd() {
                                    options_row(palette, title, xctd_level, [fast, default])
                                } else {
                                    options_row(
                                        palette,
                                        title,
                                        level,
                                        [fast, default, ("best", nsh_core::t!("archive.best"))],
                                    )
                                };
                                Some(choices.style_when(split, |v| v.flex_1()))
                            }))
                            .child(dynamic(move || {
                                options_row(
                                    palette,
                                    nsh_core::t!("archive.separator"),
                                    if selected().is_some_and(pak::uses_console_paths) {
                                        console_separator
                                    } else {
                                        separator
                                    },
                                    [
                                        ("preserve", nsh_core::t!("archive.keep")),
                                        ("forward", "/".into()),
                                        ("backward", "\\".into()),
                                    ],
                                )
                                .style_when(split, |v| v.flex_1())
                            })),
                    )
                    .child(dynamic(move || {
                        hint(
                            palette,
                            if ps3() {
                                nsh_core::t!("archive.ps3-info")
                            } else if xctd() {
                                nsh_core::t!("archive.xctd-info")
                            } else if xbox_raw() {
                                nsh_core::t!("archive.xbox-raw-info")
                            } else {
                                nsh_core::t!("archive.pak-info")
                            },
                        )
                    }))
            }
            Fields::Dzip {
                name,
                alignment,
                volumes,
                compression,
                common,
            } => {
                // Text fields receive Escape before the enclosing panel.
                let field = move |input: Input| {
                    if modal_split.is_some() {
                        return input;
                    }
                    let composing = signal(false);
                    input
                        .on_composition_change(move |event: &Composition| {
                            composing.set(event.composing)
                        })
                        .on_key_press(move |key: &str| {
                            if key == "Escape"
                                && !composing.get_untracked()
                                && !state.io.busy.get_untracked()
                            {
                                self.reset();
                            }
                        })
                };
                view()
                    .gap(px(13.0))
                    .child(text_field(
                        palette,
                        nsh_core::t!("archive.filename"),
                        name,
                        |v| field(v).placeholder("archive.dz"),
                    ))
                    .child(
                        view()
                            .test_id("archive-dialog-form-grid")
                            .style_when(split, |v| v.flex_row().items_end())
                            .gap(px(12.0))
                            .child(
                                select_field(
                                    palette,
                                    nsh_core::t!("archive.alignment"),
                                    alignment,
                                    options([
                                        ("0", nsh_core::t!("common.none")),
                                        ("512", "512 B".into()),
                                        ("2048", "2048 B".into()),
                                        ("4096", "4096 B".into()),
                                    ]),
                                )
                                .style_when(split, |v| v.flex_1()),
                            )
                            .child(
                                text_field(
                                    palette,
                                    nsh_core::t!("archive.volumes"),
                                    volumes,
                                    |v| field(v).keyboard_type(KeyboardType::Number),
                                )
                                .style_when(split, |v| v.flex_1()),
                            ),
                    )
                    .child(select_field(
                        palette,
                        nsh_core::t!("archive.default-compression"),
                        compression,
                        compression_options(),
                    ))
                    .child(
                        view()
                            .bg(rgb(palette.control))
                            .rounded(px(16.0))
                            .p(px(6.0))
                            .child(
                                expressive::switch_row(
                                    palette,
                                    "DZ Common Buffer",
                                    expressive::SwitchSize::Regular,
                                    move || common.get(),
                                )
                                .test_id("archive-dialog-common-buffer")
                                .on_change(move |&checked: &bool| common.set(checked)),
                            )
                            .child(
                                label(nsh_core::t!("archive.dz-info"), 12.0, 480, palette.muted)
                                    .line_height(px(18.0))
                                    .px(px(8.0))
                                    .pb(px(6.0)),
                            ),
                    )
                    .child(hint(palette, nsh_core::t!("archive.merge-blocks")))
            }
        }
    }

    fn apply(self, state: Workspace, tab: Tab) {
        if state.io.busy.get_untracked() || state.active.get_untracked() != Some(tab) {
            return;
        }
        match self.fields {
            Fields::Pak {
                format,
                ps3_default,
                console_separator,
                xctd_level,
                level,
                separator,
            } => {
                if let Some(format) = format.with_untracked(|value| pak::parse_format(value)) {
                    let format = if pak::ps3_default(format).is_some() {
                        let default = ps3_default.with_untracked(|value| {
                            if value == "Raw" {
                                PakCompression::None
                            } else {
                                PakCompression::Zlib
                            }
                        });
                        PakFormat::ps3(default)
                    } else {
                        format
                    };
                    let separator = if pak::uses_console_paths(format) {
                        console_separator
                    } else {
                        separator
                    };
                    let level = if format == PakFormat::Xbox360Xctd {
                        xctd_level
                    } else {
                        level
                    };
                    state.pak_properties(
                        tab,
                        EncodeOptions {
                            format,
                            compression_level: level
                                .with_untracked(|value| pak::parse_compression_level(value)),
                            path_separator: separator
                                .with_untracked(|value| pak::parse_separator(value)),
                        },
                    );
                }
            }
            Fields::Dzip {
                name,
                alignment,
                volumes,
                compression,
                common,
            } => {
                let parsed = (|| {
                    Ok(DzipOptions {
                        alignment: alignment
                            .with_untracked(|value| value.parse())
                            .map_err(|_| nsh_core::t!("archive.invalid-alignment"))?,
                        volumes: volumes
                            .with_untracked(|value| value.trim().parse())
                            .map_err(|_| nsh_core::t!("archive.invalid-volumes"))?,
                        compression: compression
                            .with_untracked(|value| parse_compression(value))
                            .ok_or_else(|| nsh_core::t!("archive.invalid-compression"))?,
                        common_buffer: common.get_untracked(),
                    })
                })();
                state.dzip_properties(tab, name.get_untracked(), parsed)
            }
        }
    }

    pub fn panel(self, state: Workspace, tab: Tab, p: Palette) -> View {
        use crate::ui::{studio, workspace};
        studio::surface(p)
            .test_id("archive-settings-panel")
            .focusable(true)
            .capture_keys(KeyCapture::keys(
                Keystroke::parse_with("escape", false).ok(),
            ))
            .on_key_down(move |event: &KeyEvent| {
                if event.key == "Escape" && !state.io.busy.get_untracked() {
                    self.reset();
                }
            })
            .role(AccessibilityRole::Group)
            .label(nsh_core::t!("studio-archive-settings"))
            .flex_1()
            .overflow_hidden()
            .child(
                studio::heading(p, workspace::SETTINGS, self.title())
                    .mx(px(16.0))
                    .my(px(15.0)),
            )
            .child(
                scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(self.body(state, p, None).px(px(13.0)).py(px(3.0))),
            )
            .child(dynamic(move || {
                self.error.get().map(|message| {
                    label(message, 13.0, 560, p.error)
                        .role(AccessibilityRole::Alert)
                        .mx(px(14.0))
                        .mt(px(6.0))
                })
            }))
            .child(
                view()
                    .flex_row()
                    .gap(px(8.0))
                    .p(px(12.0))
                    .flex_shrink_0()
                    .child(
                        action_button(
                            state,
                            p,
                            nsh_core::t!("studio-cancel"),
                            Action::Cancel,
                            move || self.reset(),
                        )
                        .flex_1()
                        .test_id("archive-settings-cancel"),
                    )
                    .child(
                        action_button(
                            state,
                            p,
                            nsh_core::t!("common.apply"),
                            Action::Confirm,
                            move || self.apply(state, tab),
                        )
                        .flex_1()
                        .test_id("archive-settings-apply"),
                    ),
            )
    }
}

pub(super) fn compression_options() -> Vec<SelectItem> {
    Compression::ALL
        .into_iter()
        .map(|compression| SelectItem::new(compression.name(), compression_label(compression)))
        .collect()
}

fn options<const N: usize>(values: [(&'static str, String); N]) -> Vec<SelectItem> {
    values
        .into_iter()
        .map(|(value, title)| SelectItem::new(value, title))
        .collect()
}

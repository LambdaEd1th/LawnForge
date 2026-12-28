//! Byte navigation and interpretation stay available even without the dock.
use nsh_core::{
    element::{LinkedSignal, linked_signal},
    prelude::*,
};
use rton_editor_core::format_bytes;

use super::{Grid, I18n, Palette, hex_mono, inspector, offset_digits, selected};
use crate::{
    ui::{
        self, button, commands, dialog,
        expressive::{self, Edge},
        form::input_field,
        icons, label, studio,
    },
    workspaces::rton::page::IDENTITY_MIN_WIDTH,
};

const TARGET: &str = "M12 2v5m0 10v5M2 12h5m10 0h5M20 12a8 8 0 1 1-16 0 8 8 0 1 1 16 0M13 12a1 1 0 1 1-2 0 1 1 0 0 1 2 0";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sheet {
    Offset,
    Details,
}

pub(super) fn strip(
    grid: Grid,
    locale: Signal<&'static str>,
    docked: Memo<bool>,
    viewport: Memo<f32>,
    active: Memo<bool>,
) -> View {
    let sheet = linked_signal(move || {
        active.get();
        None
    });
    effect(move || {
        if docked.get() && sheet.get() == Some(Sheet::Details) {
            after_answer(move || {
                if sheet.get_untracked() == Some(Sheet::Details) {
                    sheet.set(None);
                }
            });
        }
    });
    view()
        .flex_shrink_0()
        .child(dynamic(move || {
            facts(grid, I18n::new(locale.get()), !docked.get(), sheet)
        }))
        .child(when(
            move || sheet.get().is_some() && active.get(),
            move || {
                let close = move || {
                    sheet.set(None);
                    after_answer(move || grid.focus.focus());
                };
                let p = Palette::current();
                let i18n = I18n::new(locale.get());
                if sheet.get_untracked() == Some(Sheet::Offset) {
                    return jump_dialog(grid, p, i18n, close);
                }
                let width = computed(move || (viewport.get() - 24.0).clamp(0.0, 420.0));
                dialog::dialog_layer(i18n.t("hex-inspector-title"), close).child(
                    dialog::panel(p)
                        .test_id("rton-byte-sheet")
                        .overflow_hidden()
                        .h(|| px((window().height.0 * 0.84).min(712.0)))
                        .w(move || px(width.get()))
                        .child(inspector::panel(grid, width, locale).flex_1())
                        .child(
                            studio::action(
                                p,
                                nsh_core::t!("studio-close"),
                                icons::CLOSE,
                                false,
                                close,
                            )
                            .test_id("rton-close-byte")
                            .m(px(10.0)),
                        ),
                )
            },
        ))
}

fn facts(grid: Grid, i18n: I18n, floating: bool, sheet: LinkedSignal<Option<Sheet>>) -> View {
    let p = Palette::current();
    let Some((doc, offset, byte)) = selected(grid) else {
        return view();
    };
    let digits = offset_digits(doc.len());
    let selection = grid.cursor.get();
    let insert = grid.insert.get();
    let width = grid.tracks.get().width;
    let compact = width < 550.0;
    let narrow = width < 360.0;
    let range = selection.range(doc.len());
    let selected = range.len() > 1;
    let show_size = grid.workspace_width.get() < IDENTITY_MIN_WIDTH
        && ((!selected && !narrow) || width >= 880.0);
    let mode = i18n.t(if insert {
        "hex-insert"
    } else {
        "hex-overwrite"
    });
    let target = nsh_core::t!("studio-goto-offset");
    let address = if compact {
        format!("0x{offset:0digits$X}")
    } else {
        format!("{} {offset:0digits$X}", grid.offset_label.get())
    };
    let value = if compact {
        format!("0x{byte:02X}")
    } else {
        format!("{} 0x{byte:02X}", i18n.t("hex-inspector-value"))
    };
    let fact = |value: String, id: &'static str| {
        hex_mono(SharedString::from(value), rgb(p.ink))
            .flex_shrink_0()
            .test_id(id)
    };
    let mut facts = view()
        .test_id("rton-hex-status")
        .flex_1()
        .min_w(px(0.0))
        .overflow_hidden()
        .flex_row()
        .items_center()
        .gap(px(if compact { 7.0 } else { 14.0 }))
        .child(
            Edge::Single.shape(
                button(target.clone(), move || sheet.set(Some(Sheet::Offset)))
                    .test_id("rton-goto-offset")
                    .tooltip(ui::tooltip(target))
                    .focusable(true)
                    .flex_shrink_0()
                    .h(px(36.0))
                    .px(px(if narrow { 8.0 } else { 12.0 }))
                    .gap(px(7.0))
                    .bg(rgb(p.accent_soft))
                    .hover(move |s| s.bg(rgb(ui::mix(p.accent_soft, p.accent, 14))))
                    .when(!narrow, |b| b.child(ui::icon(TARGET, p.on_soft, 17.0)))
                    .child(
                        hex_mono(SharedString::from(address), rgb(p.on_soft))
                            .font_weight(FontWeight(600))
                            .test_id("rton-hex-summary-offset"),
                    ),
                36.0,
            ),
        )
        .child(fact(value, "rton-hex-summary-value"));
    if selected {
        let summary = i18n.t_args(
            "hex-selection",
            &[
                ("start", format!("{:0digits$X}", range.start)),
                ("end", format!("{:0digits$X}", range.end - 1)),
                ("count", range.len().to_string()),
            ],
        );
        let short = width < 745.0;
        let count = if short {
            format!("×{}", range.len())
        } else {
            summary.clone()
        };
        facts = facts.child(
            view()
                .min_w(px(0.0))
                .h(px(28.0))
                .justify_center()
                .px(px(if narrow { 4.0 } else { 9.0 }))
                .rounded(px(9.0))
                .bg(rgb(p.control))
                .tooltip(ui::tooltip(summary))
                .child(
                    label(count, 12.0, 580, p.ink)
                        .truncate()
                        .test_id("rton-hex-summary-selection"),
                ),
        );
    }
    if show_size {
        facts = facts.child(
            label(format_bytes(doc.len()), 12.0, 520, p.muted)
                .test_id("rton-hex-summary-size")
                .truncate(),
        );
    }

    let icon_only = width < 365.0 || (width < 410.0 && mode.chars().count() > 6);
    let ink = if insert { Palette::ON_ACCENT } else { p.ink };
    let toggle = button(mode.clone(), move || {
        grid.pending.set(None);
        grid.insert.update(|mode| *mode = !*mode);
        grid.focus.focus();
    })
    .focusable(true)
    .tooltip(ui::tooltip(mode.clone()))
    .accessibility_state(move || AccessibilityState {
        pressed: Some(ui::checked(insert)),
        ..Default::default()
    })
    .test_id("rton-hex-mode")
    .h(px(36.0))
    .px(px(if icon_only { 9.0 } else { 12.0 }))
    .gap(px(6.0))
    .flex_shrink_0()
    .bg(rgb(if insert { p.accent } else { p.control }))
    .hover(move |s| {
        s.bg(rgb(if insert {
            ui::mix(p.accent, Palette::ON_ACCENT, 8)
        } else {
            p.control_hover
        }))
    })
    .child(ui::icon(
        if insert { icons::PLUS } else { icons::EDIT },
        ink,
        18.0,
    ))
    .when(!icon_only, |v| v.child(label(mode, 13.0, 620, ink)));
    let actions = if floating {
        expressive::pair(
            toggle,
            studio::icon_action(
                p,
                i18n.t("hex-inspector-title"),
                commands::INSPECT,
                move || sheet.set(Some(Sheet::Details)),
            )
            .test_id("rton-show-byte"),
            36.0,
        )
    } else {
        Edge::Single.shape(toggle, 36.0)
    };

    view()
        .test_id("rton-hex-summary")
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h(|| px(super::summary_height()))
        .gap(px(6.0))
        .px(px(if compact { 8.0 } else { 12.0 }))
        .child(facts)
        .child(actions.flex_shrink_0())
}

fn parse_offset(value: &str, len: usize) -> Option<usize> {
    let value = value.trim();
    let digits = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .unwrap_or(value);
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    usize::from_str_radix(digits, 16)
        .ok()
        .filter(|&offset| offset < len)
}

fn jump_dialog(grid: Grid, p: Palette, i18n: I18n, close: impl Fn() + Copy + 'static) -> Dialog {
    let value = signal(String::new());
    let field = element_ref();
    let destination = computed(move || value.with(|v| parse_offset(v, grid.length.get())));
    let commit = move || {
        if let Some(offset) = destination.get_untracked() {
            grid.go(offset, grid.cursor.get_untracked().lane, false, false);
            grid.reveal(offset);
            close();
        }
    };
    after_answer(move || field.focus());
    let heading = nsh_core::t!("studio-goto-offset");
    let end = grid.len().saturating_sub(1);
    let invalid = move || value.with(|s| !s.is_empty()) && destination.get().is_none();
    dialog::dialog_layer(heading.clone(), close).child(
        dialog::panel(p)
            .p(px(20.0))
            .test_id("rton-offset-sheet")
            .w_full()
            .max_w(px(400.0))
            .gap(px(14.0))
            .child(studio::heading(p, TARGET, heading))
            .child(
                input_field(p, "0x00000000", value, || {})
                    .test_id("rton-offset-input")
                    .label(nsh_core::t!("studio-goto-hex"))
                    .h(px(48.0))
                    .rounded(px(16.0))
                    .px(px(14.0))
                    .bg(rgb(p.control))
                    .border_color(rgba(0))
                    .font_family(super::super::MONO_FONT_FAMILY)
                    .text_size(px(15.0))
                    .element_ref(&field)
                    .on_submit(move |_: &str| commit())
                    .focus(move |s| {
                        s.border_color(move || rgb(if invalid() { p.error } else { p.accent_text }))
                    })
                    .style_when(invalid, move |s| s.border_color(rgb(p.error))),
            )
            .child(
                view()
                    .gap(px(4.0))
                    .px(px(4.0))
                    .child(label(nsh_core::t!("studio-goto-hex"), 12.0, 520, p.muted))
                    .child(hex_mono(format!("0x0 – 0x{end:X}"), move || {
                        rgb(if invalid() { p.error } else { p.ink })
                    })),
            )
            .child(
                view()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.0))
                    .child(studio::action(
                        p,
                        i18n.t("unsaved-changes-cancel"),
                        icons::CLOSE,
                        false,
                        close,
                    ))
                    .child(
                        studio::action(p, nsh_core::t!("studio-goto"), icons::ARROW, true, commit)
                            .test_id("rton-offset-commit")
                            .disabled(move || destination.get().is_none()),
                    ),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::parse_offset;

    #[test]
    fn address_accepts_hex_and_never_clamps_invalid_input() {
        assert_eq!(parse_offset("0", 1), Some(0));
        assert_eq!(parse_offset(" 0Xf ", 16), Some(15));
        assert_eq!(parse_offset("0x10", 17), Some(16));
        assert_eq!(parse_offset("10", 17), Some(16));
        assert_eq!(parse_offset("0", 0), None);
        for value in ["", "0x", "10", "-1", "+1", "0 G", "FFFFFFFFFFFFFFFFF"] {
            assert_eq!(parse_offset(value, 16), None);
        }
    }
}

//! Create and apply patch dialogs, file slots and progress.
use super::*;

const WORKFLOW_NOTICE_HEIGHT: f32 = 56.0;

pub(super) fn workflow_dialog(
    state: Workspace,
    workflow: Workflow,
    palette: Palette,
    workspace_width: Memo<f32>,
) -> Dialog {
    let (title, description, second_title, second_hint, second_accept, submit, glyph) =
        match workflow {
            Workflow::Create => (
                nsh_core::t!("studio-patch-create"),
                nsh_core::t!("studio-patch-compare"),
                nsh_core::t!("studio-patch-target"),
                "RSB / OBB",
                ARCHIVE_ACCEPT,
                nsh_core::t!("studio-patch-make"),
                "M4 5h7l2 2h7v12H4zM12 10v6M9 13h6",
            ),
            Workflow::Apply => (
                nsh_core::t!("studio-patch-apply"),
                nsh_core::t!("studio-patch-rebuild"),
                nsh_core::t!("studio-patch-file"),
                "RSBP / .rsbpatch",
                PATCH_ACCEPT,
                nsh_core::t!("studio-patch-export"),
                "M4 5h7l2 2h7v12H4zM8 13h8M13 10l3 3-3 3",
            ),
        };
    let panel_width = || (window().width.0 - 32.0).clamp(0.0, 648.0);
    let panel_height = || (window().height.0 - 32.0).clamp(0.0, 720.0);
    let side_by_side = computed(|| window().width.0 >= 610.0);
    let content_height = signal(0.0_f32);
    let footer_height = signal(72.0_f32);
    let inset = move || px(if side_by_side.get() { 24.0 } else { 16.0 });
    let preferred_height = move || match content_height.get() {
        0.0 if side_by_side.get() => 406.0,
        0.0 => 502.0,
        body => body + footer_height.get() + 2.0,
    };
    let notice_bottom = || {
        let width = window().width.0;
        if width > 1200.0 {
            37.0
        } else if width > 720.0 {
            29.0
        } else {
            24.0
        }
    };
    let has_notice = move || state.io.status.with(Option::is_some);
    // Use a separate bottom notice when clear of the dialog. On shallow
    // screens, reserve a separate readable tray instead of covering the
    // scrolling form or moving the action buttons when a result arrives.
    let in_card = computed(move || {
        let free_below = (window().height.0 - preferred_height()) / 2.0;
        free_below < notice_bottom() + WORKFLOW_NOTICE_HEIGHT + 8.0
    });
    let tray = move || {
        if in_card.get() && has_notice() {
            WORKFLOW_NOTICE_HEIGHT.min((panel_height() - footer_height.get() - 48.0).max(0.0))
        } else {
            0.0
        }
    };
    let wrap = move || {
        SharedString::from(if side_by_side.get() {
            "repeat(2, minmax(0, 1fr))"
        } else {
            "minmax(0, 1fr)"
        })
    };
    let body = view()
        .w_full()
        .px(inset)
        .pt(inset)
        .gap(px(16.0))
        .on_layout(move |bounds: &Bounds<Points>| {
            let height = bounds.size.height.0;
            if content_height.get_untracked() != height {
                content_height.set(height);
            }
        })
        .child(
            view()
                .test_id("rsb-patch-workflow-heading")
                .flex_row()
                .justify_between()
                .items_start()
                .gap(px(12.0))
                .child(when(
                    move || side_by_side.get(),
                    move || {
                        view()
                            .size(px(48.0))
                            .rounded(px(17.0))
                            .items_center()
                            .justify_center()
                            .bg(rgb(palette.accent_soft))
                            .child(icon(glyph, palette.on_soft, 25.0))
                    },
                ))
                .child(
                    view()
                        .min_w(px(0.0))
                        .flex_1()
                        .child(
                            label(title.clone(), 22.0, 660, palette.ink)
                                .role(AccessibilityRole::Header)
                                .test_id("rsb-patch-workflow-title")
                                .line_height(px(28.0))
                                .letter_spacing(px(-0.2)),
                        )
                        .child(
                            label(description, 13.0, 450, palette.muted)
                                .test_id("rsb-patch-workflow-caption")
                                .line_height(px(19.0))
                                .mt(px(6.0)),
                        ),
                )
                .child(
                    studio::icon_action(palette, nsh_core::t!("studio-close"), CLOSE, move || {
                        state.cancel()
                    })
                    .focus_visible(move |s| s.outline(px(0.0)).bg(rgb(palette.control_hover)))
                    .test_id("rsb-patch-workflow-close")
                    .disabled(move || state.io.busy.get()),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(dynamic(move || {
                    let files = u64::from(state.draft.before.with(Option::is_some))
                        + u64::from(state.draft.other.with(Option::is_some));
                    view()
                        .flex_1()
                        .gap(px(8.0))
                        .child(
                            label(
                                format!("{}   {files} / 2", nsh_core::t!("studio-entries")),
                                14.0,
                                620,
                                palette.ink,
                            )
                            .test_id("patch-input-count"),
                        )
                        .child(expressive::connected().children((0..2).map(move |index| {
                            view()
                                .flex_1()
                                .h(px(6.0))
                                .rounded_full()
                                .bg(rgb(if index < files {
                                    palette.accent
                                } else {
                                    palette.control_hover
                                }))
                        })))
                }))
                .child((workflow == Workflow::Create).then(|| {
                    studio::icon_action(
                        palette,
                        nsh_core::t!("studio-swap-sources"),
                        "M3 7h17m-4-4 4 4-4 4m5 6H4m4-4-4 4 4 4",
                        move || {
                            let draft = state.draft;
                            let left = draft.before.get_untracked();
                            let right = draft.other.get_untracked();
                            batch(|| {
                                draft.before.set(right);
                                draft.other.set(left);
                                state.io.status.set(None);
                            });
                        },
                    )
                    .test_id("patch-swap-sources")
                    .disabled(move || {
                        state.io.busy.get()
                            || (state.draft.before.with(Option::is_none)
                                && state.draft.other.with(Option::is_none))
                    })
                })),
        )
        .child(
            view()
                .test_id("rsb-patch-workflow-slots")
                .grid()
                .grid_template_columns(wrap)
                .gap(px(3.0))
                .child(
                    file_slot(
                        state,
                        state.draft.before,
                        palette,
                        nsh_core::t!("studio-patch-source"),
                        "RSB / OBB",
                        ARCHIVE_ACCEPT,
                        true,
                    )
                    .test_id("rsb-patch-workflow-before"),
                )
                .child(
                    file_slot(
                        state,
                        state.draft.other,
                        palette,
                        second_title,
                        second_hint,
                        second_accept,
                        false,
                    )
                    .test_id("rsb-patch-workflow-other"),
                ),
        )
        .child(workflow_modes(state, palette));
    // The two actions can wrap in translation. Measure the actual footer
    // and give the remaining space to the independently scrollable form.
    let footer = view()
        .test_id("rsb-patch-workflow-footer")
        .w_full()
        .flex_shrink_0()
        .px(inset)
        .pt(px(16.0))
        .pb(inset)
        .on_layout(move |b: &Bounds<Points>| {
            if b.size.height.0 != footer_height.get_untracked() {
                footer_height.set(b.size.height.0);
            }
        })
        .child(
            view()
                .test_id("rsb-patch-workflow-buttons")
                .flex_row()
                .flex_wrap()
                .justify_end()
                .gap(px(8.0))
                .child(
                    workflow_button(palette, nsh_core::t!("studio-cancel"), None, move || {
                        state.cancel()
                    })
                    .test_id("rsb-patch-workflow-cancel")
                    .disabled(move || state.io.busy.get()),
                )
                .child(
                    workflow_button(palette, submit, Some(glyph), move || state.submit())
                        .test_id("rsb-patch-workflow-submit")
                        .disabled(move || {
                            state.io.busy.get()
                                || state.draft.before.with(Option::is_none)
                                || state.draft.other.with(Option::is_none)
                        }),
                ),
        );
    crate::ui::dialog::workspace_modal()
        .animation(ModalAnimation::None)
        .label(title)
        .close_on_escape(move || !state.io.busy.get())
        .close_on_backdrop_press(false)
        .on_cancel(move || state.cancel())
        .bg(rgba(0))
        .items_center()
        .justify_center()
        .child(
            view()
                .test_id("rsb-patch-workflow-backdrop")
                .absolute()
                .inset_0()
                .focusable(false)
                .on_press(move || state.cancel())
                .child(dialog::workspace_scrim())
                .child(dialog::toolbar_shade()),
        )
        .child(when(
            move || !in_card.get() && has_notice(),
            move || {
                let inset = || {
                    if window().width.0 > 1200.0 {
                        37.0
                    } else {
                        17.0
                    }
                };
                workflow_notice(state, palette, false)
                    .test_id("rsb-patch-workflow-status")
                    .absolute()
                    .left(move || {
                        let [origin, _] =
                            crate::shell::workspace_origin(window().width.0, workspace_width.get());
                        px(origin + inset())
                    })
                    .right(move || px(inset()))
                    .bottom(move || px(notice_bottom()))
            },
        ))
        .child(
            dialog::panel(palette)
                .test_id("rsb-patch-workflow")
                .w(move || px(panel_width()))
                .overflow_hidden()
                .child(
                    scroll()
                        .w_full()
                        .min_h(px(0.0))
                        .max_h(move || {
                            let reserved = tray();
                            let cap = if reserved > 0.0 {
                                panel_height().min(preferred_height())
                            } else {
                                panel_height()
                            };
                            px((cap - 2.0 - reserved - footer_height.get()).max(0.0))
                        })
                        .test_id("rsb-patch-workflow-scroll")
                        .child(body),
                )
                .child(footer)
                .child(when(
                    move || tray() > 0.0,
                    move || {
                        workflow_notice(state, palette, true)
                            .test_id("rsb-patch-workflow-status")
                            .h(move || px(tray()))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .border_t_1()
                            .border_color(rgb(palette.border))
                    },
                )),
        )
}

fn workflow_notice(state: Workspace, p: Palette, in_card: bool) -> View {
    view()
        .min_h(px(38.0))
        .justify_center()
        .pointer_events(PointerEvents::None)
        .when(!in_card, |s| {
            s.rounded(px(16.0))
                .bg(rgb(p.tool_surface()))
                .px(px(14.0))
                .py(px(7.0))
                .shadow(ui::document_shadow(p.dark))
        })
        .child(dynamic(move || {
            state.io.status.get().map(|(message, tone)| {
                let (ink, role) = match tone {
                    Tone::Normal => (p.accent_text, AccessibilityRole::Summary),
                    Tone::Warning => (p.warning, AccessibilityRole::Summary),
                    Tone::Error => (p.error, AccessibilityRole::Alert),
                };
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(9.0))
                    .child(ui::notice_mark(ink, tone, state.io.busy.get()))
                    .child(
                        label(message, 12.0, 540, ink)
                            .flex_1()
                            .line_height(px(17.0))
                            .number_of_lines(3)
                            .role(role),
                    )
            })
        }))
}

fn workflow_button(
    palette: Palette,
    title: impl Into<SharedString>,
    glyph: Option<&'static str>,
    press: impl Fn() + 'static,
) -> View {
    let title = title.into();
    let action = if let Some(glyph) = glyph {
        studio::action(palette, title, glyph, true, press)
    } else {
        button(title.clone(), press)
            .h(px(40.0))
            .px(px(18.0))
            .rounded_full()
            .focusable(true)
            .bg(rgb(palette.control))
            .hover(move |s| s.bg(rgb(palette.control_hover)))
            .disabled_style(|s| s.opacity(0.4))
            .child(label(title, 14.0, 600, palette.ink))
    };
    Edge::Single
        .shape(action, 40.0)
        .style_when(|| window().width.0 < 440.0, |s| s.flex_grow(1.0))
}

fn file_slot(
    state: Workspace,
    slot: Signal<Option<Input>>,
    palette: Palette,
    title: impl Into<SharedString>,
    hint: &'static str,
    accept: &'static str,
    first: bool,
) -> View {
    let title = title.into();
    let loaded = move || slot.with(Option::is_some);
    button(title.clone(), move || state.choose_input(slot, accept))
        .min_w(px(0.0))
        .h(px(92.0))
        .w_full()
        .flex_row()
        .gap(px(12.0))
        .p(px(12.0))
        .justify_start()
        .focusable(true)
        .rounded(px(6.0))
        .style_when(
            || window().width.0 >= 610.0,
            move |s| {
                if first {
                    s.rounded_l(px(22.0))
                } else {
                    s.rounded_r(px(22.0))
                }
            },
        )
        .style_when(
            || window().width.0 < 610.0,
            move |s| {
                if first {
                    s.rounded_t(px(22.0))
                } else {
                    s.rounded_b(px(22.0))
                }
            },
        )
        .border_1()
        .border_dashed()
        .border_color(rgb(mix(palette.border, palette.muted, 42)))
        .bg(rgb(palette.control))
        .style_when(loaded, move |style| {
            style
                .border_solid()
                .border_color(rgb(palette.accent_soft))
                .bg(rgb(palette.accent_soft))
        })
        .hover(move |style| {
            style
                .border_solid()
                .border_color(rgb(palette.accent_text))
                .bg(rgb(mix(palette.accent_soft, palette.accent, 8)))
        })
        .transition_colors()
        .duration(160.0)
        .style_when(reduce_motion, |s| s.transition_none())
        .disabled(move || state.io.busy.get())
        .child(
            view()
                .test_id("rsb-patch-workflow-slot-icon")
                .size(px(40.0))
                .flex_shrink_0()
                .rounded(move || px(if loaded() { 20.0 } else { 13.0 }))
                .items_center()
                .justify_center()
                .bg(move || {
                    rgb(if loaded() {
                        palette.accent
                    } else {
                        palette.tool_surface()
                    })
                })
                .child(dynamic(move || {
                    if loaded() {
                        icon(CHECK, Palette::ON_ACCENT, 20.0)
                    } else {
                        icon(FOLDER, palette.accent_text, 20.0)
                    }
                })),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(
                    label(title, 15.0, 640, palette.ink)
                        .line_height(px(17.0))
                        .number_of_lines(1),
                )
                .child(dynamic(move || {
                    let (name, size) = slot.with(|input| {
                        input.as_ref().map_or_else(
                            || (hint.to_owned(), nsh_core::t!("desk-open").to_string()),
                            |input| (input.name().to_owned(), ui::units(input.size())),
                        )
                    });
                    view()
                        .gap(px(4.0))
                        .child(
                            label(name.clone(), 13.0, 540, palette.muted)
                                .tooltip(crate::ui::tooltip(name))
                                .line_height(px(16.0))
                                .truncate(),
                        )
                        .child(
                            label(size, 12.0, 540, palette.accent_text)
                                .line_height(px(14.0))
                                .number_of_lines(1),
                        )
                })),
        )
}

fn workflow_modes(state: Workspace, p: Palette) -> View {
    let title = nsh_core::t!("studio-patch-mode");
    view()
        .test_id("rsb-patch-workflow-mode")
        .gap(px(10.0))
        .child(
            view()
                .test_id("rsb-patch-workflow-mode-heading")
                .gap(px(3.0))
                .child(label(title.clone(), 16.0, 640, p.ink).line_height(px(21.0)))
                .child(
                    label(nsh_core::t!("studio-patch-match"), 13.0, 460, p.muted)
                        .line_height(px(18.0)),
                ),
        )
        .child(
            expressive::connected()
                .test_id("rsb-patch-workflow-options")
                .role(AccessibilityRole::Group)
                .label(title)
                .items_stretch()
                .child(
                    mode_option(
                        state,
                        p,
                        PatchMode::Stored,
                        "Stored",
                        nsh_core::t!("studio-patch-stored"),
                    )
                    .test_id("rsb-patch-workflow-stored"),
                )
                .child(
                    mode_option(
                        state,
                        p,
                        PatchMode::Raw,
                        "Raw",
                        nsh_core::t!("studio-patch-raw"),
                    )
                    .test_id("rsb-patch-workflow-raw"),
                ),
        )
}

fn mode_option(
    state: Workspace,
    p: Palette,
    mode: PatchMode,
    title: &'static str,
    description: impl Into<SharedString>,
) -> View {
    let selected = move || state.draft.mode.get() == mode;
    let action = button(title, move || state.draft.mode.set(mode))
        .min_w(px(0.0))
        .flex_1()
        .min_h(px(72.0))
        .items_start()
        .justify_start()
        .flex_col()
        .gap(px(4.0))
        .px(px(14.0))
        .py(px(10.0))
        .bg(move || rgb(if selected() { p.accent_soft } else { p.control }))
        .hover(move |s| s.bg(rgb(mix(p.accent_soft, p.accent, 10))))
        .focusable(true)
        .accessibility_state(move || AccessibilityState {
            pressed: Some(crate::ui::checked(selected())),
            ..Default::default()
        })
        .disabled(move || state.io.busy.get())
        .child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .gap(px(8.0))
                .child(
                    label(title, 15.0, 660, p.ink)
                        .flex_1()
                        .line_height(px(20.0))
                        .text_color(move || rgb(if selected() { p.on_soft } else { p.ink })),
                )
                .child(
                    view()
                        .size(px(20.0))
                        .rounded_full()
                        .border_1()
                        .border_color(move || rgb(if selected() { p.accent } else { p.faint }))
                        .bg(move || if selected() { rgb(p.accent) } else { rgba(0) })
                        .items_center()
                        .justify_center()
                        .child(when(selected, move || {
                            icon(CHECK, Palette::ON_ACCENT, 14.0)
                        })),
                ),
        )
        .child(
            label(description, 12.0, 480, p.muted)
                .line_height(px(17.0))
                .text_color(move || rgb(if selected() { p.on_soft } else { p.muted })),
        );
    let edge = if mode == PatchMode::Stored {
        Edge::First
    } else {
        Edge::Last
    };
    edge.shape(action, 40.0)
        .style_when(selected, |s| s.rounded_l(px(20.0)).rounded_r(px(20.0)))
}

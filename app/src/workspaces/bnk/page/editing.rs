use super::*;

pub(super) fn header_editor(state: Workspace, tab: Tab, palette: Palette) -> View {
    let field = |name: String, value, test| {
        view()
            .grid()
            .grid_template_columns(SharedString::from("minmax(90px, 0.8fr) minmax(0px, 1.2fr)"))
            .items_center()
            .gap(px(9.0))
            .child(form::field_label(palette, name.clone()))
            .child(
                form::input_field(palette, name, value, || {})
                    .keyboard_type(KeyboardType::Number)
                    .submit_behavior(SubmitBehavior::Submit)
                    .on_submit(move |_: &str| state.edit_header(tab))
                    .text_right()
                    .test_id(test)
                    .disabled(move || state.io.busy.get()),
            )
    };
    section_card(palette, "BKHD")
        .test_id("bnk-header-editor")
        .bg(rgb(mix(palette.control, palette.accent, 5)))
        .border_color(rgb(mix(palette.border, palette.accent, 22)))
        .gap(px(8.0))
        .child(view().h(px(0.0)).flex_shrink_0())
        .child(field("Bank ID".to_owned(), tab.bank_id, "bnk-bank-id"))
        .child(field(
            nsh_core::t!("bnk.language-id"),
            tab.language,
            "bnk-language",
        ))
        .child(
            studio::action(
                palette,
                nsh_core::t!("bnk.apply-header"),
                APPLY,
                true,
                move || state.edit_header(tab),
            )
            .test_id("bnk-header-apply")
            .disabled(move || state.io.busy.get()),
        )
}

pub(super) fn hirc_editor(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    key: (usize, usize),
    initial: String,
) -> View {
    let initial: Arc<str> = initial.into();
    let baseline = initial.clone();
    let version = signal(0_u32);
    section_card(palette, "HIRC JSON")
        .test_id("bnk-hirc-section")
        .child(dynamic(move || {
            // Do not track draft edits here. Remount only on a deliberate Reset
            // or after the underlying selected object changes.
            version.get();
            let start = tab
                .hirc_drafts
                .with_untracked(|drafts| drafts.get(&key).cloned())
                .unwrap_or_else(|| baseline.clone());
            let baseline = baseline.clone();
            view()
                .w_full()
                .h(|| px((window().height.0 * 0.26).clamp(170.0, 340.0)))
                .min_w(px(0.0))
                .rounded(px(12.0))
                .overflow_hidden()
                .bg(rgb(palette.card))
                .border_1()
                .border_color(rgb(palette.faint))
                .p(px(4.0))
                .test_id("bnk-hirc-editor")
                .focusable(false)
                .child(
                    editor()
                        .default_value(SharedString::from(start.to_string()))
                        .language("json")
                        .accessibility_label(nsh_core::t!("bnk.json-editor"))
                        .soft_wrap(true)
                        .line_numbers(false)
                        .folding(false)
                        .indent_guides(false)
                        .font_size(Points(13.0))
                        .line_height(Points(20.0))
                        .read_only(move || state.io.busy.get())
                        .styles(editor_styles(palette))
                        .on_change(move |text: &SharedString| {
                            tab.hirc_drafts.update(|drafts| {
                                if text.as_str() == baseline.as_ref() {
                                    drafts.remove(&key);
                                } else {
                                    drafts.insert(key, Arc::from(text.as_str()));
                                }
                            });
                        })
                        .size_full(),
                )
        }))
        .child(
            view()
                .test_id("bnk-hirc-actions")
                .flex_row()
                .flex_wrap()
                .justify_end()
                .gap(px(6.0))
                .child(
                    hirc_action(palette, nsh_core::t!("common.reset"), false, move || {
                        tab.hirc_drafts.update(|drafts| {
                            drafts.remove(&key);
                        });
                        version.update(|count| *count = count.wrapping_add(1));
                    })
                    .test_id("bnk-hirc-reset")
                    .disabled(move || state.io.busy.get()),
                )
                .child(
                    hirc_action(palette, nsh_core::t!("bnk.apply-json"), true, move || {
                        let draft = tab
                            .hirc_drafts
                            .with_untracked(|drafts| drafts.get(&key).cloned());
                        state.edit_hierarchy(
                            tab,
                            key.0,
                            key.1,
                            draft.as_deref().unwrap_or(&initial),
                        );
                    })
                    .test_id("bnk-hirc-apply")
                    .disabled(move || state.io.busy.get()),
                ),
        )
        .child(
            label(
                nsh_core::t!("bnk.validation-note"),
                11.0,
                400,
                palette.faint,
            )
            .test_id("bnk-hirc-note")
            .line_height(px(14.0))
            .mt(px(-1.0)),
        )
}

fn hirc_action(
    palette: Palette,
    title: impl Into<SharedString>,
    primary: bool,
    action: impl Fn() + 'static,
) -> View {
    studio::action(
        palette,
        title,
        if primary { APPLY } else { studio::UNDO },
        primary,
        action,
    )
}

pub(super) fn media_actions(
    state: Workspace,
    tab: Tab,
    palette: Palette,
    media: &MediaSummary,
    verified: bool,
) -> View {
    use lawnforge_handoff::EntryAction;
    let disabled = !media.readable() || media.streamed() && !verified;
    let action = media.action;
    let (label, glyph) = match action {
        EntryAction::Tool(ToolKind::Wem) if media.prefetch && verified => {
            (nsh_core::t!("bnk.open-full"), PLAY)
        }
        EntryAction::Tool(ToolKind::Wem) if media.prefetch => {
            (nsh_core::t!("bnk.open-prefix"), PLAY)
        }
        EntryAction::Tool(ToolKind::Wem) => (nsh_core::t!("bnk.open-wem"), PLAY),
        _ if disabled => (nsh_core::t!("bnk.open-wem"), PLAY),
        _ => crate::workspaces::archive_browser::entry::command(action)
            .unwrap_or_else(|| (nsh_core::t!("archive-open"), ui::OPEN_FOLDER)),
    };
    let blocked = computed(move || disabled || state.io.busy.get());
    let (open, save, replace) = (media.clone(), media.clone(), media.clone());
    view()
        .test_id("bnk-media-actions")
        .min_w(px(0.0))
        .gap(px(6.0))
        .child(
            media_action(
                palette,
                label,
                glyph,
                true,
                computed(move || blocked.get() || action == EntryAction::Archive),
                move || state.open_media(tab, open.clone()),
            )
            .test_id("bnk-media-open"),
        )
        .child(
            media_action(
                palette,
                if media.prefetch {
                    nsh_core::t!("bnk.extract-prefix")
                } else if media.extension == "wem" {
                    nsh_core::t!("bnk.extract-wem")
                } else {
                    nsh_core::t!("archive-extract")
                },
                SAVE_WEM,
                false,
                blocked,
                move || state.export_media(tab, save.clone(), false),
            )
            .test_id("bnk-media-export"),
        )
        .child((media.prefetch && verified).then(|| {
            let full = media.clone();
            media_action(
                palette,
                nsh_core::t!("bnk.extract-full"),
                SAVE_WEM,
                false,
                blocked,
                move || state.export_media(tab, full.clone(), true),
            )
            .test_id("bnk-media-export-full")
        }))
        .child(
            (media.replaceable() || !media.readable() && !media.needs_external()).then(|| {
                media_action(
                    palette,
                    nsh_core::t!("bnk.replace-wem"),
                    REPLACE,
                    false,
                    blocked,
                    move || state.replace_media(tab, replace.clone()),
                )
                .test_id("bnk-media-replace")
            }),
        )
}

fn media_action(
    palette: Palette,
    title: impl Into<SharedString>,
    path: &'static str,
    primary: bool,
    blocked: Memo<bool>,
    action: impl Fn() + 'static,
) -> View {
    let ink = if primary { 0x17181a } else { palette.muted };
    let background = rgb(if primary {
        palette.accent
    } else {
        palette.control
    });
    let border = if primary {
        rgba(0)
    } else {
        rgb(palette.border)
    };
    let title = title.into();
    let hover_ink = move || {
        rgb(if blocked.get() {
            ink
        } else {
            palette.accent_text
        })
    };
    // One vector, themed by the same NSH group state as its text.
    let icon = ImageSrc::svg_markup(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    ));
    button(title.clone(), action)
        .focusable(true)
        .group()
        .w_full()
        .h(px(40.0))
        .px(px(9.0))
        .gap(px(7.0))
        .rounded(px(20.0))
        .border_1()
        .border_color(border)
        .bg(background)
        .hover(move |style| {
            style.bg(rgb(palette.accent_soft)).border_color(rgb(mix(
                palette.border,
                palette.accent,
                28,
            )))
        })
        .disabled(move || blocked.get())
        .disabled_style(move |style| style.opacity(0.36).bg(background).border_color(border))
        .child(
            svg(icon)
                .test_id("bnk-media-action-icon")
                .w(px(17.0))
                .h(px(17.0))
                .flex_shrink_0()
                .text_color(rgb(ink))
                .group_hover(move |style| style.text_color(hover_ink)),
        )
        .child(
            label(title, 13.0, 620, ink)
                .line_height(px(14.0))
                .number_of_lines(1)
                .group_hover(move |style| style.text_color(hover_ink)),
        )
}

pub(super) fn media_note(palette: Palette) -> View {
    card(palette, 13.0)
        .test_id("bnk-media-notice")
        .px(px(10.0))
        .py(px(9.0))
        .bg(rgb(palette.accent_soft))
        .border_color(rgb(mix(palette.border, palette.accent, 18)))
        .child(
            label(nsh_core::t!("bnk.replace-note"), 11.0, 400, palette.muted)
                .test_id("bnk-media-notice-text")
                .w_full()
                .line_height(px(14.0)),
        )
}

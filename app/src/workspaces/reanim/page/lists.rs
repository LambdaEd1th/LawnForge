use super::*;

pub(super) fn track_panel(state: ReanimWorkspace, tab: ReanimTab, palette: Palette) -> View {
    let blocked = move || state.blocked(tab);
    let count = computed(move || tab.doc.with(|doc| doc.animation.tracks.len()));
    let selected = computed(move || tab.selection.with(|selection| selection.main));
    detail_panel(palette)
        .test_id("reanim-tracks")
        .child(panel_heading(
            palette,
            TRACKS,
            nsh_core::t!("studio-tracks"),
            view()
                .flex_row()
                .gap(px(4.0))
                .child(
                    surface::symbol_button(
                        palette,
                        nsh_core::t!("animation.add-track"),
                        PLUS,
                        move || state.change(tab, Change::AddTrack),
                    )
                    .disabled(blocked)
                    .test_id("reanim-add-track"),
                )
                .child(
                    surface::symbol_button(
                        palette,
                        nsh_core::t!("animation.remove-track"),
                        TRASH,
                        move || state.change(tab, Change::RemoveTrack),
                    )
                    .disabled(move || blocked() || count.get() == 0)
                    .test_id("reanim-remove-track"),
                ),
        ))
        .child(when(
            move || count.get() == 0,
            move || placeholder(palette, nsh_core::t!("animation.no-track"), false),
        ))
        .child(detail_rows(
            live_rows(count, ROW_PITCH, move |index| {
                let (name, detail) = tab.doc.with(|doc| {
                    let item = doc.animation.tracks.get(index);
                    item.map(|track| {
                        (
                            model::track_name(track, index),
                            format!(
                                "{} {}",
                                track.transforms.len(),
                                nsh_core::t!("studio-frames")
                            ),
                        )
                    })
                    .unwrap_or_default()
                });
                view().px(px(8.0)).child(
                    row(
                        palette,
                        name,
                        detail,
                        (index + 1).to_string(),
                        selected.get() == index,
                        move || {
                            tab.selection.set(Selection {
                                main: index,
                                frame: 0,
                            });
                        },
                    )
                    .test_id("reanim-track-row"),
                )
            }),
            "reanim-track-scroll",
            move || count.get() > 0,
        ))
        .child(dynamic(move || {
            let selected = selected.get();
            tab.form_epoch.get();
            tab.doc
                .with_untracked(|doc| {
                    doc.animation
                        .tracks
                        .get(selected)
                        .map(|item| item.name.clone())
                })
                .map(|name| {
                    field(
                        palette,
                        nsh_core::t!("animation.track-name"),
                        "",
                        name,
                        blocked,
                        move |value| {
                            state.change(tab, Change::TrackName(value.to_owned()));
                        },
                    )
                    .px(px(12.0))
                    .pt(px(10.0))
                    .pb(px(12.0))
                    .border_t_1()
                    .border_color(rgb(palette.border))
                })
        }))
}

pub(super) fn frame_panel(
    state: ReanimWorkspace,
    tab: ReanimTab,
    palette: Palette,
    frame_list: ElementRef,
) -> View {
    let blocked = move || state.blocked(tab);
    let track = computed(move || tab.selection.with(|item| item.main));
    let frame = computed(move || tab.selection.with(|item| item.frame));
    let length = computed(move || {
        tab.doc.with(|doc| {
            doc.animation
                .tracks
                .get(track.get())
                .map(|track| track.transforms.len())
        })
    });
    let slice = computed(move || {
        let count = length.get().unwrap_or(0);
        let final_page = count.saturating_sub(1) / FRAMES_PER_PAGE;
        let page = (frame.get() / FRAMES_PER_PAGE).min(final_page);
        let start = page * FRAMES_PER_PAGE;
        (
            page,
            final_page,
            start,
            (start + FRAMES_PER_PAGE).min(count),
        )
    });
    let choose = move |frame| {
        tab.selection.set(Selection {
            main: track.get_untracked(),
            frame,
        })
    };
    detail_panel(palette)
        .test_id("reanim-frames")
        .child(panel_heading(
            palette,
            FRAMES,
            nsh_core::t!("animation.frames"),
            view()
                .flex_row()
                .gap(px(4.0))
                .child(
                    surface::symbol_button(
                        palette,
                        nsh_core::t!("animation.add-frame"),
                        PLUS,
                        move || state.change(tab, Change::AddFrame),
                    )
                    .disabled(move || blocked() || length.get().is_none())
                    .test_id("reanim-add-frame"),
                )
                .child(
                    surface::symbol_button(
                        palette,
                        nsh_core::t!("animation.remove-frame"),
                        TRASH,
                        move || state.change(tab, Change::RemoveFrame),
                    )
                    .disabled(move || blocked() || length.get().unwrap_or(0) == 0)
                    .test_id("reanim-remove-frame"),
                ),
        ))
        .child(when(
            move || length.get().is_none(),
            move || placeholder(palette, nsh_core::t!("animation.choose-track"), true),
        ))
        .child(when(
            move || length.get() == Some(0),
            move || placeholder(palette, nsh_core::t!("animation.no-frame"), false),
        ))
        .child(
            detail_rows(
                live_rows(
                    move || {
                        let (_, _, start, end) = slice.get();
                        end - start
                    },
                    ROW_PITCH,
                    move |offset| {
                        let (_, _, start, _) = slice.get();
                        let index = start + offset;
                        let Some((title, detail, hidden)) = tab.doc.with(|doc| {
                            let frame = doc
                                .animation
                                .tracks
                                .get(track.get())?
                                .transforms
                                .get(index)?;
                            Some((
                                model::frame_title(frame),
                                model::frame_detail(frame, &nsh_core::t!("animation.hidden"))
                                    .unwrap_or_else(|| nsh_core::t!("animation.inherit")),
                                frame.f == Some(-1.0),
                            ))
                        }) else {
                            return view();
                        };
                        let color = if hidden {
                            palette.error
                        } else {
                            palette.accent
                        };
                        view().px(px(8.0)).child(
                            row(
                                palette,
                                title,
                                detail,
                                index.to_string(),
                                frame.get() == index,
                                move || choose(index),
                            )
                            .label(format!("Frame {index}"))
                            .test_id("reanim-frame-row")
                            .child(
                                view()
                                    .test_id("reanim-frame-state")
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded(px(3.0))
                                    .bg(rgb(color))
                                    .flex_shrink_0(),
                            ),
                        )
                    },
                ),
                "reanim-frame-scroll",
                move || length.get().unwrap_or(0) > 0,
            )
            // Keep the virtual list mounted, but only give it layout space
            // while a track exists. The no-track hint fills the body instead.
            .element_ref(&frame_list)
            .style_when(move || length.get().is_none(), |style| style.hidden()),
        )
        .child(when(
            move || length.get().is_some(),
            move || {
                pagination()
                    .compact(true)
                    .page(move || u32::try_from(slice.get().0 + 1).unwrap_or(u32::MAX))
                    .total_pages(move || u32::try_from(slice.get().1 + 1).unwrap_or(u32::MAX))
                    .accessibility_label(nsh_core::t!("animation.paging"))
                    .previous_accessibility_label(nsh_core::t!("common.previous"))
                    .next_accessibility_label(nsh_core::t!("common.next"))
                    .item_class(format!(
                        "bg-[#{:06x}] hover:bg-[#{:06x}] disabled:opacity-[0.38]",
                        palette.control, palette.control_hover
                    ))
                    .item_style(move |style| {
                        style
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(px(9.0))
                            .flex_shrink_0()
                            .border_1()
                            .border_color(rgb(palette.border))
                            .items_center()
                            .justify_center()
                            .cursor(Cursor::Pointer)
                    })
                    .render_item(move |item: &PaginationItemState| {
                        let (id, glyph) = if item.kind == PaginationItemKind::Previous {
                            ("reanim-prev-page", PREV)
                        } else {
                            ("reanim-next-page", NEXT)
                        };
                        view()
                            .test_id(id)
                            .w_full()
                            .h_full()
                            .items_center()
                            .justify_center()
                            .child(icon(glyph, palette.ink, 13.0))
                    })
                    .on_change(move |&page: &u32| {
                        choose((page.saturating_sub(1) as usize) * FRAMES_PER_PAGE)
                    })
                    .test_id("reanim-frame-pagination")
                    .h(px(43.0))
                    .items_center()
                    .justify_center()
                    .gap(px(10.0))
                    .px(px(9.0))
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    .child(dynamic(move || {
                        let (page, final_page, _, _) = slice.get();
                        label(
                            format!("{} / {}", page + 1, final_page + 1),
                            12.0,
                            550,
                            palette.muted,
                        )
                        .test_id("reanim-frame-page-label")
                        .min_w(px(55.0))
                        .text_center()
                    }))
            },
        ))
}

fn row(
    palette: Palette,
    title: String,
    detail: String,
    index: String,
    selected: bool,
    action: impl Fn() + 'static,
) -> View {
    let face = if palette.dark {
        palette.control
    } else {
        palette.card
    };
    let active_border = mix(palette.border, palette.accent, 38);
    button(SharedString::from(title.clone()), action)
        .accessibility_state(AccessibilityState {
            selected,
            ..Default::default()
        })
        .focusable(true)
        .flex_row()
        .w_full()
        .h(px(ROW_HEIGHT))
        .gap(px(9.0))
        .items_center()
        .justify_start()
        .px(px(9.0))
        .rounded(px(11.0))
        .border_1()
        .border_color(if selected {
            rgb(active_border).alpha(1.0)
        } else {
            rgba(0)
        })
        .bg(if selected {
            rgb(palette.accent_soft).alpha(1.0)
        } else {
            rgba(0)
        })
        .hover(move |style| {
            style.bg(if selected {
                rgb(palette.accent_soft).alpha(1.0)
            } else {
                rgb(face)
            })
        })
        .child(
            view()
                .test_id("reanim-row-index")
                .w(px(35.0))
                .h(px(34.0))
                .rounded(px(12.0))
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .bg(rgb(face))
                .child(
                    label(index, 11.0, 400, palette.muted)
                        .font_family("ui-monospace, SFMono-Regular, Menlo, monospace"),
                ),
        )
        .child(
            view()
                .min_w(px(0.0))
                .flex_1()
                .gap(px(3.0))
                .child(label(title, 13.0, 630, palette.ink).number_of_lines(1))
                .child(label(detail, 12.0, 450, palette.muted).number_of_lines(1)),
        )
}

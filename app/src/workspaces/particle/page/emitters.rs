use super::*;

pub(super) fn emitter_list(state: ParticleWorkspace, tab: DocumentTab, palette: Palette) -> View {
    let blocked = move || state.blocked(tab);
    let count = computed(move || {
        tab.doc.with(|doc| match doc.as_ref() {
            ParticleDocument::Particle { particles, .. } => particles.emitters.len(),
            _ => 0,
        })
    });
    let version = computed(move || {
        tab.doc.with(|doc| match doc.as_ref() {
            ParticleDocument::Particle { version, .. } => *version,
            ParticleDocument::Trail(_) => model::parse_version("pc"),
        })
    });
    panel(palette)
        .test_id("particle-emitters")
        .child(
            view()
                .test_id("particle-emitter-tools")
                .h(px(36.0))
                .flex_shrink_0()
                .flex_row()
                .justify_between()
                .items_center()
                .gap(px(6.0))
                .child(dynamic(move || {
                    studio::heading(palette, EMITTER, nsh_core::t!("animation.emitters"))
                        .child(studio::badge(palette, count.get().to_string()))
                }))
                .child(
                    view()
                        .flex_row()
                        .gap(px(4.0))
                        .child(
                            studio::icon_action(
                                palette,
                                nsh_core::t!("animation.add-emitter"),
                                PLUS,
                                move || {
                                    if state.edit(tab, true, true, |doc, selected| {
                                        let ParticleDocument::Particle { particles, .. } = doc
                                        else {
                                            return false;
                                        };
                                        selected.main = particles.emitters.len();
                                        particles.emitters.push(ParticlesEmitter {
                                            name: Some(format!("Emitter {}", selected.main + 1)),
                                            ..Default::default()
                                        });
                                        true
                                    }) {
                                        state.io.notice(
                                            nsh_core::t!("animation.emitter-added"),
                                            Tone::Normal,
                                        );
                                    }
                                },
                            )
                            .disabled(blocked),
                        )
                        .child(
                            studio::icon_action(
                                palette,
                                nsh_core::t!("animation.remove-emitter"),
                                TRASH,
                                move || {
                                    if state.edit(tab, true, true, |doc, selected| {
                                        let ParticleDocument::Particle { particles, .. } = doc
                                        else {
                                            return false;
                                        };
                                        if selected.main >= particles.emitters.len() {
                                            return false;
                                        }
                                        particles.emitters.remove(selected.main);
                                        true
                                    }) {
                                        state.io.notice(
                                            nsh_core::t!("animation.emitter-removed"),
                                            Tone::Warning,
                                        );
                                    }
                                },
                            )
                            .disabled(move || blocked() || count.get() == 0),
                        ),
                ),
        )
        .child(when(
            move || count.get() == 0,
            move || empty_list(palette, nsh_core::t!("animation.no-emitters")),
        ))
        .child(when(
            move || count.get() > 0,
            move || {
                live_rows(count, 56.0, move |index| {
                    tab.form_epoch.get();
                    let row = tab.doc.with_untracked(|doc| match doc.as_ref() {
                        ParticleDocument::Particle { particles, .. } => {
                            particles.emitters.get(index).map(|emitter| {
                                (
                                    emitter_name(emitter, index),
                                    emitter
                                        .image
                                        .clone()
                                        .or_else(|| emitter.image_path.clone())
                                        .unwrap_or_else(|| nsh_core::t!("animation.no-image")),
                                    model::emitter_track_count(emitter),
                                )
                            })
                        }
                        _ => None,
                    });
                    let Some((name, image, tracks)) = row else {
                        return view();
                    };
                    view().h_full().pt(px(2.0)).child(
                        button(name.clone(), move || {
                            tab.selection.set(Selection {
                                main: index,
                                frame: 0,
                            })
                        })
                        .test_id("particle-emitter-row")
                        .h_full()
                        .focusable(true)
                        .justify_start()
                        .rounded(px(11.0))
                        .px(px(8.0))
                        .gap(px(9.0))
                        .bg(move || {
                            if tab.selection.get().main == index {
                                rgb(palette.accent_soft)
                            } else {
                                rgba(0)
                            }
                        })
                        .hover(move |s| s.bg(rgb(palette.accent_soft)))
                        .child(
                            view()
                                .size(px(32.0))
                                .rounded(px(8.0))
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .bg(rgb(palette.accent_soft))
                                .child(label(
                                    format!("{}", index + 1),
                                    12.0,
                                    630,
                                    palette.accent_text,
                                )),
                        )
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap(px(3.0))
                                .child(label(name, 13.0, 630, palette.ink).number_of_lines(1))
                                .child(label(image, 12.0, 430, palette.muted).number_of_lines(1)),
                        )
                        .child(label(tracks.to_string(), 11.0, 560, palette.muted).tabular_nums()),
                    )
                })
                .test_id("particle-emitter-scroll")
                .mt(px(8.0))
                .mb(px(9.0))
            },
        ))
        .child(
            view()
                .test_id("particle-version")
                .gap(px(6.0))
                .flex_shrink_0()
                .child(
                    label(nsh_core::t!("animation.layout"), 11.0, 650, palette.muted)
                        .line_height(px(14.0)),
                )
                .child(
                    select_control(palette)
                        .accessibility_label(nsh_core::t!("animation.layout"))
                        .items(
                            VERSIONS
                                .into_iter()
                                .map(|(id, label)| SelectItem::new(id, label))
                                .collect::<Vec<_>>(),
                        )
                        .value(move || SelectValue::from(model::version_code(version.get())))
                        .disabled(blocked)
                        .trigger(select_trigger(palette, SelectAppearance::Form, move || {
                            model::version_label(version.get()).into()
                        }))
                        .on_change(move |value: &Option<SharedString>| {
                            let Some(code) = value else { return };
                            let next = model::parse_version(code);
                            if state.edit(tab, false, false, |doc, _| {
                                if let ParticleDocument::Particle { version, .. } = doc
                                    && *version != next
                                {
                                    *version = next;
                                    true
                                } else {
                                    false
                                }
                            }) {
                                state.io.notice(
                                    nsh_core::t!(
                                        "animation.changed",
                                        layout = model::version_label(next)
                                    ),
                                    Tone::Normal,
                                );
                            }
                        }),
                ),
        )
}

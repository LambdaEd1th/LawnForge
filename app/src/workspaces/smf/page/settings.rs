use super::*;

pub(super) fn settings(state: SmfWorkspace, tab: Tab, p: Palette) -> View {
    let busy = move || state.io.busy.get();
    let change_level = move |level| tab.model.update(|model| model.compression_level = level);
    let dirty = move || tab.model.with(SmfTab::dirty);
    studio::panel(p)
        .test_id("smf-settings")
        .child(
            studio::heading(p, SETTINGS, nsh_core::t!("converter.compression"))
                .child(view().flex_1())
                .child(
                    studio::icon_action(
                        p,
                        nsh_core::t!("studio-restore"),
                        studio::UNDO,
                        move || {
                            tab.model.update(|m| {
                                m.variant = m.built_variant;
                                m.compression_level = m.built_level;
                            });
                        },
                    )
                    .test_id("smf-restore")
                    .disabled(move || busy() || !dirty()),
                )
                .mb(px(12.0)),
        )
        .child(smf_header_layout(tab, p, busy))
        .child(
            crate::ui::form::compression_level(
                p,
                nsh_core::t!("converter.level"),
                move || tab.model.with(|model| model.compression_level),
                busy,
                change_level,
            )
            .test_id("smf-zlib")
            .mb(px(12.0))
            .child(
                view().flex_row().justify_between().children(
                    [
                        nsh_core::t!("converter.store"),
                        nsh_core::t!("converter.balanced"),
                        nsh_core::t!("converter.best"),
                    ]
                    .map(|name| label(name, 11.0, 500, p.muted).line_height(px(14.0))),
                ),
            ),
        )
        .child(
            studio::rail(p)
                .test_id("smf-presets")
                .mb(px(15.0))
                .children(
                    [
                        (nsh_core::t!("common.fast"), 1),
                        (nsh_core::t!("converter.balanced"), 6),
                        (nsh_core::t!("converter.smallest"), 9),
                    ]
                    .map(|(name, level)| {
                        studio::segment(
                            p,
                            name,
                            move || tab.model.with(|m| m.compression_level == level),
                            move || change_level(level),
                        )
                        .flex_1()
                        .disabled(busy)
                    }),
                ),
        )
        .child(dynamic(move || {
            studio::action(
                p,
                if dirty() {
                    nsh_core::t!("converter.apply")
                } else {
                    nsh_core::t!("converter.recompress")
                },
                REFRESH,
                dirty(),
                move || state.rebuild(tab),
            )
            .test_id("smf-rebuild")
            .disabled(busy)
        }))
        .child(when(dirty, move || {
            label(nsh_core::t!("converter.export-note"), 12.0, 480, p.warning).mt(px(10.0))
        }))
}

fn smf_header_layout(tab: Tab, palette: Palette, busy: impl Fn() -> bool + 'static) -> View {
    use crate::ui::select::field_select;

    let caption = nsh_core::t!("converter.header-layout");
    const COMPACT: &str = "32-bit · 8-byte header";
    const EXTENDED: &str = "64-bit · 16-byte header";
    let extended = move || {
        tab.model
            .with(|model| model.variant == HeaderVariant::Extended64)
    };
    view()
        .test_id("smf-header-layout")
        .gap(px(7.0))
        .mb(px(12.0))
        .child(label(caption.clone(), 13.0, 650, palette.muted).line_height(px(14.0)))
        .child(
            field_select(palette, 40.0, move || {
                SharedString::from(if extended() { EXTENDED } else { COMPACT })
            })
            .accessibility_label(caption)
            .items(vec![
                SelectItem::new("compact", COMPACT),
                SelectItem::new("extended", EXTENDED),
            ])
            .value(move || {
                nsh_base::SelectValue::from(if extended() { "extended" } else { "compact" })
            })
            .disabled(busy)
            .on_change(move |selected: &Option<SharedString>| {
                if let Some(selected) = selected {
                    tab.model.update(|model| {
                        model.variant = if selected.as_ref() == "extended" {
                            HeaderVariant::Extended64
                        } else {
                            HeaderVariant::Compact32
                        };
                    });
                }
            }),
        )
}

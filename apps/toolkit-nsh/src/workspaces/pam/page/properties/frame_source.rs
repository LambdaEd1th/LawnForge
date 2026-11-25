use nsh_base::{collapsible, input};
use nsh_core::prelude::*;
use pam_editor_core::{FrameInfo, SpriteKey};
use pam_tool::model::{EditorTab, Locale, active_sprite_mut};

use super::{CHEVRON_DOWN, CHEVRON_RIGHT};
use crate::{
    i18n::pam as tr,
    ui::{Palette, button, icon, label},
    workspaces::pam::workspace::PamWorkspace,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct FrameTarget {
    tab: u64,
    revision: u64,
    sprite: SpriteKey,
    frame: usize,
}

impl FrameTarget {
    fn from_tab(tab: &EditorTab, frame: usize) -> Option<Self> {
        tab.active_sprite_info()?.frame.get(frame)?;
        Some(Self {
            tab: tab.id,
            revision: tab.document_revision,
            sprite: tab.active_sprite,
            frame,
        })
    }
}

pub(super) fn section(state: PamWorkspace, palette: Palette, locale: Locale) -> impl IntoElement {
    let target = computed(move || {
        let tab = state.active.get()?;
        let frame = tab.frame.get();
        tab.model.with(|model| FrameTarget::from_tab(model, frame))
    });
    when(
        move || target.with(Option::is_some),
        move || {
            let open = signal(false);
            let title = tr(locale, "frame_source");
            collapsible()
                .open(open)
                .px(px(14.0))
                .border_b_1()
                .border_color(rgb(palette.border))
                .child(
                    button(title.clone(), move || open.update(|open| *open = !*open))
                        .test_id("pam-frame-source-toggle")
                        .justify_start()
                        .h(px(39.0))
                        .accessibility_state(move || AccessibilityState {
                            expanded: Some(open.get()),
                            ..Default::default()
                        })
                        .child(dynamic(move || {
                            icon(
                                if open.get() {
                                    CHEVRON_DOWN
                                } else {
                                    CHEVRON_RIGHT
                                },
                                palette.muted,
                                10.0,
                            )
                        }))
                        .child(label(title, 11.0, 650, palette.ink)),
                )
                .content(each(
                    move || target.get().into_iter().collect::<Vec<_>>(),
                    |selection| *selection,
                    move |selection, _| {
                        let selection = selection.get_untracked();
                        let tab = state.active.get_untracked()?;
                        let initial = tab.model.with_untracked(|model| {
                            if FrameTarget::from_tab(model, selection.frame) != Some(selection) {
                                return None;
                            }
                            let frame = model.active_sprite_info()?.frame.get(selection.frame)?;
                            Some(serde_json::to_string_pretty(frame).unwrap_or_default())
                        })?;
                        // An uncontrolled native field must be replaced (not
                        // reconciled in place) when its initial frame changes.
                        Some(editor(state, palette, locale, target, selection, initial))
                    },
                ))
        },
    )
}

fn editor(
    state: PamWorkspace,
    palette: Palette,
    locale: Locale,
    target: Memo<Option<FrameTarget>>,
    selection: FrameTarget,
    initial: String,
) -> View {
    let draft = signal(initial.clone());
    let error = signal(None::<String>);
    let apply = tr(locale, "apply_frame");
    view()
        .min_w(px(0.0))
        .gap(px(8.0))
        .pb(px(12.0))
        .child(label(
            tr(locale, "frame_source_hint"),
            10.0,
            500,
            palette.muted,
        ))
        .child(
            input()
                .label(tr(locale, "frame_source"))
                .test_id("pam-frame-source-input")
                .multiline(true)
                .auto_capitalize(AutoCapitalize::None)
                .auto_correct(false)
                .default_value(initial)
                .h(px(210.0))
                .min_w(px(0.0))
                .p(px(8.0))
                .rounded(px(9.0))
                .border_1()
                .border_color(rgb(palette.border))
                .bg(rgb(palette.card))
                .text_color(rgb(palette.ink))
                .caret_color(rgb(palette.accent_text))
                .font_family("monospace")
                .text_size(px(10.0))
                .on_focus(move || {
                    if state.playing.get_untracked() {
                        state.stop();
                    }
                })
                .on_change(move |value: &str| {
                    draft.set(value.to_owned());
                    clear_error(state, error);
                }),
        )
        .child(dynamic(move || {
            error.get().map(|message| {
                label(message, 10.0, 500, palette.error).test_id("pam-frame-source-error")
            })
        }))
        .child(
            button(apply.clone(), move || {
                if state.busy.get_untracked() || target.get_untracked() != Some(selection) {
                    return;
                }
                match draft.with_untracked(|source| serde_json::from_str::<FrameInfo>(source)) {
                    Err(failure) => {
                        let message = failure.to_string();
                        state.status.set(Some((message.clone(), true)));
                        error.set(Some(message));
                    }
                    Ok(frame) => {
                        clear_error(state, error);
                        state.edit(move |model| {
                            let result = apply_frame(model, selection, frame);
                            if let Err(message) = &result {
                                error.set(Some(message.clone()));
                            }
                            result
                        });
                    }
                }
            })
            .test_id("pam-apply-frame-source")
            .disabled(move || state.busy.get())
            .h(px(32.0))
            .px(px(9.0))
            .rounded(px(9.0))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.accent_soft))
            .child(label(apply, 11.0, 650, palette.accent_text)),
        )
}

fn clear_error(state: PamWorkspace, error: Signal<Option<String>>) {
    if let Some(previous) = error.get_untracked() {
        if state.status.with_untracked(|status| {
            status
                .as_ref()
                .is_some_and(|(msg, err)| *err && *msg == previous)
        }) {
            state.status.set(None);
        }
        error.set(None);
    }
}

fn apply_frame(tab: &mut EditorTab, target: FrameTarget, frame: FrameInfo) -> Result<bool, String> {
    if FrameTarget::from_tab(tab, tab.current_frame) != Some(target) {
        return Ok(false);
    }
    let Some(original) = tab
        .active_sprite_info()
        .and_then(|sprite| sprite.frame.get(target.frame))
    else {
        return Ok(false);
    };
    validate_source_changes(original, &frame)?;
    tab.edit(false, |pam, sprite, index| {
        if let Some(slot) =
            active_sprite_mut(pam, sprite).and_then(|sprite| sprite.frame.get_mut(index))
        {
            *slot = frame;
        }
    })
}

fn validate_source_changes(original: &FrameInfo, frame: &FrameInfo) -> Result<(), String> {
    // Only check new or changed records. A field edit elsewhere in the frame
    // must not be blocked by an unchanged record from an existing document.
    for (index, record) in changed_records(&original.remove, &frame.remove) {
        check_instance_id("remove", index, record.index)?;
    }
    for (index, record) in changed_records(&original.append, &frame.append) {
        check_instance_id("append", index, record.index)?;
        if i16::try_from(record.preload_frame).is_err() {
            return Err(format!(
                "append[{index}].preload_frame must fit a signed 16-bit integer"
            ));
        }
    }
    for (index, record) in changed_records(&original.change, &frame.change) {
        check_instance_id("change", index, record.index)?;
        if !matches!(record.transform.len(), 2 | 3 | 6) {
            return Err(format!(
                "change[{index}].transform must contain 2, 3 or 6 numbers"
            ));
        }
        if record
            .sprite_frame_number
            .is_some_and(|value| i16::try_from(value).is_err())
        {
            return Err(format!(
                "change[{index}].sprite_frame_number must fit a signed 16-bit integer"
            ));
        }
    }
    Ok(())
}

fn changed_records<'a, T: PartialEq>(
    original: &'a [T],
    next: &'a [T],
) -> impl Iterator<Item = (usize, &'a T)> {
    next.iter()
        .enumerate()
        .filter(|(index, record)| original.get(*index) != Some(*record))
}

fn check_instance_id(field: &str, record: usize, id: i32) -> Result<(), String> {
    if id < 0 {
        return Err(format!("{field}[{record}].index must be nonnegative"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use pam_editor_core::{decode_pam_bytes, encode_pam_bytes};
    use pam_tool::model::Preferences;

    use super::*;

    #[test]
    fn source_apply_round_trips_commands_and_undoes_as_one_edit() {
        let mut tab = EditorTab::new_document(1, &Preferences::default()).unwrap();
        let target = FrameTarget::from_tab(&tab, 0).unwrap();
        let frame: FrameInfo = serde_json::from_str(
            r#"{"label":"action","stop":true,"command":[["event","sunflower"]]}"#,
        )
        .unwrap();
        assert!(apply_frame(&mut tab, target, frame.clone()).unwrap());
        let decoded = decode_pam_bytes(&encode_pam_bytes(&tab.document.pam).unwrap()).unwrap();
        assert_eq!(decoded.main_sprite.unwrap().frame, vec![frame.clone()]);
        assert!(tab.undo().unwrap());
        assert_eq!(
            tab.active_sprite_info().unwrap().frame,
            vec![FrameInfo::default()]
        );
        assert!(!tab.undo().unwrap());
        assert!(tab.redo().unwrap());
        assert_eq!(tab.active_sprite_info().unwrap().frame, vec![frame]);
    }

    #[test]
    fn source_apply_rejects_invalid_resources_without_replacing_document() {
        let mut tab = EditorTab::new_document(1, &Preferences::default()).unwrap();
        let target = FrameTarget::from_tab(&tab, 0).unwrap();
        let frame: FrameInfo =
            serde_json::from_str(r#"{"append":[{"index":0,"resource":1}]}"#).unwrap();
        assert!(
            apply_frame(&mut tab, target, frame)
                .unwrap_err()
                .contains("missing resource")
        );
        assert_eq!(FrameTarget::from_tab(&tab, 0), Some(target));
        assert_eq!(
            tab.active_sprite_info().unwrap().frame,
            vec![FrameInfo::default()]
        );
        assert!(!tab.undo().unwrap());
    }

    #[test]
    fn source_from_another_frame_or_revision_cannot_apply() {
        let mut tab = EditorTab::new_document(1, &Preferences::default()).unwrap();
        let original = FrameTarget::from_tab(&tab, 0).unwrap();
        assert!(tab.insert_frame(false).unwrap());
        let frame = FrameInfo {
            stop: true,
            ..FrameInfo::default()
        };
        assert!(!apply_frame(&mut tab, original, frame.clone()).unwrap());
        let second = FrameTarget::from_tab(&tab, 1).unwrap();
        tab.current_frame = 0;
        assert!(!apply_frame(&mut tab, second, frame).unwrap());
        assert_eq!(
            tab.active_sprite_info().unwrap().frame,
            vec![FrameInfo::default(); 2]
        );
    }

    #[test]
    fn source_rejects_new_records_that_cannot_encode_the_requested_fields() {
        let mut tab = EditorTab::new_document(1, &Preferences::default()).unwrap();
        let target = FrameTarget::from_tab(&tab, 0).unwrap();
        for (source, field) in [
            (r#"{"remove":[{"index":-1}]}"#, "remove[0].index"),
            (
                r#"{"append":[{"index":-2,"resource":0}]}"#,
                "append[0].index",
            ),
            (
                r#"{"change":[{"index":-1,"transform":[0,0]}]}"#,
                "change[0].index",
            ),
            (
                r#"{"append":[{"index":0,"resource":0,"preload_frame":32768}]}"#,
                "append[0].preload_frame",
            ),
            (
                r#"{"change":[{"index":0,"transform":[0,0,0,0]}]}"#,
                "change[0].transform",
            ),
            (
                r#"{"change":[{"index":0,"transform":[0,0],"sprite_frame_number":-32769}]}"#,
                "change[0].sprite_frame_number",
            ),
        ] {
            let frame = serde_json::from_str(source).unwrap();
            assert!(
                apply_frame(&mut tab, target, frame)
                    .unwrap_err()
                    .contains(field)
            );
        }
        assert_eq!(FrameTarget::from_tab(&tab, 0), Some(target));
        assert!(!tab.undo().unwrap());
    }

    #[test]
    fn source_keeps_unchanged_legacy_records_and_accepts_signed_wire_bounds() {
        let mut original: FrameInfo = serde_json::from_str(r#"{"remove":[{"index":-1}]}"#).unwrap();
        let mut edited = original.clone();
        edited.label = Some("keep the original remove".into());
        assert!(validate_source_changes(&original, &edited).is_ok());

        original.remove.clear();
        let frame: FrameInfo = serde_json::from_str(
            r#"{"append":[{"index":0,"resource":0,"preload_frame":-32768}],"change":[{"index":0,"transform":[0,0],"sprite_frame_number":32767}]}"#,
        )
        .unwrap();
        assert!(validate_source_changes(&original, &frame).is_ok());
    }
}

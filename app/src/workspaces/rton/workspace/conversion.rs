use super::*;

/// Display compatibility findings in the existing status and its tooltip.
/// Paths stay out of the application log.
fn compatibility_message(issue: rton_editor_core::RtonCompatibilityIssue, i18n: I18n) -> String {
    use rton_editor_core::RtonCompatibilityIssue::*;

    match issue {
        ExpectedStandardFrame => i18n.t("status-china-standard"),
        ExpectedObjectRoot => i18n.t("status-china-root"),
        WideByteLengthMismatch {
            offset,
            declared,
            actual,
        } => i18n.t_args(
            "status-china-length",
            &[
                ("offset", format!("0x{offset:X}")),
                ("declared", declared.to_string()),
                ("actual", actual.to_string()),
            ],
        ),
        ArrayCountMismatch {
            offset,
            declared,
            actual,
        } => i18n.t_args(
            "status-china-array",
            &[
                ("offset", format!("0x{offset:X}")),
                ("declared", declared.to_string()),
                ("actual", actual.to_string()),
            ],
        ),
        UidSlotOutOfRange { path, value } => i18n.t_args(
            "status-china-uid",
            &[
                ("path", path),
                ("field", "slot".into()),
                ("value", value.to_string()),
            ],
        ),
        UidGenerationOutOfRange { path, value } => i18n.t_args(
            "status-china-uid",
            &[
                ("path", path),
                ("field", "generation".into()),
                ("value", value.to_string()),
            ],
        ),
        AmbiguousRtid { path } => i18n.t_args("status-china-rtid", &[("path", path)]),
        RuntimeHandleSyntax => i18n.t("status-china-runtime"),
        EmbeddedNul { path } => i18n.t_args("status-indexed-nul", &[("path", path)]),
        BinaryMarker { path } => i18n.t_args("status-indexed-marker", &[("path", path)]),
    }
}

impl RtonWorkspace {
    pub(super) fn conversion_notice(
        self,
        i18n: I18n,
        message: String,
        issue: Option<rton_editor_core::RtonCompatibilityIssue>,
    ) {
        if let Some(issue) = issue {
            let warning = compatibility_message(issue, i18n);
            self.notice(format!("{warning} · {message}"), false);
        } else {
            self.notice(message, false);
        }
    }

    pub fn switch(self, target: WorkerEditorMode, i18n: I18n) {
        if self.busy.get_untracked() {
            return;
        }
        // The user's choice is independent from whether the current file can
        // be converted, and from whether there is a current file at all.
        preference::save_mode(target);
        self.preferred_mode.set(Some(target));
        if let Some(tab) = self.active.get_untracked() {
            tab.view_intent
                .update(|epoch| *epoch = epoch.wrapping_add(1));
            if tab.surface.with_untracked(Surface::mode) != target {
                self.convert_display(tab, target, false, i18n);
            }
            tab.opening_mode.set(None);
        }
    }

    pub fn toggle_indexed(self, i18n: I18n) {
        if self.busy.get_untracked() {
            return;
        }
        self.indexed.update(|indexed| *indexed = !*indexed);
        if let Some(tab) = self.active.get_untracked()
            && tab.surface.with_untracked(Surface::mode) == WorkerEditorMode::RtonHex
            && tab.opening_mode.get_untracked().is_none()
        {
            // Indexed changes the active binary view. Encryption applies only on export.
            self.convert_display(tab, WorkerEditorMode::RtonHex, true, i18n);
        }
    }

    fn convert_display(
        self,
        tab: RtonTab,
        target: WorkerEditorMode,
        refresh_hex: bool,
        i18n: I18n,
    ) {
        let source = match tab.conversion_source(target) {
            Ok(source) => source,
            Err(error) => {
                self.notice(error, true);
                return;
            }
        };
        let revision = tab.revision.get();
        let options = self.display_options();
        let request = WorkerModeSwitchRequest {
            source,
            target_mode: target,
            encode_options: options,
        };
        self.busy.set(true);
        self.notice(
            i18n.t_args(
                "status-switching",
                &[("mode", mode_name(target).to_owned())],
            ),
            false,
        );
        self.task(async move {
            let result = processing::convert(request).await;
            batch(|| {
                self.busy.set(false);
                if !tab.owner.is_live() {
                    return;
                }
                if tab.revision.get() != revision {
                    log_status(
                        Tone::Warning,
                        "Discarded conversion because the document changed",
                    );
                    self.notice(i18n.t("status-stale-conversion"), true);
                    return;
                }
                match result {
                    Ok(result) => {
                        if refresh_hex {
                            let WorkerSurface::RtonBytes(bytes) = result.surface else {
                                self.notice(i18n.t("status-no-export-value"), true);
                                return;
                            };
                            let len = tab.hex.current.with_untracked(|bytes| {
                                bytes.as_ref().map_or(0, ByteDocument::len)
                            });
                            // Keep the mounted grid and let Undo restore the exact
                            // previous byte representation, including its wrapper on Save.
                            tab.edit_bytes(0..len, bytes.into());
                        } else {
                            tab.replace_surface(result.surface.into(), options.encoding);
                        }
                        tab.install_index(Index {
                            stats: result.stats,
                            rows: result.tree_rows,
                        });
                        log_status(Tone::Normal, "Converted editor view");
                        self.conversion_notice(
                            i18n,
                            i18n.t_args(
                                "status-switched",
                                &[(
                                    "mode",
                                    if refresh_hex {
                                        options.encoding.label()
                                    } else {
                                        mode_name(target)
                                    }
                                    .to_owned(),
                                )],
                            ),
                            result.compatibility,
                        );
                    }
                    Err(error) => {
                        log_status(Tone::Error, "Could not convert editor view");
                        self.notice(
                            i18n.t_args("status-cannot-switch", &[("error", error)]),
                            true,
                        );
                    }
                }
            });
        });
    }

    // The workspace status is covered by the modal sheet. Only surface
    // errors from a validation of this exact document revision inside it.
    pub(in crate::workspaces::rton) fn validation_error(self, tab: RtonTab) -> Option<String> {
        let current = NoticeOrigin::Validation {
            tab_id: tab.id,
            revision: tab.revision.get(),
        };
        self.notice_state.with(|notice| {
            notice
                .as_ref()
                .filter(|n| n.error && n.origin == current)
                .map(|n| n.message.clone())
        })
    }

    pub fn validate(self, i18n: I18n) {
        let Some(tab) = self.active.get() else {
            return;
        };
        if self.busy.get() || tab.opening_mode.get_untracked().is_some() {
            return;
        }
        let revision = tab.revision.get();
        let origin = NoticeOrigin::Validation {
            tab_id: tab.id,
            revision,
        };
        let source = match tab.source() {
            Ok(source) => source,
            Err(error) => {
                self.set_notice(error, true, origin);
                return;
            }
        };
        self.busy.set(true);
        self.task(async move {
            let result = processing::parse(WorkerParseRequest { source }).await;
            batch(|| {
                self.busy.set(false);
                if !tab.owner.is_live() || tab.revision.get() != revision {
                    return;
                }
                match result {
                    Ok(result) => {
                        tab.install_index(Index {
                            stats: result.stats,
                            rows: result.tree_rows,
                        });
                        log_status(Tone::Normal, "Validated document");
                        self.conversion_notice(i18n, i18n.t("status-parsed"), result.compatibility);
                    }
                    Err(error) => {
                        log_status(Tone::Error, "Could not validate document");
                        self.set_notice(error, true, origin);
                    }
                }
            });
        });
    }
}

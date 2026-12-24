use crate::process_host::registry::EXPLORER_ARCHIVE;
use crate::session::*;
use file_service::tasks::{ExplorerArchivePlan, ExplorerTaskPlan};
use file_service::{ExplorerConflict, ExplorerConflictAction};
use std::path::PathBuf;
use tundra_sdk::files::archive::{Draft, Submission};
use ui::components::{FormAction, FormDialog, FormEvent, FormField};

#[derive(Clone, PartialEq, Eq)]
pub(in crate::session) struct ExplorerArchiveDialog {
    pub(in crate::session) form: FormDialog,
    draft: Draft,
    replace_identity: Option<platform::FileIdentity>,
}

impl std::fmt::Debug for ExplorerArchiveDialog {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExplorerArchiveDialog")
            .field("draft", &self.draft)
            .finish_non_exhaustive()
    }
}

fn password_field() -> FormField {
    FormField {
        secret: true,
        ..FormField::text(
            "password",
            (EXPLORER_ARCHIVE.password_label)().render_current(),
            "",
        )
    }
}

impl ExplorerArchiveDialog {
    fn update_format(&mut self) {
        let [field, choice, ..] = self.form.fields.as_mut_slice() else {
            return;
        };
        if !(EXPLORER_ARCHIVE.update_format)(&mut self.draft, &choice.value, &mut field.value) {
            return;
        }
        field.input = None;
        if !self.draft.format.supports_password() {
            self.form.fields.truncate(2);
        } else if self.form.fields.len() == 2 {
            self.form.fields.push(password_field());
        }
    }
}

impl ShellSession {
    pub(in crate::session) fn open_archive_creation(&mut self) {
        let Some(state) = self.app.explorer_state() else {
            return;
        };
        let paths = state.effective_selected_paths();
        let Some(directory) = state.current_location.path() else {
            return;
        };
        if state.operation.is_some() {
            return;
        }
        let Some(draft) = (EXPLORER_ARCHIVE.create)(paths, directory) else {
            return;
        };
        let labels = (EXPLORER_ARCHIVE.form_labels)(&draft.inputs);
        let mut format = FormField::text(
            "format",
            (EXPLORER_ARCHIVE.format_label)().render_current(),
            EXPLORER_ARCHIVE.formats[0].1,
        );
        format.choices = EXPLORER_ARCHIVE
            .formats
            .iter()
            .map(|(_, label)| (*label).to_owned())
            .collect();
        let mut form = FormDialog::new(
            "explorer-archive-create",
            labels.title.render_current(),
            vec![
                FormField::text(
                    "destination",
                    labels.destination.render_current(),
                    draft.original_target.to_string_lossy(),
                ),
                format,
                password_field(),
            ],
        );
        form.submit_label = Some(labels.submit.render_current());
        self.pages.explorer.archive_dialog = Some(ExplorerArchiveDialog {
            form,
            draft,
            replace_identity: None,
        });
    }

    pub(in crate::session) fn open_archive_extraction(
        &mut self,
        source: PathBuf,
        destination: Option<PathBuf>,
        password_retry: Option<String>,
    ) {
        let draft = match (EXPLORER_ARCHIVE.extract)(source, destination) {
            Ok(draft) => draft,
            Err(message) => {
                self.report_explorer_task_error(message);
                return;
            }
        };
        if self
            .app
            .explorer_state()
            .is_some_and(|state| state.operation.is_some())
        {
            self.notify_status(i18n::msg!(
                "shell-another-explorer-file-operation-is-still-running"
            ));
            return;
        }
        let labels = (EXPLORER_ARCHIVE.form_labels)(&draft.inputs);
        let mut fields = vec![FormField::text(
            "destination",
            labels.destination.render_current(),
            draft.original_target.to_string_lossy(),
        )];
        if draft.format.supports_password() {
            fields.push(password_field());
        }
        let mut form = FormDialog::new(
            "explorer-archive-extract",
            labels.title.render_current(),
            fields,
        );
        form.submit_label = Some(labels.submit.render_current());
        if let Some(message) = password_retry {
            form.message = message;
            form.selected = 1;
        }
        self.pages.explorer.archive_dialog = Some(ExplorerArchiveDialog {
            form,
            draft,
            replace_identity: None,
        });
    }

    pub(in crate::session) fn handle_archive_input(&mut self, event: InputEvent) {
        let main = self.touch_main();
        let Some(dialog) = self.pages.explorer.archive_dialog.as_mut() else {
            return;
        };
        let outcome = match event {
            InputEvent::Mouse(mouse) => dialog.form.handle_confirmed_pointer(mouse, main),
            event => dialog.form.handle_event(event, main),
        };
        dialog.update_format();
        match outcome {
            FormEvent::Action(FormAction::Submit) => self.submit_archive_dialog(None),
            FormEvent::Action(FormAction::Cancel) => {
                self.pages.explorer.archive_dialog = None;
            }
            _ => {}
        }
    }

    pub(in crate::session) fn resolve_archive_conflict(&mut self, action: ExplorerConflictAction) {
        let _ = self.update_explorer_state(|state| state.pending_conflict = None);
        self.submit_archive_dialog(Some(action));
    }

    fn submit_archive_dialog(&mut self, decision: Option<ExplorerConflictAction>) {
        let confirm = self
            .app
            .explorer_state()
            .is_some_and(|state| state.confirm_name_conflicts);
        let Some(dialog) = &mut self.pages.explorer.archive_dialog else {
            return;
        };
        let (target, confirm, collision) = match (EXPLORER_ARCHIVE.submit)(
            &dialog.draft,
            &dialog.form.fields[0].value,
            decision,
            confirm,
        ) {
            Submission::Cancel => {
                self.pages.explorer.archive_dialog = None;
                return;
            }
            Submission::Invalid => {
                dialog.form.message = i18n::tr!("explorer-archive-destination");
                return;
            }
            Submission::Ready {
                target,
                confirm,
                collision,
            } => (target, confirm, collision),
        };
        let dialog = self.pages.explorer.archive_dialog.as_ref().unwrap();
        let checks = self
            .preflight_explorer_permissions(PermissionAction::ReadFile, dialog.draft.inputs.paths())
            .and_then(|()| {
                self.preflight_explorer_permissions(
                    PermissionAction::WriteFile,
                    std::slice::from_ref(&target),
                )
            });
        if let Err(error) = checks {
            self.report_explorer_task_error(error);
            return;
        }
        if collision == ExplorerConflictAction::Replace
            && let Err(error) = self.preflight_explorer_permissions(
                PermissionAction::DeleteFile,
                std::slice::from_ref(&target),
            )
        {
            self.report_explorer_task_error(error);
            return;
        }
        if confirm && std::fs::symlink_metadata(&target).is_ok() {
            let identity = match platform::file_identity(&target) {
                Ok(identity) => identity,
                Err(error) => {
                    self.report_explorer_task_error(error.to_string());
                    return;
                }
            };
            let source = dialog.draft.inputs.paths()[0].clone();
            self.pages
                .explorer
                .archive_dialog
                .as_mut()
                .unwrap()
                .replace_identity = Some(identity);
            self.pages.explorer.explorer_overlay_selection = 0;
            self.pages.explorer.explorer_conflict_apply_to_remaining = false;
            let _ = self.update_explorer_state(|state| {
                state.pending_conflict = Some(ExplorerConflict {
                    source,
                    target,
                    remaining: 1,
                })
            });
            return;
        }
        let dialog = self.pages.explorer.archive_dialog.take().unwrap();
        let password = dialog
            .form
            .fields
            .into_iter()
            .find(|field| field.id == "password" && !field.value.is_empty())
            .map(|field| field.value);
        let replace_identity = if collision == ExplorerConflictAction::Replace {
            dialog.replace_identity
        } else {
            None
        };
        self.submit_explorer_task(
            ExplorerTaskPlan::Archive(ExplorerArchivePlan {
                inputs: dialog.draft.inputs,
                format: dialog.draft.format,
                target,
                password,
                collision,
                replace_identity,
            }),
            ShellExplorerTaskKind::Archive,
        );
    }
}

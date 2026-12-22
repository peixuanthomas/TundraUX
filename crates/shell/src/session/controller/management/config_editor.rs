use super::editor_config::Effect as ConfigEffect;
use super::*;

/// Private editor state. Configuration contents never enter recovery drafts or task output.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::session) struct ConfigEditorState {
    pub(in crate::session) edit: editor_config::State,
    pub(super) received: Option<ConfigDocument>,
    pub(in crate::session) pending_action: Option<String>,
    privileged_read: bool,
    pub(super) history: ManagementSnapshot,
}

fn field(id: &str, value: String) -> ManagementField {
    ManagementField {
        id: id.into(),
        label: management_text("field", id, id),
        value,
        required: true,
        ..Default::default()
    }
}

fn source_text(state: Option<&EditorState>) -> String {
    state.map(|s| s.source().into_owned()).unwrap_or_default()
}

impl ShellSession {
    pub(in crate::session) fn begin_config_save(&mut self, path: PathBuf) {
        if !self.authorize_editor_file(PermissionAction::ReadFile, &path) {
            return;
        }
        self.pages.editor.editor_config = ConfigEditorState {
            edit: editor_config::State::save_as(path, self.config_text()),
            ..Default::default()
        };
        self.config_operation("read", Default::default());
    }
    pub(in crate::session) fn open_editor_find(&mut self) {
        if self.config_editor_active() {
            self.open_editor_search(false);
        } else {
            self.open_edit_search(false);
        }
    }

    pub(in crate::session) fn open_editor_replace(&mut self) {
        if self.app.editor_state().is_some_and(|s| s.is_read_only()) {
            return;
        }
        if self.config_editor_active() {
            self.open_editor_search(true);
        } else {
            self.open_edit_search(true);
        }
    }

    fn open_editor_search(&mut self, replace: bool) {
        self.app.dispatch_at(
            crate::host_state::SessionCommand::Editor(document_engine::EditorCommand::SetMode(
                document_engine::EditorMode::Source,
            )),
            Instant::now(),
        );
        let remembered = &self.pages.editor.editor_search_fields;
        let selected = self
            .app
            .editor_state()
            .and_then(|s| s.selected_text())
            .unwrap_or_default();
        let mut fields = Vec::new();
        for (id, default) in [
            ("text", selected.as_str()),
            ("regex", "false"),
            ("case_sensitive", "true"),
            ("whole_word", "false"),
            ("backwards", "false"),
        ] {
            let value = remembered
                .iter()
                .find(|f| f.id == id)
                .map_or_else(|| default.to_owned(), |f| f.value.clone());
            let mut input = field(id, value);
            input.label = i18n::tr!(format!("editor-search-{id}"));
            input.required = false;
            if id != "text" {
                input.choices = vec!["false".into(), "true".into()];
            }
            fields.push(input);
        }
        if replace {
            let mut replacement = field(
                "replacement",
                remembered
                    .iter()
                    .find(|f| f.id == "replacement")
                    .map_or_else(String::new, |f| f.value.clone()),
            );
            replacement.required = false;
            replacement.label = i18n::tr!("editor-search-replacement");
            fields.push(replacement);
            fields.push(ManagementField {
                id: "scope".into(),
                label: i18n::tr!("editor-search-scope"),
                value: i18n::tr!("editor-search-all"),
                choices: vec![
                    i18n::tr!("editor-search-all"),
                    i18n::tr!("editor-search-current"),
                ],
                ..Default::default()
            });
        }
        self.config_form(
            if replace { "replace" } else { "find" },
            i18n::tr!(
                "editor-search-help",
                next_key = ui::EditorMenuAction::FindNext.shortcut_label().unwrap(),
                previous_key = ui::EditorMenuAction::FindPrevious.shortcut_label().unwrap()
            ),
            fields,
        );
    }

    fn submit_editor_search(&mut self, action: &str, fields: Vec<ManagementField>) {
        use document_engine::{
            EditorCommand,
            search::{SearchEngine, SearchOptions},
        };
        if self.pages.editor.editor_save_state.is_some()
            || self.pages.editor.editor_load_state.is_some()
            || self.pages.editor.editor_config.pending_action.is_some()
        {
            return;
        }
        let Some(state) = self.app.editor_state() else {
            return;
        };
        if action == "replace-apply" {
            let before = state.revision();
            let Some((generation, revision, replacements)) =
                self.pages.editor.editor_replace_preview.take()
            else {
                return;
            };
            if generation != self.pages.editor.editor_document_generation || revision != before {
                self.notify_status(i18n::msg!("editor-search-stale-preview"));
                return;
            }
            self.app.dispatch_at(
                crate::host_state::SessionCommand::Editor(EditorCommand::ReplaceMatches {
                    revision,
                    replacements,
                }),
                Instant::now(),
            );
            if self
                .app
                .editor_state()
                .is_some_and(|s| s.revision() != before)
            {
                self.pages.editor.editor_recovery_dirty_since = Some(Instant::now());
                self.rebuild_editor_rich_render_cache();
            }
            for document_engine::EditorEffect::Message(message) in self.app.take_editor_effects() {
                self.notify_status(message);
            }
            self.reveal_source_caret();
            return;
        }
        let value = |id: &str| {
            fields
                .iter()
                .find(|f| f.id == id)
                .map_or("", |f| f.value.as_str())
        };
        let query = value("text").to_owned();
        let options = SearchOptions {
            regex: value("regex") == "true",
            case_sensitive: value("case_sensitive") != "false",
            whole_word: value("whole_word") == "true",
        };
        let backwards = value("backwards") == "true";
        let engine = match SearchEngine::new(&query, options) {
            Ok(engine) => engine,
            Err(error) => {
                self.config_form(action, error.to_string(), fields);
                return;
            }
        };
        if action == "replace" {
            if state.is_read_only() {
                return;
            }
            let source = state.source_rope_snapshot().unwrap();
            let revision = state.revision();
            let target = (value("scope") == i18n::tr!("editor-search-current")).then(|| {
                document_engine::search::PreviewTarget {
                    selection: state.selected_range().map(std::ops::Range::from),
                    cursor: state.cursor.byte_offset,
                    backwards,
                }
            });
            self.pages.editor.editor_preview_task.cancel();
            self.pages.editor.editor_preview_request = None;
            self.pages.editor.editor_replace_preview = None;
            if source.len_bytes() > 64 * 1024 {
                self.pages.editor.editor_preview_request = Some((
                    self.pages.editor.editor_document_generation,
                    revision,
                    fields.clone(),
                ));
                self.pages.editor.editor_preview_task.start(
                    engine,
                    source,
                    value("replacement").to_owned(),
                    target,
                );
                self.config_form("replace", i18n::tr!("editor-search-working"), fields);
            } else {
                let result = engine.preview_for(&source, value("replacement"), target);
                self.finish_editor_preview(result, fields);
            }
        } else {
            self.pages.editor.editor_search_fields = fields;
            self.app.dispatch_at(
                crate::host_state::SessionCommand::Editor(EditorCommand::Find {
                    query,
                    options,
                    backwards,
                }),
                Instant::now(),
            );
            if self
                .app
                .editor_state()
                .and_then(|s| s.search.as_ref())
                .is_some_and(|s| !s.pending && s.total_matches == 0)
            {
                self.notify_status(i18n::msg!("app-editor-config-not-found"));
            }
            self.reveal_source_caret();
        }
    }
    pub(in crate::session) fn poll_editor_preview(&mut self) -> bool {
        let changed = self.poll_inline_replacement();
        if self.pages.editor.editor_preview_request.is_none() {
            return changed;
        }
        let valid_form = self
            .pages
            .management
            .management_state
            .form
            .as_ref()
            .is_some_and(|form| {
                matches!(&form.purpose, FormPurpose::Configuration(action) if action == "replace")
                    && self
                        .pages
                        .editor
                        .editor_preview_request
                        .as_ref()
                        .is_some_and(|(_, _, fields)| *fields == form.fields)
            });
        let valid_revision = self
            .pages
            .editor
            .editor_preview_request
            .as_ref()
            .is_some_and(|(generation, revision, _)| {
                *generation == self.pages.editor.editor_document_generation
                    && self
                        .app
                        .editor_state()
                        .is_some_and(|s| s.revision() == *revision)
            });
        if !valid_form || !valid_revision {
            self.pages.editor.editor_preview_task.cancel();
            self.pages.editor.editor_preview_request = None;
            return true;
        }
        if let Some(result) = self.pages.editor.editor_preview_task.take() {
            let (_, _, fields) = self.pages.editor.editor_preview_request.take().unwrap();
            self.finish_editor_preview(result, fields);
            return true;
        }
        changed
    }

    fn finish_editor_preview(
        &mut self,
        result: Result<
            Vec<document_engine::search::Replacement>,
            document_engine::search::PreviewLimitExceeded,
        >,
        fields: Vec<ManagementField>,
    ) {
        let Ok(replacements) = result else {
            self.config_form("replace", i18n::tr!("editor-search-preview-limit"), fields);
            return;
        };
        let Some(state) = self.app.editor_state() else {
            return;
        };
        let mut message = i18n::tr!("editor-search-preview-count", count = replacements.len());
        for edit in replacements.iter().take(40) {
            let line = state
                .source_position(edit.range.start)
                .map_or(1, |(line, _)| line + 1);
            let before: String = edit.original.chars().take(100).collect();
            let after: String = edit.replacement.chars().take(100).collect();
            message.push_str(&format!("\n{line}: {before:?} → {after:?}"));
        }
        if replacements.len() > 40 {
            message.push_str(&format!(
                "\n{}",
                i18n::tr!("editor-search-preview-truncated")
            ));
        }
        let revision = state.revision();
        self.pages.editor.editor_search_fields = fields;
        if replacements.is_empty() {
            self.config_form(
                "replace",
                i18n::tr!("app-editor-config-not-found"),
                self.pages.editor.editor_search_fields.clone(),
            );
        } else {
            self.pages.editor.editor_replace_preview = Some((
                self.pages.editor.editor_document_generation,
                revision,
                replacements,
            ));
            self.config_form("replace-apply", message, vec![]);
        }
    }

    pub(in crate::session) fn config_editor_active(&self) -> bool {
        self.pages.editor.editor_config.edit.path.is_some()
    }
    pub(in crate::session) fn config_editor_form_visible(&self) -> bool {
        self.active_screen() == ShellScreen::Editor
            && self
                .pages
                .management
                .management_state
                .form
                .as_ref()
                .is_some_and(|f| matches!(f.purpose, FormPurpose::Configuration(_)))
    }
    fn config_text(&self) -> String {
        source_text(self.app.editor_state())
    }

    pub(in crate::session) fn config_form(
        &mut self,
        action: &str,
        message: String,
        fields: Vec<ManagementField>,
    ) {
        self.reset_management_form_view();
        let direct_choice = action.starts_with("edit-")
            && fields
                .first()
                .is_some_and(|field| !field.choices.is_empty());
        self.pages.management.management_state.terminal_mode = false;
        self.pages.management.management_state.form = Some(ManagementEditor {
            instance: next_management_form_instance(),
            input_states: Default::default(),
            title: if let Some(dialog) = EditorDialog::from_id(action) {
                dialog.title()
            } else if action.starts_with("edit-") {
                i18n::tr!(format!("config-editor-{action}"))
            } else {
                editor_config::title(action)
            },
            message,
            message_scroll: 0,
            fields,
            selected: 0,
            purpose: FormPurpose::Configuration(action.into()),
        });
        self.pages.editor.editor_open_menu = None;
        if direct_choice {
            self.open_management_choice_field(0);
        }
        self.refresh_hit_map();
    }

    pub(in crate::session) fn config_editor_action(&mut self, action: ui::EditorConfigAction) {
        if self.pages.editor.editor_config.pending_action.is_some() {
            self.notify_status(i18n::msg!("management-operation-running"));
            return;
        }
        self.pages.editor.editor_open_menu = None;
        if let Some(effect) = self.pages.editor.editor_config.edit.activate(action) {
            self.apply_config_effect(effect);
        }
    }

    fn apply_config_effect(&mut self, effect: ConfigEffect) {
        match effect {
            ConfigEffect::Form(action, message, fields) => {
                self.config_form(action, message, fields);
                if action == "menu" {
                    self.open_management_choice_field(0);
                }
            }
            ConfigEffect::Request(action, values) => self.config_operation(action, values),
            ConfigEffect::Open(path) => self.begin_config_editor(editor_config::State::open(path)),
            ConfigEffect::Logs(unit, scope) => self.open_service_logs(&unit, &scope),
            ConfigEffect::Replace(text) => {
                if let Some(document) = self.pages.editor.editor_config.edit.document.clone() {
                    self.replace_config_text(&document, text);
                }
            }
            ConfigEffect::Preview => self.config_preview(),
            ConfigEffect::Status(message) => self.notify_status(message),
        }
    }

    pub(super) fn config_save_disabled(&self, fields: &[ManagementField]) -> bool {
        self.pages.editor.editor_config.edit.save_disabled(fields)
    }

    fn config_preview(&mut self) {
        let text = self.config_text();
        if let Some(effect) = self.pages.editor.editor_config.edit.preview(&text) {
            self.apply_config_effect(effect);
        }
    }

    pub(super) fn submit_config_form(&mut self, action: &str, fields: Vec<ManagementField>) {
        if action.starts_with("edit-") {
            self.submit_edit_dialog(action, fields);
            return;
        }
        if matches!(action, "find" | "replace" | "replace-apply") {
            self.submit_editor_search(action, fields);
            return;
        }
        let source = self.app.editor_state();
        if let Some(effect) = self
            .ui
            .pages
            .editor
            .editor_config
            .edit
            .submit(action, fields, || source_text(source))
        {
            self.apply_config_effect(effect);
        }
    }

    pub(in crate::session) fn begin_config_editor(&mut self, edit: editor_config::State) {
        if let Some(path) = &edit.path
            && !self.authorize_editor_file(PermissionAction::ReadFile, path)
        {
            return;
        }
        let replacing_busy_document = self.active_screen() == ShellScreen::Editor
            && (self.app.editor_state().is_some_and(|s| s.is_dirty())
                || self.pages.editor.editor_load_state.is_some()
                || self.pages.editor.editor_save_state.is_some());
        if let Err(message) = edit.check_open(replacing_busy_document) {
            self.notify_toast(message);
            return;
        }
        self.enter_screen(ShellScreen::Editor);
        self.pages.editor.editor_config = ConfigEditorState {
            edit,
            ..Default::default()
        };
        self.config_operation("read", Default::default());
    }

    fn config_operation(
        &mut self,
        action: &str,
        extra: std::collections::BTreeMap<String, String>,
    ) {
        let Some(path) = self.pages.editor.editor_config.edit.path.clone() else {
            return;
        };
        if matches!(action, "apply" | "permissions" | "restore")
            && !self.authorize_editor_file(PermissionAction::WriteFile, &path)
        {
            return;
        }
        if self
            .pages
            .management
            .management_state
            .operation_job
            .is_some()
        {
            self.notify_toast(i18n::msg!("management-operation-running"));
            return;
        }
        let source = self.app.editor_state();
        let mut values =
            self.ui
                .pages
                .editor
                .editor_config
                .edit
                .request_values(action, extra, || source_text(source));
        values
            .entry("path".to_string())
            .or_insert_with(|| path.display().to_string());
        self.pages.editor.editor_config.pending_action = Some(action.into());
        self.pages.editor.editor_config.received = None;
        self.pages.management.management_state.problem = None;
        let user_reload =
            action == "reload" && self.pages.editor.editor_config.edit.scope == "user";
        let privileged = !user_reload
            && (!matches!(action, "read" | "rebase" | "compare")
                || self.pages.editor.editor_config.privileged_read);
        self.start_management_operation(
            Some(ManagementCommand {
                kind: ManagementKind::SystemConfig,
                action: if matches!(action, "rebase" | "compare") {
                    "read"
                } else {
                    action
                }
                .into(),
                target: Some(path.display().to_string()),
                values,
                identity: Default::default(),
            }),
            privileged,
            false,
            None,
            Some(format!(
                "{}: {}",
                editor_config::title(action),
                path.display()
            )),
        );
        if self
            .pages
            .management
            .management_state
            .operation_job
            .is_none()
        {
            self.pages.editor.editor_config.pending_action = None;
        }
    }

    fn replace_config_text(&mut self, document: &ConfigDocument, text: String) {
        let model = document_engine::EditorDocument::from_text(
            Some(document.path.clone()),
            document_engine::DocumentKind::PlainText,
            document.content.clone(),
        );
        self.app.dispatch_at(
            crate::host_state::SessionCommand::SetEditorState(Some(EditorState::from_document(
                model,
            ))),
            Instant::now(),
        );
        if text != document.content {
            self.app.dispatch_at(
                crate::host_state::SessionCommand::Editor(
                    document_engine::EditorCommand::SelectAll,
                ),
                Instant::now(),
            );
            self.app.dispatch_at(
                crate::host_state::SessionCommand::Editor(document_engine::EditorCommand::Paste(
                    text,
                )),
                Instant::now(),
            );
        }
        self.pages.editor.editor_read_session = None;
        self.pages.editor.editor_fingerprint = None;
        self.pages.editor.editor_open_menu = None;
        self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
        self.pages.editor.editor_settings_dialog = None;
        self.rebuild_editor_rich_render_cache();
        if self.pages.editor.selected_id() == Some(self.active_page_id()) {
            self.refresh_hit_map();
        }
    }

    pub(super) fn finish_config_operation(&mut self) {
        let Some(action) = self.pages.editor.editor_config.pending_action.take() else {
            return;
        };
        self.close_auto_admin();
        if let Some(problem) = self.pages.management.management_state.problem.clone() {
            if problem.exit_code == 3
                && matches!(action.as_str(), "read" | "rebase" | "compare")
                && !self.pages.editor.editor_config.privileged_read
            {
                self.pages.editor.editor_config.privileged_read = true;
                self.pages.management.management_state.problem = None;
                self.config_operation(&action, Default::default());
                return;
            }
            let message = format!(
                "{}\n{}",
                i18n::tr!(problem.summary_key.clone()),
                problem.detail
            );
            if self.pages.editor.editor_vim_write_pending {
                self.pages.editor.editor_vim_save_result = Some(Err(message.clone()));
            }
            let edit = &mut self.pages.editor.editor_config.edit;
            let effect = edit.failure(problem.exit_code == 5, message);
            self.apply_config_effect(effect);
            return;
        }
        if action == "history" {
            let ids = self
                .pages
                .editor
                .editor_config
                .history
                .rows
                .iter()
                .map(|r| r.id.clone())
                .collect();
            self.apply_config_effect(self.pages.editor.editor_config.edit.history(ids));
            return;
        }
        let Some(document) = self.pages.editor.editor_config.received.take() else {
            let message = self
                .pages
                .management
                .management_state
                .outcome
                .clone()
                .unwrap_or_default();
            if self.pages.editor.editor_vim_write_pending {
                self.pages.editor.editor_vim_save_result = Some(Err(message.clone()));
            }
            let effect = self.pages.editor.editor_config.edit.failure(false, message);
            if action == "reload" {
                self.apply_config_effect(effect);
            }
            return;
        };
        if self.pages.editor.editor_vim_write_pending
            && matches!(action.as_str(), "apply" | "permissions" | "restore")
        {
            self.pages.editor.editor_vim_save_result = Some(Ok(document.path.clone()));
        }
        let source = self.app.editor_state();
        let effects = self.ui.pages.editor.editor_config.edit.finish(
            &action,
            document,
            || source_text(source),
            || std::path::Path::new("/usr/lib/systemd/system/sshd.service").exists(),
        );
        for effect in effects {
            self.apply_config_effect(effect);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/management/config_editor_save_tests.rs"]
mod save_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn advanced_search_previews_before_applying_and_undoes_as_one_batch() {
        let mut s = loaded();
        s.replace_config_text(&document("original\n"), "中=12\n中=34".into());
        s.open_editor_replace();
        let fields = vec![
            field("text", "中=(\\d+)".into()),
            field("regex", "true".into()),
            field("replacement", "字段=$1".into()),
        ];
        s.submit_config_form("replace", fields);
        assert_eq!(s.config_text(), "中=12\n中=34");
        let preview = s.pages.management.management_state.form.as_ref().unwrap();
        assert!(preview.message.contains("字段=12"));
        assert!(preview.message.contains("字段=34"));
        s.submit_management_form();
        assert_eq!(s.config_text(), "字段=12\n字段=34");
        s.app.dispatch_at(
            crate::host_state::SessionCommand::Editor(document_engine::EditorCommand::Undo),
            Instant::now(),
        );
        assert_eq!(s.config_text(), "中=12\n中=34");
    }

    #[test]
    fn large_preview_is_async_and_dismissed_or_edited_forms_are_not_reopened() {
        let mut s = loaded();
        let source = format!("{}needle", "line\n".repeat(20_000));
        s.replace_config_text(&document("original\n"), source.clone());
        let fields = vec![
            field("text", "needle".into()),
            field("replacement", "changed".into()),
        ];
        s.submit_config_form("replace", fields.clone());
        assert!(s.pages.editor.editor_preview_request.is_some());
        assert!(s.pages.editor.editor_replace_preview.is_none());
        let deadline = Instant::now() + Duration::from_secs(10);
        while s.pages.editor.editor_preview_request.is_some() {
            s.poll_editor_preview();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            s.pages
                .editor
                .editor_replace_preview
                .as_ref()
                .unwrap()
                .2
                .len(),
            1
        );
        assert_eq!(s.config_text(), source);
        s.submit_config_form("replace", fields.clone());
        s.pages.management.management_state.form = None;
        s.poll_editor_preview();
        assert!(s.pages.editor.editor_preview_request.is_none());
        assert!(s.pages.management.management_state.form.is_none());
        s.submit_config_form("replace", fields);
        s.pages
            .management
            .management_state
            .form
            .as_mut()
            .unwrap()
            .fields[0]
            .value = "new query".into();
        s.poll_editor_preview();
        assert!(s.pages.editor.editor_preview_request.is_none());
        assert_eq!(
            s.pages
                .management
                .management_state
                .form
                .as_ref()
                .unwrap()
                .fields[0]
                .value,
            "new query"
        );
    }

    #[test]
    fn invalid_regex_preserves_form_and_stale_preview_cannot_edit_another_revision() {
        let mut s = loaded();
        s.submit_config_form(
            "find",
            vec![field("text", "[".into()), field("regex", "true".into())],
        );
        let form = s.pages.management.management_state.form.as_ref().unwrap();
        assert_eq!(form.fields[0].value, "[");
        assert!(!form.message.is_empty());
        s.submit_config_form(
            "replace",
            vec![
                field("text", "original".into()),
                field("replacement", "changed".into()),
            ],
        );
        s.app.dispatch_at(
            crate::host_state::SessionCommand::Editor(document_engine::EditorCommand::InsertText(
                "X".into(),
            )),
            Instant::now(),
        );
        s.submit_config_form("replace-apply", vec![]);
        assert_eq!(s.config_text(), "Xoriginal\n");
    }

    fn session() -> ShellSession {
        let mut session = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (100, 36),
            ShellHomeMode::User,
        );
        session.settings_task_runtime = ShellSettingsTaskRuntime::unavailable();
        session.enter_screen(ShellScreen::Management);
        session
            .pages
            .management
            .management_state
            .bind(ManagementKind::Services);
        session.pages.management.management_state.query =
            Some(ManagementQuery::new(ManagementKind::Services));
        session
    }
    fn document(content: &str) -> ConfigDocument {
        ConfigDocument {
            path: PathBuf::from("/etc/test.conf"),
            content: content.into(),
            version: "version-1".into(),
            existed: true,
            uid: 0,
            gid: 0,
            mode: 0o640,
            validator: "none".into(),
            check: ConfigCheck::NotChecked,
            backup_id: None,
        }
    }
    fn loaded() -> ShellSession {
        let mut s = session();
        s.enter_screen(ShellScreen::Editor);
        s.pages.editor.editor_config.edit.path = Some(PathBuf::from("/etc/test.conf"));
        s.pages.editor.editor_config.pending_action = Some("read".into());
        s.pages.editor.editor_config.received = Some(document("original\n"));
        s.finish_config_operation();
        s
    }
    #[test]
    fn private_configuration_uses_editor_without_ordinary_recovery_and_returns_to_services() {
        let mut s = loaded();
        assert_eq!(s.active_screen(), ShellScreen::Editor);
        assert!(s.to_editor_view_model().configuration);
        assert_eq!(s.config_text(), "original\n");
        assert!(s.editor_recovery_context().is_none());
        s.finish_editor_close(false);
        assert_eq!(s.active_screen(), ShellScreen::Management);
        assert!(!s.config_editor_active());
    }
    #[test]
    fn failed_check_blocks_save_and_keeps_candidate_text() {
        let mut s = loaded();
        let mut d = document("invalid\n");
        d.check = ConfigCheck::Failed("bad line".into());
        s.replace_config_text(&document("original\n"), "invalid\n".into());
        s.pages.editor.editor_config.pending_action = Some("check".into());
        s.pages.editor.editor_config.received = Some(d);
        s.finish_config_operation();
        assert!(s.to_management_view_model().form.unwrap().submit_disabled);
        s.submit_management_form();
        assert!(s.pages.management.management_state.operation_job.is_none());
        assert_eq!(s.config_text(), "invalid\n");
        assert!(s.app.editor_state().unwrap().is_dirty());
    }
    #[test]
    fn failed_reload_keeps_saved_content_and_offers_recovery_and_logs() {
        let mut s = loaded();
        let _language = i18n::enter_snapshot(s.language.clone());
        s.pages.editor.editor_config.edit.service = Some("sshd.service".into());
        s.pages.editor.editor_config.pending_action = Some("reload".into());
        s.pages.management.management_state.problem = Some(problem::OperationProblem::from_error(
            &ManagementError::Failed("reload failed".into()),
        ));
        s.finish_config_operation();
        assert_eq!(s.config_text(), "original\n");
        let choices = &s
            .pages
            .management
            .management_state
            .form
            .as_ref()
            .unwrap()
            .fields[0]
            .choices;
        assert!(choices.contains(&i18n::tr!("app-editor-config-history")));
        assert!(choices.contains(&i18n::tr!("app-editor-config-logs")));
    }
    #[test]
    fn comparison_keeps_original_for_preview_and_marks_editor_dirty() {
        let mut s = loaded();
        s.pages.editor.editor_config.pending_action = Some("compare".into());
        s.pages.editor.editor_config.received = Some(document("package version\n"));
        s.finish_config_operation();
        assert_eq!(
            s.pages
                .editor
                .editor_config
                .edit
                .document
                .as_ref()
                .unwrap()
                .content,
            "original\n"
        );
        assert_eq!(s.config_text(), "package version\n");
        assert!(
            s.pages
                .management
                .management_state
                .form
                .as_ref()
                .unwrap()
                .message
                .contains("-original")
        );
        assert!(s.app.editor_state().unwrap().is_dirty());
    }
    #[test]
    fn find_selects_text_and_config_menu_is_keyboard_accessible() {
        let mut s = loaded();
        s.open_editor_find();
        s.submit_config_form("find", vec![field("text", "original".into())]);
        assert_eq!(s.app.editor_state().unwrap().selection.unwrap().focus, 8);
        s.config_editor_action(ui::EditorConfigAction::Menu);
        assert_eq!(s.pages.management.management_state.choice_field, Some(0));
        assert!(s.to_editor_view_model().config_form.is_some());
    }

    #[test]
    fn edited_recovery_becomes_a_normal_candidate_and_unchecked_save_needs_consent() {
        let mut s = loaded();
        s.pages.editor.editor_config.edit.restore_id = Some("1-2".into());
        s.pages.editor.editor_config.pending_action = Some("preview_restore".into());
        s.pages.editor.editor_config.received = Some(document("recovered\n"));
        s.finish_config_operation();
        assert_eq!(
            s.pages.editor.editor_config.edit.restore_id.as_deref(),
            Some("1-2")
        );
        s.replace_config_text(&document("original\n"), "edited recovery\n".into());
        s.config_preview();
        assert!(s.pages.editor.editor_config.edit.restore_id.is_none());
        assert!(!s.pages.editor.editor_config.edit.restore_removes);
        assert_eq!(s.config_text(), "edited recovery\n");
        s.pages.editor.editor_config.edit.check = ConfigCheck::NotChecked;
        assert!(s.config_save_disabled(&[]));
        assert!(!s.config_save_disabled(&[field("allow_unvalidated", "true".into())]));
        s.pages.editor.editor_config.edit.check = ConfigCheck::Failed("invalid".into());
        assert!(s.config_save_disabled(&[field("allow_unvalidated", "true".into())]));
    }
}

//! Route document decisions to the application bound to this page.
use crate::process_host::registry;
use crate::session::{page_state::EditorPageState, *};
use tundra_sdk::document::{
    Choice, DocumentTemplate, Effect, Event, Next, Request, ScriptEvent, ScriptTools, Snapshot,
    script::ScriptState,
};
use tundra_sdk::{App, Close, Instance};

impl EditorPageState {
    pub(in crate::session) fn document_mut(&mut self) -> &mut Instance<DocumentTemplate> {
        self.document
            .get_or_insert_with(|| self.document_entry.model())
    }

    pub(in crate::session) fn document_event(&mut self, event: Event) -> Vec<Effect> {
        self.document_mut().update(event)
    }

    pub(in crate::session) fn after_save(&self) -> Option<Next> {
        self.document.as_ref()?.page().session.after_save
    }

    pub(in crate::session) fn cancel_document_save(&mut self) -> bool {
        let closing = self.after_save() == Some(Next::Close);
        self.document_event(Event::Failed);
        closing
    }

    pub(in crate::session) fn close_document_picker(&mut self) {
        self.document_event(Event::PickerClosed);
    }

    pub(in crate::session) fn script_tools(&self) -> Option<ScriptTools<'_>> {
        self.document.as_ref()?.page().script
    }

    pub(in crate::session) fn script_enabled(&self) -> bool {
        self.script_tools().is_some()
    }

    pub(in crate::session) fn script_state(&self) -> &ScriptState {
        static EMPTY: std::sync::LazyLock<ScriptState> =
            std::sync::LazyLock::new(ScriptState::default);
        self.script_tools()
            .map(|tools| tools.state)
            .unwrap_or_else(|| &EMPTY)
    }

    pub(in crate::session) fn script_event(&mut self, event: ScriptEvent) -> Vec<Effect> {
        self.document_event(Event::Script(event))
    }

    pub(in crate::session) fn set_script_workspace(&mut self, enabled: bool) {
        if self.script_enabled() == enabled {
            return;
        }
        let entry = if enabled {
            registry::Entry::ScriptEditor
        } else {
            self.document_entry
        };
        let mut app = entry.model::<DocumentTemplate>();
        if let Some(old) = self.document.as_ref() {
            app.update(Event::Bind(old.page().session.clone()));
        }
        self.document = Some(app);
    }
}

impl ShellSession {
    pub(in crate::session) fn bind_document(&mut self) {
        self.pages.editor.document_entry =
            self.window_owner.template_entry(registry::Entry::Editor);
    }

    pub(super) fn document_snapshot(&self, editor: &EditorState) -> Snapshot {
        Snapshot {
            revision: editor.revision(),
            mode: editor.mode,
            reading: editor.is_markdown_reading(),
            has_path: editor.document.path.is_some(),
            dirty: editor.is_dirty(),
            read_only: editor.is_read_only(),
            save_blocked: !editor.can_save(),
            saving: self.pages.editor.editor_save_state.is_some(),
            selected: editor.has_selection(),
            can_undo: editor.can_undo(),
            can_redo: editor.can_redo(),
        }
    }

    pub(in crate::session) fn sync_document(&mut self) {
        let Some(editor) = self.app.editor_state() else {
            return;
        };
        let snapshot = self.document_snapshot(editor);
        self.pages.editor.document_event(Event::Changed(snapshot));
    }

    pub(in crate::session) fn editor_needs_new_page(&mut self) -> bool {
        self.sync_document();
        self.pages
            .editor
            .document_mut()
            .page()
            .session
            .needs_new_page()
    }

    pub(in crate::session) fn dirty_editor_revision(&mut self) -> Option<u64> {
        self.sync_document();
        let revision = self
            .app
            .editor_state()
            .filter(|editor| editor.is_dirty())
            .map(EditorState::revision);
        if self.pages.editor.document_mut().request_close() == Close::Wait {
            revision
        } else {
            None
        }
    }

    pub(in crate::session) fn request_document_save(
        &mut self,
        save_as: bool,
        platform: &dyn Platform,
    ) {
        if save_as && !self.allow_editor_document_change() {
            return;
        }
        let Some(editor) = self.app.editor_state() else {
            return;
        };
        let request = Request::Save {
            path: editor.document.path.clone(),
            display_name: editor.document.display_name(),
            save_as,
        };
        self.request_document_action(request, platform);
    }

    pub(super) fn request_document_action(&mut self, request: Request, platform: &dyn Platform) {
        if self.pages.editor.editor_config.pending_action.is_some()
            || self.pages.editor.editor_load_state.is_some()
            || self.app.editor_state().is_none()
        {
            return;
        }
        self.sync_document();
        for effect in self.pages.editor.document_event(Event::Request(request)) {
            match effect {
                Effect::WriteFile(path) => {
                    if let Some(snapshot) = self.app.prepare_editor_save() {
                        self.save_editor_document(path, snapshot, platform);
                    }
                }
                Effect::PickSaveLocation(name) => {
                    if let Some(snapshot) = self.app.prepare_editor_save() {
                        self.open_editor_save_picker(platform, name, snapshot);
                    }
                }
                Effect::ConfirmClose => self.confirm_editor_close(),
                Effect::Close { discard } => self.finish_editor_close(discard),
                Effect::WriteClipboard { cut } => {
                    let Some(text) = self.app.editor_state().and_then(EditorState::selected_text)
                    else {
                        continue;
                    };
                    match self.text_clipboard().write(text) {
                        Ok(()) => {
                            if cut {
                                self.apply_editor_command(
                                    document_engine::EditorCommand::DeleteSelection,
                                    platform,
                                );
                            }
                            self.notify_status(i18n::msg!(if cut {
                                "shell-cut"
                            } else {
                                "shell-copied"
                            }));
                        }
                        Err(error) => self.report_editor_error(i18n::LocalizedText::from(
                            i18n::msg!("shell-could-not-copy-error", error = error.to_string()),
                        )),
                    }
                }
                Effect::ReadClipboard => match self.text_clipboard().read() {
                    Ok(text) if !text.is_empty() => self.apply_editor_command(
                        document_engine::EditorCommand::Paste(text),
                        platform,
                    ),
                    Ok(_) => self.notify_status(i18n::msg!("shell-clipboard-is-empty")),
                    Err(error) => self.report_editor_error(i18n::LocalizedText::from(i18n::msg!(
                        "shell-could-not-paste-error",
                        error = error.to_string()
                    ))),
                },
                _ => {}
            }
        }
    }

    pub(in crate::session) fn decide_document(
        &mut self,
        next: Next,
        choice: Choice,
        platform: &dyn Platform,
    ) {
        self.sync_document();
        for effect in self
            .pages
            .editor
            .document_event(Event::Decide(next, choice))
        {
            match effect {
                Effect::Save => {
                    if next == Next::Open {
                        self.notification_dismiss_modal_by_key(EDITOR_OPEN_NOTIFICATION_KEY);
                    }
                    self.request_document_save(false, platform);
                }
                Effect::AwaitSave => {
                    let owner = self
                        .pages
                        .editor
                        .selected_id()
                        .unwrap_or(self.content_page_id());
                    self.request_page_close_after_editor_check(owner, false);
                }
                Effect::Open => {
                    self.notification_dismiss_modal_by_key(EDITOR_OPEN_NOTIFICATION_KEY);
                    self.open_editor_picker(platform);
                }
                Effect::Close { discard } => self.finish_editor_close(discard),
                Effect::Cancel(next, message) => {
                    match next {
                        Next::Close => {
                            if self.window_close == app_host::WindowClose::Checking {
                                self.window_close = app_host::WindowClose::Cancelled;
                                self.approved_editor_closes.clear();
                            }
                            self.pages.editor.editor_exit_group = false;
                            if let Some(owner) = self.pages.editor.selected_id() {
                                self.stay_on_page(owner);
                            }
                            self.notification_dismiss_modal_by_key(EDITOR_CLOSE_NOTIFICATION_KEY);
                        }
                        Next::Open => {
                            self.notification_dismiss_modal_by_key(EDITOR_OPEN_NOTIFICATION_KEY);
                        }
                    }
                    self.notify_status(message);
                }
                Effect::Status(message) => self.notify_status(message),
                _ => {}
            }
        }
    }
}

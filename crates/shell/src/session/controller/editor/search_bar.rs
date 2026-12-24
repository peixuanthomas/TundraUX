use crate::process_host::registry::DOCUMENT;
use crate::session::*;
use document_engine::{EditorCommand, search::SearchEngine};
use tundra_sdk::App;
use tundra_sdk::document::search::{Preview, Status as SearchStatus};
use ui::EditorSearchAction as Action;
use ui::EditorSearchControl as Control;

impl ShellSession {
    pub(in crate::session) fn open_edit_search(&mut self, replace: bool) {
        if self
            .app
            .editor_state()
            .is_some_and(EditorState::is_markdown_reading)
        {
            return;
        }
        let selected = (DOCUMENT.search.initial_query)(
            self.app.editor_state().and_then(EditorState::selected_text),
        );
        let labels = self.pages.editor.document_mut().page().labels.search;
        let mut search = self
            .pages
            .editor
            .editor_search_bar
            .take()
            .or_else(|| self.pages.editor.editor_search_memory.take())
            .unwrap_or_else(|| ui::EditorSearchBar::new(labels));
        search.labels = labels;
        if let Some(selected) = selected {
            search.query.set_value(selected);
        }
        search.replace = replace && self.app.editor_state().is_some_and(|s| !s.is_read_only());
        search.focus = Some(if search.replace && !search.query.value().is_empty() {
            Control::Replacement
        } else {
            Control::Query
        });
        self.pages.editor.editor_search_bar = Some(search);
        self.pages.editor.editor_open_menu = None;
        self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
        self.run_edit_search(false, false);
    }

    fn run_edit_search(&mut self, next: bool, backwards: bool) {
        let Some(search) = &self.pages.editor.editor_search_bar else {
            return;
        };
        let query = search.query.value().to_owned();
        let options = search.options;
        if let Err(error) = SearchEngine::new(&query, options) {
            self.pages
                .editor
                .editor_search_bar
                .as_mut()
                .unwrap()
                .message = Some(error.to_string());
            return;
        }
        self.pages
            .editor
            .editor_search_bar
            .as_mut()
            .unwrap()
            .message = None;
        let platform = platform::native_platform();
        self.apply_editor_command(
            if next {
                EditorCommand::FindNext { backwards }
            } else {
                EditorCommand::Find {
                    query,
                    options,
                    backwards,
                }
            },
            platform.as_ref(),
        );
    }

    pub(in crate::session) fn activate_edit_search_control(&mut self, control: Control) {
        let Some(search) = &mut self.pages.editor.editor_search_bar else {
            return;
        };
        let action = search.activate(control);
        self.apply_search_action(action);
    }

    fn apply_search_action(&mut self, action: Action) {
        match action {
            Action::Consumed => {}
            Action::Changed { query } => {
                self.cancel_inline_replacement();
                if query {
                    self.run_edit_search(false, false);
                }
            }
            Action::Next { backwards } => self.run_edit_search(true, backwards),
            Action::Close => {
                self.cancel_inline_replacement();
                self.pages.editor.editor_search_memory = self.pages.editor.editor_search_bar.take();
                self.pages.editor.editor_focus = ui::EditorFocus::Canvas;
            }
            Action::Replace { all } => self.start_inline_replacement(all),
        }
    }

    pub(in crate::session) fn handle_edit_search_key(&mut self, key: &KeyInput) -> bool {
        let Some(action) = self
            .pages
            .editor
            .editor_search_bar
            .as_mut()
            .and_then(|search| search.key(key))
        else {
            return false;
        };
        self.apply_search_action(action);
        true
    }

    pub(in crate::session) fn handle_edit_search_paste(&mut self, value: &str) -> bool {
        let Some(action) = self
            .pages
            .editor
            .editor_search_bar
            .as_mut()
            .and_then(|search| search.paste(value))
        else {
            return false;
        };
        self.apply_search_action(action);
        true
    }

    pub(in crate::session) fn focus_edit_search_pointer(
        &mut self,
        control: Control,
        mouse: MouseInput,
    ) {
        let layout = self.editor_current_layout();
        if let Some(search) = self.pages.editor.editor_search_bar.as_mut()
            && let Some(action) = search.pointer(&layout, control, mouse)
        {
            self.apply_search_action(action);
        }
    }

    fn start_inline_replacement(&mut self, all: bool) {
        let Some(state) = self.app.editor_state() else {
            return;
        };
        if state.is_read_only()
            || self.pages.editor.editor_save_state.is_some()
            || self.pages.editor.editor_load_state.is_some()
        {
            return;
        }
        let Some(search) = &self.pages.editor.editor_search_bar else {
            return;
        };
        let engine = match SearchEngine::new(search.query.value(), search.options) {
            Ok(engine) => engine,
            Err(error) => {
                self.pages
                    .editor
                    .editor_search_bar
                    .as_mut()
                    .unwrap()
                    .message = Some(error.to_string());
                return;
            }
        };
        let Some(source) = state.source_rope_snapshot() else {
            return;
        };
        let target = (DOCUMENT.search.inline_target)(
            all,
            state.selected_range().map(std::ops::Range::from),
            state.cursor.byte_offset,
        );
        let replacement = search.replacement.value().to_owned();
        let revision = state.revision();
        self.pages.editor.editor_inline_replace_request = Some(Preview::new(
            self.pages.editor.editor_document_generation,
            revision,
            (),
        ));
        self.pages
            .editor
            .editor_preview_task
            .start(engine, source, replacement, target);
    }

    pub(in crate::session) fn cancel_inline_replacement(&mut self) {
        if self
            .pages
            .editor
            .editor_inline_replace_request
            .take()
            .is_some()
        {
            self.pages.editor.editor_preview_task.cancel();
        }
    }

    pub(in crate::session) fn poll_inline_replacement(&mut self) -> bool {
        let Some(request) = &self.pages.editor.editor_inline_replace_request else {
            return false;
        };
        if !request.current(
            self.pages.editor.editor_document_generation,
            self.app.editor_state().map(EditorState::revision),
        ) || self.pages.editor.editor_search_bar.is_none()
        {
            self.cancel_inline_replacement();
            return true;
        }
        let revision = request.revision;
        let Some(result) = self.pages.editor.editor_preview_task.take() else {
            return false;
        };
        self.pages.editor.editor_inline_replace_request = None;
        match result {
            Ok(replacements) => {
                let platform = platform::native_platform();
                self.apply_editor_command(
                    EditorCommand::ReplaceMatches {
                        revision,
                        replacements,
                    },
                    platform.as_ref(),
                );
                self.run_edit_search(false, false);
            }
            Err(_) => self.notify_status((DOCUMENT.search.status)(SearchStatus::PreviewLimit)),
        }
        true
    }
}

use super::*;
use crate::components::{explorer, settings::associations};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;
use tundra_sdk::associations::FileHandler;
use ui::DefaultAppsAction as Action;
use ui::components::{FormAction, FormDialog, FormEvent, FormField};

static DEFAULTS: LazyLock<BTreeMap<&str, FileHandler>> = LazyLock::new(|| {
    let editor = storage::EditorConfig::default();
    explorer::association_suffixes()
        .map(|s| {
            (
                s,
                explorer::default_handler(s, &editor.explorer_open_extensions),
            )
        })
        .collect()
});

fn suffixes(config: &storage::StorageConfig) -> BTreeSet<&str> {
    DEFAULTS
        .keys()
        .copied()
        .chain(
            config
                .editor
                .explorer_open_extensions
                .iter()
                .map(String::as_str),
        )
        .chain(config.file_associations.keys().map(String::as_str))
        .collect()
}

pub(super) fn rows(config: &storage::StorageConfig) -> Vec<ui::DefaultAppRow> {
    let factory = config.file_associations.is_empty()
        && storage::uses_default_editor_explorer_extensions(
            &config.editor.explorer_open_extensions,
        );
    suffixes(config)
        .into_iter()
        .map(|suffix| {
            let default = DEFAULTS.get(suffix);
            let current = if factory {
                DEFAULTS[suffix].clone()
            } else {
                explorer::effective_handler(suffix, config)
            };
            let modified = default.map_or_else(
                || {
                    !config
                        .editor
                        .explorer_open_extensions
                        .iter()
                        .any(|s| s == suffix)
                        || current != FileHandler::SystemDefault
                },
                |original| original != &current,
            );
            ui::DefaultAppRow {
                suffix: suffix.into(),
                handler: match current {
                    FileHandler::Command(command) => command,
                    other => associations::label(&other),
                },
                modified,
            }
        })
        .collect()
}

fn update_handlers(
    config: &mut storage::StorageConfig,
    mut suffixes: Vec<String>,
    handler: Option<FileHandler>,
) {
    // Resolve shorter suffixes first so a batch also sees the updated fallback.
    suffixes.sort_by_key(String::len);
    for suffix in suffixes {
        config.file_associations.remove(&suffix);
        let listed = DEFAULTS.contains_key(suffix.as_str())
            || config.editor.explorer_open_extensions.contains(&suffix);
        if let Some(value) = &handler {
            // Pin a compound suffix even when it currently inherits the same command.
            if !listed
                || suffix.contains('.')
                || explorer::effective_handler(&suffix, config) != *value
            {
                config.file_associations.insert(suffix, value.clone());
            }
        } else if listed {
            let original = DEFAULTS
                .get(suffix.as_str())
                .cloned()
                .unwrap_or(FileHandler::SystemDefault);
            if explorer::effective_handler(&suffix, config) != original {
                config.file_associations.insert(suffix, original);
            }
        }
    }
}

fn targets(suffixes: &[String]) -> String {
    suffixes
        .iter()
        .map(|s| format!(".{s}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn edit_form(suffixes: &[String], config: &storage::StorageConfig) -> FormDialog {
    let current = explorer::effective_handler(&suffixes[0], config);
    let same = suffixes
        .iter()
        .skip(1)
        .all(|s| explorer::effective_handler(s, config) == current);
    let title = if suffixes.len() == 1 {
        i18n::tr!("app-settings-edit-suffix", suffix = &suffixes[0])
    } else {
        i18n::tr!("app-settings-edit-suffixes", count = suffixes.len())
    };
    let value = if same {
        associations::label(&current)
    } else {
        String::new()
    };
    let mut field = FormField::text("handler", i18n::tr!("app-settings-open-with"), value);
    field.choices = associations::choices(suffixes)
        .map(|h| associations::label(&h))
        .collect();
    let mut form = FormDialog::new("settings.default-apps.edit", title, vec![field]);
    form.submit_label = Some(i18n::tr!("settings-save"));
    form.submit_disabled = !same;
    if let FileHandler::Command(command) = current
        && same
    {
        form.fields.push(command_field(command));
        form.selected = 1;
    } else {
        form.activate_field(0);
    }
    form.message = help(&form, suffixes);
    form
}

fn command_field(command: String) -> FormField {
    FormField::text("command", i18n::tr!("app-settings-open-command"), command)
}

fn help(form: &FormDialog, suffixes: &[String]) -> String {
    let mut lines = Vec::new();
    if form.fields.len() > 1 {
        lines.push(i18n::tr!("app-settings-open-command-help", file = "{file}"));
    }
    if suffixes.len() > 1 {
        lines.push(targets(suffixes));
    }
    lines.join("\n")
}

fn selected_handler(form: &FormDialog, suffixes: &[String]) -> Option<FileHandler> {
    let field = &form.fields[0];
    let index = field
        .choices
        .iter()
        .position(|value| value == &field.value)?;
    associations::choices(suffixes).nth(index)
}

impl SettingsAssociationEditor {
    fn new(action: Action, config: &storage::StorageConfig) -> Self {
        let mut form = match &action {
            Action::Add => {
                let field = FormField::text("suffix", i18n::tr!("app-settings-suffix-label"), "");
                let mut form = FormDialog::new(
                    "settings.default-apps.add",
                    i18n::tr!("app-settings-add-suffix"),
                    vec![field],
                );
                form.message = i18n::tr!("app-settings-suffix-hint");
                form.submit_label = Some(i18n::tr!("app-settings-suffix-next"));
                form
            }
            Action::Edit(suffixes) => edit_form(suffixes, config),
            Action::Restore(suffixes) => {
                let mut form = FormDialog::new(
                    "settings.default-apps.restore",
                    i18n::tr!("app-settings-restore-suffixes"),
                    vec![],
                );
                form.message = format!(
                    "{}\n{}",
                    i18n::tr!("app-settings-restore-suffixes-help"),
                    targets(suffixes)
                );
                form.submit_label = Some(i18n::tr!("settings-restore"));
                form.selected = 1;
                form
            }
            _ => unreachable!(),
        };
        form.cancel_label = Some(i18n::tr!("settings-cancel"));
        Self {
            form,
            action,
            command: String::new(),
        }
    }

    fn change(&mut self, mut form: FormDialog, result: &FormEvent) {
        match &self.action {
            Action::Edit(suffixes) => {
                let selected = selected_handler(&form, suffixes);
                form.submit_disabled = selected.is_none();
                let command = matches!(selected, Some(FileHandler::Command(_)));
                if command && form.fields.len() == 1 {
                    form.fields
                        .push(command_field(std::mem::take(&mut self.command)));
                    if matches!(result, FormEvent::Choice { .. }) {
                        form.selected = 1;
                    }
                } else if !command && form.fields.len() > 1 {
                    self.command = form.fields.remove(1).value;
                }
                if form.fields != self.form.fields {
                    form.message = help(&form, suffixes);
                }
            }
            Action::Add if form.fields != self.form.fields => {
                form.message = i18n::tr!("app-settings-suffix-hint");
            }
            _ => {}
        }
        self.form = form;
    }
}

impl ShellSession {
    pub(in crate::session) fn default_apps_focused(&self) -> bool {
        self.pages
            .settings
            .settings_state
            .as_ref()
            .is_some_and(|state| {
                state.focus == ui::SettingsFocus::Content && state.default_apps.is_some()
            })
    }

    pub(in crate::session) fn handle_default_apps_input(&mut self, event: InputEvent) {
        if let Some(layout) = self.current_settings_layout().and_then(|l| l.default_apps) {
            self.handle_default_apps_event(event, &layout);
        }
    }

    pub(super) fn handle_default_apps_event(
        &mut self,
        event: InputEvent,
        layout: &ui::DefaultAppsLayout,
    ) {
        let state = self.pages.settings.settings_state.as_mut().unwrap();
        let page = state.default_apps.as_mut().unwrap();
        state.focus = ui::SettingsFocus::Content;
        let action = page.interaction.handle_event(event, layout);
        match action {
            Action::None => {}
            Action::Categories => state.focus = ui::SettingsFocus::Categories,
            Action::Close => self.close_settings(),
            Action::Add | Action::Edit(_) | Action::Restore(_) => {
                self.open_association_form(action)
            }
        }
        self.refresh_hit_map();
    }

    fn open_association_form(&mut self, action: Action) {
        if !self.can_change_global_settings()
            || view::launch_locked(ui::SettingsField::FileAssociations)
        {
            self.notify_settings_selection();
            return;
        }
        self.begin_workspace_draft();
        let editor = SettingsAssociationEditor::new(action, self.app.storage_config());
        let state = self.pages.settings.settings_state.as_mut().unwrap();
        let page = state.default_apps.as_mut().unwrap();
        page.editor = Some(editor);
    }

    pub(super) fn handle_association_form(&mut self, form: FormDialog, result: FormEvent) {
        let state = self.pages.settings.settings_state.as_mut().unwrap();
        let page = state.default_apps.as_mut().unwrap();
        let editor = page.editor.as_mut().unwrap();
        editor.change(form, &result);
        match result {
            FormEvent::Action(FormAction::Cancel) => {
                page.editor = None;
                self.notify_status(i18n::msg!("settings-ready"));
                return;
            }
            FormEvent::Action(FormAction::Submit) => {}
            _ => return,
        }
        match &editor.action {
            Action::Add => {
                let suffix = match associations::parse_suffix(&editor.form.fields[0].value) {
                    Ok(suffix) => suffix,
                    Err(error) => {
                        editor.form.message = error.render_current();
                        return;
                    }
                };
                if suffixes(self.app.storage_config()).contains(suffix.as_str()) {
                    let state = self.pages.settings.settings_state.as_mut().unwrap();
                    let page = state.default_apps.as_mut().unwrap();
                    page.editor = None;
                    page.interaction.reveal(&suffix);
                    self.notify_status(i18n::msg!("app-settings-suffix-exists", suffix = suffix));
                } else {
                    self.open_association_form(Action::Edit(vec![suffix]));
                }
            }
            Action::Edit(suffixes) => {
                let Some(mut handler) = selected_handler(&editor.form, suffixes) else {
                    return;
                };
                if let FileHandler::Command(command) = &mut handler {
                    let value = &editor.form.fields[1].value;
                    if storage::parse_file_command(value).is_none() {
                        editor.form.message =
                            i18n::tr!("app-settings-invalid-open-command", file = "{file}");
                        editor.form.message_scroll = 0;
                        editor.form.selected = 1;
                        return;
                    }
                    command.clone_from(value);
                }
                let suffixes = suffixes.clone();
                self.save_file_associations(suffixes, Some(handler));
            }
            Action::Restore(suffixes) => {
                let suffixes = suffixes.clone();
                self.save_file_associations(suffixes, None);
            }
            _ => unreachable!(),
        }
    }

    fn save_file_associations(&mut self, suffixes: Vec<String>, handler: Option<FileHandler>) {
        if view::launch_locked(ui::SettingsField::FileAssociations) {
            self.set_settings_error(i18n::msg!("launch-locked"));
            return;
        }
        let Some(storage) = &self.storage_manager else {
            self.set_settings_error(i18n::msg!("settings-storage-unavailable"));
            return;
        };
        let mut config = match storage.load_config() {
            Ok(config) => config,
            Err(error) => {
                self.set_settings_error(i18n::msg!(
                    "settings-load-failed",
                    reason = error.to_string()
                ));
                return;
            }
        };
        update_handlers(&mut config, suffixes, handler);
        if self.save_settings_global_config(config, ui::SettingsField::FileAssociations) {
            self.finish_association_save();
        }
    }

    pub(super) fn finish_association_save(&mut self) {
        let Some(page) = self
            .pages
            .settings
            .settings_state
            .as_mut()
            .and_then(|s| s.default_apps.as_mut())
        else {
            return;
        };
        if let Some(editor) = page.editor.take() {
            if let Action::Edit(suffixes) = editor.action
                && suffixes.len() == 1
            {
                page.interaction.reveal(&suffixes[0]);
            } else {
                page.interaction.finish_selection();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compound_suffix_keeps_its_batch_choice_after_the_shorter_one_changes() {
        let mut config = storage::StorageConfig::default();
        let command = FileHandler::Command("unpack".into());
        update_handlers(
            &mut config,
            vec!["tar.gz".into(), "gz".into()],
            Some(command.clone()),
        );
        update_handlers(
            &mut config,
            vec!["gz".into()],
            Some(FileHandler::SystemDefault),
        );
        assert_eq!(explorer::effective_handler("tar.gz", &config), command);
        update_handlers(&mut config, vec!["tar.gz".into()], None);
        assert_eq!(
            explorer::effective_handler("tar.gz", &config),
            FileHandler::Archive
        );
        assert_eq!(
            explorer::effective_handler("gz", &config),
            FileHandler::SystemDefault
        );
        update_handlers(&mut config, vec!["tar.gz".into(), "gz".into()], None);
        assert!(config.file_associations.is_empty());
    }

    #[test]
    fn restore_overrides_legacy_choices_without_reenabling_the_whole_list() {
        let mut config = storage::StorageConfig::default();
        config.editor.explorer_open_extensions = vec!["html".into(), "special".into()];
        let legacy = config.editor.clone();
        assert_eq!(
            explorer::effective_handler("html", &config),
            FileHandler::Editor
        );
        assert_eq!(
            explorer::effective_handler("md", &config),
            FileHandler::SystemDefault
        );
        update_handlers(
            &mut config,
            vec!["html".into(), "md".into(), "special".into()],
            None,
        );
        assert_eq!(config.editor, legacy);
        assert_eq!(
            explorer::effective_handler("html", &config),
            FileHandler::Html
        );
        assert_eq!(
            explorer::effective_handler("md", &config),
            FileHandler::Editor
        );
        assert_eq!(
            explorer::effective_handler("special", &config),
            FileHandler::SystemDefault
        );
        assert_eq!(
            explorer::effective_handler("txt", &config),
            FileHandler::SystemDefault
        );
        config.editor.explorer_open_extensions.clear();
        update_handlers(&mut config, vec!["txt".into()], None);
        assert!(config.editor.explorer_open_extensions.is_empty());
        assert_eq!(
            explorer::effective_handler("txt", &config),
            FileHandler::Editor
        );
    }
}

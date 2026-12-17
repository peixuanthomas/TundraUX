use crate::session::*;
use tundra_sdk::{
    App as _, Instance,
    grid::{Catalog, Effect, Entry, Event, FormKind, GridTemplate},
};

impl ShellSession {
    // Rebinding the catalog also refreshes localized names and service permissions.
    pub(super) fn launcher_grid(&self) -> Instance<GridTemplate> {
        let _language = i18n::enter_snapshot(self.language.clone());
        let mut grid = self.pages.launcher.app.clone().unwrap_or_else(|| {
            let mut app = crate::process_host::registry::launcher();
            app.start(Default::default());
            app
        });
        let mut entries = self
            .available_built_in_applications()
            .into_iter()
            .map(|app| Entry {
                id: app.id.into(),
                name: app.localized_name().render_current(),
                description: app.localized_description().render_current(),
                category: app.localized_type_label().render_current(),
                builtin: true,
                ..Default::default()
            })
            .collect::<Vec<_>>();
        if let Some(state) = self.app.launcher_state() {
            entries.extend(state.items.iter().map(|item| {
                let record = &item.record;
                let category = match record.executable_kind {
                    Some(LauncherExecutableKind::NativeBinary) => i18n::tr!("shell-application"),
                    Some(LauncherExecutableKind::Installer) => i18n::tr!("shell-installer"),
                    Some(LauncherExecutableKind::Script) => i18n::tr!("shell-script"),
                    Some(LauncherExecutableKind::Shortcut) => i18n::tr!("shell-shortcut"),
                    Some(LauncherExecutableKind::ApplicationBundle) => {
                        i18n::tr!("shell-application-bundle")
                    }
                    None => i18n::tr!("shell-unknown"),
                };
                Entry {
                    id: record.id.clone(),
                    name: app::launcher::launcher_entry_name(record).to_owned(),
                    description: record
                        .custom
                        .as_ref()
                        .map_or_else(|| record.path.clone(), |custom| custom.command.clone()),
                    location: record.custom.is_none().then(|| PathBuf::from(&record.path)),
                    category,
                    status: item.status,
                    custom_icon: app::launcher::launcher_text_icon(record).map(str::to_owned),
                    icon_path: record.ico_path.clone(),
                    terminal: record.executable_kind == Some(LauncherExecutableKind::NativeBinary)
                        || cfg!(unix)
                            && record.executable_kind == Some(LauncherExecutableKind::Script),
                    wait_for_enter: record
                        .custom
                        .as_ref()
                        .map(|custom| custom.wait_for_enter)
                        .or_else(|| {
                            record
                                .terminal
                                .as_ref()
                                .map(|settings| settings.wait_for_enter)
                        }),
                    ..Default::default()
                }
            }));
        }
        let selected = entries
            .get(self.pages.launcher.launcher_selected_index)
            .map(|item| item.id.clone());
        let sort = self.pages.common.table_sorts.get("launcher").copied();
        if let Some(sort) = sort {
            entries.sort_by(|a, b| match sort.column {
                0 => sort.compare(&a.name, &b.name),
                1 => sort.compare(&a.category, &b.category),
                2 => sort.compare(&format!("{:?}", a.status), &format!("{:?}", b.status)),
                _ => sort.compare(&a.description, &b.description),
            });
        }
        grid.update(Event::Catalog(Catalog {
            entries,
            selected,
            sorted: sort.is_some(),
            form: self
                .pages
                .launcher
                .launcher_run_settings
                .as_ref()
                .map(|state| {
                    if state.custom {
                        FormKind::Command
                    } else {
                        FormKind::RunSettings {
                            embedded: state.embedded,
                        }
                    }
                }),
            order: self.pages.launcher.order.clone(),
            query: self.pages.launcher.search.value().to_owned(),
            can_manage: self.can_manage_launcher(),
            can_execute: self.can_execute_command_line(),
        }));
        grid
    }

    pub(super) fn launcher_action(&mut self, event: Event) -> Option<Effect> {
        let mut grid = self.launcher_grid();
        let effect = grid.update(event).into_iter().next();
        if let Some(selected) = grid
            .page()
            .selected
            .and_then(|id| self.canonical_launcher_index(id))
        {
            self.pages.launcher.launcher_selected_index = selected;
        }
        if grid.page().query != self.pages.launcher.search.value() {
            self.pages.launcher.search.set_value(grid.page().query);
        }
        self.pages.launcher.app = Some(grid);
        effect
    }

    pub(in crate::session) fn load_launcher_shortcuts(&mut self) {
        if let Ok((revision, order, shortcuts)) = self.read_home_preferences()
            && (revision >= self.pages.launcher.home_revision
                || self.window_owner == window_launch::WindowOwner::Local)
        {
            self.pages.launcher.home_revision = revision;
            self.launcher_action(Event::Preferences { order, shortcuts });
        }
    }

    pub(super) fn pin_launcher_shortcut(&mut self, id: String) {
        let Some(Effect::SaveShortcuts(keys)) = self.launcher_action(Event::Pin { id, show: true })
        else {
            return;
        };
        match self.write_home_preference(self.pages.launcher.home_revision, "shortcuts", &keys) {
            Ok(revision) => {
                self.pages.launcher.home_revision = revision;
                self.launcher_action(Event::ShortcutsSaved(keys));
                if self.window_owner == window_launch::WindowOwner::Local {
                    self.refresh_home_preferences();
                }
            }
            Err(error) => self.notify_page_error(i18n::msg!(
                "shell-could-not-save-arg1-error",
                arg1 = i18n::tr!("app-home-name"),
                error = error.to_string()
            )),
        }
    }
}

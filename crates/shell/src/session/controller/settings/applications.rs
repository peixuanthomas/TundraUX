use super::*;

impl ShellSession {
    pub(super) fn select_settings_application(&mut self, application: ui::SettingsApplication) {
        if application == ui::SettingsApplication::Browser {
            self.load_browser_settings();
        }
        if let Some(state) = self.pages.settings.settings_state.as_mut() {
            state.focus = ui::SettingsFocus::Content;
            state.application = application;
            state.selected_field = ui::SettingsField::ApplicationList;
            state.scroll_offset = 0;
            self.notify_settings_selection();
        }
    }

    pub(super) fn select_settings_application_delta(&mut self, delta: isize) {
        let Some(state) = self.pages.settings.settings_state.as_ref() else {
            return;
        };
        let applications = self.pages.settings.preferences();
        if applications.is_empty() {
            return;
        }
        let index = applications
            .iter()
            .position(|application| application.owner == state.application)
            .unwrap_or(0);
        let next = (index as isize + delta).rem_euclid(applications.len() as isize) as usize;
        self.select_settings_application(applications[next].owner);
    }
}

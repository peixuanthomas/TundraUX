use crate::session::*;
use app::system_settings::{Availability, SystemSettingsBackend, UnavailableReason};

impl ShellSession {
    pub(super) fn system_settings_unavailable_reason(
        &self,
        category: ui::SettingsCategory,
    ) -> Option<String> {
        let snapshot = self.system_settings_backend.snapshot();
        let availability = match category {
            ui::SettingsCategory::Sound => snapshot.sound.availability,
            ui::SettingsCategory::Display => snapshot.display.availability,
            ui::SettingsCategory::Wifi => snapshot.wifi.availability,
            ui::SettingsCategory::Bluetooth => snapshot.bluetooth.availability,
            _ => return None,
        };
        match availability {
            Availability::Unavailable(UnavailableReason::UnsupportedPlatform) => {
                Some(i18n::tr!("settings-device-unsupported"))
            }
            Availability::Unavailable(UnavailableReason::NotIntegrated) => {
                Some(i18n::tr!("settings-device-not-integrated"))
            }
            Availability::Available => None,
        }
    }

    /// All keyboard and pointer activation paths share this availability guard.
    pub(super) fn block_unavailable_system_setting(&mut self) -> bool {
        let Some(category) = self
            .pages
            .settings
            .settings_state
            .as_ref()
            .map(|state| state.category)
        else {
            return false;
        };
        let Some(reason) = self.system_settings_unavailable_reason(category) else {
            return false;
        };
        self.notify_status(reason);
        true
    }
}

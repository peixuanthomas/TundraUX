use crate::session::*;
use crate::startup::provision::InitialProfile;
use ui::components::{FormAction, FormDialog, FormEvent, FormField};
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, PartialEq, Eq)]
pub(in crate::session) struct SystemSetup {
    pub(super) timezone: String,
    pub(super) zones: Vec<String>,
    pub(in crate::session) form: Option<FormDialog>,
    appearance: storage::AppearanceConfig,
}

impl std::fmt::Debug for SystemSetup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SystemSetup")
            .field("account_open", &self.form.is_some())
            .finish_non_exhaustive()
    }
}

impl SystemSetup {
    pub(in crate::session) fn new() -> Self {
        let timezone = std::fs::canonicalize("/etc/localtime")
            .ok()
            .and_then(|path| {
                path.strip_prefix("/usr/share/zoneinfo")
                    .ok()?
                    .to_str()
                    .map(str::to_owned)
            })
            .filter(|zone| zone != "Etc/UTC" && zone.parse::<chrono_tz::Tz>().is_ok())
            .unwrap_or_else(|| "UTC".into());
        let common = app::setup_timezone_options();
        let mut zones: Vec<_> = std::fs::read_to_string("/usr/share/zoneinfo/zone.tab")
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split('\t').nth(2))
            .chain([timezone.as_str()])
            .filter(|id| !common.iter().any(|item| item.id == *id))
            .map(str::to_owned)
            .collect();
        zones.sort_unstable();
        zones.dedup();
        Self {
            timezone,
            zones,
            form: None,
            appearance: storage::AppearanceConfig::default(),
        }
    }

    pub(super) fn open_account(&mut self, appearance: storage::AppearanceConfig) {
        let pending = std::fs::read_to_string("/etc/tundraux/pending").ok();
        self.form = Some(account_form(pending.as_deref()));
        self.appearance = appearance;
    }
}

fn account_form(pending: Option<&str>) -> FormDialog {
    let password = |id: &str, label| FormField {
        secret: true,
        ..FormField::text(id, label, "")
    };
    let mut form = FormDialog::new(
        "setup-account",
        i18n::tr!("ui-auth-create-account"),
        vec![
            FormField::text("username", i18n::tr!("ui-auth-username"), ""),
            password("password", i18n::tr!("ui-auth-password")),
            password("confirm-password", i18n::tr!("ui-auth-confirm-password")),
            FormField::toggle("automatic", i18n::tr!("ui-auth-automatic"), false),
        ],
    );
    form.message = i18n::tr!("ui-auth-manual-hint");
    form.cancel_label = Some(i18n::tr!("ui-auth-edit-setup"));
    form.submit_label = Some(i18n::tr!("ui-auth-create"));
    if let Some(name) = pending.and_then(|record| record.split_whitespace().nth(1)) {
        form.title = i18n::tr!("ui-auth-resume-account");
        form.submit_label = Some(i18n::tr!("ui-auth-finish-account"));
        form.fields[0].value = name.to_owned();
        form.fields[0].read_only = true;
        form.fields[0].disabled = true;
        form.selected = 1;
    }
    form
}

impl ShellSession {
    pub(in crate::session) fn account_form(&self) -> Option<&FormDialog> {
        self.system_setup.as_ref()?.form.as_ref()
    }

    pub(in crate::session) fn handle_setup_account_input(&mut self, input: InputEvent) {
        if self.pages.setup.setup_saving {
            return;
        }
        let area = ui::SetupLayout::account_area(self.touch_main());
        let Some(system) = self.system_setup.as_mut() else {
            return;
        };
        let Some(form) = system.form.as_mut() else {
            return;
        };
        let automatic = form.fields[3].value == "true";
        let outcome = match input {
            InputEvent::Mouse(mouse) => form.handle_confirmed_pointer(mouse, area),
            event => form.handle_event(event, area),
        };
        if automatic != (form.fields[3].value == "true") {
            form.message_error = false;
            form.message = i18n::tr!(if automatic {
                "ui-auth-manual-hint"
            } else {
                "ui-auth-automatic-hint"
            });
        }
        match outcome {
            FormEvent::Action(FormAction::Submit) => self.submit_setup_account(),
            FormEvent::Action(FormAction::Cancel) => {
                clear_passwords(form);
                system.form = None;
            }
            _ => {}
        }
    }

    fn prepare_setup_account(&mut self) -> Option<(InitialProfile, Zeroizing<String>)> {
        let timezone = self.selected_setup_timezone_value();
        let language = self.selected_setup_language_value();
        let system = self.system_setup.as_mut()?;
        let form = system.form.as_mut()?;
        let username = form.fields[0].value.clone();
        let password = Zeroizing::new(std::mem::take(&mut form.fields[1].value));
        let confirmed = *password == form.fields[2].value;
        clear_passwords(form);
        form.message_error = true;
        if username.len() > 31
            || !username.starts_with(|c: char| c.is_ascii_lowercase())
            || !username
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
        {
            form.message = i18n::tr!("ui-auth-invalid-username");
            form.selected = 0;
            return None;
        }
        if password.len() > 256
            || password.chars().count() < 8
            || password.contains(char::is_control)
        {
            form.message = i18n::tr!("ui-auth-invalid-password");
            form.selected = 1;
            return None;
        }
        if !confirmed {
            form.message = i18n::tr!("ui-auth-password-mismatch");
            form.selected = 1;
            return None;
        }
        let profile = InitialProfile {
            username,
            timezone,
            language,
            auto_admin: if form.fields[3].value == "true" {
                storage::AutoAdminPolicy::Automatic
            } else {
                storage::AutoAdminPolicy::Manual
            },
            appearance: system.appearance.clone(),
        };
        form.message = i18n::tr!("ui-auth-creating");
        form.message_error = false;
        form.submit_disabled = true;
        form.cancel_disabled = true;
        for field in &mut form.fields {
            field.disabled = true;
        }
        self.pages.setup.setup_saving = true;
        self.sync_input_keyboard();
        Some((profile, password))
    }

    fn submit_setup_account(&mut self) {
        let Some((profile, password)) = self.prepare_setup_account() else {
            return;
        };
        let work = move || profile.provision(&password);
        if crate::session_services::SessionServicesClient::current().is_none() {
            self.finish_setup_account(work());
        } else if let Err(error) = self.submit_workspace_job(
            work,
            |result| result.as_ref().is_ok_and(|output| output.status.success()),
            Self::finish_setup_account,
        ) {
            self.finish_setup_account(Err(error));
        }
    }

    fn finish_setup_account(&mut self, result: io::Result<std::process::Output>) {
        let _language = i18n::enter_snapshot(self.language.clone());
        if result.as_ref().is_ok_and(|output| output.status.success()) {
            // Only the login service can start a desktop under the new UID.
            self.shutdown_requested = true;
            return;
        }
        self.pages.setup.setup_saving = false;
        let form = self.system_setup.as_mut().unwrap().form.as_mut().unwrap();
        let output = result.ok().map(|output| output.stdout).unwrap_or_default();
        let (selected, message) = match String::from_utf8_lossy(&output).trim() {
            "username_taken" => (0, i18n::tr!("ui-auth-username-taken")),
            "invalid_username" => (0, i18n::tr!("ui-auth-invalid-username")),
            "invalid_password" => (1, i18n::tr!("ui-auth-invalid-password")),
            "invalid_timezone" => (0, i18n::tr!("ui-auth-invalid-timezone")),
            _ => (1, i18n::tr!("ui-auth-provision-failed")),
        };
        form.message = message;
        form.message_error = true;
        form.selected = selected.max(usize::from(form.fields[0].read_only));
        form.submit_disabled = false;
        form.cancel_disabled = false;
        for field in &mut form.fields {
            field.disabled = field.read_only;
        }
        self.refresh_hit_map();
    }
}

fn clear_passwords(form: &mut FormDialog) {
    for field in form.fields.iter_mut().filter(|field| field.secret) {
        field.value.zeroize();
        field.input = None;
    }
    form.message_scroll = 0;
    form.field_scroll = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resumed_account_locks_the_saved_name_and_focuses_the_password() {
        let mut form = account_form(Some("1000 alice\n"));
        assert_eq!(form.selected, 1);
        let field = &mut form.fields[0];
        assert!(field.read_only && field.disabled);
        field.edit(InputEvent::Paste("other".into()), Rect::default());
        assert_eq!(field.value, "alice");
        let fresh = account_form(None);
        assert_eq!(fresh.selected, 0);
        assert!(!fresh.fields[0].read_only);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ubuntu_account_background_error_uses_the_selected_language() {
        use std::os::unix::process::ExitStatusExt;
        let assets =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
        let [english, chinese] = ["en-US", "zh-CN"].map(|code| {
            std::sync::Arc::new(
                i18n::LanguageSnapshot::load(&assets, code, 1)
                    .unwrap()
                    .snapshot,
            )
        });
        let mut state = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
        state.language = chinese;
        let mut system = SystemSetup::new();
        system.form = Some(account_form(None));
        state.system_setup = Some(system);
        let _ambient = i18n::enter_snapshot(english);
        state.finish_setup_account(Ok(std::process::Output {
            status: std::process::ExitStatus::from_raw(1 << 8),
            stdout: b"username_taken\n".to_vec(),
            stderr: vec![],
        }));
        assert!(
            state
                .account_form()
                .unwrap()
                .message
                .contains("用户名已被占用")
        );
    }

    #[test]
    fn ubuntu_account_clears_secrets_and_keyboard_before_save_and_after_back() {
        let mut state = ShellSession::new_for_home_mode(
            ShellLaunchConfig::default(),
            (108, 20),
            ShellHomeMode::User,
        );
        while state.notification_dismiss_active_modal_without_response() {}
        state.set_navigation_path(vec![ShellScreen::FirstRunSetup]);
        let mut system = SystemSetup::new();
        system.form = Some(account_form(Some("1000 alice\n")));
        state.system_setup = Some(system);
        state.refresh_hit_map();
        state.toggle_input_keyboard();
        state.advance_input_keyboard(ui::MotionFrame::reduced(Duration::ZERO));
        state.refresh_hit_map();
        assert!(state.input_keyboard_open());
        let keyboard = state.input_keyboard_layout();
        let letter = keyboard
            .buttons
            .iter()
            .find(|key| key.action == ui::ScreenKeyboardAction::Letter('a'))
            .unwrap()
            .area;
        let point = (letter.x, letter.y);
        state.apply_input(InputEvent::mouse_down(PointerButton::Left, point));
        state.apply_input(InputEvent::mouse_up(PointerButton::Left, point));
        assert_eq!(state.account_form().unwrap().fields[1].value, "a");
        state.apply_input(InputEvent::Paste("bcdefgh".into()));
        state.apply_input(InputEvent::key(InputKey::Enter));
        state.apply_input(InputEvent::Paste("abcdefgh".into()));
        let (profile, password) = state.prepare_setup_account().unwrap();
        assert_eq!(profile.username, "alice");
        assert_eq!(password.as_str(), "abcdefgh");
        drop(password);
        assert!(!state.input_keyboard_open());
        assert!(state.keyboard_launcher_area().is_none());
        state.apply_input(InputEvent::key(InputKey::Escape));
        let form = state.account_form().unwrap();
        assert!(form.cancel_disabled && form.submit_disabled);
        assert!(form.fields.iter().all(|field| field.disabled));
        assert!(
            form.fields[1..3]
                .iter()
                .all(|field| field.input.is_none() && field.value.is_empty())
        );

        state.finish_setup_account(Err(io::ErrorKind::Interrupted.into()));
        let form = state.account_form().unwrap();
        assert_eq!(form.selected, 1);
        assert!(form.fields[0].disabled);
        assert!(!form.fields[1].disabled);
        assert!(state.keyboard_launcher_area().is_some());
        state.apply_input(InputEvent::Paste("retry-secret".into()));
        assert_eq!(
            state.account_form().unwrap().fields[1].value,
            "retry-secret"
        );
        state.apply_input(InputEvent::key(InputKey::Escape));
        assert!(state.account_form().is_none());
        assert!(!state.input_keyboard_open());
    }
}

//! First boot exchanges settings with the image helper through private pipes.
use platform::ManagedCommand;
use serde::{Deserialize, Serialize};
use std::io;
use std::process::{Command, Stdio};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct InitialProfile {
    pub username: String,
    pub timezone: String,
    pub language: String,
    pub auto_admin: storage::AutoAdminPolicy,
    pub appearance: storage::AppearanceConfig,
}

impl InitialProfile {
    pub(crate) fn provision(&self, password: &str) -> io::Result<std::process::Output> {
        #[derive(Serialize)]
        struct Request<'a> {
            #[serde(flatten)]
            profile: &'a InitialProfile,
            password: &'a str,
        }

        let mut helper = Command::new("/usr/bin/sudo")
            .args(["-n", "--", "/usr/local/libexec/tundraux-provision"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn_managed()?;
        let request = Request {
            profile: self,
            password,
        };
        serde_json::to_writer(helper.stdin.take().unwrap(), &request)?;
        helper.wait_with_output()
    }

    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn save(
        self,
        storage: &storage::StorageManager,
        session: &identity::AuthSession,
    ) -> io::Result<()> {
        if self.username != session.username {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut config = storage.load_config().map_err(io::Error::other)?;
        config.language = self.language;
        config.timezone = self.timezone;
        config.auto_admin = self.auto_admin;
        storage.save_config(&config).map_err(io::Error::other)?;
        storage
            .update_profile(&self.username, |profile| {
                profile.appearance = self.appearance;
                profile.system_status_dashboard =
                    storage::SystemStatusDashboardConfig::for_role(session.role.as_str());
            })
            .map_err(io::Error::other)?;
        let mut state = storage.load_state().map_err(io::Error::other)?;
        let shortcuts = ["explorer", "launcher", "command-line", "settings", "editor"];
        state
            .values
            .entry(format!("home.shortcuts.{}", session.user_id))
            .or_insert(serde_json::to_string(&shortcuts)?);
        storage.save_state(&state).map_err(io::Error::other)
    }
}

#[cfg(target_os = "linux")]
#[doc(hidden)]
pub fn initialize_linux_profile() -> io::Result<()> {
    use std::io::Read;

    let user = platform::linux::identity::LinuxUserContext::current()?;
    if user.process.uid == 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let profile: InitialProfile = serde_json::from_reader(io::stdin().lock().take(16 * 1024))?;
    let platform = platform::native_platform();
    let session = identity::AuthSession::current(platform.as_ref()).map_err(io::Error::other)?;
    let storage =
        storage::StorageManager::open_from_platform(platform.as_ref()).map_err(io::Error::other)?;
    profile.save(&storage.manager, &session)
}

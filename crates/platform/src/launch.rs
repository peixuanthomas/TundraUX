use crate::{AppPaths, Platform, PlatformError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::OnceLock;

const CHILD_OPTIONS: &str = "TUNDRAUX_INTERNAL_LAUNCH";
static CURRENT: OnceLock<LaunchOptions> = OnceLock::new();

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct LaunchOptions {
    pub user: Option<String>,
    pub config: Option<PathBuf>,
    pub settings: Vec<(String, String)>,
}

impl LaunchOptions {
    pub fn current() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<LaunchOptions> =
            std::sync::LazyLock::new(LaunchOptions::default);
        CURRENT.get().unwrap_or(&DEFAULT)
    }

    pub fn inherited() -> Result<Self, String> {
        match std::env::var(CHILD_OPTIONS) {
            Ok(value) => serde_json::from_str(&value).map_err(|e| e.to_string()),
            Err(std::env::VarError::NotPresent) => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn child_environment(&self) -> Option<(&'static str, String)> {
        (self != &Self::default()).then(|| {
            (
                CHILD_OPTIONS,
                serde_json::to_string(self).expect("serializable launch arguments"),
            )
        })
    }

    pub fn arguments(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(user) = &self.user {
            args.extend(["--user".into(), user.clone()]);
        }
        if let Some(path) = &self.config {
            args.extend(["--config".into(), path.display().to_string()]);
        }
        for (field, value) in &self.settings {
            args.extend(["--set".into(), format!("{field}={value}")]);
        }
        args
    }

    pub fn apply_to_child(&self, command: &mut std::process::Command) {
        command.env_remove(CHILD_OPTIONS);
        if let Some((key, value)) = self.child_environment() {
            command.env(key, value);
        }
    }

    pub fn install(mut self, platform: &dyn Platform) -> Result<(), String> {
        if self.user.is_some()
            && self.user.as_deref()
                == Some(&platform.current_username().map_err(|e| e.to_string())?)
        {
            self.user = None;
        }
        CURRENT
            .set(self)
            .map_err(|_| "launch options already initialized".to_string())
    }

    pub fn parse_prefix(args: &[String]) -> Result<(Self, &[String]), String> {
        Self::parse_prefix_indexed(args).map_err(|(_, reason)| reason)
    }

    /// Errors include the zero-based position of the offending option or value.
    pub fn parse_prefix_indexed(args: &[String]) -> Result<(Self, &[String]), (usize, String)> {
        let mut options = Self::default();
        let mut rest = args;
        while let Some(flag) = rest.first().map(String::as_str) {
            if !matches!(flag, "--user" | "--config" | "--set") {
                break;
            }
            let index = args.len() - rest.len();
            let Some(value) = rest
                .get(1)
                .filter(|s| !s.trim().is_empty() && !s.starts_with("--"))
            else {
                return Err((index, i18n::tr!("launch-missing-value", flag = flag)));
            };
            match flag {
                "--user" if options.user.is_none() => {
                    if value.chars().any(char::is_control) {
                        return Err((index + 1, i18n::tr!("launch-invalid-user")));
                    }
                    options.user = Some(value.clone())
                }
                "--config" if options.config.is_none() => {
                    options.config =
                        Some(std::path::absolute(value).map_err(|e| (index + 1, e.to_string()))?);
                }
                "--set" => {
                    let (field, value) =
                        value
                            .split_once('=')
                            .filter(|(key, _)| !key.is_empty())
                            .ok_or_else(|| (index + 1, i18n::tr!("launch-setting-syntax")))?;
                    options.settings.push((field.to_owned(), value.to_owned()));
                }
                _ => return Err((index, i18n::tr!("launch-invalid-flag", flag = flag))),
            }
            rest = &rest[2..];
        }
        Ok((options, rest))
    }

    pub fn select_paths(&self, mut paths: AppPaths) -> Result<AppPaths, PlatformError> {
        if let Some(user) = &self.user {
            let base = paths
                .data_path()
                .parent()
                .and_then(|p| p.parent())
                .ok_or_else(|| PlatformError::InvalidInput {
                    message: paths.data_path().display().to_string(),
                })?;
            let root = base
                .join("TundraUX-users")
                .join(format!("{:x}", Sha256::digest(user.as_bytes())));
            paths = AppPaths::from_parts(
                root.join("config.toml"),
                root.join("state"),
                root.join("cache"),
                root.join("logs"),
                root.join("temp"),
            )?;
        }
        if let Some(config) = &self.config {
            paths.select_config(config.clone());
        }
        Ok(paths)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_paths_keep_arbitrary_names_out_of_native_paths() {
        let base = AppPaths::from_binary_dir(std::env::temp_dir()).unwrap();
        assert_eq!(
            LaunchOptions::default().select_paths(base.clone()).unwrap(),
            base
        );
        let named = |name: &str| {
            LaunchOptions {
                user: Some(name.into()),
                ..Default::default()
            }
            .select_paths(base.clone())
            .unwrap()
        };
        assert_ne!(named("测试"), named("Test"));
        assert_ne!(named("Test"), named("test"));
        let unusual = named("../../other");
        assert!(
            unusual
                .data_path()
                .starts_with(std::env::temp_dir().join("TundraUX-users"))
        );
        assert!(!unusual.data_path().starts_with(base.data_path()));
        assert_eq!(named("测试"), named("测试"));
    }
    #[test]
    fn launch_selection_keeps_the_command_after_repeated_overrides() {
        let args = [
            "--user",
            "测试",
            "--config",
            "demo.toml",
            "--set",
            "language=zh-CN",
            "--set",
            "shortcuts.save=a=b",
            "config",
            "get",
        ]
        .map(String::from);
        let (options, command) = LaunchOptions::parse_prefix(&args).unwrap();
        assert_eq!(options.user.as_deref(), Some("测试"));
        assert!(options.config.as_ref().unwrap().is_absolute());
        assert_eq!(options.settings[1], ("shortcuts.save".into(), "a=b".into()));
        assert_eq!(command, ["config", "get"]);
        assert_eq!(
            LaunchOptions::parse_prefix(&options.arguments()).unwrap().0,
            options
        );
        for invalid in [
            vec!["--user"],
            vec!["--config", "--user"],
            vec!["--set", "language"],
            vec!["--user", "one", "--user", "two"],
        ] {
            assert!(
                LaunchOptions::parse_prefix(
                    &invalid.into_iter().map(String::from).collect::<Vec<_>>()
                )
                .is_err()
            );
        }
    }
}

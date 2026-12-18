use std::fmt;
use std::io::Write;
use std::path::Path;

use platform::Platform;
use storage::{StorageConfig, StorageLayout, StorageManager};
use watchdog::{AppWatchdog, ProcessWatchdog};

use crate::cli::arguments::{CliCommand, parse_args};
use crate::cli::asset_command::run_asset;
use crate::cli::config_command::run_config;
use crate::cli::debug_command::{drain_watchdog_incidents, run_watchdog_test};
use crate::cli::diagnostic::Input;
use crate::cli::doctor::run_doctor;
use crate::cli::help_text::{self, write_topic_help};
use crate::cli::path_report::run_paths;
use crate::cli::storage_reset::run_reset;

const CLEAR_TERMINAL_SEQUENCE: &[u8] = b"\x1b[3J\x1b[2J\x1b[H";

pub fn run<I, S, Stdout, Stderr>(args: I, stdout: &mut Stdout, stderr: &mut Stderr) -> i32
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
    Stdout: Write,
    Stderr: Write,
{
    let platform = platform::native_platform();
    run_with_platform(args, platform.as_ref(), stdout, stderr)
}

pub fn run_managed<I, S, Stdout, Stderr>(
    args: I,
    process_watchdog: &ProcessWatchdog,
    cli_watchdog: AppWatchdog,
    stdout: &mut Stdout,
    stderr: &mut Stderr,
) -> i32
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
    Stdout: Write,
    Stderr: Write,
{
    let platform = platform::native_platform();
    run_with_platform_and_watchdog(
        args,
        platform.as_ref(),
        stdout,
        stderr,
        process_watchdog,
        cli_watchdog,
    )
}

pub fn run_with_platform_and_watchdog<I, S, Stdout, Stderr>(
    args: I,
    platform: &dyn Platform,
    stdout: &mut Stdout,
    stderr: &mut Stderr,
    process_watchdog: &ProcessWatchdog,
    cli_watchdog: AppWatchdog,
) -> i32
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
    Stdout: Write,
    Stderr: Write,
{
    let args = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect::<Vec<_>>();
    let mut execute = |args: &[String], prefix: &str| {
        let code = dispatch(
            Input { args, prefix },
            platform,
            stdout,
            stderr,
            None,
            Some((process_watchdog, &cli_watchdog)),
        );
        drain_watchdog_incidents(process_watchdog, stderr);
        code
    };
    if let Ok(CliCommand::Repl { embedded }) = parse_args(&args) {
        crate::cli::repl::run_repl(embedded, Some(&cli_watchdog), |command| {
            execute(command, "/")
        })
    } else {
        execute(&args, help_text::PROGRAM)
    }
}

pub fn run_with_platform<I, S, Stdout, Stderr>(
    args: I,
    platform: &dyn Platform,
    stdout: &mut Stdout,
    stderr: &mut Stderr,
) -> i32
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
    Stdout: Write,
    Stderr: Write,
{
    let args = args
        .into_iter()
        .map(|arg| arg.as_ref().to_string())
        .collect::<Vec<_>>();
    if let Ok(CliCommand::Repl { embedded }) = parse_args(&args) {
        return crate::cli::repl::run_repl(embedded, None, |command| {
            dispatch(
                Input {
                    args: command,
                    prefix: "/",
                },
                platform,
                stdout,
                stderr,
                None,
                None,
            )
        });
    }
    dispatch(
        Input {
            args: &args,
            prefix: help_text::PROGRAM,
        },
        platform,
        stdout,
        stderr,
        None,
        None,
    )
}

#[doc(hidden)]
pub fn run_with_platform_and_asset_root<I, S, Stdout, Stderr>(
    args: I,
    platform: &dyn Platform,
    stdout: &mut Stdout,
    stderr: &mut Stderr,
    asset_root: &Path,
) -> i32
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
    Stdout: Write,
    Stderr: Write,
{
    let args = args
        .into_iter()
        .map(|arg| arg.as_ref().to_owned())
        .collect::<Vec<_>>();
    dispatch(
        Input {
            args: &args,
            prefix: help_text::PROGRAM,
        },
        platform,
        stdout,
        stderr,
        Some(asset_root),
        None,
    )
}

fn dispatch<Stdout: Write, Stderr: Write>(
    input: Input<'_>,
    platform: &dyn Platform,
    stdout: &mut Stdout,
    stderr: &mut Stderr,
    asset_root: Option<&Path>,
    managed: Option<(&ProcessWatchdog, &AppWatchdog)>,
) -> i32 {
    let args = input.args;
    match parse_args(args) {
        Ok(CliCommand::Ui(action)) => {
            crate::cli::ui_command::run_ui(platform, stdout, stderr, action)
        }
        Ok(CliCommand::Watchdog(command)) => {
            crate::cli::watchdog_command::run_watchdog(platform, stdout, stderr, command)
        }
        Ok(CliCommand::TopicHelp(topic)) => {
            let _ = write_topic_help(stdout, &topic);
            0
        }
        Ok(CliCommand::Launcher(action)) => {
            crate::cli::launcher_command::run_launcher(platform, stdout, stderr, action, input)
        }
        Ok(CliCommand::ClearLogs(action)) => {
            crate::cli::clear_logs_command::run_clear_logs(platform, stdout, stderr, action)
        }
        Ok(CliCommand::Logs(action)) => {
            crate::cli::logs_command::run_logs(platform, stdout, stderr, action)
        }
        Ok(CliCommand::Asset(action)) => run_asset(stdout, stderr, action, asset_root, input),
        Ok(CliCommand::Cls) => run_cls(stdout, stderr),
        Ok(CliCommand::Config(action)) => run_config(platform, stdout, stderr, action, input),
        Ok(CliCommand::Help) => {
            let _ = write_topic_help(stdout, "");
            0
        }
        Ok(CliCommand::Version) => {
            match writeln!(stdout, "tundra-shell {}", env!("CARGO_PKG_VERSION")) {
                Ok(()) => 0,
                Err(error) => {
                    let _ = writeln!(stderr, "ERROR: could not print version: {error}");
                    1
                }
            }
        }
        Ok(CliCommand::Reset) => run_reset(platform, stdout, stderr),
        Ok(CliCommand::Repl { .. }) => {
            let _ = writeln!(stderr, "ERROR: repl cannot be started from inside repl");
            2
        }
        Ok(CliCommand::Paths) => run_paths(platform, stdout, stderr),
        Ok(CliCommand::Doctor) => run_doctor(platform, stdout, stderr, asset_root),
        Ok(CliCommand::TestFrost) => run_animation_preview(stderr, "frost", || {
            crate::run_frost_animation_preview(stdout)
        }),
        Ok(CliCommand::TestAaStyle(style)) => run_animation_preview(stderr, "AA style", || {
            crate::run_auto_admin_style_preview(stdout, style)
        }),
        Ok(CliCommand::ScreenKeyboard) => run_animation_preview(stderr, "screen keyboard", || {
            let paths = platform.app_paths().map_err(std::io::Error::other)?;
            let storage = StorageManager::from_layout(StorageLayout::from_app_paths(&paths));
            let config = if storage.layout().config_path.exists() {
                storage.load_config().map_err(std::io::Error::other)?
            } else {
                StorageConfig::default()
            };
            let root = asset_root
                .map(Path::to_path_buf)
                .map_or_else(i18n::default_asset_root, Ok)
                .map_err(std::io::Error::other)?;
            let language = i18n::LanguageSnapshot::load_startup(root, &config.language, 1);
            let _language = i18n::enter_snapshot(std::sync::Arc::new(language.snapshot));
            crate::run_screen_keyboard(stdout, &config.appearance)
        }),
        Ok(CliCommand::UiTest) => match crate::run_ui_test(stdout) {
            Ok(()) => 0,
            Err(error) => {
                let _ = writeln!(stderr, "{error}");
                1
            }
        },
        Ok(CliCommand::TestRainbowText) => match crate::run_rainbow_text_preview(stdout) {
            Ok(()) => 0,
            Err(error) => {
                let _ = writeln!(stderr, "{error}");
                1
            }
        },
        Ok(CliCommand::TestMatrix) => run_animation_preview(stderr, "Matrix", || {
            crate::run_matrix_animation_preview(stdout)
        }),
        Ok(CliCommand::UiStyleHelp) => match write_topic_help(stdout, "debug view-ui-style") {
            Ok(()) => 0,
            Err(error) => {
                let _ = writeln!(stderr, "ERROR: could not print UI style catalogue: {error}");
                1
            }
        },
        Ok(CliCommand::ViewUiStyle(version)) => run_animation_preview(stderr, "UI style", || {
            let paths = platform.app_paths().map_err(std::io::Error::other)?;
            let storage = StorageManager::from_layout(StorageLayout::from_app_paths(&paths));
            let appearance = if storage.layout().config_path.exists() {
                storage
                    .load_config()
                    .map_err(std::io::Error::other)?
                    .appearance
            } else {
                StorageConfig::default().appearance
            };
            crate::run_ui_style_preview(stdout, version, &appearance)
        }),
        Ok(CliCommand::DebugHelp) => {
            let _ = write_topic_help(stdout, "debug");
            0
        }
        Ok(
            command @ (CliCommand::TestWatchdogError
            | CliCommand::TestWatchdogCritical
            | CliCommand::TestWatchdogPanic),
        ) => run_watchdog_test(command, managed, stdout, stderr),
        Ok(CliCommand::UpdateProbe) => write_update_probe(stdout),
        Ok(CliCommand::ApplyUpdate {
            manifest,
            parent_pid,
            recover_only,
        }) => run_update_helper(&manifest, parent_pid, recover_only, stderr),
        Err(crate::cli::CliError::InvalidUiArgument(error)) => {
            crate::cli::ui_command::argument_error(stdout, &error, args)
        }
        Err(error) => {
            let _ = writeln!(
                stderr,
                "{}",
                super::diagnostic::describe(args, &error, input.prefix)
            );
            2
        }
    }
}

fn run_cls<Stdout: Write, Stderr: Write>(stdout: &mut Stdout, stderr: &mut Stderr) -> i32 {
    match stdout
        .write_all(CLEAR_TERMINAL_SEQUENCE)
        .and_then(|()| stdout.flush())
    {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(stderr, "ERROR: could not clear terminal screen: {error}");
            1
        }
    }
}

fn run_animation_preview<Stderr, Launcher, LaunchError>(
    stderr: &mut Stderr,
    name: &str,
    launcher: Launcher,
) -> i32
where
    Stderr: Write,
    Launcher: FnOnce() -> Result<(), LaunchError>,
    LaunchError: fmt::Display,
{
    match launcher() {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(stderr, "ERROR: could not play {name} animation: {error}");
            1
        }
    }
}

fn write_update_probe(output: &mut impl Write) -> i32 {
    let identity = update_service::current_build_identity();
    let commit = identity.commit_sha.as_deref().unwrap_or("unknown");
    let dirty = if identity.dirty { "dirty" } else { "clean" };
    let _ = writeln!(
        output,
        "protocol={}\nversion={}\ncommit={}\nstate={}",
        update_service::UPDATE_PROTOCOL_VERSION,
        identity.package_version,
        commit,
        dirty
    );
    0
}

fn run_update_helper(
    manifest: &Path,
    parent_pid: u32,
    recover_only: bool,
    stderr: &mut impl Write,
) -> i32 {
    match update_service::apply_update_transaction(manifest, parent_pid, recover_only) {
        Ok(()) => 0,
        Err(error) => {
            let _ = platform::native_platform()
                .show_critical_error("TundraUX update recovery failed", &error.to_string());
            let _ = writeln!(stderr, "ERROR: {error}");
            1
        }
    }
}

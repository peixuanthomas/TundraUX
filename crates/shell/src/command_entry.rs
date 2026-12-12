use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use watchdog::{
    AppCriticality, AppDescriptor, AppId, BoundaryKind, BoundarySpec, ProcessWatchdog,
    RecoveryOutcome, WatchdogConfig, WatchdogRuntime,
};

#[cfg(target_os = "linux")]
use crate::embedded_children_linux;
use shell::cli;

pub(super) fn run(mut options: platform::LaunchOptions, args: &[String]) {
    #[cfg(target_os = "linux")]
    if args == ["__init-profile"] && options == platform::LaunchOptions::default() {
        if shell::initialize_linux_profile().is_err() {
            eprintln!("{}", i18n::tr!("ui-auth-provision-failed"));
            std::process::exit(1);
        }
        return;
    }
    let fail = |error: String| -> ! {
        eprintln!("{}", i18n::tr!("shell-entry-failed", error = error));
        std::process::exit(2);
    };
    #[cfg(target_os = "linux")]
    if args == ["__ubuntu-activate"] {
        // A rejected update must not keep the previous installation from reaching login.
        if let Err(error) = app::update::ubuntu::activate() {
            eprintln!(
                "{}",
                i18n::tr!("settings-update-failed", reason = error.to_string())
            );
        }
        return;
    }
    #[cfg(target_os = "linux")]
    if let [command, sha] = args
        && command == "__ubuntu-stage"
    {
        if let Err(error) = app::update::ubuntu::stage(sha) {
            // AA knows the user's language. Never send remote error bodies back through stderr.
            std::process::exit(if error.is_rate_limited() {
                platform::management::system_settings::UBUNTU_UPDATE_RATE_LIMITED
            } else {
                1
            });
        }
        return;
    }
    let parsed = cli::parse_args(args);
    let info = parsed.as_ref().is_ok_and(|cmd| cmd.is_help_or_version());
    if !info
        && options == platform::LaunchOptions::default()
        && (is_parent_managed_command_line(args)
            || args
                .first()
                .is_some_and(|s| matches!(s.as_str(), "__apply-update" | "__recover-update")))
    {
        options = platform::LaunchOptions::inherited().unwrap_or_else(|e| fail(e));
    }
    // External control must not write pasted text into startup diagnostics.
    // Help and previews also work without storage or watchdog initialization.
    if matches!(args.first().map(String::as_str), Some("ui" | "watchdog"))
        || parsed.as_ref().is_ok_and(|command| {
            command.is_help_or_version()
                || matches!(
                    command,
                    cli::CliCommand::UiTest | cli::CliCommand::TestRainbowText
                )
        })
    {
        shell::install_launch_options(options).unwrap_or_else(|e| fail(e));
        let _language = info.then(shell::enter_launch_language);
        std::process::exit(cli::run(
            args,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        ));
    }
    #[cfg(target_os = "linux")]
    if matches!(
        args.first().map(String::as_str),
        Some(
            "__system-helper"
                | "__system-helper-bound"
                | "__privilege-session"
                | "__aa-session"
                | "__network-rollback"
                | "__ssh-rollback"
                | "__ssh-recover-pending"
        )
    ) {
        let result = if args[0] == "__ssh-recover-pending" && args.len() == 1 {
            platform::management::ssh::recover_pending()
        } else if args[0] == "__system-helper-bound" && args.len() == 4 {
            match (args[1].parse(), args[2].parse(), args[3].parse()) {
                (Ok(actor), Ok(pid), Ok(start)) => {
                    platform::management::helper::entry_bound(actor, pid, start)
                }
                _ => Err(platform::management::ManagementError::InvalidInput(
                    i18n::tr!("platform-management-invalid-caller"),
                )),
            }
        } else if matches!(args[0].as_str(), "__privilege-session" | "__aa-session")
            && args.len() == 3
            && args[2] == "--watchdog-owner"
        {
            args[1]
                .parse::<u32>()
                .map_err(|_| {
                    platform::management::ManagementError::InvalidInput(
                        "Invalid operation owner".into(),
                    )
                })
                .and_then(|actor| {
                    platform::linux::privilege_session::supervised_entry(
                        actor,
                        args[0] == "__aa-session",
                    )
                })
        } else if args.len() != 2 || args[0] == "__aa-session" {
            Err(platform::management::ManagementError::InvalidInput(
                "Invalid internal operation arguments".into(),
            ))
        } else if args[0] == "__system-helper" || args[0] == "__privilege-session" {
            args[1]
                .parse::<u32>()
                .map_err(|_| {
                    platform::management::ManagementError::InvalidInput(
                        "Invalid operation owner".into(),
                    )
                })
                .and_then(|actor| {
                    if args[0] == "__privilege-session" {
                        platform::linux::privilege_session::entry(actor)
                    } else {
                        platform::management::helper::entry(actor)
                    }
                })
        } else if args[0] == "__ssh-rollback" {
            platform::management::ssh::rollback_transaction(&args[1])
        } else {
            platform::management::network::rollback_transaction(&args[1])
        };
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    // Reject malformed operation requests before any startup prompt or runtime.
    // They cannot execute and must retain the public argument-error exit code.
    if parsed.is_err() {
        std::process::exit(cli::run(
            args,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        ));
    }
    #[cfg(target_os = "linux")]
    match if confirmed_management_script(args) {
        // The operation parser supplies the explicit startup confirmation.
        // Real authorization and each backend's forbidden actions still apply.
        platform::linux::identity::LinuxUserContext::current()
    } else {
        shell::confirm_linux_startup()
    } {
        Ok(user) => {
            // SAFETY: no threads or runtime have been started at executable entry.
            unsafe {
                user.install_environment();
            }
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }

    shell::install_launch_options(options).unwrap_or_else(|e| fail(e));
    let _language = shell::enter_launch_language();
    if matches!(
        parsed,
        Ok(cli::CliCommand::UpdateProbe) | Ok(cli::CliCommand::ApplyUpdate { .. })
    ) {
        let mut stdout = std::io::stdout();
        let mut stderr = std::io::stderr();
        let exit_code = cli::run(args, &mut stdout, &mut stderr);
        std::process::exit(exit_code);
    }
    let parent_managed = is_parent_managed_command_line(args);
    #[cfg(target_os = "linux")]
    if parent_managed {
        // SAFETY: embedded-session variables are consumed before starting any workers.
        let resources = unsafe { shell::process_host::install_delegated_worker_resources() };
        if let Err(error) = resources.and_then(|()| embedded_children_linux::enable()) {
            eprintln!("tundra-shell could not contain embedded commands: {error}");
            std::process::exit(3);
        }
    }
    let (watchdog_runtime, process_watchdog) = match start_watchdog(parent_managed) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("tundra-shell watchdog failed to start: {error}");
            std::process::exit(3);
        }
    };
    let _ =
        process_watchdog.register_emergency_cleanup(Arc::new(shell::restore_terminal_best_effort));
    let cli_watchdog = match process_watchdog.register_app(AppDescriptor::new(
        AppId::from_static("cli"),
        "Tundra CLI",
        env!("CARGO_PKG_VERSION"),
        AppCriticality::ProcessCritical,
    )) {
        Ok(watchdog) => watchdog,
        Err(error) => {
            eprintln!("tundra-shell watchdog registration failed: {error}");
            let _ = watchdog_runtime.shutdown();
            std::process::exit(3);
        }
    };
    let mut stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    let result = cli_watchdog.run_boundary(
        BoundarySpec::new("cli.command", BoundaryKind::Process).terminal_owner(),
        AssertUnwindSafe(|| {
            cli::run_managed(
                args,
                &process_watchdog,
                cli_watchdog.clone(),
                &mut stdout,
                &mut stderr,
            )
        }),
    );
    let exit_code = match result {
        Ok(exit_code) => exit_code,
        Err(caught) => {
            let reason = caught.payload().to_string();
            let receipt = caught
                .finalize(RecoveryOutcome::Unrecoverable(
                    "CLI commands are never replayed after panic".to_string(),
                ))
                .ok();
            let report = receipt
                .as_ref()
                .and_then(|receipt| receipt.text_report_path.as_ref())
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "report path unavailable".to_string());
            eprintln!("tundra-shell panicked: {reason}\nCrash report: {report}");
            let _ = platform::native_platform().show_critical_error(
                "Tundra CLI encountered a critical error",
                &format!("{reason}\n\nCrash report: {report}"),
            );
            1
        }
    };

    let shutdown = || {
        let _ = watchdog_runtime.shutdown();
    };
    #[cfg(target_os = "linux")]
    if parent_managed {
        embedded_children_linux::finish(shutdown);
    } else {
        shutdown();
    }
    #[cfg(not(target_os = "linux"))]
    shutdown();
    std::process::exit(exit_code);
}

#[cfg(target_os = "linux")]
fn confirmed_management_script(args: &[String]) -> bool {
    match cli::parse_args(args) {
        Ok(cli::CliCommand::Management(cli::ManagementCli::Run(request))) => {
            request.yes && request.non_interactive
        }
        Ok(cli::CliCommand::Logs(cli::LogsAction::Run { .. })) => {
            args.iter().any(|arg| arg == "--yes")
                && args.iter().any(|arg| arg == "--non-interactive")
        }
        _ => false,
    }
}

fn is_parent_managed_command_line(args: &[String]) -> bool {
    matches!(
        cli::parse_args(args),
        Ok(cli::CliCommand::Repl { embedded: true })
    )
}

fn start_watchdog(
    parent_managed: bool,
) -> Result<(WatchdogRuntime, ProcessWatchdog), watchdog::WatchdogError> {
    let fallback = std::env::temp_dir().join("TundraUX").join("watchdog");
    let platform = platform::native_platform();
    let mut fallback_reason = None;
    let mut config = match platform.app_paths() {
        Ok(paths) => WatchdogConfig::new(
            paths.logs_path().join("crashes"),
            fallback.join("crashes"),
            paths.data_path(),
            "tundra-cli",
            env!("CARGO_PKG_VERSION"),
        ),
        Err(error) => {
            fallback_reason = Some(error.to_string());
            WatchdogConfig::new(
                fallback.join("crashes"),
                fallback.join("fallback"),
                fallback.join("state"),
                "tundra-cli",
                env!("CARGO_PKG_VERSION"),
            )
        }
    }
    .with_unclean_exit_tracking(!parent_managed);
    if let Ok(paths) = platform.app_paths() {
        let storage =
            storage::StorageManager::from_layout(storage::StorageLayout::from_app_paths(&paths));
        match storage.load_config() {
            Ok(saved) => {
                config.runtime_log_max_age_days = saved.runtime_logs.max_age_days;
                config.runtime_log_max_total_bytes =
                    saved.runtime_logs.max_total_mib.saturating_mul(1024 * 1024);
                config.runtime_log_segment_bytes =
                    saved.runtime_logs.segment_mib.saturating_mul(1024 * 1024);
            }
            Err(error) => fallback_reason = Some(error.to_string()),
        }
    }
    let (runtime, process) = WatchdogRuntime::start(config)?;
    if let Some(reason) = fallback_reason {
        let mut event = runtime_log::RuntimeLogEvent::new(
            runtime_log::LogContext {
                app: "cli".into(),
                module: "ux.config".into(),
                operation: "load_log_retention".into(),
                ..Default::default()
            },
            runtime_log::LogLevel::Warning,
            runtime_log::LogPhase::Degraded,
            "Log configuration unavailable; default retention or fallback paths selected",
        );
        event.error_code = Some("LOG_CONFIG_FALLBACK".into());
        event.error_chain.push(runtime_log::sanitize_text(&reason));
        runtime_log::record(event);
    }
    let process = process.install_global()?;
    let _ = process.report_own_stale_runs(|pid| platform.is_process_alive(pid).unwrap_or(true));
    Ok((runtime, process))
}

#[cfg(test)]
#[path = "../tests/unit/binary/tests.rs"]
mod tests;

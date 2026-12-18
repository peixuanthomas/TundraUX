use std::process::{Command, Stdio};

#[test]
fn help_and_version_work_without_startup_or_writable_watchdog_paths() {
    // A file cannot contain directories, even when the test runs as root.
    let blocked = std::env::current_exe().unwrap().join("unavailable");
    let cases: &[&[&str]] = &[
        &["help"],
        &["--help"],
        &["-h"],
        &["--version"],
        &["-V"],
        &["help", "config"],
        &["reset", "--help"],
        &["config", "set", "-h"],
        &["launcher", "--help"],
        &["logs", "export", "--help"],
        &["ui"],
        &["ui", "--help"],
        &["help", "ui", "text"],
        &["ui", "click", "--help"],
        &["ui", "wake", "--help"],
        &["ui", "run", "--help"],
        &["help", "ui", "run"],
        &["watchdog"],
        &["watchdog", "--help"],
        &["help", "watchdog", "kill"],
        &["watchdog", "list", "--help"],
        &["debug"],
        &["debug", "asset"],
        &["debug", "asset", "banner", "--help"],
        &["debug", "clear-logs", "all", "--yes", "--help"],
        &["logs", "query", "--limit", "10", "-h"],
        &["debug", "clear-logs"],
        &["debug", "rolltext"],
        &["debug", "rainbowtext"],
        &["debug", "test-watchdog-panic", "--help"],
    ];
    for args in cases {
        assert!(
            shell::cli::parse_args(args.iter().copied())
                .unwrap()
                .is_help_or_version()
        );
        let mut command = Command::new(env!("CARGO_BIN_EXE_tundra-shell"));
        command.args(*args).stdin(Stdio::null());
        for key in [
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "XDG_STATE_HOME",
            "XDG_RUNTIME_DIR",
            "TMPDIR",
            "TMP",
            "TEMP",
            "APPDATA",
            "LOCALAPPDATA",
        ] {
            command.env(key, &blocked);
        }
        let output = command.output().expect("run CLI information command");
        assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
        assert!(output.stderr.is_empty(), "{args:?}: {output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        if matches!(*args, ["--version"] | ["-V"]) {
            assert_eq!(
                text,
                format!("tundra-shell {}\n", env!("CARGO_PKG_VERSION"))
            );
        } else {
            assert!(text.contains("Usage:"), "{args:?}: {text}");
        }
        assert!(!text.contains('\x1b'), "must not enter terminal UI: {text}");
    }
    for args in [
        &["reset"][..],
        &["doctor"],
        &["debug", "test-watchdog-panic"],
        &["repl"],
        &["config", "get"],
        &["watchdog", "list"],
    ] {
        assert!(
            !shell::cli::parse_args(args.iter().copied())
                .unwrap()
                .is_help_or_version()
        );
    }
}

#[test]
fn incomplete_commands_offer_only_the_current_step_without_running() {
    for (input, expected, unrelated) in [
        ("config", "config get", "launcher pin"),
        ("config set", "config set <field> <value>", "config reset"),
        ("config set motion", "full", "animation-speed"),
        (
            "config set appearance.border_shape",
            "rounded",
            "animation-speed",
        ),
        ("launcher", "launcher list", "logs query"),
        ("launcher pin", "launcher pin <path>", "launcher unpin"),
        ("logs export", "--output", "logs follow"),
        ("watchdog kill", "--run", "config get"),
        (
            "debug rolltext",
            "rolltext [--color COLOR] <string>",
            "rainbowtext",
        ),
        ("debug rainbowtext", "rainbowtext <string>", "rolltext"),
        ("ui click", "--double", "--direction"),
        ("ui drag", "--from-id", "--direction"),
        ("ui key", "--phase", "--duration"),
    ] {
        let mut out = Vec::new();
        let mut err = Vec::new();
        assert_eq!(
            shell::cli::run_with_platform(
                input.split_whitespace(),
                &platform::mock::UnsupportedPlatform,
                &mut out,
                &mut err
            ),
            0,
            "{input}: {}",
            String::from_utf8_lossy(&err)
        );
        let text = String::from_utf8(out).unwrap();
        assert!(
            err.is_empty() && text.contains(expected) && !text.contains(unrelated),
            "{input}: {text}"
        );
        for request in [
            format!("help {input}"),
            format!("{input} --help"),
            format!("{input} -h"),
        ] {
            let mut out = Vec::new();
            assert_eq!(
                shell::cli::run(request.split_whitespace(), &mut out, &mut err),
                0,
                "{request}"
            );
            assert_eq!(out, text.as_bytes(), "{request}");
        }
    }
}

#[test]
fn errors_point_to_the_bad_argument_and_show_local_usage() {
    for (input, message, token, usage) in [
        (
            "debug explain",
            "unknown debug command",
            "explain",
            "debug <command>",
        ),
        (
            "config set motoin",
            "unsupported config field",
            "motoin",
            "config set",
        ),
        (
            "launcher list list",
            "unexpected argument",
            "list",
            "launcher list",
        ),
        ("logs query --bad", "unknown option", "--bad", "logs query"),
        (
            "logs query --limit",
            "missing option value",
            "--limit",
            "logs query",
        ),
        (
            "logs query --run-id 123 --file /tmp/log",
            "conflicting arguments",
            "--file",
            "logs query",
        ),
        (
            "logs query --limit 2 --limit 3",
            "duplicate option",
            "--limit",
            "logs query",
        ),
        (
            "logs query --module 中文e\u{301} --limit bad",
            "invalid value",
            "bad",
            "logs query",
        ),
        (
            "watchdog kill --run invalid --shell",
            "invalid value",
            "invalid",
            "watchdog kill",
        ),
        (
            "help debug wrong",
            "unknown debug command",
            "wrong",
            "debug <command>",
        ),
    ] {
        let mut err = Vec::new();
        assert_eq!(
            shell::cli::run(input.split_whitespace(), &mut Vec::new(), &mut err),
            2,
            "{input}"
        );
        let text = String::from_utf8(err).unwrap();
        assert!(
            text.contains(message) && text.contains(&format!("Usage: tundra-shell {usage}")),
            "{text}"
        );
        let mut lines = text.lines();
        let source = lines
            .find(|line| line.ends_with(input))
            .unwrap_or_else(|| panic!("{text}"));
        let column = ratatui::text::Span::raw(&source[..source.rfind(token).unwrap()]).width();
        assert_eq!(lines.next().unwrap().find('^'), Some(column), "{text}");
    }
}

#[test]
fn launch_and_command_errors_use_the_selected_language_and_column() {
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_tundra-shell"))
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        String::from_utf8(output.stderr).unwrap()
    };
    let error = run(&["--user", "测试", "--user", "other", "help"]);
    assert!(
        error.contains("tundra-shell --user 测试 --user\n                         ^^^^^^"),
        "{error}"
    );
    let error = run(&["--set", "language=zh-CN", "config", "set", "motoin"]);
    assert!(
        error.contains("不支持的配置字段") && error.contains("用法：tundra-shell config set"),
        "{error}"
    );
    let error = run(&[
        "--set",
        "motion=invalid-secret",
        "--user",
        "unrelated",
        "help",
    ]);
    assert!(
        error.contains("tundra-shell --set ***\n                   ^^^")
            && error.contains("appearance.motion_preference"),
        "{error}"
    );
    assert!(!error.contains("invalid-secret"));
    let error = run(&["--set", "not-an-assignment", "help"]);
    assert!(
        error.contains("--set field=value") && error.contains("^^^"),
        "{error}"
    );
    assert!(!error.contains("not-an-assignment"), "{error}");
}

#[test]
fn help_errors_keep_values_private_and_mark_the_extra_argument() {
    for (request, marker) in [
        (
            "help config set motion private",
            "tundra-shell help config set motion ***",
        ),
        ("help ui text private", "tundra-shell help ui text ***"),
    ] {
        let mut err = Vec::new();
        assert_eq!(
            shell::cli::run(request.split_whitespace(), &mut Vec::new(), &mut err),
            2
        );
        let error = String::from_utf8(err).unwrap();
        assert!(!error.contains("private"));
        assert!(
            error.contains(&format!("{marker}\n{}^^^", " ".repeat(marker.len() - 3))),
            "{error}"
        );
    }
}

use super::*;

#[test]
fn terminal_commands_run_with_the_selected_interpreter() {
    use crate::ManagedCommand;

    use SystemCommandShell::*;
    for &shell in SystemCommandShell::choices() {
        let command = match shell {
            WindowsPowerShell | Pwsh => "Write-Output 'selected'",
            Bash => "[[ -n $BASH_VERSION ]] && printf selected",
            Zsh => "[[ -n $ZSH_VERSION ]] && printf selected",
            Fish => "test -n \"$version\"; and printf selected",
            _ => "echo selected",
        };
        let (program, args) = match shell.terminal_command(command) {
            Err(e) if matches!(shell, Pwsh | Zsh | Fish) && e.kind() == io::ErrorKind::NotFound => {
                continue;
            }
            result => result.unwrap(),
        };
        assert!(program.is_absolute());
        let output = Command::new(program).args(args).output_managed().unwrap();
        assert!(output.status.success(), "{shell:?}: {output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "selected");
    }
}

#[test]
fn executable_names_follow_session_path_directory_and_platform_file_rules() {
    let root = tempfile::tempdir().unwrap();
    let mut session = SystemCommandSession::new().unwrap();
    session.directory = root.path().to_path_buf();
    session.environment.clear();
    session.environment.insert(
        "PATH".into(),
        std::env::join_paths(["bin", "missing", "bin"]).unwrap(),
    );
    std::fs::create_dir(root.path().join("bin")).unwrap();
    let suffix = if cfg!(windows) { ".cMd" } else { "" };
    for name in [
        "tundra-path-tool",
        "ignored&operator",
        "ignored space",
        "ignored\ncontrol",
    ] {
        // Windows filenames cannot contain control characters.
        if cfg!(windows) && name.contains('\n') {
            continue;
        }
        let path = root.path().join("bin").join(format!("{name}{suffix}"));
        std::fs::write(&path, "echo MUST_NOT_RUN > SENTINEL").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
    }
    std::fs::write(root.path().join("bin/ordinary.txt"), "not executable").unwrap();
    std::fs::create_dir(root.path().join("bin").join(format!("directory{suffix}"))).unwrap();
    assert_eq!(
        session.executable_search_path().executable_names(|| false),
        ["tundra-path-tool"]
    );
    assert!(!root.path().join("SENTINEL").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let link = root.path().join("bin/tundra-link");
        std::os::unix::fs::symlink("tundra-path-tool", &link).unwrap();
        assert_eq!(
            session.executable_search_path().executable_names(|| false),
            ["tundra-link", "tundra-path-tool"]
        );
        std::fs::set_permissions(
            root.path().join("bin/tundra-path-tool"),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        assert!(
            session
                .executable_search_path()
                .executable_names(|| false)
                .is_empty()
        );
    }
    #[cfg(windows)]
    {
        session.environment.insert("PATHEXT".into(), ".EXE".into());
        assert!(
            session
                .executable_search_path()
                .executable_names(|| false)
                .is_empty()
        );
        session.environment.remove(OsStr::new("PATH"));
        session.environment.remove(OsStr::new("PATHEXT"));
        session.environment.insert("Path".into(), "bin".into());
        assert_eq!(
            session.executable_search_path().executable_names(|| false),
            ["tundra-path-tool"]
        );
    }
    session.environment.insert("PATH".into(), "absent".into());
    #[cfg(windows)]
    session.environment.remove(OsStr::new("Path"));
    assert!(
        session
            .executable_search_path()
            .executable_names(|| false)
            .is_empty()
    );
    session.directory = root.path().join("bin");
    session.environment.insert("PATH".into(), "".into());
    #[cfg(windows)]
    assert_eq!(
        session.executable_search_path().executable_names(|| false),
        ["tundra-path-tool"]
    );
}

#[test]
fn system_command_hint_uses_session_paths_and_never_executes_files() {
    let root = tempfile::tempdir().unwrap();
    let mut session = SystemCommandSession::new().unwrap();
    session.directory = root.path().to_path_buf();
    session.environment.clear();
    session.environment.insert("PATH".into(), "bin".into());
    std::fs::create_dir(root.path().join("bin")).unwrap();
    let filename = if cfg!(windows) {
        "tundra-hint-test.cmd"
    } else {
        "tundra-hint-test"
    };
    let executable = root.path().join("bin").join(filename);
    std::fs::write(&executable, "echo ran > SHOULD-NOT-EXIST").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    assert!(session.is_likely_command("cd"));
    assert!(session.is_likely_command("echo"));
    assert!(session.is_likely_command("tundra-hint-test"));
    assert!(session.is_likely_command(&format!("./bin/{filename}")));
    assert!(!session.is_likely_command("tundra-hint-unknown"));
    assert!(!root.path().join("SHOULD-NOT-EXIST").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(!session.is_likely_command("tundra-hint-test"));
        assert!(session.is_likely_command("NAME=value"));
        assert!(!session.is_likely_command("1NAME=value"));
    }
    session.environment.insert("PATH".into(), "absent".into());
    assert!(!session.is_likely_command("tundra-hint-test"));
}

fn run(session: &mut SystemCommandSession, command: &str, code: i32) {
    let result = session.run(command).unwrap();
    assert_eq!(result.exit_code, code, "{command}");
    assert!(
        result.state_error.is_none(),
        "{command}: {:?}",
        result.state_error
    );
}

#[cfg(target_os = "linux")]
#[test]
fn linux_shell_selection_uses_valid_default_then_account_then_fallback() {
    let bash = OsString::from("/bin/bash");
    assert_eq!(
        select_linux_shell(Some(&bash), || panic!("unneeded account lookup")),
        Path::new("/bin/bash")
    );
    for invalid in ["", "bash", "/tundra-nonexistent-shell", "/tmp"] {
        assert_eq!(
            select_linux_shell(Some(&invalid.into()), || Some("/bin/bash".into())),
            Path::new("/bin/bash")
        );
    }
    assert_eq!(
        select_linux_shell(None, || Some("/bin/bash".into())),
        Path::new("/bin/bash")
    );
    assert_eq!(select_linux_shell(None, || None), Path::new("/bin/sh"));
}

#[cfg(target_os = "linux")]
#[test]
fn linux_bash_help_and_state_use_the_selected_shell_for_the_whole_session() {
    let mut session = SystemCommandSession::new().unwrap();
    session
        .environment
        .insert("SHELL".into(), "/bin/bash".into());
    assert!(
        session.program.is_none(),
        "prompt setup must not resolve shells"
    );
    run(
        &mut session,
        "help > /dev/null; export BASH_CHECK=$BASH_VERSION; export SHELL=/bin/dash",
        0,
    );
    assert!(
        !session
            .environment
            .get(OsStr::new("BASH_CHECK"))
            .unwrap()
            .is_empty()
    );
    run(
        &mut session,
        "[[ $BASH_VERSION = $BASH_CHECK ]] && help cd > /dev/null; unset SHELL",
        0,
    );
    run(
        &mut session,
        "[[ -n $BASH_VERSION ]] && help > /dev/null",
        0,
    );
    assert_eq!(session.program.as_deref(), Some(Path::new("/bin/bash")));
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires fish; set TUNDRA_TEST_FISH to its absolute executable path"]
fn linux_fish_preserves_native_commands_environment_directory_and_exit_status() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("space 'quote' 中文\n");
    std::fs::create_dir(&directory).unwrap();
    let mut session = SystemCommandSession::new().unwrap();
    session.environment.insert(
        "SHELL".into(),
        std::env::var_os("TUNDRA_TEST_FISH").unwrap_or_else(|| "/usr/bin/fish".into()),
    );
    session
        .environment
        .insert("DESTINATION".into(), directory.as_os_str().into());
    run(
        &mut session,
        "set -gx RETAINED 'one\n第二行=value'; cd \"$DESTINATION\"",
        0,
    );
    assert_eq!(session.directory, directory);
    run(
        &mut session,
        "test \"$RETAINED\" = 'one\n第二行=value'; and test \"$PWD\" = \"$DESTINATION\"",
        0,
    );
    run(&mut session, "cd ..", 0);
    run(&mut session, "cd -", 0);
    assert_eq!(session.directory, directory);
    run(
        &mut session,
        "set -e RETAINED; set -gx PATH /nonexistent; exit 7",
        7,
    );
    run(
        &mut session,
        "not set -q RETAINED; and test \"$PATH\" = /nonexistent",
        0,
    );
}

#[cfg(unix)]
#[test]
fn unix_commands_retain_exports_directory_and_unsets_without_changing_the_host() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("folder with 'quotes' and 中文\n");
    std::fs::create_dir(&folder).unwrap();
    let folder = std::fs::canonicalize(folder).unwrap();
    let host_directory = std::env::current_dir().unwrap();
    let host_path = std::env::var_os("PATH");
    let mut session = SystemCommandSession::new().unwrap();
    session
        .environment
        .insert("DESTINATION".into(), folder.as_os_str().into());
    run(
        &mut session,
        "export RETAINED='first line\n第二行=value'; export EMPTY=; cd \"$DESTINATION\"",
        0,
    );
    run(
        &mut session,
        "test \"$RETAINED\" = 'first line\n第二行=value' && test \"${EMPTY+x}\" = x && test \"$PWD\" = \"$DESTINATION\" && printf saved > relative-file",
        0,
    );
    assert_eq!(
        std::fs::read(folder.join("relative-file")).unwrap(),
        b"saved"
    );
    let failed = session
        .run("export PATH=/nonexistent; unset RETAINED; cd /tundra-path-that-does-not-exist")
        .unwrap();
    assert_ne!(failed.exit_code, 0);
    assert!(failed.state_error.is_none());
    run(
        &mut session,
        "test \"$PATH\" = /nonexistent && test \"${RETAINED+x}\" != x && test \"$PWD\" = \"$DESTINATION\"",
        0,
    );
    run(&mut session, "cd ..", 0);
    run(&mut session, "cd -", 0);
    assert_eq!(session.directory, std::fs::canonicalize(&folder).unwrap());
    run(
        &mut session,
        "unset PATH; export AFTER_FAILURE=yes; false",
        1,
    );
    run(&mut session, "test \"$AFTER_FAILURE\" = yes", 0);
    assert!(!session.environment.contains_key(&OsString::from("PATH")));
    assert_eq!(std::env::current_dir().unwrap(), host_directory);
    assert_eq!(std::env::var_os("PATH"), host_path);
}

#[cfg(unix)]
#[test]
fn explicit_bash_runs_even_when_the_login_shell_is_sh_and_path_changes() {
    let mut session = SystemCommandSession::with_shell(SystemCommandShell::Bash).unwrap();
    session.environment.insert("SHELL".into(), "/bin/sh".into());
    let folder = tempfile::tempdir().unwrap();
    session
        .environment
        .insert("DESTINATION".into(), folder.path().as_os_str().into());
    run(
        &mut session,
        "test -n \"$BASH_VERSION\" && ! shopt -qo posix && cd \"$DESTINATION\" && export SAVED=yes && unset PATH",
        0,
    );
    assert_eq!(
        session.directory,
        std::fs::canonicalize(folder.path()).unwrap()
    );
    run(
        &mut session,
        "test \"$SAVED\" = yes && ! shopt -qo posix",
        0,
    );
    assert!(!session.environment.contains_key(OsStr::new("PATH")));
}

#[cfg(unix)]
#[test]
fn unix_exit_and_missing_snapshots_preserve_the_last_complete_state() {
    let mut session = SystemCommandSession::new().unwrap();
    run(&mut session, "export SAVED=before; exit 7", 7);
    run(&mut session, "test \"$SAVED\" = before", 0);
    run(&mut session, "exec /bin/sh -c 'kill -INT $$'", 130);
    run(&mut session, "test \"$SAVED\" = before", 0);
    for command in [
        "export SAVED=lost; exec /usr/bin/true",
        "export SAVED=lost; trap - EXIT",
        "export SAVED='unterminated",
    ] {
        let result = session.run(command).unwrap();
        // A shell may run EXIT even after a parse error. Either way, no
        // incomplete state or partial assignment may replace SAVED.
        if !command.ends_with("unterminated") {
            assert!(result.state_error.is_some());
        }
        run(&mut session, "test \"$SAVED\" = before", 0);
    }
    let mut other = SystemCommandSession::new().unwrap();
    run(&mut other, "test \"${SAVED+x}\" != x", 0);
}

#[cfg(unix)]
#[test]
fn unix_snapshots_preserve_non_utf8_environment_and_paths() {
    use std::os::unix::ffi::OsStringExt;
    let root = tempfile::tempdir().unwrap();
    #[cfg(target_os = "linux")]
    let folder = root
        .path()
        .join(OsString::from_vec(b"non-utf8-\xff\n".to_vec()));
    // macOS filesystems reject non-UTF-8 names; environment bytes still
    // exercise lossless capture on every Unix platform.
    #[cfg(not(target_os = "linux"))]
    let folder = root.path().join("unicode-中文\n");
    std::fs::create_dir(&folder).unwrap();
    let value = OsString::from_vec(b"one=two\n\xff".to_vec());
    let mut session = SystemCommandSession::new().unwrap();
    session.environment.insert("BYTES".into(), value.clone());
    session
        .environment
        .insert("DESTINATION".into(), folder.as_os_str().into());
    run(&mut session, "cd \"$DESTINATION\"", 0);
    assert_eq!(
        session.environment.get(&OsString::from("BYTES")),
        Some(&value)
    );
    assert_eq!(session.directory, std::fs::canonicalize(folder).unwrap());
}

#[cfg(windows)]
#[test]
fn windows_commands_retain_set_directory_and_unsets() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("folder with spaces 中文 ! & %");
    std::fs::create_dir(&folder).unwrap();
    let host_directory = std::env::current_dir().unwrap();
    let mut session = SystemCommandSession::new().unwrap();
    session
        .environment
        .insert("DESTINATION".into(), folder.as_os_str().into());
    run(&mut session, "set RETAINED=中文!=value", 0);
    run(&mut session, "cd /d \"%DESTINATION%\"", 0);
    run(
        &mut session,
        "if not \"%RETAINED%\"==\"中文!=value\" exit /b 9",
        0,
    );
    run(&mut session, "echo saved>relative-file", 0);
    assert!(folder.join("relative-file").exists());
    run(&mut session, "cmd /c exit 7", 7);
    run(&mut session, "set RETAINED=", 0);
    run(&mut session, "if defined RETAINED exit /b 9", 0);
    run(&mut session, "set PATH=", 0);
    run(&mut session, "cd /d Z:\\tundra-missing-path", 1);
    run(
        &mut session,
        "if /i not \"%CD%\"==\"%DESTINATION%\" exit /b 9",
        0,
    );
    run(&mut session, "for %i in (one two) do @echo %i", 0);
    assert_eq!(std::env::current_dir().unwrap(), host_directory);
}

#[cfg(windows)]
#[test]
fn powershell_commands_retain_filesystem_location_and_environment() {
    for shell in [
        SystemCommandShell::WindowsPowerShell,
        SystemCommandShell::Pwsh,
    ] {
        let mut session = SystemCommandSession::with_shell(shell).unwrap();
        if shell == SystemCommandShell::Pwsh && session.shell_program().is_err() {
            continue;
        }
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("folder with spaces 中文 ! & %");
        std::fs::create_dir(&folder).unwrap();
        session
            .environment
            .insert("DESTINATION".into(), folder.as_os_str().into());
        run(
            &mut session,
            "Set-Location -LiteralPath $env:DESTINATION; $env:RETAINED = '中文!=value'",
            0,
        );
        assert_eq!(session.directory, folder);
        run(
            &mut session,
            "if ($env:RETAINED -ne '中文!=value') { exit 9 }",
            0,
        );
        run(&mut session, "cmd.exe /d /c exit 7", 7);
        run(&mut session, "Write-Error 'test command error'", 1);
        run(&mut session, "$env:RETAINED = $null; exit 8", 8);
        run(&mut session, "if (Test-Path Env:RETAINED) { exit 9 }", 0);
    }
}

#[cfg(windows)]
#[test]
fn windows_exit_without_snapshot_keeps_the_last_complete_state() {
    let mut session = SystemCommandSession::new().unwrap();
    run(&mut session, "set SAVED=before", 0);
    let result = session.run("set SAVED=lost&exit /b 7").unwrap();
    assert_eq!(result.exit_code, 7);
    assert!(result.state_error.is_some());
    run(&mut session, "if not \"%SAVED%\"==\"before\" exit /b 9", 0);
}

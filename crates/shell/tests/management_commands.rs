use platform::mock::UnsupportedPlatform;
use shell::cli::{CliError, parse_args, run_with_platform};

#[test]
fn device_management_commands_are_no_longer_exposed_by_the_ux_cli() {
    let mut help = Vec::new();
    assert_eq!(
        run_with_platform(["--help"], &UnsupportedPlatform, &mut help, &mut Vec::new()),
        0
    );
    let help = String::from_utf8(help).unwrap();
    for group in [
        "services",
        "processes",
        "packages",
        "network",
        "disks",
        "users",
        "system-config",
        "operations",
        "firewall",
        "ssh",
        "backups",
        "scheduled-tasks",
    ] {
        assert!(
            !help
                .lines()
                .any(|line| line.trim_start().starts_with(&format!("{group} "))),
            "{group}"
        );
        for arguments in [
            vec![group],
            vec![group, "list"],
            vec![group, "--help"],
            vec!["help", group],
        ] {
            assert_eq!(
                parse_args(arguments.iter().copied()),
                Err(CliError::UnknownCommand(group.into()))
            );
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            assert_eq!(
                run_with_platform(
                    arguments.iter().copied(),
                    &UnsupportedPlatform,
                    &mut stdout,
                    &mut stderr
                ),
                2
            );
            assert!(stdout.is_empty());
            assert!(
                String::from_utf8(stderr)
                    .unwrap()
                    .contains("unknown command")
            );
        }
    }
}

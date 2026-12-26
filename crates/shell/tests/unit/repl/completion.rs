use super::*;

#[test]
fn selected_candidates_preview_only_the_suffix_and_wrap() {
    let line = "/config get border-";
    assert_eq!(
        command_hint(line, line.len(), &[], None, true)
            .unwrap()
            .completion(),
        None
    );
    for (index, suffix) in [(0, "color"), (1, "shape"), (2, "color")] {
        let hint = command_hint(line, line.len(), &[], Some(index), true).unwrap();
        assert_eq!(hint.completion(), Some(suffix));
        assert!(
            hint.display()
                .starts_with(&format!("{suffix} (Press Tab to accept)\nSuggestions: "))
        );
        assert!(hint.display().contains(&format!("[border-{suffix}]")));
    }
    let hint = command_hint("/debug", 6, &[], Some(0), true).unwrap();
    assert_eq!(hint.completion(), Some(" asset"));
    assert!(hint.display().contains("[asset]"));
}

#[test]
fn cycling_keeps_candidates_beyond_the_first_page_visible() {
    let commands = system_candidates((0..7).map(|index| format!("tundra-tool-{index}")).collect());
    for index in [0, 5, 6, 7] {
        let hint = command_hint("tundra-tool-", 12, &commands, Some(index), true).unwrap();
        let expected = format!("{}", index % 7);
        assert_eq!(hint.completion(), Some(expected.as_str()));
        assert!(
            hint.display()
                .contains(&format!("[tundra-tool-{expected}]"))
        );
        assert!(hint.display().contains("Right to cycle"));
    }
    let typo = "tundra-tool-x";
    let hint = command_hint(typo, typo.len(), &commands, Some(0), true).unwrap();
    assert!(hint.completion().is_none());
    assert!(!hint.display().contains("Right to cycle"));
    let commands = system_candidates(vec!["中文工具一".into(), "中文工具二".into()]);
    for index in 0..2 {
        let hint = command_hint("中文工", "中文工".len(), &commands, Some(index), true).unwrap();
        assert!(hint.completion().unwrap().starts_with('具'));
    }
}

#[test]
fn ui_commands_complete_only_their_options_and_known_values() {
    for (line, expected) in [
        ("/ui ", "snapshot"),
        ("/ui ", "wake"),
        ("/ui ", "run"),
        ("/ui wake --", "--session"),
        ("/ui run flow.py --", "--session"),
        ("/help ui ", "wait"),
        ("/ui drag --", "--from-id"),
        ("/ui key --phase ", "release"),
        ("/ui wait --id save --state ", "actionable"),
        ("/ui click --button ", "middle"),
        ("/ui scroll --direction ", "down"),
        ("/config set automation.enabled ", "true"),
    ] {
        assert!(
            command_completions(line, line.len(), &[], true)
                .1
                .contains(&expected.to_string()),
            "{line}"
        );
    }
    let line = "/ui move --";
    let flags = command_completions(line, line.len(), &[], true).1;
    assert!(flags.contains(&"--id".into()));
    assert!(!flags.contains(&"--button".into()));
    let line = "/ui run flow.py --";
    assert_eq!(
        command_completions(line, line.len(), &[], true).1,
        vec!["--session"]
    );
    for line in [
        "/ui sessions --",
        "/ui text -- private ",
        "/ui click --id ",
        "/ui run flow.py -- --state ",
    ] {
        assert!(
            command_completions(line, line.len(), &[], true)
                .1
                .is_empty(),
            "{line}"
        );
    }
}

#[test]
fn removed_device_commands_have_no_ux_completions() {
    let roots = command_completions("/", 1, &[], true).1;
    for command in [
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
        assert!(!roots.contains(&format!("/{command}")));
        let line = format!("/{command} ");
        assert!(
            command_completions(&line, line.len(), &[], true)
                .1
                .is_empty(),
            "{line}"
        );
    }
    assert!(system_candidates(vec!["ssh".into()]).contains(&"ssh".into()));
}

#[test]
fn open_suggests_builtin_app_ids_only_in_command_line() {
    for (line, word) in [
        ("/op", "/open"),
        ("/help op", "open"),
        ("/open edi", "editor"),
    ] {
        assert_eq!(command_completions(line, line.len(), &[], true).1, [word]);
        assert!(
            !command_completions(line, line.len(), &[], false)
                .1
                .iter()
                .any(|s| s == word)
        );
    }
    let suggestions = command_completions("/open ", 6, &[], true).1;
    assert!(suggestions.iter().any(|s| s == "command-line"));
    assert!(
        !suggestions
            .iter()
            .any(|s| matches!(s.as_str(), "home" | "setup" | "launcher" | "example"))
    );
}

#[test]
fn lifecycle_commands_complete_only_for_the_embedded_repl() {
    for embedded in [false, true] {
        let roots = command_completions("/", 1, &[], embedded).1;
        assert_eq!(roots.contains(&"/shutdown".into()), embedded);
        assert_eq!(roots.contains(&"/reboot".into()), embedded);
    }
    for (line, expected) in [
        ("/shutdown --", "--delay"),
        ("/reboot --", "--user"),
        ("/reboot --delay 2 --", "--config"),
        ("/reboot --set language=en-US --", "--set"),
        ("/reboot -- --", "--set"),
    ] {
        assert!(
            command_completions(line, line.len(), &[], true)
                .1
                .contains(&expected.into())
        );
    }
    let line = "/reboot --delay 2 --";
    assert!(
        !command_completions(line, line.len(), &[], true)
            .1
            .contains(&"--delay".into())
    );
}

#[test]
fn large_candidate_lists_do_not_delay_each_typed_character() {
    let commands = system_candidates((0..100_000).map(|i| format!("command-{i:056}")).collect());
    let typo = "z".repeat(64);
    let pasted = "x".repeat(100_000);
    let start = Instant::now();
    for _ in 0..20 {
        let hint = command_hint("command-", 8, &commands, None, true).unwrap();
        assert!(hint.display().contains("Right to cycle"));
        assert!(command_hint(&typo, typo.len(), &commands, None, true).is_none());
        assert!(command_hint(&pasted, pasted.len(), &commands, None, true).is_none());
    }
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "large PATH stalled hints: {:?}",
        start.elapsed()
    );
}

#[test]
fn bounded_typo_distance_preserves_insert_delete_replace_and_swap() {
    // Compare every short word pair against the unrestricted definition. The
    // production code may stop at 3, since only one/two-edit corrections show.
    fn reference(left: &[char], right: &[char]) -> usize {
        let mut table = vec![vec![0; right.len() + 1]; left.len() + 1];
        for (i, row) in table.iter_mut().enumerate() {
            row[0] = i;
        }
        for j in 0..=right.len() {
            table[0][j] = j;
        }
        for i in 1..=left.len() {
            for j in 1..=right.len() {
                table[i][j] = (table[i - 1][j] + 1)
                    .min(table[i][j - 1] + 1)
                    .min(table[i - 1][j - 1] + usize::from(left[i - 1] != right[j - 1]));
                if i > 1 && j > 1 && left[i - 1] == right[j - 2] && left[i - 2] == right[j - 1] {
                    table[i][j] = table[i][j].min(table[i - 2][j - 2] + 1);
                }
            }
        }
        table[left.len()][right.len()]
    }
    let words = (0..=5)
        .flat_map(|len| {
            (0..1 << len).map(move |bits| {
                (0..len)
                    .map(|bit| if bits & (1 << bit) == 0 { 'a' } else { '中' })
                    .collect::<Vec<_>>()
            })
        })
        .collect::<Vec<_>>();
    for left in &words {
        for right in &words {
            assert_eq!(
                edit_distance(left, right),
                reference(left, right).min(3),
                "{left:?}, {right:?}"
            );
        }
    }
}

#[test]
fn every_suggested_subcommand_has_localized_help() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    for (language, usage, hint) in [
        ("en-US", "Usage: /", " (Press Tab to accept)"),
        ("zh-CN", "用法：/", "（按下 Tab 接受）"),
    ] {
        let snapshot = i18n::LanguageSnapshot::load(&root, language, 1)
            .unwrap()
            .snapshot;
        let _guard = i18n::enter_snapshot(std::sync::Arc::new(snapshot));
        let preview = command_hint("/he", 3, &[], None, true).unwrap();
        assert_eq!(preview.display(), format!("lp{hint}"));
        assert_eq!(preview.completion(), Some("lp"));
        let root = crate::cli::help_text::render("", crate::cli::help_text::PROGRAM);
        let debug = crate::cli::help_text::render("debug", "/");
        let startup = i18n::tr!("cli-startup-summary");
        assert!(root.contains(&startup) && debug.contains(&startup));
        assert!(!root.contains("explain") && !debug.contains("explain"));
        for field in next_words(&["/config".into(), "set".into()], true) {
            let topic = format!("config set {field}");
            let help = crate::cli::parse_args(topic.split_whitespace()).unwrap();
            assert_eq!(help.help_topic(), Some(topic.as_str()));
            let text = crate::cli::help_text::render(&topic, "/");
            for value in next_words(&["/config".into(), "set".into(), field], true) {
                assert!(text.contains(&value), "{value}: {text}");
            }
        }
        for group in ["config", "launcher", "debug", "logs", "ui", "watchdog"] {
            for verb in next_words(&[format!("/{group}")], true) {
                if verb == "help" {
                    continue;
                }
                assert_ne!(verb, "explain");
                let help = crate::cli::parse_args(["help", group, &verb]).unwrap();
                let topic = help.help_topic().unwrap();
                let text = crate::cli::help_text::render(topic, "/");
                assert!(
                    text.starts_with(&format!("{usage}{group} {verb}")),
                    "{language}: {text}"
                );
            }
        }
    }
}

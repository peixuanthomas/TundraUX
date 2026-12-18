use super::*;

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn only_the_embedded_repl_uses_parent_managed_lifecycle() {
    assert!(is_parent_managed_command_line(&args(&[
        "repl",
        "--embedded"
    ])));
    assert!(!is_parent_managed_command_line(&args(&["repl"])));
    assert!(!is_parent_managed_command_line(&args(&["help"])));
    assert!(!is_parent_managed_command_line(&args(&["--embedded"])));
}

#[cfg(target_os = "linux")]
#[test]
fn only_explicitly_confirmed_log_scripts_satisfy_root_startup_confirmation() {
    for values in [
        &["services", "list", "--yes", "--non-interactive"][..],
        &["repl", "--yes", "--non-interactive"][..],
        &["repl", "--embedded"][..],
        &["config", "show", "--yes", "--non-interactive"][..],
        &["logs", "query"][..],
        &["logs", "query", "--yes"][..],
    ] {
        assert!(!confirmed_log_script(&args(values)), "{values:?}");
    }
    assert!(confirmed_log_script(&args(&[
        "logs",
        "query",
        "--yes",
        "--non-interactive"
    ])));
    assert!(confirmed_log_script(&args(&[
        "logs",
        "follow",
        "--yes",
        "--non-interactive"
    ])));
}

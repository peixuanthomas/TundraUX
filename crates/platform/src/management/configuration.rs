use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Paths that require the protected configuration workflow for both Editor and Vim.
pub fn is_system_config_path(path: &std::path::Path) -> bool {
    cfg!(target_os = "linux")
        && (path.starts_with("/etc")
            || path.starts_with("/usr/lib/systemd")
            || path.starts_with("/lib/systemd")
            || path.to_string_lossy().contains("/.config/systemd/user/"))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigCandidate {
    pub path: PathBuf,
    pub expected_version: String,
    pub content: String,
}

#[cfg(target_os = "linux")]
pub(crate) fn confirm_preview(
    id: &str,
    summary: &str,
    lines: &[String],
    io: &mut dyn super::OperationInteraction,
) -> Result<(), super::ManagementError> {
    let mut pages = vec![String::new()];
    let mut rows = 0;
    for text in lines {
        let text = runtime_log::sanitize_text(text);
        for line in text.split('\n') {
            let mut remaining = line;
            loop {
                let mut end = remaining.len().min(48 * 1024);
                while !remaining.is_char_boundary(end) {
                    end -= 1;
                }
                let part = &remaining[..end];
                if rows == 100 || pages.last().unwrap().len() + part.len() + 1 > 48 * 1024 {
                    pages.push(String::new());
                    rows = 0;
                }
                pages.last_mut().unwrap().push_str(part);
                pages.last_mut().unwrap().push('\n');
                rows += 1;
                if end == remaining.len() {
                    break;
                }
                remaining = &remaining[end..];
            }
        }
    }
    let mut page = 0;
    loop {
        let apply = i18n::tr!("permissions-confirm");
        let cancel = i18n::tr!("permissions-cancel");
        let next = i18n::tr!("permissions-next");
        let previous = i18n::tr!("permissions-previous");
        let mut choices = vec![cancel.clone(), apply.clone()];
        if page + 1 < pages.len() {
            choices.push(next.clone());
        }
        if page > 0 {
            choices.push(previous.clone());
        }
        let prompt = format!(
            "{summary}\n{}\n{}",
            i18n::tr!(
                "permissions-page",
                page = (page + 1) as i64,
                pages = pages.len() as i64
            ),
            pages[page]
        );
        let answer = io.ask(id, &prompt, &choices, false)?;
        if answer == apply {
            return Ok(());
        }
        if answer == next && page + 1 < pages.len() {
            page += 1;
        } else if answer == previous && page > 0 {
            page -= 1;
        } else {
            return Err(super::ManagementError::Cancelled);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn protected_paths_match_whole_system_directories_and_user_units() {
    use std::path::Path;
    for path in [
        "/etc/hosts",
        "/usr/lib/systemd/system/demo.service",
        "/lib/systemd/user/session.target",
        "/home/user/.config/systemd/user/example.service.d/override.conf",
    ] {
        assert!(is_system_config_path(Path::new(path)));
    }
    for path in [
        "/etc-other/test",
        "/usr/lib/systemd-old/file",
        "/home/user/test.conf",
    ] {
        assert!(!is_system_config_path(Path::new(path)));
    }
}

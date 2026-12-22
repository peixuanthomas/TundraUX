use tundra_sdk::grid::{LAUNCHER_ICON_HEIGHT, LauncherViewMode as View, TargetKind};
use tundra_sdk::{Text, msg};

pub(super) fn category(kind: TargetKind) -> String {
    match kind {
        TargetKind::NativeBinary => msg!("app-launcher-application"),
        TargetKind::Installer => msg!("app-launcher-installer"),
        TargetKind::Script => msg!("app-launcher-script"),
        TargetKind::Shortcut => msg!("app-launcher-shortcut"),
        TargetKind::ApplicationBundle => msg!("app-launcher-application-bundle"),
        TargetKind::Command => msg!("app-launcher-custom-command"),
        TargetKind::Unknown => msg!("app-launcher-unknown"),
    }
    .render_current()
}

pub fn additions<'a>(outcomes: impl Iterator<Item = Option<&'a str>>) -> (Option<&'a str>, Text) {
    let mut selected = None;
    let mut added = 0;
    let mut skipped = 0;
    for outcome in outcomes {
        if let Some(id) = outcome {
            selected = Some(id);
            added += 1;
        } else {
            skipped += 1;
        }
    }
    let message = if skipped == 0 {
        msg!("app-launcher-added", count = added)
    } else {
        msg!(
            "app-launcher-added-skipped",
            count = added,
            skipped = skipped
        )
    };
    (selected, message.into())
}

pub fn confirm_launch(path: &std::path::Path, kind: TargetKind) -> Text {
    msg!(
        "app-launcher-open-with-handler",
        path = path.display().to_string(),
        kind = category(kind)
    )
    .into()
}

pub fn view(value: Option<&str>) -> View {
    match value {
        Some("details") => View::Details,
        _ => View::LargeIcons,
    }
}

pub fn toggle_view(current: View, organizing: bool) -> Option<(View, &'static str)> {
    if organizing {
        return None;
    }
    Some(match current {
        View::LargeIcons => (View::Details, "details"),
        View::Details => (View::LargeIcons, "large_icons"),
    })
}

pub fn icon_rows(icon: &str, fits: impl Fn(&str) -> bool) -> Vec<String> {
    let mut lines = icon.split('\n');
    (0..LAUNCHER_ICON_HEIGHT)
        .map(|_| {
            let mut line = String::new();
            for character in lines
                .next()
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_control())
            {
                line.push(character);
                if !fits(&line) {
                    line.pop();
                    break;
                }
            }
            line
        })
        .collect()
}

pub fn paste_rows(start: usize, value: &str) -> Option<Vec<String>> {
    let value = value.replace("\r\n", "\n");
    if value.chars().any(|c| c.is_control() && c != '\n') {
        return None;
    }
    let lines: Vec<_> = value.split('\n').map(str::to_owned).collect();
    (start + lines.len() <= LAUNCHER_ICON_HEIGHT).then_some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_entries_announces_skips_and_selects_the_last_success() {
        crate::RESOURCES
            .with_language("en-US", || {
                let (selected, message) =
                    additions([Some("one"), None, Some("two"), None].into_iter());
                assert_eq!(selected, Some("two"));
                assert_eq!(message.render_current(), "Added 2 item(s), 2 skipped");
                assert_eq!(additions([None].into_iter()).0, None);
                assert_eq!(
                    additions([Some("one")].into_iter()).1.render_current(),
                    "Added 1 item(s)"
                );
            })
            .unwrap();
    }

    #[test]
    fn icon_edits_respect_display_width_and_reject_partial_pastes() {
        let fits = |row: &str| {
            row.chars()
                .map(|c| if c.is_ascii() { 1 } else { 2 })
                .sum::<usize>()
                <= 5
        };
        assert_eq!(
            icon_rows("中文ab\n\tline2\nextra", fits),
            ["中文a", "line2"]
        );
        assert_eq!(paste_rows(0, "a\r\nb").unwrap(), ["a", "b"]);
        assert!(paste_rows(1, "a\nb").is_none());
        assert!(paste_rows(0, "a\tb").is_none());
    }

    #[test]
    fn confirmation_uses_the_same_localized_kind_as_the_catalog() {
        crate::RESOURCES
            .with_language("zh-CN", || {
                assert_eq!(category(TargetKind::Script), "脚本");
                let message = confirm_launch(std::path::Path::new("test.sh"), TargetKind::Script)
                    .render_current();
                assert!(message.contains("test.sh") && message.contains("脚本"));
            })
            .unwrap();
    }

    #[test]
    fn view_preferences_round_trip_except_while_organizing() {
        let (details, name) = toggle_view(view(None), false).unwrap();
        assert_eq!(view(Some(name)), View::Details);
        let (icons, name) = toggle_view(details, false).unwrap();
        assert_eq!(view(Some(name)), icons);
        assert_eq!(toggle_view(icons, true), None);
    }
}

use tundra_sdk::grid::TargetKind;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_entries_announces_skips_and_selects_the_last_success() {
        super::super::RESOURCES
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
    fn confirmation_uses_the_same_localized_kind_as_the_catalog() {
        super::super::RESOURCES
            .with_language("zh-CN", || {
                assert_eq!(category(TargetKind::Script), "脚本");
                let message = confirm_launch(std::path::Path::new("test.sh"), TargetKind::Script)
                    .render_current();
                assert!(message.contains("test.sh") && message.contains("脚本"));
            })
            .unwrap();
    }
}

#![doc = include_str!("../README.md")]

mod help;
pub use help::help;

use tundra_sdk::management::{Action, Application, Effect, Event, ManagementTemplate, Page, State};
use tundra_sdk::{App, ApplicationResources, Close, Launch, msg};

pub const RESOURCES: ApplicationResources = ApplicationResources {
    english: include_str!("../locales/en-US/app.ftl"),
    chinese: include_str!("../locales/zh-CN/app.ftl"),
};

pub fn create() -> Application {
    Application::new(Disks::default())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Disks {
    state: State,
}

const ACTIONS: &[Action] = &[
    Action::new("open_path", "app-disks-action-open-path"),
    Action::new("open_directory", "app-disks-action-open-directory").key('o'),
    Action::new("mount", "app-disks-action-mount").key('m'),
    Action::new("unmount", "app-disks-action-unmount").key('u'),
    Action::new("scan", "app-disks-action-scan").key('a'),
    Action::new("sort_scan", "app-disks-action-sort-scan"),
    Action::new("auto_mount", "app-disks-action-auto-mount"),
    Action::new("health", "app-disks-action-health"),
    Action::new("health-authorized", "app-disks-action-health-authorized"),
];

impl App<ManagementTemplate> for Disks {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        vec![Effect::Refresh]
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        if self.page().unavailable(&event) {
            return vec![Effect::Unavailable];
        }
        if let Event::Submit(id) = &event {
            match id.as_str() {
                "open_path" => return vec![Effect::LocateFile],
                "open_directory" => return vec![Effect::OpenDirectory],
                "sort_scan" => return vec![Effect::SortScan],
                "auto_mount" => return vec![Effect::PrepareDraft],
                _ => {}
            }
        }
        self.state.update(event)
    }

    fn page(&self) -> Page<'_> {
        Page {
            actions: ACTIONS,
            fields: &[
                ("mode", "app-disks-field-mode"),
                ("mountpoint", "app-disks-field-mountpoint"),
                ("options", "app-disks-field-options"),
                ("enabled", "app-disks-field-enabled"),
                ("directory", "app-disks-field-directory"),
                ("sort", "app-disks-field-sort"),
            ],
            columns: &[
                ("Device", "app-disks-column-device"),
                ("Type", "app-disks-column-type"),
                ("Filesystem", "app-disks-column-filesystem"),
                ("Bytes", "app-disks-column-bytes"),
                ("Mounted at", "app-disks-column-mounted-at"),
                ("Available bytes", "app-disks-column-available-bytes"),
                ("Available inodes", "app-disks-column-available-inodes"),
                ("Disk health", "app-disks-column-disk-health"),
                ("Total inodes", "app-disks-column-total-inodes"),
                ("Inode usage", "app-disks-column-inode-usage"),
                ("Path", "app-disks-column-path"),
                ("Result type", "app-disks-column-result-type"),
                ("Logical bytes", "app-disks-column-logical-bytes"),
                ("On disk bytes", "app-disks-column-on-disk-bytes"),
                ("Unique files", "app-disks-column-unique-files"),
            ],
            primary: &["open_path", "open_directory", "mount", "unmount", "scan"],

            ..Page::new("disks", msg!("app-disks-title"), &self.state)
        }
    }

    fn request_close(&mut self) -> Close {
        Close::Allow
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_actions_and_selection_are_local_to_the_instance() {
        RESOURCES.validate().unwrap();
        let mut app = create();
        assert_eq!(app.start(Launch::default()), [Effect::Refresh]);
        for code in ["en-US", "zh-CN"] {
            RESOURCES
                .with_language(code, || {
                    let page = app.page();
                    assert_eq!(page.id, "disks");
                    assert!(!page.title.unwrap().render_current().starts_with('['));
                    for &(_, key) in page.fields.iter().chain(page.columns) {
                        assert!(!msg!(key).render_current().starts_with('['));
                    }
                    for &(_, _, _, key) in page.options {
                        assert!(!msg!(key).render_current().starts_with('['));
                    }
                    for action in page.actions {
                        assert!(!msg!(action.label).render_current().starts_with('['));
                    }
                })
                .unwrap();
        }
        app.update(Event::Focus(Some("first".into())));
        assert_eq!(app.page().state.selection.current.as_deref(), Some("first"));
        assert_eq!(create().page().state.selection.current, None);
        assert_eq!(app.request_close(), Close::Allow);
    }

    #[test]
    fn scan_navigation_and_mount_drafts_are_distinct_from_mounting() {
        let mut app = create();
        for (id, expected) in [
            ("mount", Effect::Execute),
            ("unmount", Effect::Execute),
            ("scan", Effect::Execute),
            ("sort_scan", Effect::SortScan),
            ("auto_mount", Effect::PrepareDraft),
            ("open_directory", Effect::OpenDirectory),
            ("open_path", Effect::LocateFile),
        ] {
            assert_eq!(app.update(Event::Submit(id.into())), [expected]);
        }
        assert_ne!(
            app.page().action("scan").unwrap().shortcut,
            app.page().action("mount").unwrap().shortcut
        );
    }
}

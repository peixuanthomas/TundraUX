use super::*;
use tundra_sdk::files::{Options, Preference};
use tundra_sdk::settings::Field::*;

impl Explorer {
    pub(super) fn options(&self) -> Option<Options> {
        if self.is_picker() {
            return None;
        }
        let settings = self.listing.settings?;
        let preferences = [
            (
                "hidden",
                ShowHidden,
                "app-explorer-show-hidden-files",
                settings.hidden,
            ),
            (
                "system",
                ShowSystem,
                "app-explorer-show-system-files",
                settings.system,
            ),
            (
                "extensions",
                ShowExtensions,
                "app-explorer-show-file-extensions",
                settings.extensions,
            ),
            (
                "folders-first",
                FoldersFirst,
                "app-explorer-folders-first",
                settings.folders_first,
            ),
            (
                "case-sensitive",
                CaseSensitiveSort,
                "app-explorer-case-sensitive-sort",
                settings.case_sensitive,
            ),
            (
                "size-format",
                SizeFormat,
                "app-explorer-size-format",
                settings.binary_sizes,
            ),
            (
                "date-zone",
                DateZone,
                "app-explorer-date-zone",
                settings.configured_zone,
            ),
            (
                "confirm-delete",
                ConfirmDelete,
                "app-explorer-confirm-delete",
                settings.confirm_delete,
            ),
            (
                "confirm-conflicts",
                ConfirmNameConflicts,
                "app-explorer-confirm-name-conflicts",
                settings.confirm_conflicts,
            ),
            (
                "sidebar",
                ShowSidebar,
                "app-explorer-show-quick-access",
                settings.sidebar,
            ),
        ]
        .into_iter()
        .map(|(id, field, label, (value, default))| Preference {
            id,
            field,
            label: msg!(label).into(),
            value: msg!(match (field, value) {
                (SizeFormat, true) => "app-explorer-human-binary",
                (SizeFormat, false) => "app-explorer-bytes",
                (DateZone, true) => "app-explorer-configured",
                (DateZone, false) => "app-explorer-utc",
                (_, true) => "app-explorer-on",
                (_, false) => "app-explorer-off",
            })
            .into(),
            enabled: settings.writable,
            modified: value != default,
        })
        .collect();
        Some(Options {
            title: msg!("app-explorer-advanced-options").into(),
            preferences,
            close: msg!("app-explorer-close").into(),
        })
    }
}

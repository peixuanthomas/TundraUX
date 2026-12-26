use tundra_sdk::grid::{Action, ActionLabel, CatalogLabels, EntryLabels, LauncherViewMode};
use tundra_sdk::msg;

pub(super) fn labels(mode: LauncherViewMode, organizing: bool, count: usize) -> CatalogLabels {
    use Action::*;
    let actions = [
        (
            Organize,
            if organizing {
                msg!("app-launcher-organize-done")
            } else {
                msg!("app-launcher-organize")
            },
            msg!("app-launcher-organize"),
        ),
        (Add, msg!("app-launcher-add"), msg!("app-launcher-add")),
        (
            Open,
            msg!("app-launcher-open"),
            msg!("app-launcher-open-description"),
        ),
        (
            Remove,
            msg!("app-launcher-remove"),
            msg!("app-launcher-remove-description"),
        ),
        (
            Refresh,
            msg!("app-launcher-refresh"),
            msg!("app-launcher-refresh-description"),
        ),
        (
            ToggleView,
            msg!("app-launcher-view"),
            msg!("app-launcher-view-description"),
        ),
        (
            RunSettings,
            msg!("app-launcher-run-settings"),
            msg!("app-launcher-run-settings-description"),
        ),
    ]
    .into_iter()
    .map(|(action, label, description)| {
        (
            action,
            ActionLabel {
                label: label.render_current(),
                description: description.render_current(),
            },
        )
    })
    .collect();
    let mode = match mode {
        LauncherViewMode::LargeIcons => msg!("app-launcher-large-icons"),
        LauncherViewMode::Details => msg!("app-launcher-details"),
    };
    CatalogLabels {
        actions,
        search: format!("{} ", msg!("app-launcher-search").render_current()),
        no_matches: msg!("app-launcher-no-matches").render_current(),
        empty: msg!("app-launcher-empty").render_current(),
        empty_action: msg!("app-launcher-empty-open-explorer").render_current(),
        view_mode: msg!("app-launcher-view-mode", mode = mode).render_current(),
        count: if organizing {
            msg!("app-launcher-organizing-count", count = count).render_current()
        } else {
            msg!("app-launcher-item-count", count = count).render_current()
        },
        columns: [
            msg!("app-launcher-column-name").render_current(),
            msg!("app-launcher-type").render_current(),
            msg!("app-launcher-integrity").render_current(),
            msg!("app-launcher-path").render_current(),
        ],
        status: [
            msg!("app-launcher-ready").render_current(),
            msg!("app-launcher-checking").render_current(),
            msg!("app-launcher-changed").render_current(),
            msg!("app-launcher-missing").render_current(),
            msg!("app-launcher-needs-approval").render_current(),
            msg!("app-launcher-unsupported").render_current(),
        ],
        edit: EntryLabels {
            add_to_home: msg!("app-launcher-add-to-home").render_current(),
            name: msg!("app-launcher-change-name").render_current(),
            command: msg!("app-launcher-change-command").render_current(),
            icon: msg!("app-launcher-change-icon").render_current(),
            ico: msg!("app-launcher-ico").render_current(),
            ico_path: msg!("app-launcher-ico-path").render_current(),
            keep_screen: msg!("app-launcher-keep-screen").render_current(),
            command_help: msg!("app-launcher-command-help").render_current(),
            icon_help: msg!("app-launcher-icon-help").render_current(),
            ico_help: msg!("app-launcher-ico-help").render_current(),
        },
    }
}

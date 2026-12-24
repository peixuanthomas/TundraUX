use super::{CATEGORIES, MAINTENANCE, OPERATIONS};
use PackageOperation::*;
use PackageScope::*;
use tundra_sdk::{PackageOperation, PackageRules, PackageScope, PackageServiceMessage, Text, msg};

pub const SERVICE_RULES: PackageRules = PackageRules {
    scope_id,
    available: in_scope,
    label,
    target_label,
    message: |kind| {
        use PackageServiceMessage::*;
        match kind {
            MissingDetails => msg!("app-packages-details-missing"),
            InvalidSelection => msg!("app-packages-selection-invalid"),
            OperationUnavailable => msg!("app-packages-operation-unavailable"),
            NoUpdates => msg!("app-packages-no-updates"),
            DangerousOperation => msg!("app-packages-operation-danger"),
        }
        .into()
    },
};

pub fn scope_id(scope: PackageScope) -> &'static str {
    CATEGORIES
        .iter()
        .map(|(scope, id, ..)| (scope, id))
        .chain(MAINTENANCE.iter().map(|(scope, id, ..)| (scope, id)))
        .find(|(candidate, _)| **candidate == scope)
        .map(|(_, id)| *id)
        .expect("package category")
}

pub fn in_scope(operation: PackageOperation, scope: PackageScope) -> bool {
    match operation {
        Install => scope == Search,
        Remove => matches!(scope, Installed | Search),
        Upgrade | RefreshSources => matches!(scope, Installed | Search | Updates),
        UpgradeAll => scope == Updates,
        CheckDatabase | ConfigurePending | RepairDependencies => scope == Status,
        CompareConfig => scope == Conflicts,
        AddSource | EditSource | EnableSource | DisableSource | RemoveSource => scope == Sources,
    }
}

pub fn label(operation: PackageOperation, action: &str) -> Text {
    let label = match action {
        "pacman_install" => "app-packages-system-install",
        "pacman_upgrade" => "app-packages-system-upgrade",
        "pacman_upgrade_all" => "app-packages-system-upgrade-all",
        _ => {
            OPERATIONS
                .iter()
                .find(|(candidate, ..)| *candidate == operation)
                .expect("package operation")
                .2
        }
    };
    msg!(label).into()
}

pub fn target_label(id: &str, name: &str) -> String {
    if name == id {
        id.to_owned()
    } else {
        msg!("app-packages-target-label", name = name, id = id).render_current()
    }
}

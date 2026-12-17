use platform::management::selection::{self, Target};
use platform::management::{
    ManagementAction, ManagementCommand, ManagementKind, ManagementQuery, ManagementRow,
    ManagementSnapshot,
};
use std::collections::{BTreeMap, BTreeSet};
use tundra_sdk::{Capability, PackageList, PackageOperation, PackageScope, Record, Text};

use PackageOperation::{Install, Remove, Upgrade, UpgradeAll};
use PackageScope::{Installed, Search, Updates};

pub(super) struct Prepared {
    pub command: ManagementCommand,
    pub label: Text,
    pub targets: Vec<String>,
    pub dangerous: bool,
    pub privileged: bool,
    pub launch_targets: Vec<String>,
}

pub(super) fn query(
    scope: PackageScope,
    filter: String,
    target: Option<String>,
) -> ManagementQuery {
    ManagementQuery {
        kind: ManagementKind::Packages,
        filter,
        scope: match scope {
            Installed => "installed",
            Updates => "updates",
            Search => "search",
        }
        .into(),
        target,
        options: BTreeMap::new(),
    }
}

pub(super) fn sdk_list(snapshot: &ManagementSnapshot) -> PackageList {
    let mut columns = vec![
        i18n::tr!("app-packages-column-package"),
        i18n::tr!("app-packages-column-installed"),
        i18n::tr!("app-packages-column-available"),
    ];
    if snapshot.backend == "brew" {
        columns.push(i18n::tr!("app-packages-column-type"));
    }
    let mut list = PackageList {
        columns,
        global: snapshot
            .actions
            .iter()
            .filter_map(capability)
            .filter(|capability| capability.operation == UpgradeAll)
            .collect(),
        notices: if snapshot.backend == "pacman" {
            vec![i18n::msg!("app-packages-pacman-cache").into()]
        } else {
            snapshot.notices.iter().cloned().map(Text::from).collect()
        },
        ..Default::default()
    };
    let mut seen = BTreeSet::new();
    for row in &snapshot.rows {
        if row.id.is_empty() {
            continue;
        }
        if !seen.insert(&row.id) {
            // Two native rows with the same target cannot be confirmed reliably.
            list.actions.remove(&row.id);
            list.installed.retain(|id| id != &row.id);
            continue;
        }
        if is_installed(row) {
            list.installed.push(row.id.clone());
        }
        list.actions.insert(
            row.id.clone(),
            row.actions.iter().filter_map(capability).collect(),
        );
        list.rows.push(record(row, &snapshot.backend));
    }
    list
}

pub(super) fn sdk_detail(snapshot: &ManagementSnapshot, target: &str) -> Result<Record, Text> {
    let Some(row) = unique_row(snapshot, target) else {
        return Err(i18n::msg!("app-packages-details-missing").into());
    };
    Ok(record(row, &snapshot.backend))
}

fn record(row: &ManagementRow, backend: &str) -> Record {
    let summary = match backend {
        "brew" => row.cells.get(4),
        "winget" => None,
        _ => row.cells.get(3),
    }
    .cloned()
    .unwrap_or_default();
    let linux = matches!(backend, "apt/dpkg" | "dnf4" | "dnf5" | "pacman");
    let mut details = Vec::new();
    for (key, value) in &row.detail {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed == "—" || trimmed == summary.trim() {
            continue;
        }
        let field = if linux {
            linux_detail(key, value)
        } else {
            (key.clone(), value.clone())
        };
        if !details.contains(&field) {
            details.push(field);
        }
    }
    let name = row.cells.first().unwrap_or(&row.id).clone();
    let (installed, available) = if backend == "brew" { (2, 3) } else { (1, 2) };
    let cell = |index| row.cells.get(index).cloned().unwrap_or_default();
    let mut cells = vec![name, cell(installed), cell(available)];
    if backend == "brew" {
        cells.push(cell(1));
    }
    Record {
        id: row.id.clone(),
        cells,
        summary,
        details,
    }
}

fn linux_detail(key: &str, value: &str) -> (String, String) {
    let label = match key {
        "Package" => "app-packages-detail-package",
        "Architecture" => "app-packages-detail-architecture",
        "Installed" => "app-packages-detail-installed",
        "Available" => "app-packages-detail-available",
        "Description" => "app-packages-detail-description",
        "Repository" => "app-packages-detail-source",
        "Package status" => "app-packages-detail-package-status",
        "Homepage" => "app-packages-detail-homepage",
        "Cached repository version" => "app-packages-detail-cached-version",
        "Installed architecture" => "app-packages-detail-installed-arch",
        "Repository architecture" => "app-packages-detail-repository-arch",
        "Installed versions" => "app-packages-detail-installed-versions",
        "Removal scope" => "app-packages-detail-removal-scope",
        "Depends" | "Depends On" => "app-packages-detail-depends",
        "Pre-Depends" => "app-packages-detail-pre-depends",
        "Recommends" => "app-packages-detail-recommends",
        "Suggests" => "app-packages-detail-suggests",
        "Conflicts" | "Conflicts With" => "app-packages-detail-conflicts",
        "Breaks" => "app-packages-detail-breaks",
        "Replaces" => "app-packages-detail-replaces",
        "Essential" => "app-packages-detail-essential",
        "Priority" => "app-packages-detail-priority",
        "Section" => "app-packages-detail-section",
        "Size" | "Download Size" => "app-packages-detail-size",
        "Installed-Size" | "Installed Size" => "app-packages-detail-installed-size",
        "Licenses" => "app-packages-detail-licenses",
        "URL" => "app-packages-detail-url",
        "Provides" => "app-packages-detail-provides",
        "Optional Deps" => "app-packages-detail-optional-deps",
        "Install Reason" => "app-packages-detail-install-reason",
        _ => return (key.into(), value.into()),
    };
    let value = if key == "Removal scope" {
        i18n::tr!("app-packages-removal-versions")
    } else {
        value.into()
    };
    (i18n::tr!(label), value)
}

fn operation(id: &str) -> Option<PackageOperation> {
    match id {
        "install" | "pacman_install" => Some(Install),
        "remove" => Some(Remove),
        "upgrade" | "pacman_upgrade" => Some(Upgrade),
        "upgrade_all" | "pacman_upgrade_all" => Some(UpgradeAll),
        _ => None,
    }
}

fn capability(action: &ManagementAction) -> Option<Capability> {
    if !action.fields.is_empty() {
        return None;
    }
    let operation = operation(&action.id)?;
    let label = match action.id.as_str() {
        "pacman_install" => "app-packages-system-install",
        "pacman_upgrade" => "app-packages-system-upgrade",
        "pacman_upgrade_all" => "app-packages-system-upgrade-all",
        _ => match operation {
            Install => "app-packages-install",
            Remove => "app-packages-remove",
            Upgrade => "app-packages-upgrade",
            UpgradeAll => "app-packages-upgrade-all",
        },
    };
    Some(Capability {
        operation,
        label: i18n::msg!(label).into(),
        disabled: action.disabled_reason.clone().map(Text::from),
        dangerous: action.dangerous,
        batch: selection::supports(ManagementKind::Packages, &action.id),
    })
}

fn unique_row<'a>(snapshot: &'a ManagementSnapshot, id: &str) -> Option<&'a ManagementRow> {
    let mut rows = snapshot.rows.iter().filter(|row| row.id == id);
    let first = rows.next()?;
    rows.next().is_none().then_some(first)
}

fn is_installed(row: &ManagementRow) -> bool {
    row.identity
        .get("installed_version")
        .is_some_and(|version| !version.is_empty())
}

fn target_label(row: &ManagementRow) -> String {
    match row.cells.first() {
        Some(name) if name != &row.id => {
            i18n::tr!("app-packages-target-label", name = name, id = &row.id)
        }
        _ => row.id.clone(),
    }
}

pub(super) fn prepare(
    snapshot: &ManagementSnapshot,
    scope: PackageScope,
    requested: PackageOperation,
    targets: &[String],
) -> Result<Prepared, Text> {
    let invalid = || Text::from(i18n::msg!("app-packages-selection-invalid"));
    let unavailable = || Text::from(i18n::msg!("app-packages-operation-unavailable"));
    let action_for = |actions: &[ManagementAction]| {
        actions
            .iter()
            .position(|action| operation(&action.id) == Some(requested) && action.fields.is_empty())
    };
    if requested == UpgradeAll {
        if scope != Updates || !targets.is_empty() {
            return Err(invalid());
        }
        if snapshot.rows.is_empty() {
            return Err(i18n::msg!("app-packages-no-updates").into());
        }
        let action = &snapshot.actions[action_for(&snapshot.actions).ok_or_else(unavailable)?];
        let capability = capability(action).ok_or_else(unavailable)?;
        if let Some(disabled) = capability.disabled {
            return Err(disabled);
        }
        let mut seen = BTreeSet::new();
        if snapshot
            .rows
            .iter()
            .any(|row| row.id.is_empty() || !seen.insert(&row.id))
        {
            return Err(invalid());
        }
        return Ok(Prepared {
            command: ManagementCommand {
                kind: ManagementKind::Packages,
                action: action.id.clone(),
                target: None,
                values: action.values.clone(),
                identity: BTreeMap::new(),
            },
            label: capability.label,
            targets: snapshot.rows.iter().map(target_label).collect(),
            dangerous: capability.dangerous,
            privileged: action.privileged,
            launch_targets: Vec::new(),
        });
    }
    if targets.is_empty()
        || (requested == Install && scope != Search)
        || (requested == Remove && scope == Updates)
    {
        return Err(invalid());
    }
    let mut rows = BTreeMap::new();
    for id in targets {
        if id.is_empty() || rows.insert(id.as_str(), None).is_some() {
            return Err(invalid());
        }
    }
    for row in &snapshot.rows {
        if let Some(target) = rows.get_mut(row.id.as_str())
            && target.replace(row).is_some()
        {
            return Err(invalid());
        }
    }
    let selected = targets
        .iter()
        .map(|id| {
            let row = rows[id.as_str()].ok_or_else(invalid)?;
            let action = &row.actions[action_for(&row.actions).ok_or_else(unavailable)?];
            if let Some(reason) = &action.disabled_reason {
                return Err(reason.clone().into());
            }
            Ok((row, action))
        })
        .collect::<Result<Vec<_>, Text>>()?;
    let (row, action) = selected[0];
    let capability = capability(action).ok_or_else(unavailable)?;
    let mut command = ManagementCommand {
        kind: ManagementKind::Packages,
        action: action.id.clone(),
        target: Some(row.id.clone()),
        identity: row.identity.clone(),
        values: action.values.clone(),
    };
    if selected.len() > 1 {
        if !capability.batch
            || selected.iter().any(|(_, candidate)| {
                candidate.id != action.id || candidate.values != action.values
            })
        {
            return Err(unavailable());
        }
        let selection = selected
            .iter()
            .map(|(row, _)| Target {
                id: row.id.clone(),
                identity: row.identity.clone(),
            })
            .collect::<Vec<_>>();
        command.values.insert(
            selection::KEY.into(),
            serde_json::to_string(&selection).map_err(|_| invalid())?,
        );
        command.target = None;
        command.identity.clear();
    }
    Ok(Prepared {
        command,
        label: capability.label,
        targets: selected.iter().map(|(row, _)| target_label(row)).collect(),
        dangerous: selected.iter().any(|(_, action)| action.dangerous),
        privileged: selected.iter().any(|(_, action)| action.privileged),
        launch_targets: if requested == Install {
            targets.to_vec()
        } else {
            Vec::new()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(id: &str) -> ManagementAction {
        ManagementAction {
            id: id.into(),
            dangerous: id == "remove",
            privileged: id.starts_with("pacman_"),
            ..Default::default()
        }
    }

    fn row(id: &str, version: &str, actions: &[&str]) -> ManagementRow {
        ManagementRow {
            id: id.into(),
            cells: vec!["Demo".into(), version.into()],
            identity: BTreeMap::from([("installed_version".into(), version.into())]),
            actions: actions.iter().map(|id| action(id)).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn native_identity_and_batch_groups_survive_the_round_trip() {
        let snapshot = ManagementSnapshot {
            backend: "brew".into(),
            rows: vec![
                row("formula:demo", "", &["install"]),
                row("cask:demo", "", &["install"]),
            ],
            actions: vec![
                action("refresh"),
                action("scope_sources"),
                action("repair_configure"),
            ],
            ..Default::default()
        };
        let list = sdk_list(&snapshot);
        assert!(list.global.is_empty());
        assert!(list.installed.is_empty());
        assert_eq!(list.rows[0].cells, list.rows[1].cells);
        let targets = list
            .rows
            .iter()
            .map(|row| row.id.clone())
            .collect::<Vec<_>>();
        let prepared = app_packages::RESOURCES
            .with_language("en-US", || {
                prepare(&snapshot, Search, Install, &targets).unwrap()
            })
            .unwrap();
        assert_eq!(prepared.launch_targets, targets);
        assert!(!prepared.privileged && !prepared.dangerous);
        let expanded = selection::expand(&prepared.command).unwrap();
        for (command, expected) in expanded.iter().zip(&snapshot.rows) {
            assert_eq!(command.target.as_ref(), Some(&expected.id));
            assert_eq!(command.identity, expected.identity);
            assert_eq!(command.action, "install");
        }
        assert_ne!(prepared.targets[0], prepared.targets[1]);
    }

    #[test]
    fn list_keeps_core_cells_and_distinguishes_homebrew_types_without_description_columns() {
        let mut formula = row("formula:demo", "1", &["remove"]);
        formula.cells = ["Demo", "Formula", "1", "2", "Longer description"]
            .map(str::to_owned)
            .to_vec();
        formula.detail = vec![
            ("Description".into(), "Longer description".into()),
            ("Homepage".into(), "".into()),
            ("Source".into(), "core".into()),
            ("Source".into(), "core".into()),
        ];
        let mut cask = formula.clone();
        cask.id = "cask:demo".into();
        cask.cells[1] = "Cask".into();
        let snapshot = ManagementSnapshot {
            backend: "brew".into(),
            rows: vec![formula, cask],
            ..Default::default()
        };
        let list = app_packages::RESOURCES
            .with_language("en-US", || sdk_list(&snapshot))
            .unwrap();
        assert_eq!(list.columns, ["Package", "Installed", "Available", "Type"]);
        assert_eq!(list.rows[0].cells, ["Demo", "1", "2", "Formula"]);
        assert_eq!(list.rows[1].cells, ["Demo", "1", "2", "Cask"]);
        assert_eq!(list.rows[0].summary, "Longer description");
        assert_eq!(list.rows[0].details, [("Source".into(), "core".into())]);
    }

    #[test]
    fn native_restrictions_and_duplicate_targets_are_enforced_before_execution() {
        let mut snapshot = ManagementSnapshot {
            backend: "brew".into(),
            rows: vec![
                row("formula:demo", "1", &["remove", "upgrade"]),
                row("cask:demo", "1", &["remove", "upgrade"]),
            ],
            ..Default::default()
        };
        snapshot.rows[1].actions[1].disabled_reason = Some("pinned".into());
        let targets: Vec<String> = vec!["formula:demo".into(), "cask:demo".into()];
        assert_eq!(
            prepare(&snapshot, Installed, Upgrade, &targets).err(),
            Some("pinned".into())
        );
        assert!(prepare(&snapshot, Updates, Remove, &targets).is_err());
        assert!(prepare(&snapshot, Installed, Remove, &["unlisted".into()]).is_err());
        assert!(
            prepare(
                &snapshot,
                Installed,
                Remove,
                &[targets[0].clone(), targets[0].clone()]
            )
            .is_err()
        );
        let removal = prepare(&snapshot, Installed, Remove, &targets).unwrap();
        assert!(removal.dangerous);
        assert!(removal.launch_targets.is_empty());
        snapshot.rows.push(snapshot.rows[0].clone());
        assert!(!sdk_list(&snapshot).actions.contains_key(&targets[0]));
        assert!(sdk_detail(&snapshot, &targets[0]).is_err());
        assert!(prepare(&snapshot, Installed, Remove, &targets).is_err());
    }

    #[test]
    fn platform_plans_and_system_upgrade_labels_stay_at_the_service_boundary() {
        let mut plan = action("upgrade_all");
        plan.values
            .insert("winget_plan".into(), "native-plan".into());
        let snapshot = ManagementSnapshot {
            backend: "winget".into(),
            rows: vec![row("Demo.Demo", "1", &["upgrade"])],
            actions: vec![plan.clone()],
            ..Default::default()
        };
        let prepared = prepare(&snapshot, Updates, UpgradeAll, &[]).unwrap();
        assert_eq!(prepared.command.values, plan.values);
        assert!(prepared.command.identity.is_empty());
        assert!(prepared.command.target.is_none());
        assert_eq!(prepared.targets.len(), 1);

        let snapshot = ManagementSnapshot {
            backend: "pacman".into(),
            rows: vec![row("demo", "", &["pacman_install"])],
            ..Default::default()
        };
        let sdk = sdk_list(&snapshot);
        let prepared = prepare(&snapshot, Search, Install, &["demo".into()]).unwrap();
        assert_eq!(prepared.command.action, "pacman_install");
        assert!(prepared.privileged);
        assert_eq!(
            prepared.label,
            i18n::msg!("app-packages-system-install").into()
        );
        assert_eq!(sdk.actions["demo"][0].label, prepared.label);
    }
}

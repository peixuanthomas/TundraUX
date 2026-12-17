use platform::management::selection::{self, Target};
use platform::management::{
    ManagementAction, ManagementCommand, ManagementKind, ManagementQuery, ManagementRow,
    ManagementSnapshot,
};
use std::collections::{BTreeMap, BTreeSet};
use tundra_sdk::{Capability, PackageList, PackageOperation, PackageScope, Record, Text};

use PackageOperation::*;
use PackageScope::*;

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
            Sources => "sources",
            Conflicts => "conflicts",
            Status => "status",
        }
        .into(),
        target,
        options: BTreeMap::new(),
    }
}

pub(super) fn sdk_list(scope: PackageScope, snapshot: &ManagementSnapshot) -> PackageList {
    let mut list = PackageList {
        backend: snapshot.backend.clone(),
        columns: snapshot.columns.clone(),
        maintenance: snapshot
            .actions
            .iter()
            .filter_map(|action| match action.id.as_str() {
                "scope_sources" => Some(Sources),
                "scope_status" => Some(Status),
                "scope_conflicts" => Some(Conflicts),
                _ => None,
            })
            .collect(),
        global: snapshot
            .actions
            .iter()
            .filter_map(capability)
            .filter(|capability| {
                capability.operation.global() && in_scope(capability.operation, scope)
            })
            .collect(),
        notices: snapshot.notices.iter().cloned().map(Text::from).collect(),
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
            row.actions
                .iter()
                .filter_map(capability)
                .filter(|capability| {
                    !capability.operation.global() && in_scope(capability.operation, scope)
                })
                .collect(),
        );
        list.rows.push(record(row));
    }
    list
}

pub(super) fn sdk_detail(snapshot: &ManagementSnapshot, target: &str) -> Result<Record, Text> {
    let Some(row) = unique_row(snapshot, target) else {
        return Err(i18n::msg!("app-packages-details-missing").into());
    };
    Ok(record(row))
}

fn record(row: &ManagementRow) -> Record {
    Record {
        id: row.id.clone(),
        cells: row.cells.clone(),
        details: row.detail.clone(),
        ..Default::default()
    }
}

fn in_scope(operation: PackageOperation, scope: PackageScope) -> bool {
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

fn operation(id: &str) -> Option<PackageOperation> {
    match id {
        "install" | "pacman_install" => Some(Install),
        "remove" => Some(Remove),
        "upgrade" | "pacman_upgrade" => Some(Upgrade),
        "upgrade_all" | "pacman_upgrade_all" => Some(UpgradeAll),
        "refresh" => Some(RefreshSources),
        "check_database" => Some(CheckDatabase),
        "repair_configure" => Some(ConfigurePending),
        "repair_dependencies" => Some(RepairDependencies),
        "source_add" => Some(AddSource),
        "edit_package_source" => Some(EditSource),
        "source_enable" => Some(EnableSource),
        "source_disable" => Some(DisableSource),
        "source_remove" => Some(RemoveSource),
        "compare_package_config" => Some(CompareConfig),
        _ => None,
    }
}

fn capability(action: &ManagementAction) -> Option<Capability> {
    if !action.fields.is_empty() && action.id != "source_add" {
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
            RefreshSources => "app-packages-refresh-sources",
            CheckDatabase => "app-packages-check-database",
            ConfigurePending => "app-packages-configure-pending",
            RepairDependencies => "app-packages-repair-dependencies",
            AddSource => "app-packages-add-source",
            EditSource => "app-packages-edit-source",
            EnableSource => "app-packages-enable-source",
            DisableSource => "app-packages-disable-source",
            RemoveSource => "app-packages-remove-source",
            CompareConfig => "app-packages-compare-config",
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
    if !in_scope(requested, scope) {
        return Err(invalid());
    }
    let action_for = |actions: &[ManagementAction]| {
        actions.iter().position(|action| {
            operation(&action.id) == Some(requested)
                && (action.fields.is_empty() || requested == AddSource)
        })
    };
    if requested.global() {
        if !targets.is_empty() {
            return Err(invalid());
        }
        if requested == UpgradeAll && snapshot.rows.is_empty() {
            return Err(i18n::msg!("app-packages-no-updates").into());
        }
        let action = &snapshot.actions[action_for(&snapshot.actions).ok_or_else(unavailable)?];
        let capability = capability(action).ok_or_else(unavailable)?;
        if let Some(disabled) = capability.disabled {
            return Err(disabled);
        }
        let mut seen = BTreeSet::new();
        if requested == UpgradeAll
            && snapshot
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
            targets: if requested == UpgradeAll {
                snapshot.rows.iter().map(target_label).collect()
            } else {
                vec![snapshot.backend.clone()]
            },
            dangerous: capability.dangerous,
            privileged: action.privileged,
            launch_targets: Vec::new(),
        });
    }
    if targets.is_empty() || (requested.configuration() && targets.len() != 1) {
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
        let list = sdk_list(Installed, &snapshot);
        assert_eq!(list.global.len(), 1);
        assert_eq!(list.global[0].operation, RefreshSources);
        assert!(list.installed.is_empty());
        assert_eq!(list.rows[0].cells, list.rows[1].cells);
        let targets = list
            .rows
            .iter()
            .map(|row| row.id.clone())
            .collect::<Vec<_>>();
        let prepared = crate::process_host::registry::PACKAGE_RESOURCES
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
        assert!(
            !sdk_list(Installed, &snapshot)
                .actions
                .contains_key(&targets[0])
        );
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
        let sdk = sdk_list(Search, &snapshot);
        let prepared = prepare(&snapshot, Search, Install, &["demo".into()]).unwrap();
        assert_eq!(prepared.command.action, "pacman_install");
        assert!(prepared.privileged);
        assert_eq!(
            prepared.label,
            i18n::msg!("app-packages-system-install").into()
        );
        assert_eq!(sdk.actions["demo"][0].label, prepared.label);
    }

    #[test]
    fn maintenance_uses_native_source_identity_and_rejects_untrusted_operations() {
        let mut source = row("source", "", &["source_disable", "edit_package_source"]);
        source.identity = BTreeMap::from([("source_digest".into(), "original".into())]);
        source.actions[0]
            .values
            .insert("path".into(), "/etc/sources.list".into());
        let mut repair = action("repair_dependencies");
        repair.privileged = true;
        let mut snapshot = ManagementSnapshot {
            backend: "apt/dpkg".into(),
            rows: vec![source.clone()],
            actions: vec![
                action("scope_sources"),
                action("scope_conflicts"),
                action("scope_status"),
                action("source_add"),
                repair,
            ],
            ..Default::default()
        };
        let list = sdk_list(Sources, &snapshot);
        assert_eq!(list.maintenance, [Sources, Conflicts, Status]);
        assert_eq!(list.global.len(), 1);
        assert_eq!(list.global[0].operation, AddSource);
        let target = [source.id.clone()];
        let draft = prepare(&snapshot, Sources, DisableSource, &target).unwrap();
        assert_eq!(draft.command.identity, source.identity);
        assert_eq!(draft.command.values, source.actions[0].values);
        assert!(prepare(&snapshot, Conflicts, DisableSource, &target).is_err());
        assert!(prepare(&snapshot, Sources, RepairDependencies, &[]).is_err());
        assert!(prepare(&snapshot, Status, RepairDependencies, &target).is_err());
        assert!(
            prepare(&snapshot, Status, RepairDependencies, &[])
                .unwrap()
                .privileged
        );
        snapshot.rows.push(source);
        assert!(prepare(&snapshot, Sources, EditSource, &target).is_err());
    }

    #[test]
    fn registered_list_handles_keys_pointer_and_language_changes_with_or_without_rows() {
        use ratatui::{Terminal, backend::TestBackend, layout::Rect};
        use tundra_sdk::{Effect, Event, Launch, ServiceResult, SystemRequest};
        use ui::{
            InputEvent, Key, MouseButton, MouseEvent, RenderContext,
            list_detail::ListDetailController,
        };
        for code in ["en-US", "zh-CN"] {
            crate::process_host::registry::PACKAGE_RESOURCES
                .with_language(code, || {
                    let mut app = crate::process_host::registry::packages();
                    let mut controller = ListDetailController::new();
                    let mut effects = app.start(Launch::default());
                    let area = Rect::new(0, 0, 106, 16);
                    let mut terminal =
                        Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
                    for (scope, current, next) in [
                        (Installed, "installed", "sources"),
                        (Sources, "sources", "conflicts"),
                        (Conflicts, "conflicts", "status"),
                        (Status, "status", "updates"),
                    ] {
                        let [
                            Effect::Request(
                                request,
                                SystemRequest::List {
                                    scope: requested, ..
                                },
                            ),
                        ] = effects.as_slice()
                        else {
                            panic!("expected one list request")
                        };
                        assert_eq!(*requested, scope);
                        let snapshot = ManagementSnapshot {
                            backend: "apt/dpkg".into(),
                            actions: ["scope_sources", "scope_conflicts", "scope_status"]
                                .map(action)
                                .into(),
                            ..Default::default()
                        };
                        app.update(Event::Result(
                            *request,
                            ServiceResult::List(sdk_list(scope, &snapshot)),
                        ));
                        let page = app.page();
                        assert_eq!(page.active, current);
                        let capture = ui::automation::FrameCapture::begin(area, "packages");
                        terminal
                            .draw(|frame| {
                                controller.render(&page, frame, area, &RenderContext::default())
                            })
                            .unwrap();
                        let controls = capture.finish_controls();
                        let rect = controls
                            .nodes
                            .iter()
                            .find(|node| node.id.ends_with(&format!("packages.category.{next}")))
                            .unwrap_or_else(|| panic!("missing {next}"))
                            .rect;
                        let (x, y) = (rect.x + rect.width / 2, rect.y + rect.height / 2);
                        assert_eq!(
                            controller.handle_event(
                                &page,
                                InputEvent::mouse(MouseEvent::down(x, y, MouseButton::Left)),
                                area
                            ),
                            None
                        );
                        let event = controller
                            .handle_event(
                                &page,
                                InputEvent::mouse(MouseEvent::up(x, y, MouseButton::Left)),
                                area,
                            )
                            .unwrap();
                        assert_eq!(event, Event::Command(next.into()));
                        effects = app.update(event);
                    }
                    for (key, id) in [(6, "search"), (7, "installed"), (8, "updates")] {
                        let event = controller
                            .handle_event(&app.page(), InputEvent::key(Key::F(key)), area)
                            .unwrap();
                        assert_eq!(event, Event::Command(id.into()));
                        app.update(event);
                        assert_eq!(app.page().active, id);
                    }
                })
                .unwrap();
        }
    }

    #[test]
    fn package_keys_require_live_actions_and_a_completion_refreshes_the_same_view() {
        use tundra_sdk::{Effect, Event, Launch, ServiceResult, SystemRequest};
        use ui::{InputEvent, Key, list_detail::ListDetailController};
        let mut app = crate::process_host::registry::packages();
        let mut controller = ListDetailController::new();
        app.start(Launch::default());
        let snapshot = ManagementSnapshot {
            backend: "winget".into(),
            rows: vec![row("org.demo", "1", &["remove"])],
            ..Default::default()
        };
        let area = ratatui::layout::Rect::new(0, 0, 106, 16);
        let mut list = sdk_list(Installed, &snapshot);
        list.actions.get_mut("org.demo").unwrap()[0].disabled = Some("Unavailable".into());
        app.update(Event::Result(1, ServiceResult::List(list)));
        assert!(app.update(Event::Command("remove".into())).is_empty());
        assert!(
            controller
                .handle_event(&app.page(), InputEvent::key(Key::F(3)), area)
                .is_none()
        );
        app.update(Event::Command("refresh".into()));
        app.update(Event::Result(
            2,
            ServiceResult::List(sdk_list(Installed, &snapshot)),
        ));
        let action = controller
            .handle_event(&app.page(), InputEvent::key(Key::Char('x')), area)
            .unwrap();
        let effects = app.update(action);
        let [
            Effect::Request(
                id,
                SystemRequest::Execute {
                    list: 2,
                    operation: Remove,
                    targets,
                },
            ),
        ] = effects.as_slice()
        else {
            panic!("expected a removal request")
        };
        assert_eq!(targets, &["org.demo"]);
        assert!(matches!(
            app.update(Event::Result(*id, ServiceResult::Completed("OK".into())))
                .first(),
            Some(Effect::Request(
                _,
                SystemRequest::List {
                    scope: Installed,
                    ..
                }
            ))
        ));
    }
}

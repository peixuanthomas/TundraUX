use super::*;
use tundra_sdk::Record;

const FORMULA: &str = "formula:demo";
const CASK: &str = "cask:demo";

fn capability(operation: PackageOperation) -> Capability {
    Capability {
        operation,
        label: operations::label(operation, ""),
        disabled: None,
        dangerous: operation == Remove,
        batch: operation != UpgradeAll,
    }
}

fn fixture(entries: &[(&str, &[PackageOperation], bool)]) -> PackageList {
    let mut list = PackageList {
        columns: vec!["Name".into(), "Version".into()],
        ..Default::default()
    };
    for (id, operations, installed) in entries {
        list.rows.push(Record {
            id: id.to_string(),
            cells: vec!["示例 demo".into(), "1.0".into()],
            summary: format!("Summary for {id}"),
            details: vec![("Version".into(), "1.0".into())],
        });
        list.actions.insert(
            id.to_string(),
            operations.iter().copied().map(capability).collect(),
        );
        if *installed {
            list.installed.push(id.to_string());
        }
    }
    list.global.push(capability(UpgradeAll));
    list
}

fn command(app: &mut dyn App, id: &str) -> Vec<Effect> {
    app.update(Event::Command(id.into()))
}

fn bind(app: &mut dyn App, id: RequestId, list: PackageList) {
    assert!(
        app.update(Event::Result(id, ServiceResult::List(list)))
            .is_empty()
    );
}

fn request(effects: Vec<Effect>) -> (RequestId, SystemRequest) {
    let mut requests = effects.into_iter().filter_map(|effect| match effect {
        Effect::Request(id, request) => Some((id, request)),
        _ => None,
    });
    let request = requests.next().expect("a request");
    assert!(requests.next().is_none());
    request
}

fn select(app: &mut dyn App, current: &str, batch: Option<&[&str]>) {
    app.update(Event::Selection(Selection {
        current: Some(current.into()),
        batch: batch.map(|ids| ids.iter().map(|id| (*id).into()).collect()),
        mode: batch.is_some(),
    }));
}

fn enabled(app: &dyn App, id: &str) -> bool {
    app.page()
        .actions
        .iter()
        .any(|command| command.id == id && command.disabled.is_none())
}

#[test]
fn empty_lists_keep_navigation_and_use_distinct_request_ids() {
    let mut app = create();
    let (installed, first) = request(app.start(Launch::default()));
    assert_eq!(installed, 1);
    assert_eq!(
        first,
        SystemRequest::List {
            scope: Installed,
            filter: String::new()
        }
    );
    assert!(app.page().loading);
    assert_eq!(
        app.page().refresh.unwrap().shortcut,
        Some(Shortcut::Function(5))
    );
    assert_eq!(
        app.page()
            .categories
            .into_iter()
            .map(|category| (category.id, category.shortcut))
            .collect::<Vec<_>>(),
        [
            ("installed".into(), Some(Shortcut::Function(7))),
            ("updates".into(), Some(Shortcut::Function(8))),
            ("search".into(), Some(Shortcut::Function(6))),
        ]
    );
    bind(&mut *app, installed, PackageList::default());
    assert_eq!(app.page().selection, Selection::default());
    assert!(!app.page().loading);
    assert_eq!(
        app.page().empty,
        Some(msg!("app-packages-no-installed").into())
    );
    assert!(!enabled(&*app, "remove"));

    let (browse, _) = request(command(&mut *app, "search"));
    let effects = app.update(Event::Filter("绘图 editor".into()));
    assert!(effects.contains(&Effect::Cancel(browse)));
    let (search, effect) = request(effects);
    assert!(search > browse && browse > installed);
    assert_eq!(
        effect,
        SystemRequest::List {
            scope: Search,
            filter: "绘图 editor".into()
        }
    );
    assert!(
        app.update(Event::Result(
            browse,
            ServiceResult::List(fixture(&[(FORMULA, &[Install], false)]))
        ))
        .is_empty()
    );
    assert_eq!(app.page().active, "search");
    assert!(app.page().focus_search);
    assert!(app.page().rows.is_empty());
    assert!(app.page().loading);
    bind(&mut *app, search, PackageList::default());
    assert_eq!(
        app.page().empty,
        Some(msg!("app-packages-no-matches").into())
    );
}

#[test]
fn mixed_targets_and_empty_batches_cannot_submit_and_same_names_keep_distinct_ids() {
    let mut app = create();
    app.start(Launch::default());
    let (list, _) = request(command(&mut *app, "search"));
    bind(
        &mut *app,
        list,
        fixture(&[(FORMULA, &[Install], false), (CASK, &[Remove], true)]),
    );
    assert_eq!(app.page().selection.current.as_deref(), Some(FORMULA));
    assert_eq!(app.page().rows[0].cells[0], app.page().rows[1].cells[0]);
    assert_eq!(
        app.page()
            .actions
            .iter()
            .find(|command| command.id == "remove")
            .unwrap()
            .role,
        Role::Danger
    );
    assert!(enabled(&*app, "install"));
    select(&mut *app, FORMULA, Some(&[]));
    assert!(!enabled(&*app, "install"));
    assert!(command(&mut *app, "install").is_empty());
    select(&mut *app, CASK, Some(&[FORMULA, CASK]));
    assert!(!enabled(&*app, "install"));
    assert!(!enabled(&*app, "remove"));
    assert!(command(&mut *app, "install").is_empty());
    assert!(command(&mut *app, "remove").is_empty());
    select(&mut *app, CASK, None);
    let (_, effect) = request(command(&mut *app, "remove"));
    assert_eq!(
        effect,
        SystemRequest::Execute {
            list,
            operation: Remove,
            targets: vec![CASK.into()]
        }
    );
}

#[test]
fn batch_support_and_disabled_capabilities_apply_to_the_whole_selection() {
    for batch_supported in [false, true] {
        let mut app = create();
        app.start(Launch::default());
        let (list, _) = request(command(&mut *app, "search"));
        let mut data = fixture(&[(FORMULA, &[Install], false), (CASK, &[Install], false)]);
        let cask = &mut data.actions.get_mut(CASK).unwrap()[0];
        cask.batch = batch_supported;
        if batch_supported {
            cask.disabled = Some("Pinned in this fixture".into());
        }
        bind(&mut *app, list, data);
        select(&mut *app, FORMULA, Some(&[FORMULA, CASK]));
        assert!(!enabled(&*app, "install"));
        assert!(command(&mut *app, "install").is_empty());
    }
}

#[test]
fn denied_cancelled_and_failed_writes_retain_selection_and_never_offer_a_recent_install() {
    for result in [
        ServiceResult::Denied("denied".into()),
        ServiceResult::Cancelled,
        ServiceResult::Failed("failed".into()),
    ] {
        let mut app = create();
        app.start(Launch {
            can_add_to_launcher: true,
        });
        let (list, _) = request(command(&mut *app, "search"));
        bind(
            &mut *app,
            list,
            fixture(&[(FORMULA, &[Install], false), (CASK, &[Install], false)]),
        );
        select(&mut *app, FORMULA, Some(&[FORMULA, CASK]));
        let selection = app.page().selection;
        let (write, effect) = request(command(&mut *app, "install"));
        assert_eq!(
            effect,
            SystemRequest::Execute {
                list,
                operation: Install,
                targets: vec![CASK.into(), FORMULA.into()]
            }
        );
        assert_eq!(app.request_close(), Close::Wait);
        assert!(command(&mut *app, "install").is_empty());
        assert!(
            app.update(Event::Result(
                write,
                ServiceResult::Progress("working".into())
            ))
            .is_empty()
        );
        assert_eq!(app.page().status, Some("working".into()));
        let effects = app.update(Event::Result(write, result));
        assert!(matches!(effects.as_slice(), [Effect::Notify(_)]));
        assert_eq!(app.request_close(), Close::Allow);
        assert_eq!(app.page().selection, selection);
        assert!(enabled(&*app, "install"));
        assert!(!enabled(&*app, "add-recent-to-launcher"));
        assert!(
            app.update(Event::Result(
                write,
                ServiceResult::Completed("late".into())
            ))
            .is_empty()
        );
    }
}

#[test]
fn success_and_unknown_refresh_and_preserve_remaining_ids() {
    for result in [
        ServiceResult::Completed("done".into()),
        ServiceResult::Unknown("check again".into()),
    ] {
        let mut app = create();
        let (list, _) = request(app.start(Launch::default()));
        let entries = [(FORMULA, &[Remove][..], true), (CASK, &[Remove][..], true)];
        bind(&mut *app, list, fixture(&entries));
        select(&mut *app, FORMULA, Some(&[FORMULA, CASK]));
        let (write, _) = request(command(&mut *app, "remove"));
        let previous = app.page().revision;
        let (refresh, effect) = request(app.update(Event::Result(write, result)));
        assert_eq!(
            effect,
            SystemRequest::List {
                scope: Installed,
                filter: String::new()
            }
        );
        assert_eq!(app.page().rows.len(), 2);
        assert!(!enabled(&*app, "remove"));
        bind(&mut *app, refresh, fixture(&entries[1..]));
        let page = app.page();
        assert!(page.revision > previous);
        assert_eq!(page.selection.current.as_deref(), Some(CASK));
        assert_eq!(page.selection.batch, Some(BTreeSet::from([CASK.into()])));
    }
}

#[test]
fn upgrade_all_requires_unfiltered_updates_and_no_active_batch() {
    let mut app = create();
    let (installed, _) = request(app.start(Launch::default()));
    bind(
        &mut *app,
        installed,
        fixture(&[(FORMULA, &[Upgrade], true)]),
    );
    assert!(command(&mut *app, "upgrade-all").is_empty());
    let (updates, _) = request(command(&mut *app, "updates"));
    let data = fixture(&[(FORMULA, &[Upgrade], true)]);
    bind(&mut *app, updates, data.clone());
    assert!(enabled(&*app, "upgrade-all"));
    select(&mut *app, FORMULA, Some(&[]));
    assert!(command(&mut *app, "upgrade-all").is_empty());
    select(&mut *app, FORMULA, None);
    let (filtered, _) = request(app.update(Event::Filter("demo".into())));
    bind(&mut *app, filtered, data.clone());
    assert!(command(&mut *app, "upgrade-all").is_empty());
    let (unfiltered, _) = request(app.update(Event::Filter(String::new())));
    bind(&mut *app, unfiltered, data);
    let (_, effect) = request(command(&mut *app, "upgrade-all"));
    assert_eq!(
        effect,
        SystemRequest::Execute {
            list: unfiltered,
            operation: UpgradeAll,
            targets: Vec::new()
        }
    );
}

#[test]
fn details_are_bound_to_the_live_request_and_failure_keeps_the_list() {
    let mut app = create();
    let (list, _) = request(app.start(Launch::default()));
    let data = fixture(&[(FORMULA, &[Remove], true), (CASK, &[Remove], true)]);
    bind(&mut *app, list, data.clone());
    let (old, effect) = request(app.update(Event::Details(FORMULA.into())));
    assert_eq!(
        effect,
        SystemRequest::Details {
            scope: Installed,
            target: FORMULA.into()
        }
    );
    let changes = app.update(Event::Selection(Selection {
        current: Some(CASK.into()),
        ..Default::default()
    }));
    assert_eq!(changes, vec![Effect::Cancel(old)]);
    let (current, _) = request(app.update(Event::Details(CASK.into())));
    let mut outdated = data.rows[0].clone();
    outdated.details.clear();
    assert!(
        app.update(Event::Result(old, ServiceResult::Details(outdated)))
            .is_empty()
    );
    assert_eq!(app.page().rows, data.rows);
    let failure = app.update(Event::Result(
        current,
        ServiceResult::Failed("missing detail".into()),
    ));
    assert_eq!(
        failure,
        vec![Effect::Notify(Notification::Error("missing detail".into()))]
    );
    assert_eq!(app.page().rows, data.rows);
    let (retry, _) = request(app.update(Event::Details(CASK.into())));
    let mut detail = data.rows[1].clone();
    detail.cells = vec!["Different listing".into()];
    detail.summary = "Richer description".into();
    detail
        .details
        .push(("Homepage".into(), "example.test".into()));
    app.update(Event::Result(retry, ServiceResult::Details(detail.clone())));
    assert_eq!(app.page().rows[0], data.rows[0]);
    assert_eq!(app.page().rows[1].cells, data.rows[1].cells);
    assert_eq!(app.page().rows[1].summary, detail.summary);
    assert_eq!(app.page().rows[1].details, detail.details);
    assert!(enabled(&*app, "remove"));
}

#[test]
fn successful_install_supports_package_and_command_choices_before_list_refresh_finishes() {
    let mut app = create();
    app.start(Launch {
        can_add_to_launcher: true,
    });
    let (list, _) = request(command(&mut *app, "search"));
    bind(
        &mut *app,
        list,
        fixture(&[(FORMULA, &[Install], false), (CASK, &[Install], false)]),
    );
    select(&mut *app, CASK, Some(&[FORMULA, CASK]));
    let (write, _) = request(command(&mut *app, "install"));
    let (refresh, _) = request(app.update(Event::Result(
        write,
        ServiceResult::Completed("installed".into()),
    )));
    assert!(
        app.page()
            .actions
            .iter()
            .any(|command| command.id == "add-recent-to-launcher" && command.completion_action)
    );
    let effects = RESOURCES
        .with_language("zh-CN", || command(&mut *app, "add-recent-to-launcher"))
        .unwrap();
    assert!(effects.is_empty());
    let items = &app.page().choice.unwrap().items;
    assert_eq!(
        items.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
        [CASK, FORMULA]
    );
    assert_ne!(items[0].1, items[1].1);
    assert!(app.update(Event::Choice(Some("unknown".into()))).is_empty());
    let (lookup, effect) = request(app.update(Event::Choice(Some(CASK.into()))));
    assert!(lookup > refresh);
    assert_eq!(
        effect,
        SystemRequest::LauncherCommands {
            target: CASK.into()
        }
    );
    assert!(
        app.update(Event::Result(
            lookup,
            ServiceResult::LauncherCommands(vec!["one".into(), "two".into()])
        ))
        .is_empty()
    );
    assert!(app.page().choice.is_some());
    assert_eq!(
        app.update(Event::Choice(Some("two".into()))),
        vec![Effect::AddLauncherCommand {
            name: "示例 demo".into(),
            command: "two".into()
        }]
    );
    assert!(app.page().choice.is_none());
}

#[test]
fn installed_launcher_targets_require_permission_and_allow_a_blank_or_prefilled_command() {
    for allowed in [false, true] {
        let mut app = create();
        let (list, _) = request(app.start(Launch {
            can_add_to_launcher: allowed,
        }));
        bind(&mut *app, list, fixture(&[(FORMULA, &[Remove], true)]));
        assert_eq!(enabled(&*app, "add-to-launcher"), allowed);
        if !allowed {
            assert!(command(&mut *app, "add-to-launcher").is_empty());
            continue;
        }
        for (commands, expected) in [
            (vec![], ""),
            (vec!["/usr/bin/demo".into()], "/usr/bin/demo"),
        ] {
            let (lookup, effect) = request(command(&mut *app, "add-to-launcher"));
            assert_eq!(
                effect,
                SystemRequest::LauncherCommands {
                    target: FORMULA.into()
                }
            );
            let effects = app.update(Event::Result(
                lookup,
                ServiceResult::LauncherCommands(commands),
            ));
            assert_eq!(
                effects,
                vec![Effect::AddLauncherCommand {
                    name: "示例 demo".into(),
                    command: expected.into()
                }]
            );
        }
        let (lookup, _) = request(command(&mut *app, "add-to-launcher"));
        assert!(command(&mut *app, "updates").contains(&Effect::Cancel(lookup)));
        assert!(
            app.update(Event::Result(
                lookup,
                ServiceResult::LauncherCommands(vec!["late".into()])
            ))
            .is_empty()
        );
        assert!(app.page().choice.is_none());
    }
}

#[test]
fn empty_updates_cannot_submit_a_global_operation() {
    let mut app = create();
    let (first, _) = request(app.start(Launch::default()));
    bind(&mut *app, first, fixture(&[]));
    let (updates, _) = request(command(&mut *app, "updates"));
    bind(&mut *app, updates, fixture(&[]));
    assert!(!enabled(&*app, "upgrade-all"));
    assert!(command(&mut *app, "upgrade-all").is_empty());
}

#[test]
fn native_fields_become_package_rows_with_distinct_homebrew_types() {
    RESOURCES
        .with_language("en-US", || {
            let mut app = create();
            let (id, _) = request(app.start(Launch::default()));
            let mut list = fixture(&[(FORMULA, &[Remove], true), (CASK, &[Remove], true)]);
            list.backend = "brew".into();
            for (record, kind) in list.rows.iter_mut().zip(["Formula", "Cask"]) {
                record.cells = ["Demo", kind, "1", "2", "Longer description"]
                    .map(str::to_owned)
                    .to_vec();
                record.details = vec![
                    ("Description".into(), "Longer description".into()),
                    ("Homepage".into(), "".into()),
                    ("Source".into(), "core".into()),
                    ("Source".into(), "core".into()),
                ];
            }
            bind(&mut *app, id, list);
            let page = app.page();
            assert_eq!(page.columns, ["Package", "Installed", "Available", "Type"]);
            assert_eq!(page.rows[0].cells, ["Demo", "1", "2", "Formula"]);
            assert_eq!(page.rows[1].cells, ["Demo", "1", "2", "Cask"]);
            assert_eq!(page.rows[0].summary, "Longer description");
            assert_eq!(page.rows[0].details, [("Source".into(), "core".into())]);
        })
        .unwrap();
}

fn maintenance_list(entries: &[(&str, &[PackageOperation], bool)]) -> PackageList {
    let mut list = fixture(entries);
    list.maintenance = vec![Sources, Conflicts, Status];
    list.global = [
        AddSource,
        CheckDatabase,
        ConfigurePending,
        RepairDependencies,
    ]
    .map(capability)
    .into();
    list
}

#[test]
fn maintenance_shortcut_follows_the_current_package_category() {
    let mut app = create();
    let (installed, _) = request(app.start(Launch::default()));
    for (category, target) in [
        ("installed", "conflicts"),
        ("updates", "status"),
        ("search", "sources"),
    ] {
        let id = if category == "installed" {
            installed
        } else {
            request(command(&mut *app, category)).0
        };
        let mut list = maintenance_list(&[]);
        list.global.push(capability(RefreshSources));
        bind(&mut *app, id, list);
        let page = app.page();
        let shortcuts = page
            .categories
            .iter()
            .filter(|c| c.shortcut == Some(Shortcut::Function(3)))
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(shortcuts, [target]);
        assert!(
            page.actions
                .iter()
                .any(|command| command.id == "refresh-sources"
                    && command.shortcut == Some(Shortcut::Letter('e')))
        );
    }
}

#[test]
fn sources_and_conflicts_preserve_the_target_and_open_only_reviewed_drafts() {
    let mut app = create();
    let (installed, _) = request(app.start(Launch::default()));
    assert!(command(&mut *app, "sources").is_empty());
    bind(&mut *app, installed, maintenance_list(&[]));
    assert_eq!(app.page().categories.len(), 6);
    assert!(!enabled(&*app, "add-source"));
    for (category, scope, operation, id) in [
        ("sources", Sources, DisableSource, "disable-source"),
        ("conflicts", Conflicts, CompareConfig, "compare-config"),
    ] {
        let (list, query) = request(command(&mut *app, category));
        assert_eq!(
            query,
            SystemRequest::List {
                scope,
                filter: String::new()
            }
        );
        assert_eq!(app.page().categories.len(), 6);
        let target = "/etc/packages.list";
        bind(
            &mut *app,
            list,
            maintenance_list(&[(target, &[operation], false)]),
        );
        select(&mut *app, target, Some(&[]));
        assert!(!app.page().multi && !app.page().selection.mode);
        assert!(app.update(Event::Details(target.into())).is_empty());
        assert!(!enabled(&*app, "check-database"));
        assert_eq!(enabled(&*app, "add-source"), scope == Sources);
        let (request_id, execute) = request(command(&mut *app, id));
        assert_eq!(
            execute,
            SystemRequest::Execute {
                list,
                operation,
                targets: vec![target.into()]
            }
        );
        assert_eq!(app.request_close(), Close::Wait);
        assert!(
            app.update(Event::Result(
                request_id,
                ServiceResult::ConfigurationOpened
            ))
            .is_empty()
        );
        assert_eq!(app.request_close(), Close::Allow);
        assert_eq!(app.page().selection.current.as_deref(), Some(target));
    }
}

#[test]
fn repair_actions_require_status_and_a_current_enabled_capability() {
    let mut app = create();
    let (installed, _) = request(app.start(Launch::default()));
    bind(&mut *app, installed, maintenance_list(&[]));
    assert!(command(&mut *app, "repair-dependencies").is_empty());
    let (list, _) = request(command(&mut *app, "status"));
    let mut status = maintenance_list(&[]);
    status.global[2].disabled = Some("Unavailable".into());
    bind(&mut *app, list, status);
    assert!(command(&mut *app, "configure-pending").is_empty());
    assert!(command(&mut *app, "add-source").is_empty());
    assert!(enabled(&*app, "check-database"));
    let (id, execute) = request(command(&mut *app, "repair-dependencies"));
    assert_eq!(
        execute,
        SystemRequest::Execute {
            list,
            operation: RepairDependencies,
            targets: vec![]
        }
    );
    assert!(!enabled(&*app, "check-database"));
    app.update(Event::Result(id, ServiceResult::Cancelled));
    assert!(enabled(&*app, "check-database"));
}

#[test]
fn only_category_actions_are_offered_and_system_upgrades_remain_explicit() {
    use operations::{in_scope, label, scope_id, target_label};
    assert_eq!(scope_id(Updates), "updates");
    assert_eq!(scope_id(Conflicts), "conflicts");
    assert!(in_scope(UpgradeAll, Updates));
    assert!(!in_scope(UpgradeAll, Installed));
    assert!(!in_scope(Install, Installed));
    assert!(in_scope(EnableSource, Sources));
    assert!(!in_scope(CompareConfig, Sources));
    assert_eq!(target_label("same", "same"), "same");
    RESOURCES
        .with_language("en-US", || {
            assert_eq!(label(Install, "install").render_current(), "Install");
            assert_eq!(
                label(Upgrade, "pacman_upgrade").render_current(),
                "Upgrade selected package and entire system"
            );
            assert_eq!(target_label("cask:demo", "Demo"), "Demo (cask:demo)");
        })
        .unwrap();
}

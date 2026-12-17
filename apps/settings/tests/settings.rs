use app_settings::{RESOURCES, create};
use tundra_sdk::settings::{Effect, Event};
use tundra_sdk::{App, Launch, settings::*, web::*};

fn browser_panel() -> tundra_sdk::Instance<SettingsTemplate> {
    let mut app = create();
    app.start(Launch::default());
    app.update(Event::Register(vec![Preferences {
        owner: Application::Browser,
        name: "app-settings-browser-settings",
        fields: &[
            Field::Browser(BrowserField::SearchEngine),
            Field::Browser(BrowserField::Install),
            Field::Browser(BrowserField::Rollback),
            Field::Browser(BrowserField::CancelJob),
            Field::Browser(BrowserField::RestoreTabs),
            Field::Browser(BrowserField::DeleteData),
            Field::Browser(BrowserField::Uninstall),
            Field::Browser(BrowserField::ClearSites),
        ],
    }]));
    app
}

#[test]
fn engine_choices_follow_the_running_version_and_available_backups() {
    RESOURCES.validate().unwrap();
    let mut app = browser_panel();
    for (language, install, update, reinstall, cancel) in [
        (
            "en-US",
            "Download and install",
            "Update",
            "Reinstall",
            "Cancel",
        ),
        ("zh-CN", "下载并安装", "更新", "重新安装", "取消"),
    ] {
        RESOURCES
            .with_language(language, || {
                let mut status = Status::default();
                status.engine.available = Some("1.2.3".into());
                let mut choices = |status: &Status| {
                    app.update(Event::BrowserStatus(Some(status.clone())));
                    app.page().groups.remove(1).items
                };
                assert_eq!(choices(&status)[0].value, install);
                status.engine.installed = Some("1.2.2".into());
                let actions = choices(&status);
                assert_eq!(actions[0].value, update);
                let rollback = Field::Browser(BrowserField::Rollback);
                assert!(!actions.iter().any(|i| i.field == rollback));
                status.engine.can_rollback = true;
                assert!(choices(&status).iter().any(|i| i.field == rollback));
                status.engine.installed = Some("1.2.3".into());
                assert_eq!(choices(&status)[0].value, reinstall);
                status.engine.busy = true;
                status.engine.progress = Some(Progress::Downloading {
                    downloaded: 2048,
                    total: 4096,
                });
                let actions = choices(&status);
                assert_eq!(actions.len(), 1);
                assert_eq!(actions[0].value, cancel);
                assert!(actions[0].description.contains("2.0 KiB / 4.0 KiB"));
            })
            .unwrap();
    }
}

#[test]
fn only_the_current_confirmation_can_apply_and_engine_availability_is_checked_again() {
    let mut app = browser_panel();
    let mut status = Status::default();
    status.engine.installed = Some("1".into());
    app.update(Event::BrowserStatus(Some(status.clone())));
    let mut ask = |field| {
        let effects = app.update(Event::Activate(field));
        let [Effect::Confirm { id, .. }] = effects.as_slice() else {
            panic!()
        };
        *id
    };
    let clear = ask(BrowserField::ClearSites);
    let delete = ask(BrowserField::DeleteData);
    assert!(app.update(Event::Confirm(clear)).is_empty());
    assert_eq!(
        app.update(Event::Confirm(delete)),
        [Effect::Apply(Request::DeleteData)]
    );
    assert!(app.update(Event::Confirm(delete)).is_empty());
    let effects = app.update(Event::Activate(BrowserField::Uninstall));
    let [Effect::Confirm { id, .. }] = effects.as_slice() else {
        panic!()
    };
    status.engine.busy = true;
    app.update(Event::BrowserStatus(Some(status)));
    assert!(app.update(Event::Confirm(*id)).is_empty());
}

#[test]
fn the_restore_toggle_is_derived_from_the_latest_snapshot() {
    let mut app = browser_panel();
    let event = Event::Activate(BrowserField::RestoreTabs);
    assert!(app.update(event.clone()).is_empty());
    for enabled in [false, true] {
        app.update(Event::BrowserStatus(Some(Status {
            restore_tabs: enabled,
            ..Default::default()
        })));
        assert_eq!(
            app.update(event.clone()),
            [Effect::Apply(Request::SetRestoreTabs(!enabled))]
        );
    }
}

#[test]
fn only_declared_fields_are_shown_and_the_app_converts_edits_to_typed_values() {
    let mut app = create();
    app.update(Event::Register(vec![
        Preferences {
            owner: Application::Editor,
            name: "app-settings-name",
            fields: &[Field::CursorDelay],
        },
        Preferences {
            owner: Application::FileExplorer,
            name: "app-settings-name",
            fields: &[Field::ShowHidden, Field::SortField],
        },
    ]));
    RESOURCES
        .with_language("en-US", || {
            let page = app.page();
            assert_eq!(page.applications[0].owner, Application::FileExplorer);
            let groups = page
                .sections
                .groups(Section::Explorer(ExplorerConfig::default()), true);
            let fields: Vec<_> = groups
                .iter()
                .flat_map(|group| &group.items)
                .map(|item| item.field)
                .collect();
            assert_eq!(
                fields,
                [Field::ShowHidden, Field::SortField, Field::RestoreDefaults]
            );
            assert_eq!(groups[1].items[0].value, "Name");
            let Some(Value::Explorer(explorer)) = page
                .sections
                .change(Field::SortField, Value::Explorer(ExplorerConfig::default()))
            else {
                panic!()
            };
            assert_eq!(explorer.sort_field, ExplorerSortField::Type);
            assert_eq!(
                page.sections.picker(Field::Language),
                Some(Picker::Language)
            );
            assert_eq!(
                page.sections.change(
                    Field::MotionPreference,
                    Value::Motion(MotionPreference::Full)
                ),
                Some(Value::Motion(MotionPreference::Reduced))
            );
            assert!(
                page.sections
                    .change(Field::BorderColor, Value::Flag(true))
                    .is_none()
            );
        })
        .unwrap();
}

#[test]
fn read_only_settings_and_unavailable_devices_explain_which_actions_are_blocked() {
    let app = create();
    RESOURCES
        .with_language("en-US", || {
            let page = app.page();
            let sections = page.sections;
            let groups = sections.groups(
                Section::Device {
                    device: Device::Wifi,
                    unavailable: "offline".into(),
                },
                true,
            );
            assert!(!groups.is_empty());
            assert!(groups.iter().flat_map(|g| &g.items).all(|item| {
                !item.enabled && item.unavailable_reason.as_deref() == Some("offline")
            }));
            let groups = sections.groups(
                Section::RegionTime {
                    language: "English".into(),
                    system_zone: false,
                    zone: Some("UTC".into()),
                    zone_unavailable: None,
                    weather: None,
                    sync: TimeSync::Local {
                        network: false,
                        server: None,
                    },
                },
                false,
            );
            assert!(
                groups
                    .iter()
                    .flat_map(|g| &g.items)
                    .all(|item| !item.enabled)
            );
            let groups = sections.groups(Section::Reset, false);
            assert_eq!(groups[0].items.len(), 2);
            assert!(groups[0].items.iter().all(|item| !item.enabled));
        })
        .unwrap();
}

#[test]
fn update_actions_follow_the_selected_build_permissions_and_progress() {
    let app = create();
    RESOURCES
        .with_language("en-US", || {
            let page = app.page();
            let mut build = Build {
                channel: Channel::Beta,
                version: "1.0",
                revision: Some("aaaaaaaa"),
                remote: Some(RemoteBuild {
                    branch: "main",
                    revision: "aaaaaaaa",
                    version: None,
                    identical: true,
                    behind: false,
                }),
                selected: Some("aaaaaaaa"),
                confirmed: None,
                dirty: false,
                busy: false,
                supported: true,
                admin: true,
            };
            assert!(!page.sections.update_available(&build));
            build.selected = Some("bbbbbbbb");
            build.confirmed = build.selected;
            let update = page.sections.update(&build);
            assert!(update.action.unwrap().enabled);
            assert!(update.confirmation.unwrap().message.contains("bbbbbbbb"));
            build.busy = true;
            assert!(!page.sections.update(&build).action.unwrap().enabled);
            build.busy = false;
            build.admin = false;
            assert!(!page.sections.update(&build).action.unwrap().enabled);
        })
        .unwrap();
}

#[test]
fn a_removed_action_or_a_detached_browser_cannot_reuse_an_old_confirmation() {
    let mut app = browser_panel();
    app.update(Event::BrowserStatus(Some(Status::default())));
    assert!(app.update(Event::Activate(BrowserField::Check)).is_empty());
    let effects = app.update(Event::Activate(BrowserField::ClearSites));
    let [Effect::Confirm { id, .. }] = effects.as_slice() else {
        panic!()
    };
    app.update(Event::BrowserStatus(None));
    app.update(Event::BrowserStatus(Some(Status::default())));
    assert!(app.update(Event::Confirm(*id)).is_empty());
    app.update(Event::Register(vec![]));
    assert!(
        app.update(Event::Activate(BrowserField::DeleteData))
            .is_empty()
    );
}

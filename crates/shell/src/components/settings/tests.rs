use super::{RESOURCES, create};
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
    for (language, search, install, update, reinstall, cancel) in [
        (
            "en-US",
            "Search engine",
            "Download and install",
            "Update",
            "Reinstall",
            "Cancel",
        ),
        (
            "zh-CN",
            "搜索引擎",
            "下载并安装",
            "更新",
            "重新安装",
            "取消",
        ),
    ] {
        RESOURCES
            .with_language(language, || {
                let mut status = Status::default();
                status.engine.available = Some("1.2.3".into());
                app.update(Event::BrowserStatus(Some(status.clone())));
                let settings = app.page();
                let search_row = settings
                    .groups
                    .iter()
                    .flat_map(|group| &group.items)
                    .find(|item| item.field == Field::Browser(BrowserField::SearchEngine))
                    .unwrap();
                assert_eq!(search_row.label, search);
                assert_eq!(
                    super::browser::search_engine_label().render_current(),
                    search
                );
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
        let restore = &app.page().groups[0].items[1];
        assert_eq!(restore.checked, Some(enabled));
        assert!(restore.value.is_empty());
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
            assert!(groups[0].items[0].value.is_empty());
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
fn unsupported_devices_never_report_invented_values_or_allow_actions() {
    let app = create();
    for (language, linux_reason, other_reason) in [
        (
            "en-US",
            "This feature is not available yet.",
            "This feature is not supported on this platform yet.",
        ),
        ("zh-CN", "此功能暂不可用", "当前平台暂不支持此功能"),
    ] {
        RESOURCES
            .with_language(language, || {
                for (linux, reason) in [(true, linux_reason), (false, other_reason)] {
                    for device in [
                        Device::Sound,
                        Device::Display,
                        Device::Wifi,
                        Device::Bluetooth,
                    ] {
                        let groups = app
                            .page()
                            .sections
                            .groups(Section::Device { device, linux }, true);
                        assert!(!groups.is_empty());
                        for item in groups.iter().flat_map(|group| &group.items) {
                            assert!(!item.enabled);
                            assert_eq!(item.checked, None);
                            assert_eq!(item.unavailable_reason.as_deref(), Some(reason));
                        }
                    }
                }
            })
            .unwrap();
    }
}

#[test]
fn read_only_settings_explain_which_actions_are_blocked() {
    let app = create();
    RESOURCES
        .with_language("en-US", || {
            let page = app.page();
            let sections = page.sections;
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
            let groups = sections.groups(Section::Reset { show_example: true }, false);
            assert_eq!(groups[0].items.len(), 2);
            assert_eq!(groups[1].items[0].field, Field::ShowExample);
            assert_eq!(groups[1].items[0].checked, Some(true));
            assert!(
                groups
                    .iter()
                    .flat_map(|g| &g.items)
                    .all(|item| !item.enabled)
            );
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
                git_tree: None,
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

#[test]
fn storage_alerts_keep_the_critical_limit_below_or_equal_to_the_low_limit() {
    let app = create();
    let sections = app.page().sections;
    let current = Thresholds {
        low: 10,
        critical: 5,
    };
    for field in [Field::SystemLowAvailable, Field::SystemLowPercentage] {
        assert_eq!(
            sections.thresholds(field, current, 3),
            Some(Thresholds {
                low: 3,
                critical: 3
            })
        );
    }
    for field in [
        Field::SystemCriticalAvailable,
        Field::SystemCriticalPercentage,
    ] {
        assert_eq!(
            sections.thresholds(field, current, 20),
            Some(Thresholds {
                low: 10,
                critical: 10
            })
        );
        assert_eq!(
            sections.thresholds(field, current, 3),
            Some(Thresholds {
                low: 10,
                critical: 3
            })
        );
    }
    assert_eq!(
        sections.thresholds(Field::AnimationSpeed, current, 50),
        None
    );
}

#[test]
fn animation_edits_are_checked_together_and_report_the_first_invalid_phase() {
    let app = create();
    let sections = app.page().sections;
    let times = [[1, 2, 3], [4, 5, 6], [7, 8, 2000]];
    for (language, first, last) in [("en-US", "Page", "Deceleration"), ("zh-CN", "页面", "减速")]
    {
        RESOURCES
            .with_language(language, || {
                let form = sections.animation(true, times);
                assert!(form.phases[0].label.contains(first));
                assert!(form.phases[8].label.contains(last));
                assert!(form.phases.iter().all(|item| item.enabled));
                assert!(
                    sections
                        .animation(false, times)
                        .phases
                        .iter()
                        .all(|item| !item.enabled)
                );
                for (index, field) in form.phases.iter().enumerate() {
                    assert_eq!(sections.phase_index(field.field), Some(index));
                }
                let mut inputs = std::array::from_fn(|index| form.phases[index].value.as_str());
                assert_eq!(sections.animation_values(inputs, 1, 2000).unwrap(), times);
                inputs[6] = "2001";
                inputs[4] = "invalid";
                let (index, error) = sections.animation_values(inputs, 1, 2000).unwrap_err();
                assert_eq!(index, 4);
                assert!(!error.render_current().contains("[app-settings-"));
                assert!(sections.number("0", 1, 2000).is_err());
                assert!(sections.number("2001", 1, 2000).is_err());
            })
            .unwrap();
    }
}

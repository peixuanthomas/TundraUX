use super::*;
use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use ui::{
    HomeViewModel, LauncherItemViewModel, LauncherViewMode, LauncherViewModel, launcher_layout,
};

fn ordinary_apps() -> impl Iterator<Item = launch_service::BuiltInApplicationDescriptor> {
    catalog()
        .filter(|app| !app.entry.is_layer())
        .map(|app| app.descriptor)
}

#[test]
fn every_entry_has_a_unique_stable_id_and_bilingual_title_and_description() {
    let mut english = i18n::LanguageSnapshot::embedded(1);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    let mut chinese = i18n::LanguageSnapshot::load(&root, "zh-CN", 2)
        .unwrap()
        .snapshot;
    for snapshot in [&mut english, &mut chinese] {
        add_resources(snapshot).unwrap();
    }
    let mut ids = std::collections::HashSet::new();
    assert_eq!(APPLICATIONS.len(), 17);
    assert_eq!(COMPONENTS.len(), 9);
    assert_eq!(catalog().count(), 26);
    assert_eq!(ordinary_apps().count(), 23);
    for app in catalog() {
        let d = app.descriptor;
        assert!(ids.insert(d.id));
        assert_eq!(find(d.id).unwrap().entry, app.entry);
        assert_eq!(
            find(d.id.strip_prefix("builtin.").unwrap()).unwrap().entry,
            app.entry
        );
        for msg in [
            d.localized_name(),
            d.localized_description(),
            d.localized_type_label(),
        ] {
            for snapshot in [&english, &chinese] {
                let text = snapshot.render_text(&msg);
                assert!(
                    !text.is_empty() && !text.starts_with('[') && !text.starts_with("app-"),
                    "{}: {text}",
                    d.id
                );
            }
        }
        let (en, zh) = if app.entry.is_component() {
            ("System component", "系统组件")
        } else {
            ("Built-in application", "内置应用")
        };
        assert_eq!(english.render_text(&d.localized_type_label()), en);
        assert_eq!(chinese.render_text(&d.localized_type_label()), zh);
        assert_ne!(
            english.render_text(&d.localized_description()),
            chinese.render_text(&d.localized_description()),
            "{}",
            d.id
        );
    }
    assert_eq!(
        find("builtin.music-next").unwrap().descriptor.id,
        "builtin.music"
    );
    assert_eq!(
        find("builtin.packages-next").unwrap().descriptor.id,
        "builtin.packages"
    );
}

#[test]
fn management_logs_and_scripts_keep_platform_visibility_and_distinct_entry_points() {
    for id in [
        "builtin.services",
        "builtin.processes",
        "builtin.packages",
        "builtin.network",
        "builtin.disks",
        "builtin.firewall",
        "builtin.ssh",
        "builtin.backups",
        "builtin.scheduled-tasks",
        "builtin.logs",
        "builtin.script-editor",
    ] {
        let application = ordinary_apps()
            .find(|item| item.id == id)
            .expect("built-in application");
        assert!(!application.admin_only);
        assert!(!application.description.is_empty());
        assert_eq!(
            application.available_on_platform(PlatformKind::Windows),
            matches!(id, "builtin.logs" | "builtin.packages")
        );
        assert_eq!(
            application.available_on_platform(PlatformKind::Macos),
            matches!(id, "builtin.logs" | "builtin.packages")
        );
        assert!(application.available_on_platform(PlatformKind::Linux));
    }
}

#[test]
fn user_management_is_a_linux_home_application() {
    let users = ordinary_apps()
        .find(|item| item.id == "builtin.users")
        .expect("user management entry");
    assert!(!users.admin_only);
    for platform in [
        PlatformKind::Linux,
        PlatformKind::Windows,
        PlatformKind::Macos,
    ] {
        assert_eq!(
            users.available_on_platform(platform),
            platform == PlatformKind::Linux
        );
    }
}

fn builtin_item(entry: launch_service::BuiltInApplicationDescriptor) -> LauncherItemViewModel {
    LauncherItemViewModel {
        source: ui::LauncherItemSource::BuiltIn,
        capabilities: ui::LauncherItemCapabilities::BUILT_IN,
        ..LauncherItemViewModel::new(
            entry.id,
            entry.localized_name().render_current(),
            entry.localized_description().render_current(),
            entry.localized_type_label().render_current(),
            ui::LauncherItemStatus::Ready,
        )
    }
}

#[test]
fn home_and_launcher_share_built_in_application_artwork_and_images() {
    let assets = ui::RuntimeAsciiAssets::load_default().unwrap();
    let home = HomeViewModel::user_with_icon_assets("User", "Now", Vec::new(), assets.clone());
    let items = ordinary_apps().map(builtin_item).collect();
    let launcher = ui::LauncherViewModel::from_parts(
        items,
        None,
        ui::LauncherViewMode::LargeIcons,
        false,
        Vec::new(),
        assets,
    );
    for item in &launcher.items {
        let key = match item.id.as_str() {
            "builtin.system-status" => "system_status",
            id => id.strip_prefix("builtin.").unwrap(),
        };
        let application_key = match item.id.as_str() {
            "builtin.script-editor" => "builtin.editor",
            id => id,
        };
        let icon = home.home_icon_for_label(key).unwrap();
        assert_eq!(icon.key(), application_key);
        assert!(
            std::ptr::eq(icon, launcher.item_icon(item).unwrap()),
            "{key}"
        );
        assert_eq!(
            home.home_icon_image_path_for_label(key),
            launcher.item_graphic_path(item),
            "Home image path {key}"
        );
        assert_eq!(
            Some(home.home_icon_image_bytes_for_label(key).unwrap()),
            launcher.item_graphic_bytes(item),
            "Home image bytes {key}"
        );
    }
}

#[test]
fn built_in_launcher_tiles_render_theme_art_and_supply_terminal_images() {
    let items = ordinary_apps().map(builtin_item).collect();
    let model = LauncherViewModel::from_parts(
        items,
        Some(0),
        LauncherViewMode::LargeIcons,
        false,
        Vec::new(),
        ui::RuntimeAsciiAssets::load_default().unwrap(),
    );
    let area = Rect::new(0, 0, 140, 40);
    let layout = launcher_layout(area, &model);
    assert_eq!(layout.items.len(), model.items.len());
    let mut terminal = Terminal::new(TestBackend::new(area.width, area.height)).unwrap();
    let context = ui::RenderContext::default();
    terminal
        .draw(|frame| ui::render_launcher_content(frame, area, &model, &context, None))
        .unwrap();

    let graphics = ui::TerminalGraphicsProbe::from_terminal_capabilities(
        ui::EditorGraphicsProtocol::Iterm2,
        8,
        16,
        false,
        false,
    );
    let picker = graphics.picker().unwrap();
    let buffer = terminal.backend().buffer();
    for tile in &layout.items {
        let item = &model.items[tile.index];
        let icon = model.item_icon(item).unwrap();
        assert_ne!(Some(icon), model.default_app_icon(), "{}", item.id);
        for (y, line) in (tile.icon_area.y..tile.icon_area.bottom()).zip(icon.lines()) {
            let painted: String = (tile.icon_area.x..tile.icon_area.right())
                .map(|x| buffer[(x, y)].symbol())
                .collect();
            assert_eq!(painted.trim(), line.trim(), "{}", item.id);
        }
        let bytes = model
            .item_graphic_bytes(item)
            .unwrap_or_else(|| panic!("missing image for {}", item.id));
        picker
            .prepare_bytes(bytes, tile.icon_area)
            .unwrap_or_else(|error| panic!("invalid image for {}: {error}", item.id));
    }
}

#[test]
fn app_help_uses_only_its_own_resources_in_both_languages() {
    use tundra_sdk::help::Section;
    for app in catalog() {
        if matches!(
            app.entry.registration().map(|app| app.factory),
            Some(Factory::List(_) | Factory::Player(_) | Factory::Video(_))
        ) {
            assert!(app.help.is_none());
            continue;
        }
        let create = app.help.expect("built-in help");
        for language in ["en-US", "zh-CN"] {
            app.resources
                .with_language(language, || {
                    let check = |text: &tundra_sdk::Text| {
                        let value = text.render_current();
                        assert!(
                            !value.is_empty()
                                && !value.starts_with('[')
                                && !value.starts_with("app-"),
                            "{}: {value}",
                            app.descriptor.id
                        );
                    };
                    let help = create();
                    check(&help.title);
                    assert!(!help.sections.is_empty());
                    for section in &help.sections {
                        if let Section::Group { title, rows } = section {
                            check(title);
                            assert!(!rows.is_empty());
                            for row in rows {
                                if matches!(row.keys, tundra_sdk::Text::Message(_)) {
                                    check(&row.keys);
                                }
                                check(&row.description);
                            }
                        }
                    }
                    let model = ui::PageHelpViewModel::application(help);
                    let rows: Vec<_> = model
                        .sections
                        .iter()
                        .flat_map(|section| &section.rows)
                        .collect();
                    match app.entry {
                        Entry::Management(ManagementKind::Services) => {
                            assert!(rows.iter().any(|r| r.keys == "A / X / T"))
                        }
                        Entry::Management(ManagementKind::Processes) => {
                            assert!(rows.iter().any(|r| r.keys == "P / C"))
                        }
                        Entry::Browser => {
                            assert!(rows.iter().any(|r| r.keys == "Ctrl+L"))
                        }
                        _ => {}
                    }
                })
                .unwrap();
        }
    }
}

#[test]
fn direct_template_ids_are_stable_on_the_wire_and_reject_unknown_entries() {
    for registered in catalog() {
        let entry = registered.entry;
        if !entry.is_plain_launch() {
            assert!(serde_json::to_value(entry).is_err());
            assert!(serde_json::from_value::<Entry>(serde_json::json!(entry.id())).is_err());
            continue;
        }
        let value = serde_json::to_value(entry).unwrap();
        assert_eq!(value.as_str(), Some(entry.id()));
        assert_eq!(serde_json::from_value::<Entry>(value).unwrap(), entry);
    }
    assert!(serde_json::from_str::<Entry>(r#""unregistered""#).is_err());
}

#[test]
fn shortcut_lookup_uses_app_keys_without_caching_translated_labels() {
    use crate::{InputKey, InputModifiers, KeyInput};
    use ui::components::AppShortcut;

    assert_eq!(
        KeyInput::new(InputKey::Space).shortcut(),
        KeyInput::new(InputKey::Char(' ')).shortcut()
    );
    let ctrl_s = KeyInput::with_modifiers(InputKey::Char('S'), InputModifiers::CTRL);
    assert_eq!(ctrl_s.shortcut(), Some(Key::Ctrl('s')));
    assert_eq!(ctrl_s.released().shortcut(), None);
    let modified =
        KeyInput::with_modifiers(InputKey::Char('X'), InputModifiers::new(true, true, false));
    assert_eq!(modified.shortcut(), None);
    assert_eq!(
        KeyInput::from_label("F5").shortcut(),
        Some(Key::function(5))
    );
    assert_eq!(
        KeyInput::with_modifiers(InputKey::Enter, InputModifiers::SHIFT).shortcut(),
        Some(Key::ShiftEnter)
    );

    for registered in catalog() {
        let Some(help) = registered.help else {
            continue;
        };
        for binding in help().bindings() {
            assert!(!binding.id.is_empty());
            assert!(!binding.keys.is_empty());
            for key in binding.keys {
                assert!(
                    registered.entry.commands(key).any(|id| id == binding.id),
                    "{} {}",
                    registered.descriptor.id,
                    key.label()
                );
            }
        }
    }
}

#[test]
fn application_services_follow_the_registration() {
    for app in catalog() {
        let entry = app.entry;
        assert_eq!(
            entry.needs(HostService::Playback),
            matches!(
                entry.registration().map(|app| app.factory),
                Some(Factory::Player(_) | Factory::Video(_))
            )
        );
        if entry.needs(HostService::Script) {
            assert!(entry.needs(HostService::Document));
        }
        if entry.needs(HostService::Web) || entry.needs(HostService::Playback) {
            assert!(entry.single_instance());
        }
        assert_eq!(
            app.services.contains(&HostService::LauncherCommands),
            entry.needs(HostService::LauncherCommands)
        );
    }
}

#[test]
fn a_template_cannot_launch_without_its_required_service() {
    for app in &APPLICATIONS {
        let platform = app
            .metadata
            .descriptor
            .platforms
            .iter()
            .copied()
            .find(|&platform| app.available_on(platform, true))
            .unwrap_or_else(|| panic!("no supported platform for {}", app.metadata.key()));
        if matches!(app.factory, Factory::Terminal(_)) {
            assert!(!app.available_on(platform, false));
        }
        if matches!(app.factory, Factory::List(_))
            || matches!(app.metadata.entry, Entry::Management(_))
        {
            continue;
        }
        let mut missing = app.clone();
        missing.metadata.services = &[];
        assert!(
            !missing.available_on(platform, true),
            "{}",
            app.metadata.key()
        );
    }
}

#[test]
fn an_additional_table_cannot_expand_a_service_beyond_its_supported_platforms() {
    let mut app = Entry::Management(ManagementKind::Services)
        .registered()
        .clone();
    // Emulate a plain registration on all platforms, with a Linux-only service.
    app.metadata.entry = Entry::Clock;
    app.metadata.descriptor.platforms = ALL;
    assert!(!app.available_on(PlatformKind::Linux, true));
    app.metadata.services = &[HostService::Management(ManagementKind::Services)];
    assert!(app.available_on(PlatformKind::Linux, true));
    assert!(!app.available_on(PlatformKind::Macos, true));
    app.metadata.services = &[HostService::Management(ManagementKind::SystemSettings)];
    assert!(!app.available_on(PlatformKind::Linux, true));
}

#[test]
fn debug_switch_only_adds_example_to_the_available_applications() {
    let mut launcher = storage::LauncherConfig::default();
    let entries = |config: &storage::LauncherConfig| {
        available(PlatformKind::Macos, false, config)
            .map(|item| item.entry)
            .collect::<Vec<_>>()
    };
    let original = entries(&launcher);
    assert!(!original.contains(&Entry::Example));
    launcher.show_example = true;
    let mut enabled = entries(&launcher);
    assert_eq!(enabled.pop(), Some(Entry::Example));
    assert_eq!(enabled, original);
    assert!(Entry::Example.registered().metadata.services.is_empty());
    launcher.show_example = false;
    assert_eq!(entries(&launcher), original);
}

#[test]
fn default_launcher_order_interleaves_components_and_independent_apps() {
    let first = available(PlatformKind::Linux, true, &Default::default())
        .take(10)
        .map(Metadata::key)
        .collect::<Vec<_>>();
    assert_eq!(
        first,
        [
            "command-line",
            "editor",
            "script-editor",
            "explorer",
            "settings",
            "system-status",
            "music",
            "video",
            "browser",
            "clock"
        ]
    );
    assert_eq!(
        available(PlatformKind::Macos, false, &Default::default())
            .next()
            .unwrap()
            .entry,
        Entry::Editor
    );
}

#[test]
fn shell_components_keep_their_catalog_entries_without_an_application_factory() {
    for entry in [
        Entry::Home,
        Entry::Setup,
        Entry::Launcher,
        Entry::Explorer,
        Entry::Editor,
        Entry::ScriptEditor,
        Entry::Browser,
        Entry::Clock,
        Entry::Settings,
    ] {
        assert!(entry.is_component(), "{entry:?}");
        assert!(entry.registration().is_none(), "{entry:?}");
        assert_eq!(find(entry.id()).unwrap().entry, entry);
    }
    for app in &APPLICATIONS {
        assert!(!app.metadata.entry.is_component());
        assert!(app.metadata.entry.registration().is_some());
    }
}

#[test]
fn shell_components_start_and_close_without_an_application_host() {
    use tundra_sdk::{App, Close};

    fn check<T: tundra_sdk::Template>(mut component: Instance<T>, close: Close) {
        component.start(Launch::default());
        let _ = component.page();
        assert_eq!(component.request_close(), close);
    }

    check(home::create(), Close::Allow);
    check(setup::create(), Close::Cancel);
    check(launcher::create(), Close::Allow);
    check(explorer::create(), Close::Allow);
    check(editor::create(), Close::Allow);
    check(script_editor::create(), Close::Allow);
    check(browser::create(), Close::Allow);
    check(clock::create(), Close::Allow);
    check(settings::create(), Close::Allow);
}

#[test]
fn every_factory_supports_a_display_independent_lifecycle() {
    for app in &APPLICATIONS {
        let expected = match app.metadata.entry {
            Entry::CommandLine => tundra_sdk::Close::Wait,
            _ => tundra_sdk::Close::Allow,
        };
        assert_eq!(
            app.factory.check_lifecycle(),
            expected,
            "{}",
            app.metadata.key()
        );
    }
}

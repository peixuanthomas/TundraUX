use super::*;
use std::path::Path;

struct Fixture {
    root: PathBuf,
    state: ShellSession,
    storage: StorageManager,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Some(parent) = self.storage.layout().config_path.parent() {
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
fn copy_tree(source: &Path, destination: &Path) {
    std::fs::create_dir_all(destination).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = destination.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
fn fixture() -> Fixture {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "tux-language-session-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let assets = root.join("assets");
    let (store, _) = ui::AsciiAssetStore::load_default_with_root_and_recovery(&assets).unwrap();
    copy_tree(
        &Path::new(ascii_assets::CANONICAL_ASSETS_DIR).join("locales"),
        &assets.join("locales"),
    );
    let paths = platform::build_linux_app_paths(
        root.join("config"),
        root.join("data"),
        root.join("cache"),
        root.join("state"),
        root.join("temp"),
    )
    .unwrap();
    let storage = StorageManager::open(paths).unwrap().manager;
    let mut startup = ShellStartupState::clean(
        PlatformKind::Linux,
        PlatformCapabilities::native_supported(),
    );
    startup.storage_manager = Some(storage.clone());
    let mut state = ShellSession::new_with_startup_and_assets(
        ShellLaunchConfig::default(),
        (120, 40),
        startup,
        ui::RuntimeAsciiAssets::from_store(store),
    );
    state.app.dispatch_at(
        crate::host_state::SessionCommand::SetAuthSession(Some(AuthSession {
            source: identity::IdentitySource::SystemCurrentProcess,
            session_id: "language-test".into(),
            user_id: "language-admin".into(),
            username: "admin".into(),
            role: UserRole::Admin,
            started_at_epoch_ms: 1,
        })),
        Instant::now(),
    );
    Fixture {
        root,
        state,
        storage,
    }
}

#[test]
fn language_change_cancels_a_press_and_leaves_other_templates_alone() {
    let mut f = fixture();
    let state = &mut f.state;
    state.open_clock();
    let (_, layout) = state.clock_layout_at(Instant::now());
    let button = layout.new_button;
    let press = |kind| InputEvent::Mouse(MouseInput::new(button.x, button.y, kind));
    state.apply_input(press(ui::MouseEventKind::Down(PointerButton::Left)));
    assert!(state.interaction.button_capture.is_some());
    let dashboard = state.pages.system_status.clone();
    let settings = state.pages.settings.clone();
    let (catalog, loaded) = state.prepare_language("zh-CN").unwrap();
    state.publish_language(catalog, loaded);
    assert_eq!(state.language_code(), "zh-CN");
    assert!(state.interaction.button_capture.is_none());
    state.apply_input(press(ui::MouseEventKind::Up(PointerButton::Left)));
    assert!(state.pages.clock.clock_create_state.is_none());
    assert_eq!(state.pages.system_status, dashboard);
    assert_eq!(state.pages.settings, settings);
}

#[test]
fn clock_entry_capacity_measures_session_labels_and_restores_the_ambient_language() {
    let mut f = fixture();
    f.state.terminal_size = (108, 30);
    let english = f.state.language.clone();
    let chinese = Arc::new(
        i18n::LanguageSnapshotData {
            code: "zh-CN".into(),
            generation: 2,
            current: vec![
                "ui-clock-touch-new = N 新建一个闹钟或倒计时\nui-clock-touch-manage = M 管理已保存的提醒事项\n"
                    .into(),
            ],
            english: Vec::new(),
        }
        .restore_validated()
        .unwrap(),
    );
    f.state.language = chinese.clone();
    let _ambient = i18n::enter_snapshot(english.clone());
    let now = Instant::now();
    let bounds = Rect::new(0, 0, 108, 30);
    let main = match f.state.shell_layout_for(bounds) {
        ui::ShellLayout::Full { main, .. } | ui::ShellLayout::Compact(main) => main,
    };
    let model = f
        .state
        .to_clock_view_model_at(&f.state.app.snapshot().clock, now);
    let ambient = ui::clock_page_layout(main, &model);
    let localized = i18n::with_snapshot(&chinese, || ui::clock_page_layout(main, &model));
    assert!(localized.new_button.width > ambient.new_button.width);
    assert!(localized.entry_capacity < ambient.entry_capacity);
    assert_eq!(
        f.state.clock_layout_at(now).1.entry_capacity,
        localized.entry_capacity
    );
    assert!(Arc::ptr_eq(&i18n::current_snapshot(), &english));
}

#[test]
fn same_language_selection_reloads_disk_and_keeps_retained_messages() {
    let mut f = fixture();
    f.state.window_owner =
        window_launch::WindowOwner::App(window_launch::WindowApplication::Settings);
    f.state
        .save_region_picker_value(Some("zh-Hans".into()), None);
    assert_eq!(f.state.language_code(), "zh-CN");
    assert_eq!(f.storage.load_config().unwrap().language, "zh-CN");
    let generation = f.state.language.generation();
    let message = i18n::msg!("resources-recovery-ok");
    assert_eq!(f.state.language.render(&message), "确定");
    let path = f.root.join("assets/locales/zh-CN/recovery/startup.ftl");
    let original = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        original.replace(
            "resources-recovery-ok = 确定",
            "resources-recovery-ok = 重载成功",
        ),
    )
    .unwrap();
    f.state.save_region_picker_value(Some("zh-CN".into()), None);
    assert!(f.state.language.generation() > generation);
    assert_eq!(f.state.language.render(&message), "重载成功");
    assert_eq!(f.state.window_language_reloaded.as_deref(), Some("zh-CN"));
    let exported = f.state.export_window_language().unwrap();
    assert!(PreparedLanguage::restore_from_shell(exported.clone(), "en-US").is_none());
    let restored = PreparedLanguage::restore_from_shell(exported, "zh-Hans").unwrap();
    assert_eq!(
        restored.snapshot.generation(),
        f.state.language.generation()
    );
    assert_eq!(restored.snapshot.render(&message), "重载成功");
    assert_eq!(
        restored.catalog.options(),
        f.state.language_catalog.options()
    );
}

#[test]
fn failed_reload_preserves_snapshot_configuration_and_setup_selection() {
    let mut f = fixture();
    f.state.save_region_picker_value(Some("zh-CN".into()), None);
    f.state.configure_setup();
    f.state
        .pages
        .setup
        .update(tundra_sdk::wizard::Event::LanguageChanged("zh-CN".into()));
    let snapshot = f.state.language.clone();
    let config = std::fs::read(&f.storage.layout().config_path).unwrap();
    std::fs::write(
        f.root.join("assets/locales/zh-CN/custom.ftl"),
        "broken = {\n",
    )
    .unwrap();
    f.state.save_region_picker_value(Some("zh-CN".into()), None);
    assert!(Arc::ptr_eq(&snapshot, &f.state.language));
    assert_eq!(
        std::fs::read(&f.storage.layout().config_path).unwrap(),
        config
    );
    assert_eq!(f.state.pages.setup.model().language, "zh-CN");
    assert!(
        f.state
            .app
            .notification_center()
            .alert_message_for_key("shell.language-reload")
            .is_some()
    );
}

#[test]
fn reloading_discovers_new_language_metadata_without_loading_it_during_render() {
    let mut f = fixture();
    let directory = f.root.join("assets/locales/fr-FR");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("manifest.toml"),
        "format_version = 1\ncode = \"fr-FR\"\nnative_name = \"Français\"\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("messages.ftl"),
        "resources-recovery-ok = D’accord\n",
    )
    .unwrap();
    assert!(
        !f.state
            .language_options()
            .iter()
            .any(|option| option.code == "fr-FR")
    );
    f.state.save_region_picker_value(Some("en-US".into()), None);
    assert!(
        f.state
            .language_options()
            .iter()
            .any(|option| option.code == "fr-FR")
    );
    f.state.save_region_picker_value(Some("fr-FR".into()), None);
    std::fs::remove_dir_all(f.root.join("assets/locales")).unwrap();
    assert_eq!(
        f.state
            .language
            .render(&i18n::msg!("resources-recovery-ok")),
        "D’accord"
    );
    assert_eq!(
        f.state
            .language
            .render(&i18n::msg!("resources-recovery-title")),
        "Resource recovery"
    );
}

#[test]
fn recovery_summary_is_updated_in_place_and_distinguishes_fallback() {
    let mut f = fixture();
    f.state.repaired_resource_paths.push("assets/a".into());
    f.state.show_resource_recovery_report();
    let id = f.state.app.notification_center().active_modal_id();
    f.state.fallback_resource_paths.push("assets/b".into());
    f.state.show_resource_recovery_report();
    assert_eq!(f.state.app.notification_center().active_modal_id(), id);
    let modal = f.state.app.notification_center().active_modal().unwrap();
    assert_eq!(modal.actions.len(), 2);
    assert_eq!(modal.actions[0].id, "repair-restart");
    assert_eq!(modal.actions[1].id, "exit");
    assert!(
        f.state
            .language
            .render_text(&modal.message)
            .contains("Built-in resources are active")
    );
    assert_eq!(f.state.app.notification_center().queued_modal_count(), 0);
}

#[test]
fn configuration_write_failure_does_not_publish_valid_candidate() {
    let mut f = fixture();
    let before = f.state.language.clone();
    let disk = std::fs::read(&f.storage.layout().config_path).unwrap();
    let mut attempted = false;
    f.state
        .save_region_picker_value_with(Some("zh-CN".into()), None, |_, storage, candidate| {
            attempted = true;
            assert_eq!(candidate.language, "zh-CN");
            Err(storage::StorageError::Io {
                operation: "write test configuration",
                path: storage.layout().config_path.clone(),
                message: "injected persistence failure".into(),
            })
        });
    assert!(attempted);
    assert!(Arc::ptr_eq(&before, &f.state.language));
    assert_eq!(
        std::fs::read(&f.storage.layout().config_path).unwrap(),
        disk
    );
    assert_eq!(f.storage.load_config().unwrap().language, "en-US");
}

#[test]
fn resource_repair_action_restores_chinese_and_graphics_then_requests_restart() {
    let mut f = fixture();
    let chinese = f.root.join("assets/locales/zh-CN/recovery/startup.ftl");
    let image = f
        .root
        .join("assets/themes/default/app_icons/system_status.png");
    std::fs::write(&chinese, "broken = {\n").unwrap();
    std::fs::remove_file(&image).unwrap();
    f.state
        .fallback_resource_paths
        .push(chinese.display().to_string());
    f.state.show_resource_recovery_report();
    assert_eq!(
        f.state.apply_input(InputEvent::key(InputKey::Enter)),
        ShellAction::Exit
    );
    assert!(f.state.restart_requested);
    assert!(image.is_file());
    assert!(
        std::fs::read_to_string(chinese)
            .unwrap()
            .contains("resources-recovery-title = 资源恢复")
    );
}

#[test]
fn repaired_unreadable_chinese_file_is_not_reported_as_fallback() {
    let mut f = fixture();
    let path = f.root.join("assets/locales/zh-CN/recovery/startup.ftl");
    std::fs::write(&path, [0xff, 0xfe]).unwrap();
    f.state.save_region_picker_value(Some("zh-CN".into()), None);
    assert_eq!(f.state.language_code(), "zh-CN");
    assert!(
        f.state
            .repaired_resource_paths
            .iter()
            .any(|repaired| Path::new(repaired) == path)
    );
    assert!(f.state.fallback_resource_paths.is_empty());
    let modal = f.state.app.notification_center().active_modal().unwrap();
    assert_eq!(
        f.state.language.render_text(&modal.actions[0].label),
        "自动修复并重启"
    );
}

#[test]
fn failed_resource_repair_keeps_two_actions_and_exit_does_not_restart() {
    let mut f = fixture();
    let image = f
        .root
        .join("assets/themes/default/app_icons/system_status.png");
    std::fs::remove_file(&image).unwrap();
    std::fs::create_dir(&image).unwrap();
    f.state
        .fallback_resource_paths
        .push(image.display().to_string());
    f.state.show_resource_recovery_report();
    assert_eq!(
        f.state.apply_input(InputEvent::key(InputKey::Enter)),
        ShellAction::Redraw
    );
    assert!(!f.state.restart_requested);
    let modal = f.state.app.notification_center().active_modal().unwrap();
    assert_eq!(modal.actions.len(), 2);
    assert!(
        f.state
            .language
            .render_text(&modal.message)
            .contains("could not be repaired")
    );
    assert!(image.is_dir());
    assert_eq!(
        f.state.apply_input(InputEvent::key(InputKey::Escape)),
        ShellAction::Exit
    );
    assert!(!f.state.restart_requested);
}

#[test]
fn failed_resource_repair_can_retry_after_write_blocker_is_removed() {
    let mut f = fixture();
    let language_file = f.root.join("assets/locales/zh-CN/recovery/startup.ftl");
    std::fs::remove_file(&language_file).unwrap();
    std::fs::create_dir(&language_file).unwrap();
    f.state
        .fallback_resource_paths
        .push(language_file.display().to_string());
    f.state.show_resource_recovery_report();
    assert_eq!(
        f.state.apply_input(InputEvent::key(InputKey::Enter)),
        ShellAction::Redraw
    );
    assert!(!f.state.restart_requested);
    std::fs::remove_dir(&language_file).unwrap();
    assert_eq!(
        f.state.apply_input(InputEvent::key(InputKey::Enter)),
        ShellAction::Exit
    );
    assert!(f.state.restart_requested);
    assert!(language_file.is_file());
}

#[test]
fn healthy_reload_does_not_reopen_acknowledged_startup_recovery() {
    let mut f = fixture();
    f.state.repaired_resource_paths.push("old-repair".into());
    f.state.show_resource_recovery_report();
    f.state.app.dispatch_at(
        crate::host_state::SessionCommand::Notification(
            session_core::NotificationCommand::DismissModalByKey("shell.resource-recovery".into()),
        ),
        Instant::now(),
    );
    f.state.save_region_picker_value(Some("en-US".into()), None);
    assert!(f.state.app.notification_center().active_modal().is_none());
    assert!(f.state.repaired_resource_paths.is_empty());
}
#[test]
fn post_rename_persistence_failure_restores_previous_configuration() {
    let mut f = fixture();
    let before = f.state.language.clone();
    let config = f.storage.load_config().unwrap();
    f.state
        .save_region_picker_value_with(Some("zh-CN".into()), None, |_, storage, candidate| {
            storage.save_config(candidate).unwrap();
            Err(storage::StorageError::Io {
                operation: "sync parent after rename",
                path: storage.layout().config_path.clone(),
                message: "injected directory sync failure".into(),
            })
        });
    assert!(Arc::ptr_eq(&before, &f.state.language));
    assert_eq!(f.storage.load_config().unwrap(), config);
}
#[test]
fn discovered_language_rows_share_setup_render_and_mouse_geometry() {
    let mut f = fixture();
    let directory = f.root.join("assets/locales/fr-FR");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("manifest.toml"),
        "format_version = 1\ncode = \"fr-FR\"\nnative_name = \"Français\"\n",
    )
    .unwrap();
    std::fs::write(
        directory.join("messages.ftl"),
        "resources-recovery-ok = Oui\n",
    )
    .unwrap();
    f.state.save_region_picker_value(Some("en-US".into()), None);
    f.state
        .set_navigation_path(vec![ShellScreen::FirstRunSetup]);
    f.state.pages.setup.set_step("language-time");
    let _language = i18n::enter_snapshot(f.state.language.clone());
    f.state.pages.common.focused_component = ShellComponent::Wizard("SetupLanguage");
    f.state.refresh_hit_map();
    let count = f.state.language_options().len();
    assert_eq!(count, 3);
    let model = f.state.to_setup_view_model();
    let layout = ui::setup_layout(f.state.touch_main(), &model);
    let buttons = layout.options("SetupLanguage");
    assert_eq!(buttons.len(), count);
    for (index, button) in buttons.iter().enumerate() {
        assert!(!button.is_empty());
        let point = (button.x + button.width / 2, button.y);
        assert_eq!(
            f.state.hit_map.target_at(point),
            Some(ShellComponent::Wizard("SetupLanguage"))
        );
        assert_eq!(f.state.setup_language_index_at(point), Some(index));
    }
}

#[test]
fn switching_to_a_wrapped_setup_language_reveals_its_row() {
    let mut f = fixture();
    for suffix in 'A'..='X' {
        let code = format!("zz-X{suffix}");
        let directory = f.root.join("assets/locales").join(&code);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("manifest.toml"),
            format!("format_version = 1\ncode = \"{code}\"\nnative_name = \"Language {suffix}\"\n"),
        )
        .unwrap();
        std::fs::write(
            directory.join("messages.ftl"),
            format!("resources-recovery-ok = Localized {suffix}\n"),
        )
        .unwrap();
    }
    f.state.save_region_picker_value(Some("en-US".into()), None);
    f.state.terminal_size = (108, 20);
    f.state
        .set_navigation_path(vec![ShellScreen::FirstRunSetup]);
    f.state.refresh_hit_map();
    let _language = i18n::enter_snapshot(f.state.language.clone());
    let initial = f.state.to_setup_view_model();
    let last = initial.page.field("SetupLanguage").unwrap().choices.len() - 1;
    let layout = ui::setup_layout(f.state.touch_main(), &initial);
    assert!(layout.options("SetupLanguage")[last].is_empty());

    f.state.apply_input(InputEvent::from_key_label("Up"));

    let selected = f.state.to_setup_view_model();
    assert_eq!(
        selected
            .page
            .field("SetupLanguage")
            .unwrap()
            .selected_index()
            .unwrap(),
        last
    );
    assert_eq!(f.state.language.code(), "zz-XX");
    assert_eq!(
        f.state
            .language
            .render(&i18n::msg!("resources-recovery-ok")),
        "Localized X"
    );
    let _language = i18n::enter_snapshot(f.state.language.clone());
    let layout = ui::setup_layout(f.state.touch_main(), &selected);
    let option = layout.options("SetupLanguage")[last];
    assert!(!option.is_empty());
    assert_eq!(
        f.state.setup_language_index_at((option.x, option.y)),
        Some(last)
    );

    let scrolled = layout.viewport.offset;
    f.state.apply_input(InputEvent::mouse_scroll(
        ScrollDirection::Up,
        (option.x, option.y),
    ));
    let after_wheel = f.state.to_setup_view_model();
    assert_eq!(
        after_wheel
            .page
            .field("SetupLanguage")
            .unwrap()
            .selected_index()
            .unwrap(),
        last
    );
    assert_eq!(f.state.language.code(), "zz-XX");
    assert!(after_wheel.interaction.page_offset < scrolled);
    f.state.apply_input(InputEvent::Resize {
        width: 109,
        height: 20,
    });
    assert_eq!(
        f.state.to_setup_view_model().interaction.page_offset,
        after_wheel.interaction.page_offset
    );
}

#[test]
fn window_language_export_cache_tracks_reloads_and_cannot_be_mutated_by_a_caller() {
    let mut fixture = fixture();
    fixture
        .state
        .save_region_picker_value(Some("zh-CN".into()), None);
    let first = fixture.state.export_window_language().unwrap();
    assert!(Arc::ptr_eq(
        &first,
        &fixture.state.export_window_language().unwrap()
    ));
    let first_generation = PreparedLanguage::restore_from_shell(first, "zh-CN")
        .unwrap()
        .snapshot
        .generation();
    let path = fixture
        .root
        .join("assets/locales/zh-CN/recovery/startup.ftl");
    let original = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        original.replace(
            "resources-recovery-ok = 确定",
            "resources-recovery-ok = 缓存已刷新",
        ),
    )
    .unwrap();
    fixture
        .state
        .save_region_picker_value(Some("zh-CN".into()), None);
    let current = fixture.state.export_window_language().unwrap();
    let restored = PreparedLanguage::restore_from_shell(current.clone(), "zh-CN").unwrap();
    assert!(restored.snapshot.generation() > first_generation);
    assert_eq!(
        restored
            .snapshot
            .render(&i18n::msg!("resources-recovery-ok")),
        "缓存已刷新"
    );
    let mut modified = current.clone();
    Arc::make_mut(&mut modified)["snapshot"]["code"] = "invalid".into();
    assert_eq!(fixture.state.export_window_language().unwrap(), current);
    assert!(PreparedLanguage::restore_from_shell(modified, "zh-CN").is_none());
}

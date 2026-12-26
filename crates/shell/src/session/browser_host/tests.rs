use super::*;
use browser_runtime::{Download, Item, Kind, Page};
use std::fs;
use std::path::Path;
use std::thread;
use tundra_sdk::settings::BrowserField;

fn exercise(run: impl FnOnce(&AppWatchdog, &Path, Profile)) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap();
    let storage = StorageManager::open(platform::AppPaths::from_binary_dir(&path).unwrap())
        .unwrap()
        .manager;
    let profile = Profile {
        storage,
        user: "../reader/中文".into(),
    };
    let (runtime, process) =
        watchdog::WatchdogRuntime::start_isolated(watchdog::WatchdogConfig::new(
            path.join("reports"),
            path.join("fallback"),
            path.join("state"),
            "browser-tests",
            "test",
        ))
        .unwrap();
    let watchdog = process
        .register_app(watchdog::AppDescriptor::new(
            watchdog::AppId::from_static("browser-tests"),
            "Browser",
            "test",
            watchdog::AppCriticality::Optional,
        ))
        .unwrap();
    run(&watchdog, &path, profile);
    runtime.shutdown().unwrap();
}

#[track_caller]
fn settle(mut complete: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !complete() {
        assert!(Instant::now() < deadline, "browser host did not settle");
        thread::sleep(Duration::from_millis(10));
    }
}

fn settings_controls(page: &BrowserPageState) -> Vec<BrowserField> {
    let mut app = crate::components::settings::create();
    app.update(tundra_sdk::settings::Event::Register(
        crate::process_host::registry::preferences().collect(),
    ));
    app.update(tundra_sdk::settings::Event::BrowserStatus(Some(
        BrowserSettings {
            engine: engine_status(&page.view.engine),
            ..Default::default()
        },
    )));
    app.page()
        .groups
        .iter()
        .flat_map(|card| &card.items)
        .filter_map(|item| match item.field {
            ui::SettingsField::Browser(action) => Some(action),
            _ => None,
        })
        .collect()
}

fn item(id: u64, text: &str) -> Item {
    Item {
        id,
        kind: Kind::Input,
        text: text.into(),
        value: String::new(),
        url: String::new(),
        disabled: false,
    }
}

#[test]
fn browser_follows_saved_region_changes_without_reloading_the_page() {
    exercise(|watchdog, _, profile| {
        let mut host = BrowserHost::default();
        host.profile = Some(profile.clone());
        let mut state = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
        let auth = seed_system_profile(&profile.storage, "reader", Default::default());
        state.storage_manager = Some(profile.storage);
        state.app.dispatch_at(
            crate::host_state::SessionCommand::SetAuthSession(Some(auth)),
            Instant::now(),
        );
        state.open_browser(None);
        let mut poll = |state: &mut ShellSession| {
            host.poll(state, &platform::mock::UnsupportedPlatform, watchdog, false);
        };
        poll(&mut state);
        state.pages.browser.view.engine.running = true;

        state.save_region_picker_value(Some("zh-Hans".into()), None);
        poll(&mut state);
        state.save_region_picker_value(Some("zh-CN".into()), None);
        poll(&mut state);
        state.save_region_picker_value(None, Some("Asia/Tokyo".into()));
        poll(&mut state);
        state.save_region_picker_value(Some("en-US".into()), Some("invalid".into()));
        poll(&mut state);
        assert_eq!(
            state.pages.browser.commands,
            [
                Command::SetRegion(Region::new("zh-CN", "UTC")),
                Command::SetRegion(Region::new("zh-CN", "Asia/Tokyo")),
                Command::SetRegion(Region::new("en-US", "UTC")),
            ]
        );
    });
}

#[test]
fn browser_follows_the_effective_icons_until_the_user_selects_a_mode() {
    exercise(|watchdog, _, profile| {
        let mut host = BrowserHost::default();
        host.profile = Some(profile);
        host.checked = Some(Instant::now());
        let mut state = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
        state.open_browser(None);
        state.set_terminal_image_support(true);
        state.default_icon_display_mode = storage::IconDisplayMode::Image;
        let poll = |host: &mut BrowserHost, state: &mut ShellSession| {
            host.poll(state, &platform::mock::UnsupportedPlatform, watchdog, true);
            state.pages.browser.view.graphics()
        };
        assert!(state.graphical_icons_enabled());
        assert!(poll(&mut host, &mut state));
        state.pages.browser.view.graphics_override = Some(false);
        assert!(!poll(&mut host, &mut state));
        state.pages.browser.view.graphics_override = Some(true);
        state.default_icon_display_mode = storage::IconDisplayMode::Ascii;
        assert!(poll(&mut host, &mut state));
        state.set_terminal_image_support(false);
        assert!(!poll(&mut host, &mut state));
        state.set_terminal_image_support(true);
        assert!(poll(&mut host, &mut state));
        state.pages.browser.view.graphics_override = None;
        assert!(!poll(&mut host, &mut state));
    });
}

#[test]
fn settings_maintain_a_closed_browser_profile_in_order_without_an_engine() {
    use web::{Provider, Request};
    exercise(|watchdog, _, profile| {
        let auth = seed_system_profile(&profile.storage, "reader", Default::default());
        let mut state = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
        state.storage_manager = Some(profile.storage.clone());
        state.app.dispatch_at(
            crate::host_state::SessionCommand::SetAuthSession(Some(auth.clone())),
            Instant::now(),
        );
        let mut maintenance = Maintenance::default();
        maintenance.request(&auth, Request::SetSearchEngine(Provider::Bing));
        maintenance.request(&auth, Request::SetRestoreTabs(true));
        let mut status = None;
        let result = watchdog.run_boundary(
            watchdog::BoundarySpec::new("browser-settings", watchdog::BoundaryKind::UiSession),
            std::panic::AssertUnwindSafe(|| {
                settle(|| {
                    if let Some(update) = maintenance.poll(&state, status.as_ref()) {
                        status = Some(update);
                    }
                    !maintenance.busy()
                });
            }),
        );
        assert!(result.is_ok());
        let status = status.unwrap();
        assert_eq!(status.error, None);
        assert!(status.restore_tabs && !status.engine.running && !status.engine.busy);
        assert_eq!(status.provider, Provider::Bing);
        let stored = profile.storage.load_browser_data(&auth.user_id).unwrap();
        assert!(stored.restore_tabs);
        assert_eq!(stored.search_engine, Provider::Bing);
        assert!(state.window_launches.is_empty());
        assert!(state.pages.browser.selected_id().is_none());

        maintenance.request(&auth, Request::DeleteData);
        state.app.dispatch_at(
            crate::host_state::SessionCommand::SetAuthSession(None),
            Instant::now(),
        );
        maintenance.poll(&state, None);
        assert!(!maintenance.busy());
        assert_eq!(
            profile.storage.load_browser_data(&auth.user_id).unwrap(),
            stored
        );
    });
}

#[test]
fn hidden_browser_applies_settings_to_live_data_and_never_publishes_page_errors() {
    exercise(|watchdog, path, profile| {
        let mut host = BrowserHost::default();
        host.profile = Some(profile.clone());
        host.checked = Some(Instant::now());
        let mut state = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
        state.open_browser(None);
        let page = &mut state.pages.browser;
        page.view.panel_to(Panel::Web, Control::Address);
        page.view.engine.directory = path.join("browser-engine");
        page.feedback
            .notice("private navigation error".into(), true);
        Arc::make_mut(&mut page.view.data)
            .bookmarks
            .push(tundra_sdk::web::Bookmark {
                title: "Example".into(),
                url: "https://example.org/".into(),
            });
        let mut apply = |action| {
            state.pages.browser.settings_actions.push_back(action);
            host.poll(
                &mut state,
                &platform::mock::UnsupportedPlatform,
                watchdog,
                false,
            );
            let Some(WindowRequest::BrowserStatus(status)) = state.window_launches.pop_front()
            else {
                panic!()
            };
            status
        };
        let status = apply(web::Request::SetSearchEngine(
            tundra_sdk::web::Provider::Bing,
        ));
        assert_eq!(status.provider, tundra_sdk::web::Provider::Bing);
        assert!(status.error.is_none());
        assert!(!status.restore_tabs);
        let status = apply(web::Request::SetRestoreTabs(true));
        assert!(status.restore_tabs);
        host.stop();
        let saved = profile.storage.load_browser_data(&profile.user).unwrap();
        assert_eq!(saved.search_engine, status.provider);
        assert!(saved.restore_tabs);
        assert_eq!(saved.bookmarks.len(), 1);
    });
}

#[test]
fn html_windows_do_not_record_visits_or_restore_tabs() {
    let mut host = BrowserHost::default();
    let mut page = BrowserPageState::default();
    page.view.page_only = true;
    page.view.panel_to(Panel::Web, Control::Canvas);
    let library = Arc::make_mut(&mut page.view.data);
    library.restore_tabs = true;
    library.last_tabs.push("https://saved.test/".into());
    let saved = page.view.data.clone();
    for url in ["about:blank", "", "https://linked.test/"] {
        update_page(
            &mut page,
            Page {
                tab: 1,
                document: 2,
                title: "Example".into(),
                url: url.into(),
                ..Page::default()
            },
            108,
        );
        assert_eq!(page.view.focus, Control::Canvas);
        assert!(!page.view.new_tab());
    }
    host.remember_tabs(&mut page);
    assert!(!page.dirty);
    assert!(host.pending_save.is_none());
    assert_eq!(page.view.data, saved);
}

#[test]
fn startup_blank_page_does_not_take_keyboard_input_back_from_the_site() {
    let mut page = BrowserPageState::default();
    let url = "https://example.com/";
    page.view.panel_to(Panel::Web, Control::Canvas);
    page.view.address.set_value(url);
    let mut snapshot = Page {
        tab: 1,
        url: "about:blank".into(),
        ..Page::default()
    };
    for document in 1..=2 {
        snapshot.document = document;
        update_page(&mut page, snapshot.clone(), 108);
        assert_eq!(page.view.focus, Control::Canvas);
        assert_eq!(page.view.address.value(), url);
    }
    snapshot.document += 1;
    snapshot.url = url.into();
    update_page(&mut page, snapshot.clone(), 108);
    assert_eq!(page.view.focus, Control::Canvas);
    snapshot.tab += 1;
    snapshot.url = "about:blank".into();
    update_page(&mut page, snapshot, 108);
    assert_eq!(page.view.focus, Control::Address);
    assert!(page.view.address.value().is_empty());
}

#[test]
fn page_changes_retain_address_draft_focus_and_safe_indices() {
    let mut page = BrowserPageState::default();
    page.view.panel_to(Panel::Web, Control::Address);
    let mut snapshot = Page {
        tab: 1,
        url: "about:blank".into(),
        ..Page::default()
    };
    update_page(&mut page, snapshot.clone(), 108);
    assert!(page.view.address.value().is_empty());
    assert!(!page.dirty);
    page.view.address.set_value("新闻");
    snapshot.url = "https://example.com/".into();
    snapshot.loading = true;
    update_page(&mut page, snapshot.clone(), 108);
    assert!(!page.dirty);
    assert_eq!(page.view.address.value(), "新闻");
    snapshot.loading = false;
    snapshot.title = "Example".into();
    snapshot.items = vec![item(42, "Query")];
    update_page(&mut page, snapshot.clone(), 108);
    assert!(page.dirty);
    assert_eq!(page.view.data.history[0].title, "Example");
    page.view.focus = Control::Row(0);
    page.view.editing = Some(42);
    snapshot.focused = Some(42);
    snapshot.items.insert(0, item(5, "Another field"));
    update_page(&mut page, snapshot.clone(), 108);
    assert_eq!(page.view.focus, Control::Row(1));
    assert_eq!(page.view.editing, Some(42));
    page.view.scroll = 1;
    page.view.frame = Some(browser_runtime::Frame {
        id: 1,
        tab: 1,
        width: 1,
        height: 1,
        rgba: vec![0; 4].into(),
        jpeg: None,
    });
    snapshot.url.push_str("#reading");
    update_page(&mut page, snapshot.clone(), 108);
    assert_eq!(page.view.editing, Some(42));
    assert_eq!(page.view.scroll, 1);
    assert!(page.view.frame.is_some());
    snapshot.focused = Some(5);
    update_page(&mut page, snapshot.clone(), 108);
    assert_eq!(page.view.editing, None);
    snapshot.document += 1;
    update_page(&mut page, snapshot.clone(), 108);
    assert!(page.view.frame.is_none());
    assert_eq!(page.view.scroll, 0);
    page.view.panel_to(Panel::Upload, Control::Apply);
    snapshot.items.clear();
    update_page(&mut page, snapshot, 108);
    assert_eq!(page.view.panel, Panel::Upload);
    assert_eq!(page.view.resume_focus(), Control::Canvas);
}

#[test]
fn a_browser_row_replaced_before_release_does_not_activate() {
    let mut state = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
    state.open_browser(None);
    let area = state.touch_main();
    let width = area.width.saturating_sub(1);
    let mut snapshot = Page {
        tab: 1,
        document: 1,
        title: "Original page".into(),
        url: "https://example.org/".into(),
        items: vec![Item {
            kind: Kind::Link,
            url: "https://example.org/article".into(),
            ..item(11, "Read article")
        }],
        ..Default::default()
    };
    state
        .pages
        .browser
        .view
        .panel_to(Panel::Web, Control::Canvas);
    update_page(&mut state.pages.browser, snapshot.clone(), width);
    let row = Control::Row(0);
    let rect = ui::browser::layout(area, &state.pages.browser.view)
        .rect(row)
        .unwrap();
    let point = (rect.x + rect.width / 2, rect.y);

    state.handle_browser_input(InputEvent::mouse_down(PointerButton::Left, point));
    assert_eq!(state.pages.browser.view.pressed, Some(row));
    snapshot.title = "Updated title".into();
    update_page(&mut state.pages.browser, snapshot.clone(), width);
    state.handle_browser_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert_eq!(
        state.pages.browser.commands.pop_front(),
        Some(Command::Activate(11))
    );
    assert!(state.pages.browser.commands.is_empty());

    state.handle_browser_input(InputEvent::mouse_down(PointerButton::Left, point));
    snapshot.items.insert(
        0,
        Item {
            kind: Kind::Button,
            ..item(22, "Show dialog")
        },
    );
    update_page(&mut state.pages.browser, snapshot, width);
    assert_eq!(
        ui::browser::layout(area, &state.pages.browser.view).hit(point),
        Some(row)
    );
    state.handle_browser_input(InputEvent::mouse_up(PointerButton::Left, point));
    assert!(
        state.pages.browser.commands.is_empty(),
        "{:?}",
        state.pages.browser.commands
    );
}

#[test]
fn switching_tabs_after_clearing_history_only_records_new_navigations() {
    let mut page = BrowserPageState::default();
    let first = Page {
        tab: 1,
        document: 10,
        url: "https://example.org/".into(),
        ..Page::default()
    };
    let second = Page {
        tab: 2,
        document: 11,
        url: "https://example.com/".into(),
        ..Page::default()
    };
    update_page(&mut page, first.clone(), 96);
    update_page(&mut page, second.clone(), 96);
    update_page(&mut page, first.clone(), 96);
    assert_eq!(page.view.data.history[0].url, second.url);
    Arc::make_mut(&mut page.view.data).history.clear();
    page.dirty = false;
    update_page(&mut page, second.clone(), 96);
    update_page(&mut page, first.clone(), 96);
    update_page(
        &mut page,
        Page {
            title: "Late title".into(),
            ..first.clone()
        },
        96,
    );
    assert!(!page.dirty && page.view.data.history.is_empty());
    update_page(
        &mut page,
        Page {
            document: 12,
            ..first.clone()
        },
        96,
    );
    assert_eq!(page.view.data.history.len(), 1);
    update_page(
        &mut page,
        Page {
            document: 12,
            title: "Loaded".into(),
            ..first
        },
        96,
    );
    assert_eq!(page.view.data.history[0].title, "Loaded");
    update_page(
        &mut page,
        Page {
            url: "https://example.com/article".into(),
            ..second
        },
        96,
    );
    assert_eq!(page.view.data.history.len(), 2);
}

#[test]
fn external_links_wait_for_the_current_prompt_and_reveal_the_new_tab() {
    let mut page = BrowserPageState::default();
    let first = "https://example.com/one".to_owned();
    let second = "https://example.org/two".to_owned();
    page.links.extend([first.clone(), second.clone()]);
    page.open_pending_links();
    assert_eq!(
        page.commands.pop_front(),
        Some(Command::Navigate(first.clone()))
    );
    assert_eq!(page.commands.pop_front(), Some(Command::NewTab(second)));
    Arc::make_mut(&mut page.view.page).tab = 7;
    page.links.push_back(first.clone());
    for panel in [
        Panel::Save(0),
        Panel::Upload,
        Panel::Dialog,
        Panel::Bookmark(None),
        Panel::Select(2),
    ] {
        page.view.panel_to(panel, Control::Apply);
        page.open_pending_links();
        assert_eq!(page.view.panel, panel);
        assert!(page.commands.is_empty());
    }
    page.view.panel_to(Panel::Downloads, Control::Close);
    page.open_pending_links();
    assert_eq!(page.view.panel, Panel::Web);
    assert_eq!(page.view.focus, Control::Canvas);
    assert_eq!(page.commands.pop_front(), Some(Command::NewTab(first)));
    assert!(page.links.is_empty());
}

#[test]
fn errors_keep_diagnostic_codes_and_crash_recovery_controls() {
    let mut snapshot = i18n::LanguageSnapshot::embedded(0);
    crate::process_host::registry::add_resources(&mut snapshot).unwrap();
    let _language = i18n::enter_snapshot(snapshot.into());
    let mut host = BrowserHost::default();
    let mut page = BrowserPageState::default();
    let clip = text_clipboard::SessionTextClipboard::standalone();
    page.view.engine.installed = Some("1.0.0".into());
    page.view.engine.recovery.can_rollback = true;
    page.view.engine.running = true;
    page.view.panel_to(Panel::Web, Control::Address);
    host.event(
        &mut page,
        Event::Error("CHROMIUM_BrokenPipe".into()),
        &clip,
        108,
    );
    host.event(&mut page, Event::Closed, &clip, 108);
    assert!(page.feedback.error.is_some());
    assert!(
        page.feedback
            .error
            .as_deref()
            .unwrap()
            .contains("CHROMIUM_BrokenPipe")
    );
    assert_eq!(page.view.panel, Panel::Engine);
    let controls = settings_controls(&page);
    assert!(controls.contains(&BrowserField::Restart));
    assert!(controls.contains(&BrowserField::Rollback));
}

#[test]
fn resetting_the_browser_closes_its_picker_before_another_link_arrives() {
    exercise(|watchdog, root, profile| {
        for reset in [Event::Closed, Event::SiteDataCleared] {
            let mut host = BrowserHost::default();
            host.profile = Some(profile.clone());
            host.checked = Some(Instant::now());
            let mut state = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
            let platform = state.picker_fixture(root);
            state.open_browser(None);
            let owner = state.active_page_id();
            let clipboard = state.text_clipboard();
            let page = &mut *state.pages.browser;
            page.view.engine.running = true;
            page.view.panel_to(Panel::Web, Control::Canvas);
            host.event(
                page,
                Event::Upload(browser_runtime::Upload {
                    id: 17,
                    origin: "https://example.org".into(),
                    multiple: false,
                    accept: ".txt".into(),
                }),
                &clipboard,
                108,
            );
            assert!(host.show_prompt(page));
            state.handle_browser_input_at(
                InputEvent::key(InputKey::Enter),
                Instant::now(),
                &platform,
            );
            let picker = state.active_page_id();
            assert_eq!(state.active_screen(), ShellScreen::Explorer);
            host.event(&mut state.pages.browser, reset, &clipboard, 108);
            assert!(host.poll(&mut state, &platform, watchdog, false));
            assert_eq!(state.active_page_id(), owner);
            assert!(state.page_screen(picker).is_none());
            assert!(state.pages.browser.picker.is_none());
            state.finish_browser_picker(picker, vec![root.join("late.txt")]);
            assert!(
                !state
                    .pages
                    .browser
                    .commands
                    .iter()
                    .any(|command| matches!(command, Command::Upload { .. }))
            );
            state.open_browser(Some("https://example.org/next".into()));
            assert_eq!(state.active_page_id(), owner);
            assert_eq!(state.pages.browser.ids(), [owner]);
        }
    });
}

#[test]
fn queued_prompts_do_not_replace_a_picker_or_an_open_dialog() {
    let mut page = BrowserPageState::default();
    let mut host = BrowserHost::default();
    let clipboard = text_clipboard::SessionTextClipboard::standalone();
    page.view.panel_to(Panel::Web, Control::Canvas);
    page.picker = Some((
        PageInstanceId::new(),
        page_state::BrowserFileRequest::Upload(9),
    ));
    host.event(
        &mut page,
        Event::Dialog(browser_runtime::Dialog {
            id: 1,
            tab: 0,
            origin: "https://dialog.example.org".into(),
            kind: "prompt".into(),
            message: "Question".into(),
            default: "Default".into(),
        }),
        &clipboard,
        108,
    );
    host.event(
        &mut page,
        Event::Upload(browser_runtime::Upload {
            origin: "https://uploads.example.org".into(),
            id: 2,
            multiple: true,
            accept: ".txt".into(),
        }),
        &clipboard,
        108,
    );
    assert!(!host.show_prompt(&mut page));
    page.picker = None;
    assert!(host.show_prompt(&mut page));
    assert_eq!(page.view.focus, Control::Field);
    assert_eq!(page.view.field.value(), "Default");
    page.view.field.set_value("回答");
    assert!(!host.show_prompt(&mut page));
    assert_eq!(page.view.field.value(), "回答");
    page.view.panel_to(Panel::Web, Control::Canvas);
    assert!(host.show_prompt(&mut page));
    assert_eq!(page.view.upload.unwrap().accept, ".txt");
}

#[test]
fn delivery_failure_releases_staging_and_keeps_the_reason() {
    exercise(|watchdog, path, _| {
        let mut page = BrowserPageState::default();
        let mut host = BrowserHost::default();
        let missing = path.join("missing");
        host.download(
            &mut page.view,
            download("id", DownloadState::Finished(missing)),
        );
        page.view.transfers[0].target = Some(path.join("no.wav"));
        settle(|| {
            host.poll_downloads(&mut page, watchdog);
            page.view.transfers[0].info.state == DownloadState::Failed
        });
        assert_eq!(
            page.commands.pop_front(),
            Some(Command::CancelDownload("id".into()))
        );
        assert!(!host.cancel_download(&mut page.view, "id"));
        let t = &page.view.transfers[0];
        assert_eq!(t.info.state, DownloadState::Failed);
        assert!(t.failure.is_some());
        assert!(!t.can_choose_path());
        assert!(page.view.data.downloads.is_empty());
    });
}

fn download(id: &str, state: DownloadState) -> Download {
    Download {
        id: id.into(),
        url: "https://example.com/song".into(),
        name: "song.wav".into(),
        received: 4,
        total: Some(4),
        state,
    }
}

#[test]
fn completed_transfers_wait_for_approval_and_cancelled_transfers_stay_cancelled() {
    exercise(|watchdog, path, _| {
        let mut page = BrowserPageState::default();
        let mut host = BrowserHost::default();
        let source = path.join("staged");
        let destination = path.join("song.wav");
        fs::write(&source, b"RIFF").unwrap();
        fs::write(&destination, b"keep").unwrap();
        fs::write(path.join("song (2).wav"), b"another").unwrap();
        host.download(
            &mut page.view,
            download("1", DownloadState::Finished(source.clone())),
        );
        assert!(host.show_prompt(&mut page));
        assert_eq!(page.view.panel, Panel::Save(0));
        assert!(!host.poll_downloads(&mut page, watchdog));
        assert!(source.exists());
        assert!(!host.has_running_operations(&page));
        page.view.transfers[0].target = Some(destination.clone());
        assert!(host.has_running_operations(&page));
        settle(|| {
            host.poll_downloads(&mut page, watchdog);
            page.view.transfers[0].saved.is_some()
        });
        assert!(!host.has_running_operations(&page));
        assert_eq!(fs::read(destination).unwrap(), b"keep");
        assert_eq!(fs::read(path.join("song (2).wav")).unwrap(), b"another");
        assert_eq!(fs::read(path.join("song (3).wav")).unwrap(), b"RIFF");
        assert_eq!(page.view.data.downloads, [path.join("song (3).wav")]);
        assert!(!source.exists());
        assert!(page.dirty);
        let records = browser::downloads::saved_transfers(&page.view.data);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].saved, page.view.transfers[0].saved);
        assert!(!records[0].can_choose_path());
        host.download(&mut page.view, download("2", DownloadState::InProgress));
        page.view.transfers[1].target = Some(path.join("cancel.wav"));
        assert!(host.has_running_operations(&page));
        host.cancel_download(&mut page.view, "2");
        assert!(!host.has_running_operations(&page));
        host.download(
            &mut page.view,
            download("2", DownloadState::Finished(path.join("late"))),
        );
        assert_eq!(page.view.transfers[1].info.state, DownloadState::Cancelled);
        assert!(!host.poll_downloads(&mut page, watchdog));
    });
}

#[test]
fn reopening_the_browser_only_restores_web_tabs_when_enabled() {
    exercise(|_, _, profile| {
        let mut host = BrowserHost::default();
        host.profile = Some(profile.clone());
        let mut page = BrowserPageState::default();
        let first = "https://example.org/a";
        let second = "http://example.org/b#section";
        for url in [
            first,
            "about:blank",
            "",
            "file:///private",
            "https://user:pass@example.org/",
            second,
            first,
        ] {
            page.view.tabs.push(browser_runtime::Tab {
                id: page.view.tabs.len() as u64 + 1,
                url: url.into(),
                title: String::new(),
            });
        }
        application(&mut page.app).update(web::Event::Tabs {
            active: 1,
            tabs: page.view.tabs.clone(),
        });
        host.remember_tabs(&mut page);
        assert!(host.pending_save.is_none());
        update_library(
            &mut page.app,
            &mut page.view.data,
            web::Event::Change {
                request: web::Request::SetRestoreTabs(true),
                engine: Default::default(),
            },
        );
        host.remember_tabs(&mut page);
        host.stop();
        let saved = profile.storage.load_browser_data(&profile.user).unwrap();
        assert_eq!(saved.last_tabs, [first, second, first]);

        let mut reopened = BrowserPageState::default();
        reopened.view.data = Arc::new(saved);
        reopened.restore_tabs();
        reopened.open_pending_links();
        assert_eq!(
            reopened.commands,
            [
                Command::Navigate(first.into()),
                Command::NewTab(second.into()),
                Command::NewTab(first.into()),
            ]
        );

        host.profile = Some(profile.clone());
        page.view.tabs.retain(|tab| tab.url == "about:blank");
        application(&mut page.app).update(web::Event::Tabs {
            active: 1,
            tabs: page.view.tabs.clone(),
        });
        host.remember_tabs(&mut page);
        host.stop();
        let saved = profile.storage.load_browser_data(&profile.user).unwrap();
        assert!(saved.restore_tabs && saved.last_tabs.is_empty());
        let mut blank = BrowserPageState::default();
        blank.view.data = Arc::new(saved);
        blank.restore_tabs();
        blank.open_pending_links();
        assert!(blank.commands.is_empty());
    });
}

#[test]
fn restored_tabs_validate_saved_urls_and_leave_room_for_launch_links() {
    let mut page = BrowserPageState::default();
    let data = Arc::make_mut(&mut page.view.data);
    data.last_tabs = vec![
        "about:blank".into(),
        "file:///private".into(),
        "https://example.org/".into(),
    ];
    page.restore_tabs();
    assert!(page.links.is_empty());
    Arc::make_mut(&mut page.view.data).restore_tabs = true;
    page.restore_tabs();
    assert_eq!(page.links, ["https://example.org/"]);
    page.links = VecDeque::from(["https://example.org/launch".into()]);
    let data = Arc::make_mut(&mut page.view.data);
    data.last_tabs = vec!["https://example.org/tab".into(); browser_runtime::MAX_TABS];
    page.restore_tabs();
    assert_eq!(page.links.len(), browser_runtime::MAX_TABS);
    assert_eq!(page.links.back().unwrap(), "https://example.org/launch");
    update_library(
        &mut page.app,
        &mut page.view.data,
        web::Event::Change {
            request: web::Request::ResetPreferences,
            engine: Default::default(),
        },
    );
    assert!(!page.view.data.restore_tabs && page.view.data.last_tabs.is_empty());
}

#[test]
fn shutdown_flushes_last_snapshot_and_delete_is_per_account() {
    exercise(|watchdog, _, profile| {
        let mut host = BrowserHost::default();
        host.profile = Some(profile.clone());
        let mut page = BrowserPageState::default();
        for (document, title) in ["One", "Two", "Three"].into_iter().enumerate() {
            update_library(
                &mut page.app,
                &mut page.view.data,
                web::Event::Visit {
                    tab: 1,
                    document: document as u64,
                    url: "https://example.com/".into(),
                    title: title.into(),
                },
            );
            page.dirty = true;
            host.save_data(&mut page, watchdog);
        }
        host.stop();
        let storage = &profile.storage;
        assert_eq!(
            storage.load_browser_data(&profile.user).unwrap().history[0].title,
            "Three"
        );
        let path = storage.browser_profile(&profile.user);
        assert_eq!(path.parent(), Some(storage.layout().data_path.as_path()));
        let other = storage.browser_profile("someone else");
        fs::create_dir_all(path.join("chromium")).unwrap();
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("keep"), b"private").unwrap();
        profile.clear().unwrap();
        assert!(!path.exists());
        assert_eq!(
            storage.load_browser_data(&profile.user).unwrap(),
            BrowserData::default()
        );
        assert!(other.join("keep").is_file());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&other, &path).unwrap();
            assert!(profile.clear().is_err());
            assert!(other.join("keep").is_file());
        }
    });
}

#[test]
fn confirmed_deletion_clears_a_corrupt_record_and_the_private_site_data() {
    exercise(|watchdog, path, profile| {
        let mut host = BrowserHost::default();
        host.profile = Some(profile.clone());
        host.checked = Some(Instant::now());
        let mut page = BrowserPageState::default();
        page.view.engine.directory = path.join("browser-engine");
        let directory = profile.storage.browser_profile(&profile.user);
        let record = directory.with_extension("v1.json");
        fs::create_dir_all(directory.join("chromium")).unwrap();
        fs::write(directory.join("chromium/Cookies"), b"private").unwrap();
        fs::write(&record, b"broken").unwrap();

        page.job = Some(Job::Start);
        settle(|| {
            host.manage(&mut page, watchdog, i18n::current_snapshot());
            host.management.is_none()
        });
        assert!(page.feedback.error.is_some());
        assert_eq!(fs::read(&record).unwrap(), b"broken");
        assert!(directory.join("chromium/Cookies").exists());

        page.job = Some(Job::DeleteData);
        settle(|| {
            host.manage(&mut page, watchdog, i18n::current_snapshot());
            host.management.is_none()
        });
        assert!(page.feedback.error.is_none(), "{:?}", page.feedback.error);
        host.stop();
        assert!(!record.exists() && !directory.exists());
        assert_eq!(
            profile.storage.load_browser_data(&profile.user).unwrap(),
            BrowserData::default()
        );
    });
}

#[test]
fn uninstall_keeps_user_data_and_does_not_start_a_browser() {
    exercise(|watchdog, path, profile| {
        let directory = path.join("browser-engine");
        let mut host = BrowserHost::default();
        host.profile = Some(profile.clone());
        host.checked = Some(Instant::now());
        let mut page = BrowserPageState::default();
        page.view.engine.directory = directory;
        let data = BrowserData {
            restore_tabs: true,
            ..Default::default()
        };
        profile
            .storage
            .save_browser_data(&profile.user, &data)
            .unwrap();
        for command in [Job::Start, Job::Uninstall] {
            page.job = Some(command);
            settle(|| {
                host.manage(&mut page, watchdog, i18n::current_snapshot());
                host.management.is_none()
            });
            assert!(page.feedback.error.is_none(), "{:?}", page.feedback.error);
            assert!(host.browser.is_none());
            assert_eq!(*page.view.data, data);
            assert_eq!(
                profile.storage.load_browser_data(&profile.user).unwrap(),
                data
            );
        }
        let controls = settings_controls(&page);
        assert!(controls.contains(&BrowserField::DeleteData));
        assert!(!controls.contains(&BrowserField::Uninstall));
        page.job = Some(Job::DeleteData);
        settle(|| {
            host.manage(&mut page, watchdog, i18n::current_snapshot());
            host.management.is_none()
        });
        assert!(page.feedback.error.is_none(), "{:?}", page.feedback.error);
        assert!(host.browser.is_none());
        assert_eq!(*page.view.data, BrowserData::default());
        assert_eq!(
            profile.storage.load_browser_data(&profile.user).unwrap(),
            BrowserData::default()
        );
    });
}

#[test]
fn first_install_reuses_the_running_check_and_can_be_cancelled_or_retried() {
    for (request, cancel) in [(false, false), (true, true), (true, false)] {
        exercise(|watchdog, path, profile| {
            let mut state = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
            state.open_browser(None);
            let engine = &mut state.pages.browser.view.engine;
            engine.directory = path.join("browser-engine");
            engine.busy = true;
            engine.progress = Some(Default::default());
            let (complete, wait) = mpsc::channel();
            let mut host = BrowserHost::default();
            host.profile = Some(profile);
            host.checked = Some(Instant::now());
            host.management = Some(management::Operation {
                plan: browser::engine::EngineOperation {
                    requested: Job::Check,
                    automatic: true,
                },
                progress: mpsc::channel().1,
                worker: Worker::start(watchdog, "check", move |_| {
                    wait.recv_timeout(Duration::from_secs(10)).unwrap();
                    // An invalid version fails before the installer can open a network connection.
                    let release = engine::Release {
                        version: "invalid".into(),
                        size: 1,
                    };
                    Ok((
                        management::Outcome::Checked(release),
                        engine::Recovery::default(),
                    ))
                })
                .unwrap(),
            });
            let token = host.management.as_ref().unwrap().worker.cancel.clone();
            let poll = |host: &mut BrowserHost, state: &mut ShellSession| {
                host.poll(state, &platform::mock::UnsupportedPlatform, watchdog, true);
            };
            poll(&mut host, &mut state);
            assert!(state.pages.browser.view.offer_install);
            assert_eq!(state.pages.browser.view.focus, Control::Install);
            assert!(!host.has_running_operations(&state.pages.browser));
            if request {
                state.handle_browser_input(InputEvent::key(InputKey::Enter));
                poll(&mut host, &mut state);
                assert!(host.has_running_operations(&state.pages.browser));
                assert!(!state.pages.browser.view.offer_install);
                assert!(!token.is_cancelled());
            }
            if cancel {
                state
                    .pages
                    .browser
                    .settings_actions
                    .push_back(web::Request::CancelJob);
                poll(&mut host, &mut state);
                assert!(token.is_cancelled());
            }
            complete.send(()).unwrap();
            settle(|| {
                poll(&mut host, &mut state);
                host.management.is_none()
            });
            let page = &state.pages.browser;
            assert_eq!(page.feedback.error.is_some(), request && !cancel);
            assert!(!host.has_running_operations(page));
            assert!(page.view.offer_install);
            assert_eq!(page.view.focus, Control::Install);
            assert!(!page.view.engine.busy);
            if request && !cancel {
                state.handle_browser_input(InputEvent::key(InputKey::Enter));
                poll(&mut host, &mut state);
                assert!(host.has_running_operations(&state.pages.browser));
                assert!(state.pages.browser.feedback.error.is_none());
                assert!(host.settings_error.is_none());
            }
            host.stop();
        });
    }
}

#[test]
fn unavailable_rollback_does_not_close_the_page_or_cancel_transfers() {
    exercise(|watchdog, path, profile| {
        let mut host = BrowserHost::default();
        host.profile = Some(profile);
        let mut page = BrowserPageState::default();
        page.view.engine.directory = path.join("browser-engine");
        page.view.engine.installed = Some("1.0.0".into());
        page.view.engine.running = true;
        page.view.address.set_value("https://example.com/");
        host.download(&mut page.view, download("1", DownloadState::InProgress));
        page.job = Some(Job::Install);
        assert!(host.manage(&mut page, watchdog, i18n::current_snapshot()));
        assert!(page.feedback.error.is_some() && page.view.engine.running);
        assert!(host.management.is_none());
        page.job = Some(Job::Rollback);
        assert!(host.manage(&mut page, watchdog, i18n::current_snapshot()));
        assert!(host.management.is_none());
        assert!(page.feedback.error.is_some());
        assert!(page.view.engine.running);
        assert_eq!(page.view.address.value(), "https://example.com/");
        assert_eq!(page.view.transfers[0].info.state, DownloadState::InProgress);
    });
}

#[test]
fn missing_engine_files_offer_reinstallation_without_discarding_the_version_record() {
    exercise(|watchdog, path, profile| {
        let mut host = BrowserHost::default();
        host.profile = Some(profile);
        host.checked = Some(Instant::now());
        let mut page = BrowserPageState::default();
        page.view.engine.directory = path.join("repair");
        fs::create_dir(&page.view.engine.directory).unwrap();
        let pointer = page.view.engine.directory.join("versions.json");
        let record = br#"{"active":"brave-1.0.0-123456789012"}"#;
        fs::write(&pointer, record).unwrap();
        page.view.engine.available = Some(engine::Release {
            version: "1.0.0".into(),
            size: 1024,
        });
        page.job = Some(Job::Start);
        settle(|| {
            host.manage(&mut page, watchdog, i18n::current_snapshot());
            host.management.is_none()
        });
        assert!(page.view.engine.damaged);
        assert!(page.view.engine.recovery.can_reinstall);
        assert_eq!(settings_controls(&page)[2], BrowserField::Install);
        assert_eq!(fs::read(&pointer).unwrap(), record);
        let controls = settings_controls(&page);
        assert!(controls.contains(&BrowserField::Install));
        assert!(!controls.contains(&BrowserField::Restart));
        assert!(!controls.contains(&BrowserField::Rollback));
        assert!(host.browser.is_none());
    });
}

#[test]
fn damaged_engine_can_be_removed_without_overwriting_the_pointer() {
    exercise(|watchdog, path, profile| {
        let mut host = BrowserHost::default();
        host.profile = Some(profile);
        host.checked = Some(Instant::now());
        let mut page = BrowserPageState::default();
        page.view.engine.directory = path.join("broken");
        fs::create_dir(&page.view.engine.directory).unwrap();
        let pointer = page.view.engine.directory.join("versions.json");
        fs::write(&pointer, b"bad").unwrap();
        page.view.engine.recovery.can_rollback = true;
        page.view.engine.available = Some(engine::Release {
            version: "1.0.0".into(),
            size: 1024,
        });
        page.job = Some(Job::Start);
        settle(|| {
            host.manage(&mut page, watchdog, i18n::current_snapshot());
            host.management.is_none()
        });
        assert!(page.view.engine.damaged);
        assert_eq!(page.view.engine.recovery, engine::Recovery::default());
        assert_eq!(settings_controls(&page)[2], BrowserField::Check);
        assert!(page.feedback.error.is_some());
        assert_eq!(fs::read(&pointer).unwrap(), b"bad");
        let controls = settings_controls(&page);
        assert!(controls.contains(&BrowserField::Uninstall));
        assert!(!controls.contains(&BrowserField::Rollback));
        assert!(!controls.contains(&BrowserField::Install));
        page.job = Some(Job::Uninstall);
        settle(|| {
            host.manage(&mut page, watchdog, i18n::current_snapshot());
            host.management.is_none()
        });
        assert!(!page.view.engine.damaged);
        assert_eq!(settings_controls(&page)[2], BrowserField::Install);
        assert!(!pointer.exists());
    });
}

#[test]
#[ignore = "requires a verified Brave engine directory and permission to bind a loopback port"]
fn managed_engine_uses_private_profile_and_pauses_graphics_when_hidden() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    let directory = PathBuf::from(std::env::var_os("TUNDRA_TEST_BROWSER_ENGINE").unwrap());
    exercise(|watchdog, _, profile| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let mut host = BrowserHost::default();
        host.profile = Some(profile.clone());
        host.region = Some(Region::new("en-US", "UTC"));
        host.checked = Some(Instant::now());
        let mut page = BrowserPageState::default();
        page.view.engine.directory = directory;
        page.view.image_support = true;
        page.links.push_back(url.clone());
        page.job = Some(Job::Start);
        let main = Rect::new(0, 0, 120, 36);
        let clip = text_clipboard::SessionTextClipboard::standalone();
        settle(|| {
            if let Ok((mut stream, _)) = listener.accept() {
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_millis(300)))
                    .unwrap();
                let mut headers = BufReader::new(&stream)
                    .take(16 * 1024)
                    .lines()
                    .map_while(Result::ok);
                if headers.any(|line| line.is_empty()) {
                    let body = "<title>Host Test</title><h1>Hello</h1><input value=sample>";
                    let _ = write!(
                        stream,
                        "HTTP/1.0 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                }
            }
            host.manage(&mut page, watchdog, i18n::current_snapshot());
            host.poll_browser(&mut page, watchdog, &clip, main, true);
            host.save_data(&mut page, watchdog);
            assert!(page.feedback.error.is_none(), "{:?}", page.feedback.error);
            page.view
                .lines
                .iter()
                .any(|line| line.text.contains("Hello"))
        });
        assert_eq!(page.view.address.value(), url);
        assert_eq!(page.view.wrap_width, 119);
        page.view.set_reading(true, main);
        settle(|| {
            host.poll_browser(&mut page, watchdog, &clip, main, true);
            page.view.page.items.len() == 1 && page.view.page.items[0].text == "Hello"
        });
        assert_eq!(page.view.lines.len(), 1);
        assert!(matches!(
            host.viewport,
            Some(Command::Viewport {
                mode: ViewMode::Reading { images: true },
                ..
            })
        ));
        page.view.set_reading(false, main);
        settle(|| {
            host.poll_browser(&mut page, watchdog, &clip, main, true);
            page.view
                .page
                .items
                .iter()
                .any(|item| item.value == "sample")
        });
        page.view.graphics_override = Some(true);
        settle(|| {
            host.poll_browser(&mut page, watchdog, &clip, main, true);
            assert!(page.feedback.error.is_none(), "{:?}", page.feedback.error);
            assert!(matches!(
                host.viewport,
                Some(Command::Viewport {
                    width: 960,
                    height: 528,
                    mode: ViewMode::Graphics,
                    visible: true,
                    ..
                })
            ));
            page.view.frame.is_some()
        });
        let large = Rect::new(0, 0, 280, 73);
        settle(|| {
            host.poll_browser(&mut page, watchdog, &clip, large, true);
            page.view
                .frame
                .as_ref()
                .is_some_and(|frame| (frame.width, frame.height) == (1920, 960))
        });
        let frame = page.view.frame.as_ref().unwrap().id;
        assert!(!host.update_viewport(&mut page.view, Rect::new(0, 0, 320, 83), true));
        assert_eq!(page.view.frame.as_ref().unwrap().id, frame);
        host.poll_browser(&mut page, watchdog, &clip, main, false);
        assert!(matches!(
            host.viewport,
            Some(Command::Viewport { visible: false, .. })
        ));
        assert!(page.view.frame.is_none());
        host.stop();
        assert_eq!(
            profile
                .storage
                .load_browser_data(&profile.user)
                .unwrap()
                .history[0]
                .url,
            url
        );
        let profile_path = profile.storage.browser_profile(&profile.user);
        assert!(profile_path.join("chromium").is_dir());
        assert_eq!(
            fs::read_dir(profile_path.join("downloads"))
                .unwrap()
                .count(),
            0
        );
    });
}

#[test]
fn background_dialog_waits_for_its_tab_and_expires_if_closed() {
    let mut page = BrowserPageState::default();
    let mut host = BrowserHost::default();
    page.view.panel_to(Panel::Web, Control::Canvas);
    page.view.tabs.push(browser_runtime::Tab {
        id: 3,
        title: "Other".into(),
        url: "https://other.test/".into(),
    });
    let prompt = || {
        Prompt::Dialog(browser_runtime::Dialog {
            id: 4,
            tab: 3,
            origin: "https://other.test".into(),
            kind: "alert".into(),
            message: "Message".into(),
            default: String::new(),
        })
    };
    host.prompts.push_back(prompt());
    assert!(!host.show_prompt(&mut page));
    assert_eq!(host.prompts.len(), 1);
    Arc::make_mut(&mut page.view.page).tab = 3;
    assert!(host.show_prompt(&mut page));
    assert_eq!(page.view.panel, Panel::Dialog);
    page.view.panel_to(Panel::Web, Control::Canvas);
    page.view.tabs.clear();
    Arc::make_mut(&mut page.view.page).tab = 1;
    host.prompts.push_back(prompt());
    assert!(!host.show_prompt(&mut page));
    assert!(host.prompts.is_empty());
}

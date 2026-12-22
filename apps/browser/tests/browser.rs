use app_browser::{RESOURCES, create};
use tundra_sdk::{App, Launch, web::*};

#[test]
fn tab_actions_expire_with_their_tab_and_the_title_follows_the_language() {
    RESOURCES.validate().unwrap();
    let mut app = create();
    app.start(Launch::default());
    app.update(Event::Tabs {
        active: 5,
        tabs: vec![Tab {
            id: 5,
            title: "Example".into(),
            url: "https://example.org".into(),
        }],
    });
    for (language, title) in [("en-US", "Browser"), ("zh-CN", "浏览器")] {
        RESOURCES
            .with_language(language, || {
                let page = app.page();
                assert_eq!(page.title.render_current(), title);
                let text = |label| page.labels[&label].render_current();
                let (bookmark, settings) = if language == "zh-CN" {
                    ("收藏", "浏览器设置")
                } else {
                    ("Bookmark", "Browser settings")
                };
                assert_eq!(text(Label::Star), bookmark);
                assert_eq!(text(Label::Settings), settings);
                for value in page.labels.values() {
                    let value = value.render_current();
                    assert!(
                        !value.is_empty() && !value.contains("[app-browser-"),
                        "{value}"
                    );
                }
                assert_eq!(page.active, page.tabs[0].id);
            })
            .unwrap();
    }
    let switch = Navigation::Switch(5);
    assert_eq!(
        app.update(Event::Navigate(switch)),
        [Effect::Navigate(switch)]
    );
    app.update(Event::Tabs {
        active: 6,
        tabs: vec![],
    });
    assert!(app.update(Event::Navigate(switch)).is_empty());
    assert!(app.update(Event::Navigate(Navigation::Close(5))).is_empty());
}

#[test]
fn restored_tabs_leave_room_for_incoming_addresses_and_titles_do_not_duplicate_visits() {
    let mut app = create();
    app.update(Event::Library(
        Library {
            restore_tabs: true,
            last_tabs: vec![
                "about:blank".into(),
                "https://one.test/".into(),
                "https://two.test/".into(),
            ],
            ..Default::default()
        }
        .into(),
    ));
    assert_eq!(
        app.update(Event::Restore {
            incoming: vec!["file:///private".into(), "https://new.test/".into()],
            limit: 2,
        }),
        [Effect::Open(vec![
            "https://one.test/".into(),
            "https://new.test/".into()
        ])]
    );
    let visit = |document, title: &str| Event::Visit {
        document,
        tab: 5,
        url: "https://example.org".into(),
        title: title.into(),
    };
    for (document, title) in [(7, ""), (7, "Example"), (8, "Second")] {
        assert_eq!(app.update(visit(document, title)), [Effect::Save]);
        assert_eq!(app.page().library.history.len(), 1);
        assert_eq!(app.page().library.history[0].title, title);
    }
    app.update(Event::ClearHistory);
    assert!(app.update(visit(8, "Repeated")).is_empty());
    assert!(app.page().library.history.is_empty());
}

#[test]
fn editing_a_bookmark_collapses_duplicates_and_normalizes_the_title() {
    let mut app = create();
    let entry = |url: &str| Bookmark {
        title: url.to_string(),
        url: url.to_string(),
    };
    app.update(Event::Library(
        Library {
            bookmarks: vec![
                entry("https://example.org/"),
                entry("https://previous.test/"),
            ],
            ..Default::default()
        }
        .into(),
    ));
    assert_eq!(
        app.update(Event::SaveBookmark {
            index: Some(1),
            entry: Bookmark {
                title: "  ".into(),
                ..entry("https://example.org")
            },
        }),
        [Effect::Save]
    );
    assert_eq!(
        app.page().library.bookmarks,
        [entry("https://example.org/")]
    );
}

#[test]
fn requests_recheck_engine_state_and_use_explicit_preference_values() {
    let mut app = create();
    let mut engine = Engine::default();
    let mut change = |request, engine: &Engine| {
        app.update(Event::Change {
            request,
            engine: engine.clone(),
        })
    };
    for _ in 0..2 {
        assert_eq!(
            change(Request::SetRestoreTabs(true), &engine),
            [Effect::Save]
        );
    }
    assert_eq!(
        change(Request::ClearSites, &engine),
        [Effect::Manage(Job::ClearSites)]
    );
    engine.running = true;
    assert_eq!(
        change(Request::ClearSites, &engine),
        [Effect::ClearLiveSites]
    );
    engine.busy = true;
    assert!(change(Request::Check, &engine).is_empty());
    assert!(change(Request::CancelJob, &engine).is_empty());
    engine.progress = Some(Progress::Verifying);
    assert_eq!(
        change(Request::CancelJob, &engine),
        [Effect::Manage(Job::CancelJob)]
    );
}

#[test]
fn picking_too_many_files_cancels_the_request_unless_multiple_files_are_allowed() {
    let mut app = create();
    for multiple in [true, false] {
        let files = vec!["a".into(), "b".into()];
        assert_eq!(
            app.update(Event::Upload {
                id: 42,
                files: files.clone(),
                multiple
            }),
            [Effect::Upload {
                id: 42,
                files: if multiple { files } else { vec![] }
            }]
        );
    }
    assert_eq!(
        app.update(Event::Download {
            id: "doc".into(),
            files: vec![]
        }),
        [Effect::Download {
            id: "doc".into(),
            destination: None
        }]
    );
}

#[test]
fn the_browser_resolves_addresses_and_rejects_local_pages_from_history() {
    let mut app = create();
    for (url, title) in [
        ("https://a.test", "a"),
        ("https://b.test", "b"),
        ("about:blank", "x"),
        ("https://a.test", "new"),
    ] {
        app.update(Event::Visit {
            tab: 1,
            document: 1,
            url: url.into(),
            title: title.into(),
        });
    }
    assert_eq!(app.page().library.history.len(), 2);
    assert_eq!(app.page().library.history[0].title, "new");
    assert_eq!(
        app.update(Event::Address("x.com".into())),
        [Effect::Go("https://x.com/".into())]
    );
    assert_eq!(
        app.update(Event::Address("file:///private".into())),
        [Effect::InvalidAddress]
    );
}

#[test]
fn reading_is_only_available_for_documents_and_does_not_change_preferences() {
    let mut app = create();
    let library = app.page().library.clone();
    let toggle = |new_tab, reading| Event::SwitchReading { new_tab, reading };
    assert!(app.update(toggle(true, false)).is_empty());
    assert_eq!(
        app.update(toggle(false, false)),
        [Effect::ShowReading(true)]
    );
    assert_eq!(
        app.update(toggle(false, true)),
        [Effect::ShowReading(false)]
    );
    assert_eq!(app.page().library, &library);
}

#[test]
fn graphics_and_first_install_honor_the_hosts_capabilities() {
    let mut app = create();
    assert_eq!(
        app.update(Event::SwitchMode {
            supported: false,
            graphics: false
        }),
        [Effect::NoImages]
    );
    let library = app.page().library.clone();
    assert_eq!(
        app.update(Event::SwitchMode {
            supported: true,
            graphics: false
        }),
        [Effect::ShowGraphics(true)]
    );
    assert_eq!(app.page().library, &library);
    app.update(Event::FirstRun {
        engine: Engine::default(),
        can_install: true,
    });
    assert!(app.page().offer_install);
    assert_eq!(app.update(Event::Install), [Effect::Manage(Job::Install)]);
    assert!(app.update(Event::Install).is_empty());
    app.update(Event::FirstRun {
        engine: Engine {
            damaged: true,
            ..Default::default()
        },
        can_install: true,
    });
    assert!(!app.page().offer_install);
}

#[test]
fn filename_collisions_keep_the_original_stem_extension_and_native_characters() {
    use std::path::Path;
    let app = create();
    let alternate_name = app.page().alternate_name;
    for (requested, count, next) in [
        ("文档.版本.pdf", 1, "文档.版本 (2).pdf"),
        ("文档.版本.pdf", 2, "文档.版本 (3).pdf"),
        ("folder/.profile", 1, ".profile (2)"),
        ("folder/data", 5, "data (6)"),
    ] {
        assert_eq!(alternate_name(Path::new(requested), count).unwrap(), next);
    }
}

#[test]
fn only_published_absolute_files_enter_the_bounded_download_history() {
    let mut app = create();
    let folder = std::env::temp_dir();
    let file = |index: usize| folder.join(format!("下载-{index}.txt"));
    assert!(app.update(Event::Published("transfer".into())).is_empty());
    for index in 0..DOWNLOAD_LIMIT + 3 {
        assert_eq!(app.update(Event::Published(file(index))), [Effect::Save]);
    }
    assert!(
        app.update(Event::Published(file(DOWNLOAD_LIMIT + 2)))
            .is_empty()
    );
    assert_eq!(app.update(Event::Published(file(5))), [Effect::Save]);
    let downloads = &app.page().library.downloads;
    assert_eq!(downloads.len(), DOWNLOAD_LIMIT);
    assert_eq!(downloads[0], file(5));
    assert_eq!(downloads[1], file(DOWNLOAD_LIMIT + 2));
    assert_eq!(downloads.last().unwrap(), &file(3));
    assert_eq!(downloads.iter().filter(|path| **path == file(5)).count(), 1);
}

#[test]
fn only_the_startup_tab_takes_the_first_link_and_refresh_stops_a_load() {
    let mut app = app_browser::create();
    let links = vec![
        "https://first.test/".to_owned(),
        "https://last.test/".to_owned(),
    ];
    assert_eq!(
        app.update(Event::OpenLinks {
            tab: 0,
            links: links.clone()
        }),
        [
            Effect::Go(links[0].clone()),
            Effect::NewTab(links[1].clone())
        ]
    );
    assert_eq!(
        app.update(Event::OpenLinks {
            tab: 1,
            links: links.clone()
        }),
        [
            Effect::NewTab(links[0].clone()),
            Effect::NewTab(links[1].clone())
        ]
    );
    assert_eq!(
        app.update(Event::Refresh { loading: true }),
        [Effect::Navigate(Navigation::Stop)]
    );
    assert_eq!(
        app.update(Event::Refresh { loading: false }),
        [Effect::Navigate(Navigation::Reload)]
    );
}

#[test]
fn drafts_use_saved_titles_and_invalid_saved_addresses_are_not_searches() {
    let mut app = create();
    let saved = Bookmark {
        title: "Saved".into(),
        url: "https://example.org/".into(),
    };
    let page = Bookmark {
        title: "Page".into(),
        url: "file:///private".into(),
    };
    app.update(Event::Library(
        Library {
            bookmarks: vec![saved.clone()],
            history: vec![page.clone(), saved.clone()],
            ..Default::default()
        }
        .into(),
    ));
    assert_eq!(
        app.update(Event::BookmarkDraft {
            index: Some(0),
            page: page.clone()
        }),
        [Effect::BookmarkDraft(saved.clone())]
    );
    assert_eq!(
        app.update(Event::BookmarkDraft { index: None, page }),
        [Effect::BookmarkDraft(Bookmark {
            title: "Page".into(),
            url: String::new()
        })]
    );
    assert_eq!(
        app.update(Event::OpenBookmark(0)),
        [Effect::Go(saved.url.clone())]
    );
    assert_eq!(app.update(Event::OpenHistory(0)), [Effect::InvalidAddress]);
    assert_eq!(app.update(Event::OpenHistory(1)), [Effect::Go(saved.url)]);
    assert!(app.update(Event::OpenBookmark(1)).is_empty());
    assert!(app.update(Event::OpenHistory(2)).is_empty());
}

use super::*;
use crate::session::window_launch::{WindowApplication, WindowOwner};
use browser_runtime::{Download, DownloadState, Frame, Item, Page, Pointer, Upload};
use std::sync::Arc;
use ui::MouseEventKind;
use ui::browser::Transfer;

fn area(s: &ShellSession) -> Rect {
    let ui::ShellLayout::Full { main, .. } = s.shell_layout_for(Rect::new(0, 0, 108, 20)) else {
        panic!("expected full layout");
    };
    main
}

fn item(id: u64, kind: Kind, label: &str) -> Item {
    Item {
        id,
        kind,
        text: label.into(),
        value: String::new(),
        url: String::new(),
        disabled: false,
    }
}

#[test]
fn browser_reports_each_failure_once_even_when_more_events_follow() {
    let mut session = browser();
    session
        .pages
        .browser
        .feedback
        .notice("navigation failed".into(), true);
    session
        .pages
        .browser
        .feedback
        .notice("copied".into(), false);
    session.publish_browser_notices();
    session.publish_browser_notices();
    assert_eq!(session.notification_history.panel(false).cards.len(), 1);
    assert!(session.to_shell_chrome_view_model().status.error.is_none());
    assert_eq!(session.status(), "copied");
}

fn browser() -> ShellSession {
    let mut s = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
    s.open_browser(None);
    let bounds = area(&s);
    let v = &mut s.pages.browser.view;
    v.panel_to(Panel::Web, Control::Canvas);
    v.engine.running = true;
    v.page = Arc::new(Page {
        tab: 1,
        title: "示例".into(),
        url: "https://example.org/".into(),
        items: vec![
            item(1, Kind::Heading, "Welcome 🌎"),
            item(2, Kind::Input, "姓名"),
            item(3, Kind::Password, "Password"),
            item(
                4,
                Kind::Select(vec![("甲".into(), "a".into()), ("乙".into(), "b".into())]),
                "选择",
            ),
            item(5, Kind::Button, "提交"),
        ],
        ..Default::default()
    });
    v.reflow(bounds.width.saturating_sub(1));
    s
}

fn click(s: &mut ShellSession, c: Control) {
    let rect = layout(area(s), &s.pages.browser.view)
        .rect(c)
        .expect("visible control");
    let pt = (rect.x + rect.width / 2, rect.y);
    s.handle_browser_input(InputEvent::mouse_down(PointerButton::Left, pt));
    s.handle_browser_input(InputEvent::mouse_up(PointerButton::Left, pt));
}

fn key(s: &mut ShellSession, key: InputKey) {
    s.handle_browser_input(InputEvent::key(key));
}

fn shortcut(s: &mut ShellSession, ch: char) {
    s.handle_browser_input(InputEvent::key_with_modifiers(
        InputKey::Char(ch),
        InputModifiers::CTRL,
    ));
}

#[test]
fn html_windows_keep_browser_shortcuts_out_of_the_page() {
    let mut s = browser();
    s.pages.browser.view.page_only = true;
    assert_eq!(s.to_page_help_view_model().sections[0].rows.len(), 3);
    for ch in ['l', 't', 'd', 'j', 'f'] {
        shortcut(&mut s, ch);
        assert_eq!(s.pages.browser.view.focus, Control::Canvas);
        assert_eq!(s.pages.browser.view.panel, Panel::Web);
        assert!(s.pages.browser.commands.is_empty());
    }
    key(&mut s, InputKey::F(5));
    assert_eq!(s.pages.browser.commands.pop_front(), Some(Command::Reload));
    key(&mut s, InputKey::Tab);
    assert_eq!(
        s.pages.browser.commands.pop_front(),
        Some(Command::Activate(2))
    );
    let html = WindowLaunch::Html("示例 #1.html".into());
    let normal = WindowLaunch::Browser { url: None };
    assert_eq!(html.title(), "示例 #1.html");
    assert!(!html.can_reuse(&html));
    assert!(!normal.can_reuse(&html));
    assert!(!html.single_instance());
}

#[test]
fn background_tab_close_keeps_the_active_address_and_uses_the_clicked_id() {
    let mut s = browser();
    let v = &mut s.pages.browser.view;
    v.tabs = (1..=20)
        .map(|id| browser_runtime::Tab {
            id,
            title: format!("Tab {id}"),
            url: "about:blank".into(),
        })
        .collect();
    v.address.set_value("unfinished query");
    v.focus = Control::Address;
    let tabs = v.tabs.clone();
    application(&mut s.pages.browser.app).update(web::Event::Tabs { active: 1, tabs });
    click(&mut s, Control::CloseTab(2));
    assert_eq!(
        s.pages.browser.commands.pop_front(),
        Some(Command::CloseTab(2))
    );
    assert_eq!(s.pages.browser.view.focus, Control::Address);
    assert_eq!(s.pages.browser.view.address.value(), "unfinished query");
    let bounds = area(&s);
    s.handle_browser_input(InputEvent::mouse_scroll(
        ScrollDirection::Down,
        (bounds.x, bounds.y),
    ));
    assert_eq!(s.pages.browser.view.first_tab, 1);
    click(&mut s, Control::New);
    assert_eq!(
        s.pages.browser.commands.pop_front(),
        Some(Command::NewTab(String::new()))
    );
}

#[test]
fn new_tab_opens_bookmarks_with_keys_and_clicks_after_scrolling() {
    let mut s = browser();
    let v = &mut s.pages.browser.view;
    v.page = Arc::new(Page {
        tab: 1,
        url: "about:blank".into(),
        ..Default::default()
    });
    v.lines = Arc::default();
    v.focus = Control::Address;
    Arc::make_mut(&mut v.data).bookmarks = (0..29)
        .map(|i| tundra_sdk::web::Bookmark {
            title: format!("站点 {i}"),
            url: format!("https://example.org/{i}"),
        })
        .collect();
    key(&mut s, InputKey::Down);
    key(&mut s, InputKey::End);
    assert_eq!(s.pages.browser.view.focus, Control::Shortcut(28));
    key(&mut s, InputKey::Enter);
    assert_eq!(
        s.pages.browser.commands.pop_front(),
        Some(Command::Navigate("https://example.org/28".into()))
    );
    let body = layout(area(&s), &s.pages.browser.view).body;
    s.handle_browser_input(InputEvent::mouse_scroll(
        ScrollDirection::Up,
        (body.x, body.y),
    ));
    click(&mut s, Control::Shortcut(16));
    assert_eq!(
        s.pages.browser.commands.pop_front(),
        Some(Command::Navigate("https://example.org/16".into()))
    );
    let bar = layout(area(&s), &s.pages.browser.view)
        .rect(Control::Scroll)
        .unwrap();
    s.handle_browser_input(InputEvent::mouse_down(PointerButton::Left, (bar.x, bar.y)));
    s.handle_browser_input(InputEvent::mouse_up(
        PointerButton::Left,
        (bar.x, bar.bottom() - 1),
    ));
    click(&mut s, Control::Shortcut(28));
    assert_eq!(
        s.pages.browser.commands.pop_front(),
        Some(Command::Navigate("https://example.org/28".into()))
    );
}

#[test]
fn typing_and_selection_use_dom_focus_while_browser_diagnostics_hide_keys() {
    let mut s = browser();
    key(&mut s, InputKey::Tab);
    key(&mut s, InputKey::Char('赵'));
    s.handle_browser_input(InputEvent::paste("文"));
    key(&mut s, InputKey::Tab);
    let input = InputEvent::key(InputKey::Char('!'));
    s.record_input_diagnostics(&RoutedEvent {
        input: input.clone(),
        target: RoutedTarget::Component(ShellComponent::Browser),
        command: ShellCommand::BrowserInput(input.clone()),
    });
    assert_eq!(s.last_key_event, None);
    s.handle_browser_input(input);
    key(&mut s, InputKey::Enter);
    assert_eq!(
        s.pages.browser.commands,
        [
            Command::Activate(2),
            Command::Input {
                id: 2,
                text: "赵".into()
            },
            Command::Input {
                id: 2,
                text: "文".into()
            },
            Command::Activate(3),
            Command::Input {
                id: 3,
                text: "!".into()
            },
            Command::InputKey {
                id: 3,
                key: "Enter".into(),
                modifiers: 0
            }
        ]
    );
    click(&mut s, Control::Row(3));
    assert_eq!(s.pages.browser.view.panel, Panel::Select(4));
    key(&mut s, InputKey::Down);
    key(&mut s, InputKey::Enter);
    assert_eq!(
        s.pages.browser.commands.back(),
        Some(&Command::SetValue {
            id: 4,
            value: "b".into()
        })
    );
    assert_eq!(s.pages.browser.view.focus, Control::Row(3));
}

#[test]
fn filtering_options_keeps_the_original_dom_value_and_rejects_an_empty_result() {
    let mut s = browser();
    click(&mut s, Control::Row(3));
    assert_eq!(s.pages.browser.view.focus, Control::Field);
    key(&mut s, InputKey::Char('乙'));
    assert_eq!(s.pages.browser.view.selected_item(), Some(1));
    key(&mut s, InputKey::Char('甲'));
    key(&mut s, InputKey::Down);
    key(&mut s, InputKey::Enter);
    assert_eq!(s.pages.browser.view.panel, Panel::Select(4));
    assert!(s.pages.browser.commands.is_empty());
    key(&mut s, InputKey::Backspace);
    key(&mut s, InputKey::Enter);
    assert_eq!(
        s.pages.browser.commands.pop_back(),
        Some(Command::SetValue {
            id: 4,
            value: "b".into()
        })
    );
}

#[test]
fn search_bookmark_and_history_actions_stay_in_this_window() {
    let mut s = browser();
    click(&mut s, Control::Star);
    assert_eq!(s.pages.browser.view.field.value(), "示例");
    click(&mut s, Control::Apply);
    assert!(s.pages.browser.dirty);
    click(&mut s, Control::More);
    click(&mut s, Control::Bookmarks);
    s.handle_browser_input(InputEvent::paste("示例"));
    assert_eq!(s.pages.browser.view.selected_item(), Some(0));
    click(&mut s, Control::Edit);
    s.pages.browser.view.field.set_value("edited");
    click(&mut s, Control::Apply);
    assert_eq!(s.pages.browser.view.data.bookmarks[0].title, "edited");
    click(&mut s, Control::Star);
    click(&mut s, Control::Remove);
    assert!(s.pages.browser.view.data.bookmarks.is_empty());
    let page = &mut *s.pages.browser;
    update_library(
        &mut page.app,
        &mut page.view.data,
        web::Event::Visit {
            tab: 1,
            document: 1,
            url: "https://example.org/".into(),
            title: "visit".into(),
        },
    );
    click(&mut s, Control::More);
    click(&mut s, Control::History);
    click(&mut s, Control::ClearHistory);
    assert_eq!(s.pages.browser.view.focus, Control::Cancel);
    assert_eq!(s.pages.browser.view.data.history.len(), 1);
    click(&mut s, Control::Apply);
    assert!(s.pages.browser.view.data.history.is_empty());
    click(&mut s, Control::Close);
    shortcut(&mut s, 'l');
    s.handle_browser_input(InputEvent::paste("冬季 风景"));
    key(&mut s, InputKey::Enter);
    assert!(
        matches!(s.pages.browser.commands.back(),Some(Command::Navigate(url)) if url.starts_with("https://www.google.com/search?q="))
    );
}

#[test]
fn tabbing_into_a_field_moves_copy_from_the_page_selection_to_that_field() {
    let mut s = browser();
    let pos = layout(area(&s), &s.pages.browser.view)
        .rect(Control::Row(0))
        .unwrap();
    s.handle_browser_input(InputEvent::mouse_down(PointerButton::Left, (pos.x, pos.y)));
    let drag = MouseInput::new(pos.x + 6, pos.y, MouseEventKind::Drag(PointerButton::Left));
    s.handle_browser_input(InputEvent::Mouse(drag));
    s.handle_browser_input(InputEvent::mouse_up(
        PointerButton::Left,
        (pos.x + 6, pos.y),
    ));
    shortcut(&mut s, 'c');
    assert_eq!(s.text_clipboard().read().unwrap(), "Welcome");
    key(&mut s, InputKey::Tab);
    assert!(s.pages.browser.view.selection.is_none());
    shortcut(&mut s, 'a');
    shortcut(&mut s, 'c');
    assert_eq!(
        s.pages.browser.commands,
        [
            Command::Activate(2),
            Command::InputKey {
                id: 2,
                key: "a".into(),
                modifiers: 2
            },
            Command::InputCopy(2)
        ]
    );
}

#[test]
fn copying_a_password_preserves_the_clipboard_and_never_requests_a_dom_copy() {
    let mut s = browser();
    s.text_clipboard().write("previous".into()).unwrap();
    click(&mut s, Control::Row(2));
    assert_eq!(
        s.pages.browser.commands.pop_front(),
        Some(Command::Activate(3))
    );
    shortcut(&mut s, 'c');
    s.pages.browser.view.selection = Some(((2, 0), (2, 7)));
    shortcut(&mut s, 'c');
    assert!(s.pages.browser.commands.is_empty());
    assert_eq!(s.text_clipboard().read().unwrap(), "previous");
}

fn graphics_browser() -> (ShellSession, (u16, u16)) {
    let mut s = browser();
    click(&mut s, Control::Mode);
    assert!(!s.pages.browser.view.graphics());
    assert!(s.pages.browser.feedback.error.is_some());
    s.pages.browser.view.image_support = true;
    click(&mut s, Control::Mode);
    let bounds = area(&s);
    assert!(!s.pages.browser.dirty);
    let v = &mut s.pages.browser.view;
    assert!(v.graphics());
    assert_eq!(v.page.tab, 1);
    let body = layout(bounds, v).body;
    let (width, height) = (u32::from(body.width) * 5, u32::from(body.height) * 10);
    v.frame = Some(Frame {
        id: 100,
        tab: 1,
        width,
        height,
        rgba: vec![0; (width * height * 4) as usize].into(),
        jpeg: None,
    });
    (s, (body.x + 1, body.y + 2))
}

#[test]
fn paste_requires_page_focus_in_both_modes() {
    for graphics in [false, true] {
        let mut s = if graphics {
            graphics_browser().0
        } else {
            browser()
        };
        s.text_clipboard().write("paste".into()).unwrap();
        if graphics {
            shortcut(&mut s, 'l');
            key(&mut s, InputKey::Tab);
            assert_eq!(s.pages.browser.view.focus, Control::Go);
        } else {
            click(&mut s, Control::Row(1));
            assert_eq!(
                s.pages.browser.commands.pop_front(),
                Some(Command::Activate(2))
            );
            Arc::make_mut(&mut s.pages.browser.view.page).focused = Some(2);
            click(&mut s, Control::Star);
            click(&mut s, Control::Apply);
            assert_eq!(s.pages.browser.view.focus, Control::Star);
        }
        shortcut(&mut s, 'v');
        s.handle_browser_input(InputEvent::paste("terminal"));
        assert!(s.pages.browser.feedback.error.is_some());
        assert!(s.pages.browser.commands.is_empty());
        if graphics {
            key(&mut s, InputKey::Escape);
        } else {
            click(&mut s, Control::Row(1));
            assert_eq!(
                s.pages.browser.commands.pop_front(),
                Some(Command::Activate(2))
            );
        }
        shortcut(&mut s, 'v');
        let expected = if graphics {
            Command::Text("paste".into())
        } else {
            Command::Input {
                id: 2,
                text: "paste".into(),
            }
        };
        assert_eq!(s.pages.browser.commands, [expected]);
        s.pages.browser.view.frame = None;
        s.pages.browser.view.editing = None;
        shortcut(&mut s, 'v');
        assert!(s.pages.browser.feedback.error.is_some());
        assert_eq!(s.pages.browser.commands.len(), 1);
    }
}

#[test]
fn reading_blocks_page_actions_and_copies_at_the_centered_position() {
    for graphics in [false, true] {
        let mut s = if graphics {
            graphics_browser().0
        } else {
            browser()
        };
        let bounds = area(&s);
        let view = &mut s.pages.browser.view;
        Arc::make_mut(&mut view.page)
            .items
            .push(item(6, Kind::Link, "Read here"));
        view.editing = Some(2);
        click(&mut s, Control::Reading);
        let v = &s.pages.browser.view;
        assert!(v.reading && !v.graphics() && v.editing.is_none());
        assert_eq!(v.lines.len(), 3);
        assert_eq!(v.lines[2].text, "Read here");
        let body = layout(bounds, v).body;
        let x = body.x + (body.width - 10) / 2;
        click(&mut s, Control::Row(2));
        shortcut(&mut s, 'c');
        s.handle_browser_input(InputEvent::paste("secret"));
        assert!(s.pages.browser.commands.is_empty());
        s.handle_browser_input(InputEvent::mouse_down(PointerButton::Left, (x, body.y)));
        s.handle_browser_input(InputEvent::Mouse(MouseInput::new(
            x + 6,
            body.y,
            MouseEventKind::Drag(PointerButton::Left),
        )));
        s.handle_browser_input(InputEvent::mouse_up(PointerButton::Left, (x + 6, body.y)));
        shortcut(&mut s, 'c');
        assert_eq!(s.text_clipboard().read().unwrap(), "Welcome");
        for _ in 0..layout(bounds, &s.pages.browser.view).controls.len() {
            key(&mut s, InputKey::Tab);
            let focus = s.pages.browser.view.focus;
            assert!(!matches!(focus, Control::Row(_)));
            if focus == Control::Reading {
                break;
            }
        }
        assert_eq!(s.pages.browser.view.focus, Control::Reading);
        key(&mut s, InputKey::Enter);
        assert!(!s.pages.browser.view.reading);
        assert_eq!(s.pages.browser.view.graphics(), graphics);
        assert!(s.pages.browser.commands.is_empty());
    }
}

#[test]
fn system_browser_only_opens_the_current_http_page_on_request() {
    let mut s = browser();
    let bounds = area(&s);
    let clipboard = s.text_clipboard();
    click(&mut s, Control::More);
    let page = &mut *s.pages.browser;
    page.view.address.set_value("https://unfinished.test/");
    assert!(
        layout(bounds, &page.view)
            .rect(Control::SystemBrowser)
            .is_some()
    );
    assert!(matches!(
        page.activate(bounds, Control::SystemBrowser, &clipboard),
        Some(FileAction::SystemBrowser(url)) if url == "https://example.org/"
    ));
    assert_eq!(page.view.panel, Panel::Web);
    for url in [
        "about:blank",
        "file:///tmp/test",
        "https://name:secret@example.com/",
    ] {
        Arc::make_mut(&mut page.view.page).url = url.into();
        page.view.panel_to(Panel::Menu, Control::Bookmarks);
        assert!(
            layout(bounds, &page.view)
                .rect(Control::SystemBrowser)
                .is_none()
        );
        assert!(
            page.activate(bounds, Control::SystemBrowser, &clipboard)
                .is_none()
        );
    }
}

#[test]
fn graphics_shortcuts_go_to_the_page_but_escape_dismisses_local_controls_first() {
    let (mut s, _) = graphics_browser();
    Arc::make_mut(&mut s.pages.browser.view.page).loading = true;
    for key in [InputKey::Escape, InputKey::F(8), InputKey::Insert] {
        s.apply_input(InputEvent::key(key));
    }
    assert_eq!(
        s.pages.browser.commands,
        ["Escape", "F8", "Insert"].map(|key| Command::Key {
            key: key.into(),
            modifiers: 0,
        })
    );
    s.pages.browser.commands.clear();
    for shortcut in ['l', 'f'] {
        s.apply_input(InputEvent::key_with_modifiers(
            InputKey::Char(shortcut),
            InputModifiers::CTRL,
        ));
        s.apply_input(InputEvent::key(InputKey::Escape));
        assert_eq!(s.pages.browser.view.panel, Panel::Web);
        assert_eq!(s.pages.browser.view.focus, Control::Canvas);
        assert!(s.pages.browser.commands.is_empty());
    }
}

#[test]
fn graphics_page_receives_playback_keys_and_composed_text() {
    let (mut s, _) = graphics_browser();
    key(&mut s, InputKey::Space);
    key(&mut s, InputKey::Char('k'));
    key(&mut s, InputKey::Char('文'));
    assert_eq!(
        s.pages.browser.commands,
        [
            Command::Key {
                key: " ".into(),
                modifiers: 0
            },
            Command::Key {
                key: "k".into(),
                modifiers: 0
            },
            Command::Text("文".into()),
        ]
    );
}

#[test]
fn graphics_double_click_tracks_the_page_and_release_not_the_video_frame() {
    let (mut s, point) = graphics_browser();
    let now = Instant::now();
    let click = |s: &mut ShellSession, point, ms| {
        let at = now + Duration::from_millis(ms);
        s.apply_input_at(InputEvent::mouse_down(PointerButton::Left, point), at);
        s.apply_input_at(InputEvent::mouse_up(PointerButton::Left, point), at);
    };
    click(&mut s, point, 0);
    s.pages.browser.view.frame.as_mut().unwrap().id += 1;
    let nearby = (point.0 + 1, point.1);
    s.apply_input_at(
        InputEvent::mouse_moved(nearby),
        now + Duration::from_millis(50),
    );
    click(&mut s, nearby, 100);
    click(&mut s, point, 200);
    Arc::make_mut(&mut s.pages.browser.view.page).document += 1;
    click(&mut s, point, 300);
    click(&mut s, point, 801);
    let actions: Vec<_> = s
        .pages
        .browser
        .commands
        .iter()
        .map(|command| {
            let Command::Pointer { action, .. } = command else {
                panic!("{command:?}")
            };
            *action
        })
        .collect();
    use Pointer::*;
    assert_eq!(
        actions,
        [
            Press,
            Release,
            Move,
            DoublePress,
            Release,
            Press,
            Release,
            Press,
            Release,
            Press,
            Release
        ]
    );
}

#[test]
fn graphics_drags_keep_their_release_across_keyboard_input() {
    let (mut s, pt) = graphics_browser();
    s.handle_browser_input(InputEvent::mouse_down(PointerButton::Left, pt));
    s.handle_browser_input(InputEvent::key_with_modifiers(
        InputKey::Right,
        InputModifiers::SHIFT,
    ));
    let end = (pt.0 + 1, pt.1);
    s.handle_browser_input(InputEvent::Mouse(MouseInput::new(
        end.0,
        end.1,
        MouseEventKind::Drag(PointerButton::Left),
    )));
    s.handle_browser_input(InputEvent::mouse_up(PointerButton::Left, end));
    assert_eq!(
        s.pages.browser.commands,
        [
            Command::Pointer {
                frame: 100,
                x: 7,
                y: 25,
                action: Pointer::Press
            },
            Command::Key {
                key: "ArrowRight".into(),
                modifiers: 8
            },
            Command::Pointer {
                frame: 100,
                x: 12,
                y: 25,
                action: Pointer::Drag
            },
            Command::Pointer {
                frame: 100,
                x: 12,
                y: 25,
                action: Pointer::Release
            },
        ]
    );
    click(&mut s, Control::Mode);
    assert!(!s.pages.browser.view.graphics());
    assert_eq!(s.pages.browser.view.page.tab, 1);
}

#[test]
fn a_cancelled_graphics_press_cannot_click_when_the_button_comes_up() {
    let (mut s, pt) = graphics_browser();
    for event in [
        InputEvent::FocusLost,
        InputEvent::Resize {
            width: 120,
            height: 36,
        },
        InputEvent::key(InputKey::Escape),
    ] {
        s.handle_browser_input(InputEvent::mouse_down(PointerButton::Left, pt));
        s.handle_browser_input(event);
        assert_eq!(s.pages.browser.view.pressed, None);
        s.handle_browser_input(InputEvent::mouse_up(PointerButton::Left, pt));
        assert_eq!(
            s.pages.browser.commands,
            [
                Command::Pointer {
                    frame: 100,
                    x: 7,
                    y: 25,
                    action: Pointer::Press
                },
                Command::CancelPointer
            ]
        );
        s.pages.browser.commands.clear();
    }
}

#[test]
fn transfers_require_the_original_picker_and_never_launch_on_completion() {
    let mut s = browser();
    s.window_owner = WindowOwner::View(WindowApplication::Browser);
    let v = &mut s.pages.browser.view;
    v.upload = Some(Upload {
        origin: "https://uploads.example.org".into(),
        id: 19,
        multiple: true,
        accept: "image/*".into(),
    });
    v.panel_to(Panel::Upload, Control::Apply);
    let root = tempfile::tempdir().unwrap();
    let platform = &s.picker_fixture(root.path());
    s.handle_browser_input_at(InputEvent::key(InputKey::Enter), Instant::now(), platform);
    let request = s.pages.browser.picker.as_ref().unwrap().0;
    s.open_browser(Some("https://example.org/next".into()));
    assert_eq!(
        s.pages.browser.links.pop_front().as_deref(),
        Some("https://example.org/next")
    );
    assert_eq!(s.active_page_id(), request);
    assert!(s.window_launches.is_empty());
    assert!(s.pages.browser.commands.is_empty());
    assert!(matches!(
        &s.pages.explorer.explorer_purpose,
        ExplorerPurpose::Pick(PickMode::Files { multiple: true, accept }) if accept == "image/*"
    ));
    s.finish_browser_picker(PageInstanceId::new(), vec![]);
    assert!(s.pages.browser.picker.is_some());
    s.apply_input_with_platform(InputEvent::key(InputKey::Escape), platform);
    assert_eq!(s.active_screen(), ShellScreen::Browser);
    assert!(s.pages.browser.picker.is_none());
    s.finish_browser_picker(request, vec![]);
    assert_eq!(
        s.pages.browser.commands.pop_front(),
        Some(Command::Upload {
            id: 19,
            paths: vec![]
        })
    );
    assert_eq!(s.pages.browser.view.panel, Panel::Web);
    let v = &mut s.pages.browser.view;
    v.transfers.push(Transfer {
        info: Download {
            id: "asset".into(),
            name: "音频.mp3".into(),
            url: "https://example.org/asset".into(),
            received: 0,
            total: Some(1024),
            state: DownloadState::InProgress,
        },
        saved: None,
        failure: None,
        target: None,
        speed: 0,
        saving: false,
    });
    v.panel_to(Panel::Save(0), Control::Apply);
    s.handle_browser_input_at(InputEvent::key(InputKey::Enter), Instant::now(), platform);
    assert!(s.pages.browser.commands.is_empty());
    let path = root.path().canonicalize().unwrap().join("音频.mp3");
    assert_eq!(s.active_screen(), ShellScreen::Explorer);
    assert!(s.submit_editor_save_as_from_explorer(platform));
    assert_eq!(s.active_screen(), ShellScreen::Browser);
    assert!(s.window_launches.is_empty());
    assert_eq!(
        s.pages.browser.view.transfers[0].target.as_ref(),
        Some(&path)
    );
    assert_eq!(
        s.pages.browser.commands.pop_front(),
        Some(Command::AcceptDownload("asset".into()))
    );
    assert!(s.pages.browser.view.transfers[0].saved.is_none());
}

#[test]
fn stale_upload_picker_does_not_answer_a_new_upload_or_bypass_authentication() {
    let mut s = browser();
    let root = tempfile::tempdir().unwrap();
    let v = &mut s.pages.browser.view;
    v.upload = Some(Upload {
        id: 41,
        origin: "https://example.org".into(),
        multiple: false,
        accept: ".txt".into(),
    });
    v.panel_to(Panel::Upload, Control::Apply);
    let enter = || InputEvent::key(InputKey::Enter);
    s.handle_browser_input_at(
        enter(),
        Instant::now(),
        &platform::mock::UnsupportedPlatform,
    );
    assert_eq!(s.active_screen(), ShellScreen::Browser);
    assert!(s.pages.browser.picker.is_none());
    let platform = &s.picker_fixture(root.path());
    let path = root.path().canonicalize().unwrap().join("upload.txt");
    std::fs::write(&path, "data").unwrap();
    s.handle_browser_input_at(enter(), Instant::now(), platform);
    assert_eq!(s.active_screen(), ShellScreen::Explorer);
    s.pages.browser.view.upload.as_mut().unwrap().id = 42;
    assert!(s.select_explorer_path(&path));
    s.confirm_picker();
    assert_eq!(s.active_screen(), ShellScreen::Browser);
    assert!(s.pages.browser.commands.is_empty());
    assert_eq!(s.pages.browser.view.upload.as_ref().unwrap().id, 42);
    s.handle_browser_input_at(enter(), Instant::now(), platform);
    assert!(s.select_explorer_path(&path));
    s.confirm_picker();
    assert_eq!(
        s.pages.browser.commands,
        [Command::Upload {
            id: 42,
            paths: vec![path]
        }]
    );
}

#[test]
fn browser_installs_from_startup_with_enter_or_a_completed_click() {
    for keyboard in [true, false] {
        let mut s = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
        s.open_browser(None);
        s.window_owner = WindowOwner::View(WindowApplication::Browser);
        let bounds = area(&s);
        let app = application(&mut s.pages.browser.app);
        app.update(web::Event::FirstRun {
            engine: Default::default(),
            can_install: true,
        });
        let offer = app.page().offer_install;
        let view = &mut s.pages.browser.view;
        view.offer_install = offer;
        view.focus = Control::Install;
        let button = layout(bounds, view).rect(Control::Install).unwrap();
        let point = (button.x, button.y);
        s.handle_browser_input(InputEvent::mouse_down(PointerButton::Left, point));
        s.handle_browser_input(InputEvent::mouse_up(
            PointerButton::Left,
            (button.x - 1, button.y),
        ));
        assert!(s.pages.browser.job.is_none());
        if keyboard {
            key(&mut s, InputKey::Tab);
            assert_eq!(s.pages.browser.view.focus, Control::Settings);
            key(&mut s, InputKey::BackTab);
            assert_eq!(s.pages.browser.view.focus, Control::Install);
            key(&mut s, InputKey::Enter);
        } else {
            click(&mut s, Control::Install);
        }
        assert_eq!(s.pages.browser.job, Some(web::Job::Install));
        assert!(s.window_launches.is_empty());
        assert_eq!(s.pages.browser.view.panel, Panel::Engine);
    }
}

#[test]
fn browser_settings_open_the_system_page_from_more_and_from_startup() {
    for installed in [true, false] {
        let mut s = browser();
        s.window_owner = WindowOwner::View(WindowApplication::Browser);
        if installed {
            click(&mut s, Control::More);
        } else {
            s.pages.browser.view.engine.running = false;
            s.pages
                .browser
                .view
                .panel_to(Panel::Engine, Control::Settings);
        }
        let bounds = area(&s);
        let rect = layout(bounds, &s.pages.browser.view)
            .rect(Control::Settings)
            .unwrap();
        s.handle_browser_input(InputEvent::mouse_down(
            PointerButton::Left,
            (rect.x, rect.y),
        ));
        s.handle_browser_input(InputEvent::mouse_up(
            PointerButton::Left,
            (rect.x, rect.y - 1),
        ));
        assert!(s.window_launches.is_empty());
        click(&mut s, Control::Settings);
        assert!(matches!(
            s.window_launches.pop_front(),
            Some(window_launch::WindowRequest::Open {
                launch: WindowLaunch::BrowserSettings,
                new_session: false,
            })
        ));
        assert_eq!(
            s.pages.browser.view.panel,
            if installed { Panel::Web } else { Panel::Engine }
        );
    }
}

#[test]
fn pasting_after_a_field_loses_focus_cannot_expose_text_in_the_address_bar() {
    let mut session = browser();
    session.pages.browser.view.focus = Control::Row(2);
    session.handle_browser_input(InputEvent::paste("hidden-value"));
    assert!(session.pages.browser.view.address.value().is_empty());
    assert!(session.pages.browser.commands.is_empty());
    assert!(session.pages.browser.feedback.error.is_some());
}

#[test]
fn cancelled_transfers_do_not_prompt_again_on_enter() {
    let mut session = browser();
    let view = &mut session.pages.browser.view;
    view.transfers.push(Transfer {
        info: Download {
            id: "test".into(),
            name: "aborted.zip".into(),
            url: String::new(),
            total: None,
            received: 0,
            state: DownloadState::Cancelled,
        },
        failure: None,
        target: None,
        saved: None,
        speed: 0,
        saving: false,
    });
    view.panel_to(Panel::Downloads, Control::Row(0));
    key(&mut session, InputKey::Enter);
    assert_eq!(session.pages.browser.view.panel, Panel::Downloads);
    assert!(session.pages.browser.picker.is_none());
}

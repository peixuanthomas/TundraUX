use super::*;
use ratatui::{Terminal, backend::TestBackend};
use serde_json::{Value, json};

fn conversation(replies: &[Value]) -> (io::Result<bool>, Vec<Value>) {
    let (client, mut server) = UnixStream::pair().unwrap();
    for reply in replies {
        let bytes = serde_json::to_vec(reply).unwrap();
        server
            .write_all(&(bytes.len() as u32).to_ne_bytes())
            .unwrap();
        server.write_all(&bytes).unwrap();
    }
    server.shutdown(std::net::Shutdown::Write).unwrap();
    let outcome = sign_in(client, "demo", Zeroizing::new("a 演示 \"pass\"".into()));
    let mut requests = vec![];
    let mut header = [0; 4];
    while server.read_exact(&mut header).is_ok() {
        let mut bytes = vec![0; u32::from_ne_bytes(header) as usize];
        server.read_exact(&mut bytes).unwrap();
        requests.push(serde_json::from_slice(&bytes).unwrap());
    }
    (outcome, requests)
}

#[test]
fn password_is_sent_once_and_the_desktop_starts_only_after_authentication() {
    let (result, requests) = conversation(&[
        json!({"type":"auth_message","auth_message_type":"info"}),
        json!({"type":"auth_message","auth_message_type":"secret"}),
        json!({"type":"success"}),
        json!({"type":"success"}),
    ]);
    assert!(result.unwrap());
    assert_eq!(
        requests,
        vec![
            json!({"type":"create_session","username":"demo"}),
            json!({"type":"post_auth_message_response","response":null}),
            json!({"type":"post_auth_message_response","response":"a 演示 \"pass\""}),
            json!({"type":"start_session","cmd":["/usr/local/bin/tundraux-desktop"],"env":[]}),
        ]
    );
}

#[test]
fn rejects_missing_and_unexpected_challenges_and_never_replays_passwords() {
    let challenge = json!({"type":"auth_message","auth_message_type":"secret"});
    for mut messages in [
        vec![json!({"type":"success"})],
        vec![json!({"type":"auth_message","auth_message_type":"visible"})],
        vec![challenge.clone(), challenge.clone()],
    ] {
        messages.push(json!({"type":"success"}));
        let (result, requests) = conversation(&messages);
        assert!(!result.unwrap());
        assert_eq!(requests.last().unwrap(), &json!({"type":"cancel_session"}));
        assert_eq!(requests.len(), messages.len());
    }
    for kind in ["auth_error", "error"] {
        let (result, requests) = conversation(&[
            challenge.clone(),
            json!({"type":"error","error_type":kind}),
            json!({"type":"success"}),
        ]);
        assert_eq!(result.ok(), (kind == "auth_error").then_some(false));
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[2], json!({"type":"cancel_session"}));
    }
}

#[test]
fn both_languages_mask_passwords_and_allow_an_immediate_retry() {
    for locale in ["en-US", "zh-CN"] {
        let _language = i18n::enter_snapshot(Arc::new(
            i18n::LanguageSnapshot::load_startup(
                concat!(env!("CARGO_MANIFEST_DIR"), "/../ascii-assets/assets"),
                locale,
                1,
            )
            .snapshot,
        ));
        for (width, height) in [(108, 20), (120, 36), (180, 50)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            let theme = TundraTheme::default_dark();
            let banner = Text::from("ridge\n".repeat(20));
            let mut form = login_form("demo".into());
            let area = Rect::new(0, 0, width, height);
            let mut main = area;
            for attempt in ["first-secret", "retry-123"] {
                assert_eq!(form.selected, 1);
                form.handle_event(InputEvent::Paste(attempt.into()), main);
                terminal
                    .draw(|frame| {
                        main = render(
                            frame,
                            &form,
                            &banner,
                            &theme,
                            ButtonFrame::new(None, None, &theme),
                        );
                    })
                    .unwrap();
                let screen = terminal
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .map(|cell| cell.symbol())
                    .filter(|symbol| *symbol != " ")
                    .collect::<String>();
                assert!(screen.contains("demo"));
                assert_eq!(screen.contains("ridge"), height >= 36);
                assert!(screen.contains(&"•".repeat(attempt.len())));
                assert!(!screen.contains(attempt));
                assert!(screen.contains(&i18n::tr!("ui-greeter-login").replace(' ', "")));
                assert!(screen.contains(&i18n::tr!("ui-greeter-power").replace(' ', "")));
                assert_eq!(
                    form.handle_event(InputEvent::key(Key::Enter), main),
                    FormEvent::Action(FormAction::Submit)
                );
                assert_eq!(take_password(&mut form).as_str(), attempt);
                assert!(form.fields[1].input.is_none());
                assert!(form.fields[1].value.is_empty());
                form.message = i18n::tr!("shell-invalid-username-or-password");
            }
        }
    }
}

#[test]
fn power_needs_a_click_inside_the_same_button_and_defaults_to_cancel() {
    let area = Rect::new(0, 0, 108, 20);
    let mut form = login_form(String::new());
    assert_eq!(form.selected, 0);
    let target = form.layout(area).form_buttons[0].1;
    let point = (target.x, target.y);
    form.handle_event(InputEvent::mouse_down(MouseButton::Left, point), area);
    assert_eq!(
        form.handle_event(InputEvent::mouse_up(MouseButton::Left, (0, 0)), area),
        FormEvent::None
    );
    form.handle_event(InputEvent::mouse_down(MouseButton::Left, point), area);
    assert_eq!(
        form.handle_event(InputEvent::mouse_up(MouseButton::Left, point), area),
        FormEvent::Action(FormAction::Custom("power".into()))
    );
    assert_eq!(
        power_form().handle_event(InputEvent::key(Key::Enter), area),
        FormEvent::Action(FormAction::Cancel)
    );
}

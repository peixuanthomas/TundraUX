//! The Ubuntu sign-in screen runs outside the workspace. Only greetd opens a PAM session.
use platform::ManagedCommand;
use ratatui::{Frame, layout::Rect, text::Text, widgets::Paragraph};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    process::{Command, Stdio},
    sync::Arc,
    time::Duration,
};
use ui::{
    InputEvent, Key, MouseButton, MouseEventKind, RenderContext, TundraTheme,
    components::{
        ButtonFrame, FormAction, FormButton, FormDialog, FormEvent, FormField, contains_point,
    },
};
use zeroize::Zeroizing;

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Request<'a> {
    CreateSession {
        username: &'a str,
    },
    PostAuthMessageResponse {
        response: Option<&'a str>,
    },
    StartSession {
        cmd: [&'a str; 1],
        env: [&'a str; 0],
    },
    CancelSession,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Reply {
    AuthMessage { auth_message_type: String },
    Error { error_type: String },
    Success,
}

fn exchange(socket: &mut UnixStream, request: Request<'_>) -> io::Result<Reply> {
    // greetd-ipc(7) prefixes JSON with a native-endian u32, including password replies.
    let packet = Zeroizing::new(serde_json::to_vec(&request)?);
    socket.write_all(&(packet.len() as u32).to_ne_bytes())?;
    socket.write_all(&packet)?;
    drop(packet);
    let mut size = [0; 4];
    socket.read_exact(&mut size)?;
    let size = u32::from_ne_bytes(size) as usize;
    if size > 64 * 1024 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut reply = vec![0; size];
    socket.read_exact(&mut reply)?;
    Ok(serde_json::from_slice(&reply)?)
}

fn sign_in(
    mut socket: UnixStream,
    username: &str,
    password: Zeroizing<String>,
) -> io::Result<bool> {
    socket.set_read_timeout(Some(Duration::from_secs(20)))?;
    socket.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut secret = Some(password);
    let mut reply = exchange(&mut socket, Request::CreateSession { username })?;
    loop {
        match reply {
            Reply::AuthMessage { auth_message_type } => {
                let answer = match auth_message_type.as_str() {
                    "secret" if secret.is_some() => secret.take(),
                    "info" | "error" => None,
                    _ => {
                        // Never replay the password into another prompt or a visible response.
                        exchange(&mut socket, Request::CancelSession)?;
                        return Ok(false);
                    }
                };
                reply = exchange(
                    &mut socket,
                    Request::PostAuthMessageResponse {
                        response: answer.as_ref().map(|text| text.as_str()),
                    },
                )?;
            }
            Reply::Success if secret.is_none() => {
                return match exchange(
                    &mut socket,
                    Request::StartSession {
                        cmd: ["/usr/local/bin/tundraux-desktop"],
                        env: [],
                    },
                )? {
                    Reply::Success => Ok(true),
                    _ => {
                        let _ = exchange(&mut socket, Request::CancelSession);
                        Err(io::ErrorKind::ConnectionAborted.into())
                    }
                };
            }
            Reply::Success => {
                exchange(&mut socket, Request::CancelSession)?;
                return Ok(false);
            }
            Reply::Error { error_type } => {
                // greetd keeps the failed conversation until the greeter explicitly cancels it.
                let _ = exchange(&mut socket, Request::CancelSession);
                return if error_type == "auth_error" {
                    Ok(false)
                } else {
                    Err(io::ErrorKind::ConnectionAborted.into())
                };
            }
        }
    }
}

fn owner() -> Option<String> {
    let uid = fs::read_to_string("/etc/tundraux/owner")
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()?;
    platform::management::users::accounts(Some(&uid.to_string()))
        .ok()?
        .into_iter()
        .find(|user| user.uid == uid && user.local && !user.system)
        .map(|user| user.username)
}

fn login_form(username: String) -> FormDialog {
    let mut password = FormField::text("password", i18n::tr!("shell-password"), "");
    password.secret = true;
    let mut form = FormDialog::new(
        "login",
        i18n::tr!("ui-greeter-title"),
        vec![
            FormField::text("username", i18n::tr!("management-field-username"), username),
            password,
        ],
    );
    form.selected = usize::from(!form.fields[0].value.is_empty());
    form.message = i18n::tr!("ui-greeter-hint");
    form.buttons = vec![
        FormButton::new(
            "power",
            i18n::tr!("ui-greeter-power"),
            FormAction::Custom("power".into()),
        ),
        FormButton {
            shortcut: Some(Key::F(10)),
            ..FormButton::new("login", i18n::tr!("ui-greeter-login"), FormAction::Submit)
        },
    ];
    form
}

fn power_form() -> FormDialog {
    let mut form = FormDialog::new("power", i18n::tr!("ui-greeter-power"), vec![]);
    form.message = i18n::tr!("ui-greeter-confirm-power");
    form.submit_label = Some(i18n::tr!("ui-greeter-power"));
    form.selected = 1;
    form
}

fn take_password(form: &mut FormDialog) -> Zeroizing<String> {
    form.selected = usize::from(!form.fields[0].value.is_empty());
    let field = &mut form.fields[1];
    field.input = None;
    Zeroizing::new(std::mem::take(&mut field.value))
}

fn render(
    frame: &mut Frame<'_>,
    form: &FormDialog,
    banner: &Text<'_>,
    theme: &TundraTheme,
    buttons: ButtonFrame,
) -> Rect {
    let area = frame.area();
    frame.buffer_mut().set_style(area, theme.body_style());
    let mut main = area;
    let height = banner.height() as u16;
    let width = banner.width() as u16;
    if width > 0 && width <= area.width && height + 16 <= area.height {
        let top = area.y + (area.height - height - 16) / 2;
        frame.render_widget(
            Paragraph::new(banner.clone()).style(theme.body_style()),
            Rect::new(area.x + (area.width - width) / 2, top, width, height),
        );
        main.y = top + height;
        main.height = 16;
    }
    let mut context = RenderContext::from_theme(theme, Default::default(), Default::default());
    context.buttons = Some(buttons);
    form.render_frame(frame, main, &context);
    main
}

pub(super) fn run() -> io::Result<()> {
    let socket = std::env::var_os("GREETD_SOCK").ok_or(io::ErrorKind::NotConnected)?;
    let user = platform::linux::identity::LinuxUserContext::current()?;
    if user.username != "tundra" || user.process.uid == 0 {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    // Prevent another process of the greeter account from reading the authentication exchange.
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let language = fs::read_to_string("/etc/tundraux/language").unwrap_or_default();
    let locale = if language.trim() == "zh-CN" {
        "zh-CN"
    } else {
        "en-US"
    };
    let _language = i18n::enter_snapshot(Arc::new(
        i18n::LanguageSnapshot::load_startup("/opt/tundraux/assets", locale, 1).snapshot,
    ));
    let theme = TundraTheme::default_dark();
    let banner = Text::from(shell::banner_lines().unwrap_or_default().join("\n"));
    let mut terminal = shell::TerminalGuard::enter(io::stdout())?;
    terminal.enable_keyboard_reporting()?;
    let mut form = login_form(owner().unwrap_or_default());
    let mut login = None;
    let mut buttons = ButtonFrame::new(None, None, &theme);
    loop {
        let mut main = Rect::default();
        terminal.terminal_mut().draw(|frame| {
            main = render(frame, &form, &banner, &theme, buttons.clone());
        })?;
        let event = shell::crossterm_event_to_input(crossterm::event::read()?);
        let mut next = ButtonFrame::new(None, None, &theme);
        if event == InputEvent::FocusLost {
            next.keyboard_focus_visible = false;
            if login.is_none() {
                drop(take_password(&mut form));
            }
        }
        if let InputEvent::Mouse(mouse) = &event {
            let hit = buttons
                .regions()
                .into_iter()
                .find(|button| contains_point(button.area, mouse.column(), mouse.row()));
            next.keyboard_focus_visible = false;
            if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                next.pressed = hit.clone();
            }
            if !matches!(mouse.kind, MouseEventKind::Up(_)) {
                next.hovered = hit;
            }
        }
        buttons = next;
        match form.handle_event(event, main) {
            FormEvent::Action(FormAction::Custom(_)) => {
                drop(take_password(&mut form));
                login = Some(std::mem::replace(&mut form, power_form()));
            }
            FormEvent::Action(FormAction::Cancel) => {
                if let Some(previous) = login.take() {
                    form = previous;
                }
            }
            FormEvent::Action(FormAction::Submit) => {
                if let Some(previous) = login.take() {
                    if Command::new("/usr/bin/systemctl")
                        .args(["--no-ask-password", "poweroff"])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status_managed()
                        .is_ok_and(|status| status.success())
                    {
                        return terminal.restore();
                    }
                    form = previous;
                    form.message = i18n::tr!("ui-greeter-power-failed");
                    form.message_error = true;
                    continue;
                }
                let password = take_password(&mut form);
                let username = form.fields[0].value.trim();
                if username.is_empty()
                    || password.is_empty()
                    || matches!(username, "tundra" | "root")
                {
                    form.message = i18n::tr!("shell-invalid-username-or-password");
                    form.message_error = true;
                    continue;
                }
                form.message = i18n::tr!("ui-greeter-busy");
                form.message_error = false;
                terminal.terminal_mut().draw(|frame| {
                    render(frame, &form, &banner, &theme, buttons.clone());
                })?;
                form.message = match UnixStream::connect(&socket)
                    .and_then(|stream| sign_in(stream, username, password))
                {
                    Ok(true) => return terminal.restore(),
                    Ok(false) => i18n::tr!("shell-invalid-username-or-password"),
                    Err(_) => i18n::tr!("ui-greeter-unavailable"),
                };
                form.message_error = true;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/greeter.rs"]
mod tests;

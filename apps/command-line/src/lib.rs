#![doc = include_str!("../README.md")]

mod help;
mod lifecycle;
pub use help::help;
pub use lifecycle::LIFECYCLE;

pub const RESOURCES: tundra_sdk::ApplicationResources = tundra_sdk::ApplicationResources {
    english: include_str!("../locales/en-US/command-line.ftl"),
    chinese: include_str!("../locales/zh-CN/command-line.ftl"),
};

use tundra_sdk::terminal::{ClosePrompt, Effect, Event, Page, Status, TerminalTemplate};
use tundra_sdk::{App, Close, Instance, Launch, msg};

pub fn create() -> Instance<TerminalTemplate> {
    Instance::new(CommandLine::default())
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct CommandLine {
    program: Option<String>,
    wait_for_enter: Option<bool>,
    status: Status,
    close: Option<ClosePrompt>,
}

impl CommandLine {
    fn primary(&self) -> Option<Effect> {
        match self.status {
            Status::Running => None,
            Status::Exited(_) if self.wait_for_enter == Some(true) => Some(Effect::Return),
            _ => Some(Effect::Restart),
        }
    }
    fn can_return(&self) -> bool {
        self.status != Status::Running && self.program.is_some()
    }
}

impl App<TerminalTemplate> for CommandLine {
    fn start(&mut self, _: Launch) -> Vec<Effect> {
        *self = Self::default();
        Vec::new()
    }

    fn update(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Program {
                title,
                wait_for_enter,
            } => {
                self.program = Some(title);
                self.wait_for_enter = wait_for_enter;
            }
            Event::Exited { code, success } if self.status == Status::Running => {
                self.status = Status::Exited(i32::try_from(code).unwrap_or(i32::MAX));
                self.close = None;
                if self.wait_for_enter == Some(false) || (success && self.wait_for_enter.is_none())
                {
                    return vec![Effect::Return];
                }
            }
            Event::Failed => {
                self.status = Status::Failed;
                self.close = None;
            }
            Event::Confirm => {
                if let Some(effect) = self.primary() {
                    if effect == Effect::Restart {
                        self.status = Status::Running;
                    }
                    return vec![effect];
                }
            }
            Event::Return if self.can_return() => return vec![Effect::Return],
            _ => {}
        }
        Vec::new()
    }

    fn page(&self) -> Page<'_> {
        Page {
            id: "command-line",
            program: self.program.as_deref(),
            status: self.status,
            primary: self.primary(),
            can_return: self.can_return(),
            message: match self.status {
                Status::Exited(code) if self.wait_for_enter == Some(true) => {
                    Some(msg!("app-command-line-wait-for-enter", code = code).into())
                }
                _ => None,
            },
            close: self.close.as_ref(),
        }
    }

    fn request_close(&mut self) -> Close {
        if self.status != Status::Running {
            return Close::Allow;
        }
        let (title, message) = if let Some(program) = &self.program {
            (
                msg!("app-command-line-close-program-title"),
                msg!(
                    "app-command-line-close-program-message",
                    program = program.clone()
                ),
            )
        } else {
            (
                msg!("app-command-line-close-title"),
                msg!("app-command-line-close-message"),
            )
        };
        self.close = Some(ClosePrompt {
            title: title.into(),
            message: message.into(),
            cancel: msg!("app-command-line-cancel").into(),
            confirm: msg!("app-command-line-terminate").into(),
        });
        Close::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_program_exit_policy_and_restart_are_per_session() {
        for (wait, success, returns) in [
            (None, true, true),
            (None, false, false),
            (Some(false), false, true),
            (Some(true), true, false),
        ] {
            let mut app = create();
            app.start(Launch::default());
            app.update(Event::Program {
                title: "测试".into(),
                wait_for_enter: wait,
            });
            assert_eq!(app.request_close(), Close::Wait);
            assert_eq!(app.page().primary, None);
            assert!(app.update(Event::Confirm).is_empty());
            let effects = app.update(Event::Exited { code: 42, success });
            assert_eq!(effects.contains(&Effect::Return), returns);
            assert_eq!(app.request_close(), Close::Allow);
            assert!(app.page().close.is_none());
            if !returns {
                assert!(app.page().can_return);
                assert_eq!(
                    app.page().primary,
                    Some(if wait == Some(true) {
                        Effect::Return
                    } else {
                        Effect::Restart
                    })
                );
                assert_eq!(
                    app.update(Event::Confirm),
                    [if wait == Some(true) {
                        Effect::Return
                    } else {
                        Effect::Restart
                    }]
                );
            }
        }
    }

    #[test]
    fn failure_allows_retry_and_only_external_programs_can_return_early() {
        let mut app = create();
        app.start(Launch::default());
        app.update(Event::Failed);
        assert!(app.update(Event::Return).is_empty());
        assert_eq!(app.update(Event::Confirm), [Effect::Restart]);
        assert!(app.update(Event::Confirm).is_empty());
        app.update(Event::Program {
            title: "foo".into(),
            wait_for_enter: Some(true),
        });
        app.update(Event::Failed);
        assert_eq!(app.update(Event::Return), [Effect::Return]);
        assert_eq!(app.update(Event::Confirm), [Effect::Restart]);
    }

    #[test]
    fn close_prompts_and_exit_messages_follow_language_changes() {
        RESOURCES.validate().unwrap();
        let mut app = create();
        app.start(Launch::default());
        app.update(Event::Program {
            title: "日志 e\u{301}".into(),
            wait_for_enter: Some(true),
        });
        assert_eq!(app.request_close(), Close::Wait);
        let close = app.page().close.unwrap().clone();
        app.update(Event::Exited {
            code: 8,
            success: false,
        });
        for (code, label) in [("en-US", "Terminate"), ("zh-CN", "终止")] {
            RESOURCES
                .with_language(code, || {
                    assert!(close.message.render_current().contains("日志 e\u{301}"));
                    assert!(close.confirm.render_current().contains(label));
                    assert!(app.page().message.unwrap().render_current().contains('8'));
                })
                .unwrap();
        }
    }
}

pub const PREFERENCES: tundra_sdk::settings::Preferences = {
    use tundra_sdk::settings::{Application, Field, Preferences};
    Preferences {
        owner: Application::CommandLine,
        name: "app-command-line-name",
        fields: &[Field::CommandLineShell, Field::LauncherShell],
    }
};

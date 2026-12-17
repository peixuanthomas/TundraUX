use super::{Installed, Packages};
use tundra_sdk::{
    Choice, Command, Effect, Notification, Record, RequestId, ServiceResult, SystemRequest, Text,
    msg,
};

#[derive(Clone)]
pub(super) struct LaunchTarget {
    id: String,
    name: String,
}

impl LaunchTarget {
    pub(super) fn from_record(row: &Record) -> Self {
        Self {
            id: row.id.clone(),
            name: row.cells.first().unwrap_or(&row.id).clone(),
        }
    }

    fn label(&self) -> String {
        if self.name == self.id {
            self.name.clone()
        } else {
            msg!(
                "app-packages-target-label",
                name = &self.name,
                id = &self.id
            )
            .render_current()
        }
    }
}

enum ChoicePurpose {
    Package(Vec<LaunchTarget>),
    Command(String),
}

pub(super) struct LauncherChoice {
    pub(super) menu: Choice,
    purpose: ChoicePurpose,
}

#[derive(Default)]
pub(super) struct Launcher {
    pub(super) allowed: bool,
    pub(super) recent: Vec<LaunchTarget>,
    pub(super) choice: Option<LauncherChoice>,
    lookup: Option<(RequestId, String)>,
}

impl Launcher {
    pub(super) fn dismiss(&mut self) -> Vec<Effect> {
        self.choice = None;
        self.lookup
            .take()
            .map(|(id, _)| Effect::Cancel(id))
            .into_iter()
            .collect()
    }

    pub(super) fn status(&self) -> Option<Text> {
        self.lookup
            .as_ref()
            .map(|(_, name)| msg!("app-packages-looking-up-launcher", name = name).into())
    }

    pub(super) fn language_changed(&mut self) {
        if let Some(choice) = &mut self.choice
            && let ChoicePurpose::Package(targets) = &choice.purpose
        {
            for ((_, label), target) in choice.menu.items.iter_mut().zip(targets) {
                *label = target.label();
            }
        }
    }
}

impl Packages {
    pub(super) fn launcher_actions(&self, selected: &[&str]) -> Vec<Command> {
        if !self.launcher.allowed {
            return Vec::new();
        }
        let has_installed = self.ready_list.is_some()
            && self.scope == Installed
            && selected.iter().any(|id| self.is_installed(id));
        let mut actions = Vec::new();
        if has_installed {
            actions.push(Command::new(
                "add-to-launcher",
                msg!("app-packages-add-to-launcher"),
            ));
        }
        if !self.launcher.recent.is_empty() {
            let mut recent = Command::new(
                "add-recent-to-launcher",
                msg!(if has_installed {
                    "app-packages-add-recent-to-launcher"
                } else {
                    "app-packages-add-to-launcher"
                }),
            );
            recent.completion_action = true;
            actions.push(recent);
        }
        if self.launcher.lookup.is_some() || self.pending_write.is_some() {
            for action in &mut actions {
                action.disabled = Some(msg!("app-packages-operation-running").into());
            }
        }
        actions
    }

    pub(super) fn add_to_launcher(&mut self, recent: bool) -> Vec<Effect> {
        if !self.launcher.allowed
            || self.launcher.lookup.is_some()
            || self.launcher.choice.is_some()
            || self.pending_write.is_some()
        {
            return Vec::new();
        }
        let targets = if recent {
            self.launcher.recent.clone()
        } else if self.ready_list.is_some() && self.scope == Installed {
            let selected = self.selected();
            selected
                .into_iter()
                .filter(|id| self.is_installed(id))
                .filter_map(|id| self.row(id))
                .map(LaunchTarget::from_record)
                .collect()
        } else {
            Vec::new()
        };
        match targets.as_slice() {
            [] => Vec::new(),
            [target] => self.find_launcher_commands(target.clone()),
            _ => {
                self.launcher.choice = Some(LauncherChoice {
                    menu: Choice {
                        title: msg!("app-packages-choose-launcher-package").into(),
                        items: targets
                            .iter()
                            .map(|target| (target.id.clone(), target.label()))
                            .collect(),
                    },
                    purpose: ChoicePurpose::Package(targets),
                });
                Vec::new()
            }
        }
    }

    pub(super) fn choose_launcher_item(&mut self, choice: Option<String>) -> Vec<Effect> {
        let Some(id) = choice else {
            return self.launcher.dismiss();
        };
        let Some(choice) = &self.launcher.choice else {
            return Vec::new();
        };
        if !choice
            .menu
            .items
            .iter()
            .any(|(candidate, _)| candidate == &id)
        {
            return Vec::new();
        }
        let choice = self
            .launcher
            .choice
            .take()
            .expect("matching launcher choice");
        match choice.purpose {
            ChoicePurpose::Package(targets) => {
                let target = targets
                    .into_iter()
                    .find(|target| target.id == id)
                    .expect("listed package");
                self.find_launcher_commands(target)
            }
            ChoicePurpose::Command(name) => vec![Effect::AddLauncherCommand { name, command: id }],
        }
    }

    fn find_launcher_commands(&mut self, target: LaunchTarget) -> Vec<Effect> {
        let id = self.next_request();
        self.launcher.lookup = Some((id, target.name));
        vec![Effect::Request(
            id,
            SystemRequest::LauncherCommands { target: target.id },
        )]
    }

    pub(super) fn launcher_result(&mut self, id: RequestId, result: ServiceResult) -> Vec<Effect> {
        if !self
            .launcher
            .lookup
            .as_ref()
            .is_some_and(|(pending, _)| *pending == id)
        {
            return Vec::new();
        }
        let (_, name) = self
            .launcher
            .lookup
            .take()
            .expect("matching launcher lookup");
        match result {
            ServiceResult::LauncherCommands(commands) if commands.len() > 1 => {
                self.launcher.choice = Some(LauncherChoice {
                    menu: Choice {
                        title: msg!("app-packages-choose-launcher-command", name = &name).into(),
                        items: commands
                            .into_iter()
                            .map(|command| (command.clone(), command))
                            .collect(),
                    },
                    purpose: ChoicePurpose::Command(name),
                });
                Vec::new()
            }
            ServiceResult::LauncherCommands(mut commands) => vec![Effect::AddLauncherCommand {
                name,
                command: commands.pop().unwrap_or_default(),
            }],
            ServiceResult::Failed(_) | ServiceResult::Unknown(_) => {
                vec![Effect::AddLauncherCommand {
                    name,
                    command: String::new(),
                }]
            }
            ServiceResult::Denied(reason) => vec![Effect::Notify(Notification::Error(reason))],
            _ => Vec::new(),
        }
    }
}

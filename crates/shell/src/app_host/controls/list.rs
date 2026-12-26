use super::*;

pub(super) struct ListHost {
    pub app: Box<dyn crate::process_host::list::HostedList>,
    pub view: ListDetailController,
    pub services: Option<Services>,
    pub can_add_to_launcher: bool,
}

impl ListHost {
    pub(super) fn update(
        &mut self,
        event: Event,
        window: &mut HostWindow,
        notifications: &mut session_core::NotificationCenter,
    ) -> io::Result<()> {
        if let Event::Command(id) = &event {
            let page = self.app.page();
            if !page
                .actions
                .iter()
                .chain(&page.categories)
                .chain(&page.refresh)
                .any(|command| command.id == *id && command.disabled.is_none())
            {
                return Ok(());
            }
        }
        let effects = self.app.update(event);
        self.apply(effects, window, notifications)
    }

    pub(super) fn apply(
        &mut self,
        effects: Vec<Effect>,
        window: &mut HostWindow,
        notifications: &mut session_core::NotificationCenter,
    ) -> io::Result<()> {
        for effect in effects {
            match effect {
                Effect::Request(id, request) => {
                    let Some(service) = &mut self.services else {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    };
                    service.submit(id, request);
                    if let Some(configuration) = service.configuration.take() {
                        let request = WindowRequest::Open {
                            launch: WindowLaunch::PackageConfig(configuration),
                            new_session: true,
                        };
                        window.output.push_back(AppToShell::OpenApp(request));
                    }
                }
                Effect::Cancel(id) => {
                    if let Some(service) = &mut self.services {
                        service.cancel(id);
                    }
                }
                Effect::AddLauncherCommand { name, command } => {
                    if self.can_add_to_launcher {
                        let request = WindowRequest::AddLauncherCommand { name, command };
                        window.output.push_back(AppToShell::OpenApp(request));
                    }
                }
                Effect::Notify(notification) => notify(notifications, notification),
            }
        }
        let page = self.app.page();
        self.view.sync(&page);
        if let Some(service) = &mut self.services {
            service.set_launcher_available(
                page.actions
                    .iter()
                    .any(|action| action.completion_action && action.disabled.is_none()),
            );
        }
        Ok(())
    }
}

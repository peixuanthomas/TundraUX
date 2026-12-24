use super::*;
use crate::session::window_launch::{WindowApplication, WindowOwner};

impl Workspace {
    pub(super) fn instance(&self, role: WindowApplication) -> Option<SessionId> {
        self.windows.iter().rev().find_map(|(&id, w)| {
            (w.launch.application() == role
                && !w.launch_error
                && !matches!(
                    w.close,
                    CloseProgress::Exiting | CloseProgress::Cleaning(_) | CloseProgress::Waiting
                )
                && !matches!(
                    w.state,
                    ProcessState::Exited { .. } | ProcessState::ForceStopping
                ))
            .then_some(id)
        })
    }

    // These windows cover the split tree without modifying its selection or history.
    pub(super) fn layer(&self) -> Option<SessionId> {
        self.instance(WindowApplication::Setup)
            .or_else(|| self.instance(WindowApplication::Launcher))
            .or_else(|| {
                if self.selection.focused().is_none() {
                    self.instance(WindowApplication::Home)
                } else {
                    None
                }
            })
    }

    pub(super) fn foreground(&self) -> Option<SessionId> {
        self.layer().or_else(|| self.selection.focused())
    }

    pub(in crate::session) fn shows_taskbar(&self) -> bool {
        !self.taskbar_order.is_empty()
            && self.instance(WindowApplication::Setup).is_none()
            && self.instance(WindowApplication::Launcher).is_none()
    }

    pub(super) fn ensure_desktop(&mut self, state: &ShellSession) -> io::Result<bool> {
        if self.shutdown
            || self.pending_global.is_some()
            || self.pending_update.is_some()
            || self.pending_reset.is_some()
            || state.window_owner != WindowOwner::Shell
            || state.auth_session().is_none()
            || WorkerConnection::current().is_none()
        {
            return Ok(false);
        }
        let launch = match state.content_screen() {
            ShellScreen::FirstRunSetup => WindowLaunch::Setup,
            ShellScreen::Home => WindowLaunch::Home,
            _ => return Ok(false),
        };
        if self.windows.values().any(|w| w.launch == launch) {
            return Ok(false);
        }
        self.open(launch, state.auth_session())?;
        Ok(true)
    }

    pub(super) fn show_launcher(
        &mut self,
        state: &ShellSession,
        select: Option<std::ffi::OsString>,
        command: Option<(String, String)>,
    ) -> io::Result<()> {
        if self.instance(WindowApplication::Launcher).is_none()
            && self.instance(WindowApplication::Setup).is_none()
            && state.auth_session().is_some()
            && !state.is_strict_guest()
        {
            self.open(
                WindowLaunch::Launcher { select, command },
                state.auth_session(),
            )?;
        }
        Ok(())
    }

    pub(super) fn finish_setup(&mut self, state: &mut ShellSession, id: SessionId) {
        if let Some(session) = state.pending_personalization_session.clone() {
            state.attach_system_session(session);
            if state.content_screen() == ShellScreen::Home {
                state.pages.common.first_run_guide = true;
                use tundra_sdk::App;
                if let Some(message) = crate::process_host::registry::Entry::Setup
                    .model::<tundra_sdk::wizard::WizardTemplate>()
                    .page()
                    .complete_notice
                {
                    state.notify_status(message);
                }
                self.request_close(id);
            }
        }
    }
}

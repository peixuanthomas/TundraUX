use super::*;
use crate::session::window_launch::PickMode;
use tundra_sdk::media::{Command, Control, Effect, Event, Picker, PlayerTemplate, Status};
use ui::player::PlayerController;
use workspace_protocol::MusicCommand;

pub(super) struct PlayerHost {
    pub app: Box<dyn App<PlayerTemplate>>,
    pub view: PlayerController,
    watchdog: AppWatchdog,
    worker: Option<audio_runtime::Player>,
    commands: VecDeque<Command>,
}

impl PlayerHost {
    pub(super) fn new(app: Box<dyn App<PlayerTemplate>>, watchdog: AppWatchdog) -> Self {
        Self {
            app,
            view: PlayerController::default(),
            watchdog,
            worker: None,
            commands: VecDeque::new(),
        }
    }

    pub(super) fn update(
        &mut self,
        event: Event,
        window: &mut HostWindow,
        notifications: &mut app::NotificationCenter,
    ) -> io::Result<()> {
        let effects = self.app.update(event);
        self.apply(effects, window, notifications)
    }

    pub(super) fn apply(
        &mut self,
        effects: Vec<Effect>,
        window: &mut HostWindow,
        notifications: &mut app::NotificationCenter,
    ) -> io::Result<()> {
        for effect in effects {
            match effect {
                Effect::Pick(request, picker) => {
                    let launch = WindowLaunch::ExplorerPicker {
                        request,
                        mode: PickMode::music(picker == Picker::Folder),
                    };
                    window
                        .output
                        .push_back(AppToShell::OpenApp(serde_json::to_value(
                            WindowRequest::Open {
                                launch,
                                new_session: false,
                            },
                        )?));
                }
                Effect::Playback(command) => self.commands.push_back(command),
                Effect::Notify(notification) => notify(notifications, notification),
                Effect::ResolveError => notifications.resolve_alert(DEFAULT_ALERT_KEY),
            }
        }
        Ok(())
    }

    pub(super) fn receive(
        &mut self,
        message: ShellToApp,
        window: &mut HostWindow,
        notifications: &mut app::NotificationCenter,
    ) -> io::Result<bool> {
        let event = match message {
            ShellToApp::FilePickerResult { request, paths } => {
                Event::Picked(request, paths.into_iter().map(|p| p.0).collect())
            }
            ShellToApp::OpenMusic(paths) => Event::Open(paths.into_iter().map(|p| p.0).collect()),
            ShellToApp::ControlMusic(command)
                if self.app.page().player.snapshot.status != Status::Stopped =>
            {
                match command {
                    MusicCommand::Previous => Event::Activate(Control::Previous),
                    MusicCommand::Toggle => Event::Activate(Control::Toggle),
                    MusicCommand::Next => Event::Activate(Control::Next),
                    MusicCommand::Seek(position) => Event::Seek(position),
                }
            }
            _ => return Ok(false),
        };
        self.update(event, window, notifications)?;
        Ok(true)
    }

    pub(super) fn poll(
        &mut self,
        window: &mut HostWindow,
        notifications: &mut app::NotificationCenter,
    ) -> io::Result<bool> {
        let Some(snapshot) =
            window.poll_player(&self.watchdog, &mut self.worker, &mut self.commands, || {
                self.app.page().player.snapshot.clone()
            })
        else {
            return Ok(false);
        };
        self.update(Event::Playback(snapshot), window, notifications)?;
        Ok(true)
    }

    pub(super) fn stop(&mut self) {
        self.commands.clear();
        self.worker = None;
    }
}

use super::*;
use tundra_sdk::media::{Command, Control, Effect, Event, PlayerTemplate, Status};
use ui::player::PlayerController;
use workspace_protocol::{MusicCommand, MusicPlayback};

pub(super) struct PlayerHost {
    pub app: tundra_sdk::Instance<PlayerTemplate>,
    pub view: PlayerController,
    pub(super) watchdog: AppWatchdog,
    pub(super) request: Option<(tundra_sdk::RequestId, tundra_sdk::files::PickMode)>,
    pub(super) init: WindowInit,
    pub(super) platform: Arc<dyn Platform>,
    worker: Option<audio_runtime::Player>,
    commands: VecDeque<Command>,
}

impl PlayerHost {
    pub(super) fn new(
        app: tundra_sdk::Instance<PlayerTemplate>,
        watchdog: AppWatchdog,
        init: WindowInit,
        platform: Arc<dyn Platform>,
    ) -> Self {
        Self {
            app,
            view: PlayerController::default(),
            watchdog,
            request: None,
            init,
            platform,
            worker: None,
            commands: VecDeque::new(),
        }
    }

    pub(super) fn update(
        &mut self,
        event: Event,
        notifications: &mut session_core::NotificationCenter,
    ) {
        let effects = self.app.update(event);
        self.apply(effects, notifications)
    }

    pub(super) fn apply(
        &mut self,
        effects: Vec<Effect>,
        notifications: &mut session_core::NotificationCenter,
    ) {
        for effect in effects {
            match effect {
                Effect::Pick(request, mode) => self.request = Some((request, mode)),
                Effect::Playback(command) => self.commands.push_back(command),
                Effect::Notify(notification) => notify(notifications, notification),
                Effect::ResolveError => notifications.resolve_alert(DEFAULT_ALERT_KEY),
            }
        }
    }

    pub(super) fn receive(
        &mut self,
        message: ShellToApp,
        notifications: &mut session_core::NotificationCenter,
    ) -> bool {
        let event = match message {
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
            _ => return false,
        };
        self.update(event, notifications);
        true
    }

    pub(super) fn poll(
        &mut self,
        window: &mut HostWindow,
        notifications: &mut session_core::NotificationCenter,
    ) -> bool {
        use tundra_sdk::media::AudioError;
        while let Some(command) = self.commands.pop_front() {
            if self.worker.is_none() {
                self.worker = audio_runtime::Player::start(&self.watchdog).ok();
            }
            if self
                .worker
                .as_ref()
                .is_none_or(|p| p.send(command).is_err())
            {
                self.worker = None;
                let mut snapshot = self.app.page().player.snapshot.clone();
                snapshot.error = Some(AudioError::Worker);
                snapshot.status = Status::Stopped;
                window.output.push_back(AppToShell::MusicPlayback(None));
                self.update(Event::Playback(snapshot), notifications);
                return true;
            }
        }
        let Some(snapshot) = self.worker.as_mut().and_then(|worker| worker.poll()) else {
            return false;
        };
        // A minimized player still publishes its clock without drawing a window.
        let playback = snapshot
            .current
            .filter(|_| snapshot.status != Status::Stopped)
            .map(|track| MusicPlayback {
                track,
                title: snapshot.title.clone(),
                paused: snapshot.status == Status::Paused,
                position: snapshot.position,
                duration: snapshot.duration.filter(|value| !value.is_zero()),
            });
        window.output.push_back(AppToShell::MusicPlayback(playback));
        self.update(Event::Playback(snapshot), notifications);
        true
    }

    pub(super) fn stop(&mut self) {
        self.commands.clear();
        self.worker = None;
    }
}

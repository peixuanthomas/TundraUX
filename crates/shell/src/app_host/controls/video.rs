use super::*;
use app_video::{Effect as VideoEffect, Event as VideoEvent, VideoTemplate};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU8, AtomicU16, Ordering},
};
use ui::{MediaKey, MouseEventKind};
use video_runtime::{Error, Frame, Request, Source};
use workspace_protocol::{MusicCommand, MusicPlayback};

use tundra_sdk::document::video::{Command, Effect};
use ui::video::{
    VideoAction::{self, *},
    VideoViewModel,
};

fn next_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn message(error: Error) -> String {
    match error {
        Error::MissingTools => i18n::tr!("ui-editor-video-missing"),
        Error::Read => i18n::tr!("ui-editor-video-read"),
        Error::Unsupported => i18n::tr!("ui-editor-video-unsupported"),
        Error::Decode | Error::Cancelled => i18n::tr!("ui-editor-video-failed"),
    }
}

#[derive(Debug, Default)]
struct Playback {
    worker: platform::task_events::Latest<Result<(), Error>>,
    latest: Arc<Mutex<Option<Frame>>>,
    volume: Arc<AtomicU8>,
    jpeg_height: Arc<AtomicU16>,
    size: Option<[u32; 2]>,
}

pub(super) struct Stream {
    source: Source,
    pub(super) view: VideoViewModel,
    task: Playback,
}

impl Stream {
    fn new(source: Source) -> Self {
        Self {
            view: VideoViewModel::new(next_id(), source.duration, source.audio),
            source,
            task: Playback::default(),
        }
    }

    fn cancel(&mut self) {
        if self.task.size.take().is_some() {
            self.task.worker.cancel();
            // A late frame from an old seek can only reach its own slot.
            self.task.latest = Arc::default();
        }
    }

    fn apply(&mut self, command: Command) {
        match app_video::playback::update(&mut self.view.playback, command) {
            Effect::Restart => self.cancel(),
            Effect::Volume(volume) => self.task.volume.store(volume, Ordering::Relaxed),
            Effect::None => {}
        }
    }

    fn ensure_started(
        &mut self,
        bounds: [u32; 2],
        group: &ManagedTaskGroup,
        jpeg_height: Option<u16>,
    ) -> Result<(), Error> {
        if let Some(height) = jpeg_height {
            self.task.jpeg_height.store(height, Ordering::Relaxed);
        }
        let size = self.source.fitted_size(bounds);
        if self.task.size == Some(size) {
            return Ok(());
        }
        self.cancel();
        self.task.size = Some(size);
        if !self.view.playback.playing
            && self.view.image.as_ref().is_some_and(|(_, image)| {
                image.position == self.view.playback.position
                    && image.size == size
                    && image.jpeg.is_none()
            })
        {
            return Ok(());
        }
        self.task
            .volume
            .store(self.view.playback.output_volume(), Ordering::Relaxed);
        let source = self.source.clone();
        let volume = self.task.volume.clone();
        let slot = self.task.latest.clone();
        let limit = jpeg_height.map(|_| self.task.jpeg_height.clone());
        let position = self.view.playback.position;
        let speed_percent = self.view.playback.speed_percent;
        let playing = self.view.playback.playing;
        self.task
            .worker
            .submit_in(group, move |cancel| {
                let request = Request {
                    position,
                    speed_percent,
                    playing,
                    jpeg_height: limit.as_deref(),
                    bounds,
                };
                source.play(request, &volume, cancel, |image| {
                    let previous = slot.lock().unwrap().replace(image);
                    if previous.is_none() {
                        platform::task_events::notify();
                    }
                })
            })
            .map_err(|_| Error::Decode)
    }

    fn poll(
        &mut self,
        bounds: [u32; 2],
        group: &ManagedTaskGroup,
        jpeg_height: Option<u16>,
    ) -> Result<bool, Error> {
        if self.view.playback.failed {
            return Ok(false);
        }
        self.ensure_started(bounds, group, jpeg_height)?;
        let done = self.task.worker.take();
        let image = self.task.latest.lock().unwrap().take();
        let changed = image.is_some() || done.is_some();
        if let Some(mut frame) = image {
            // Seeking while paused decodes one still without reopening the audio device.
            if !self.view.playback.playing
                && let Some((_, previous)) = &self.view.image
            {
                frame.audio_unavailable = previous.audio_unavailable;
            }
            self.view.playback.position = frame.position;
            self.view.image = Some((next_id(), frame));
        }
        if let Some(result) = done {
            result?;
            if self.view.playback.playing
                && self
                    .view
                    .image
                    .as_ref()
                    .is_some_and(|(_, f)| f.jpeg.is_some())
            {
                self.task.size = None;
            }
            self.apply(Command::Finished);
        }
        Ok(changed)
    }

    fn activate(&mut self, action: VideoAction) {
        if self.view.enabled(action) {
            self.apply(match action {
                Toggle | Canvas | Seek => Command::Toggle,
                Back => Command::Back,
                Forward => Command::Forward,
                Slower => Command::Slower,
                Faster => Command::Faster,
                Mute | Volume => Command::Mute,
                Previous | Next | Open => return,
            });
        }
    }

    fn cancel_pointer(&mut self) {
        self.view.pressed = None;
        self.view.hover = None;
        self.view.seek_preview = None;
        self.view.volume_preview = None;
    }

    fn keyboard(&mut self, key: &KeyInput) -> Option<VideoAction> {
        self.cancel_pointer();
        self.view.pointer_focus = false;
        let pressed = key.phase == InputPhase::Press;
        match key.key {
            InputKey::Tab | InputKey::BackTab => {
                let backwards = key.modifiers.shift || key.key == InputKey::BackTab;
                let order = VideoAction::CONTROLS;
                let mut index = order
                    .iter()
                    .position(|a| *a == self.view.focus)
                    .unwrap_or(0);
                for _ in order {
                    index = (index + if backwards { order.len() - 1 } else { 1 }) % order.len();
                    if self.view.enabled(order[index]) {
                        self.view.focus = order[index];
                        break;
                    }
                }
            }
            InputKey::Left | InputKey::Right if self.view.focus == Volume => {
                self.apply(if key.key == InputKey::Left {
                    Command::Quieter
                } else {
                    Command::Louder
                });
            }
            InputKey::Left | InputKey::Media(MediaKey::Rewind) => return Some(Back),
            InputKey::Right | InputKey::Media(MediaKey::FastForward) => return Some(Forward),
            InputKey::Char('j' | 'J') => self.apply(Command::Rewind),
            InputKey::Char('l' | 'L') => self.apply(Command::Advance),
            InputKey::Home => self.apply(Command::Start),
            InputKey::End => self.apply(Command::End),
            InputKey::Char('[' | '<') => return Some(Slower),
            InputKey::Char(']' | '>') => return Some(Faster),
            InputKey::Up | InputKey::Char('+' | '=') | InputKey::Media(MediaKey::RaiseVolume) => {
                self.apply(Command::Louder);
            }
            InputKey::Down | InputKey::Char('-') | InputKey::Media(MediaKey::LowerVolume) => {
                self.apply(Command::Quieter);
            }
            _ if !pressed => {}
            InputKey::Space
            | InputKey::Char(' ' | 'k' | 'K')
            | InputKey::Media(MediaKey::PlayPause) => return Some(Toggle),
            InputKey::Media(MediaKey::Play) => self.apply(Command::Play),
            InputKey::Media(MediaKey::Pause) => self.apply(Command::Pause),
            InputKey::Media(MediaKey::Stop) => self.apply(Command::Stop),
            InputKey::Char('m' | 'M') | InputKey::Media(MediaKey::MuteVolume) => return Some(Mute),
            InputKey::Enter => return Some(self.view.focus),
            _ => {}
        }
        None
    }

    fn pointer(
        &mut self,
        layout: &ui::video::VideoLayout,
        mouse: MouseInput,
    ) -> Option<VideoAction> {
        let point = mouse.coordinates();
        if mouse.kind == MouseEventKind::Moved && self.view.pointer == Some(point) {
            return None;
        }
        self.view.pointer = Some(point);
        self.view.pointer_focus = true;
        let hit = layout
            .hit(point)
            .filter(|(action, _)| self.view.enabled(*action));
        let action = hit.map(|(action, _)| action);
        match mouse.kind {
            MouseEventKind::Moved => self.view.hover = action,
            MouseEventKind::Scroll(direction) => {
                self.cancel_pointer();
                match direction {
                    ScrollDirection::Up => self.apply(Command::Louder),
                    ScrollDirection::Down => self.apply(Command::Quieter),
                    _ => {}
                }
            }
            MouseEventKind::Down(PointerButton::Left)
            | MouseEventKind::Click(PointerButton::Left)
            | MouseEventKind::Drag(PointerButton::Left)
            | MouseEventKind::Up(PointerButton::Left) => {
                if matches!(
                    mouse.kind,
                    MouseEventKind::Down(_) | MouseEventKind::Click(_)
                ) {
                    self.cancel_pointer();
                    self.view.pressed = action;
                }
                if self.view.pressed != action || action.is_none() {
                    self.cancel_pointer();
                    return None;
                }
                let (control, rect) = hit?;
                let up = matches!(mouse.kind, MouseEventKind::Up(_) | MouseEventKind::Click(_));
                self.view.hover = action;
                if matches!(control, Seek | Volume) {
                    let ratio = f64::from(point.0 - rect.x)
                        / f64::from(rect.width.saturating_sub(1).max(1));
                    if control == Seek {
                        self.view.seek_preview = Some(self.view.playback.duration.mul_f64(ratio));
                    } else {
                        self.view.volume_preview = Some((ratio * 100.).round() as u8);
                    }
                }
                if up {
                    self.view.focus = if control == Canvas { Toggle } else { control };
                    let seek = self.view.seek_preview;
                    let level = self.view.volume_preview;
                    self.cancel_pointer();
                    if let Some(position) = seek {
                        self.apply(Command::Seek(position));
                    } else if let Some(level) = level {
                        self.apply(Command::Volume(level));
                    } else {
                        return action;
                    }
                }
            }
            _ => self.cancel_pointer(),
        }
        None
    }
}

pub(super) struct VideoHost {
    pub app: tundra_sdk::Instance<VideoTemplate>,
    pub watchdog: AppWatchdog,
    pub init: WindowInit,
    pub platform: Arc<dyn Platform>,
    pub request: Option<(tundra_sdk::RequestId, tundra_sdk::files::PickMode)>,
    pub help: Option<FormDialog>,
    pub images: ui::TerminalImageCache,
    loader: platform::task_events::Latest<Result<Source, Error>>,
    group: ManagedTaskGroup,
    pub(super) stream: Option<Stream>,
    pub(super) jpeg_height: Option<u16>,
    open_pressed: bool,
    last_report: Option<MusicPlayback>,
    load_error: Option<Error>,
    previous_playback: Option<tundra_sdk::document::video::Playback>,
}

impl VideoHost {
    pub fn new(
        app: tundra_sdk::Instance<VideoTemplate>,
        watchdog: AppWatchdog,
        init: WindowInit,
        platform: Arc<dyn Platform>,
    ) -> Self {
        Self {
            app,
            group: watchdog.task_group("video"),
            watchdog,
            jpeg_height: (init.inline_jpeg && init.image_cell_size.is_some())
                .then_some(workspace::MEDIA_HEIGHTS[0]),
            init,
            platform,
            request: None,
            help: None,
            images: Default::default(),
            loader: Default::default(),
            stream: None,
            open_pressed: false,
            last_report: None,
            load_error: None,
            previous_playback: None,
        }
    }

    pub fn stop(&mut self) {
        self.loader.cancel();
        if let Some(mut stream) = self.stream.take() {
            self.previous_playback = Some(stream.view.playback);
            stream.cancel();
        }
        self.images.clear();
        self.open_pressed = false;
    }

    pub fn update(&mut self, event: VideoEvent) {
        for effect in self.app.update(event) {
            match effect {
                VideoEffect::Pick(id, mode) => self.request = Some((id, mode)),
                VideoEffect::Load(path) => {
                    self.stop();
                    self.load_error = self
                        .loader
                        .submit_in(&self.group, move |cancel| {
                            Source::open(&path, || cancel.load(Ordering::Acquire))
                        })
                        .err()
                        .map(|_| Error::Decode);
                }
            }
        }
    }

    pub fn receive(&mut self, message: ShellToApp) -> bool {
        match message {
            ShellToApp::OpenVideo(paths) => {
                self.update(VideoEvent::Open(paths.into_iter().map(|p| p.0).collect()))
            }
            ShellToApp::MediaHeight(height) if self.jpeg_height.is_some() => {
                self.jpeg_height = Some(height)
            }
            ShellToApp::ControlMusic(command) => {
                let Some(stream) = &mut self.stream else {
                    return false;
                };
                match command {
                    MusicCommand::Previous => self.update(VideoEvent::Previous),
                    MusicCommand::Next => self.update(VideoEvent::Next),
                    MusicCommand::Toggle => stream.apply(Command::Toggle),
                    MusicCommand::Seek(position) => stream.apply(Command::Seek(position)),
                }
            }
            _ => return false,
        }
        true
    }

    fn cell_size(&self) -> [u16; 2] {
        self.init
            .image_cell_size
            .unwrap_or([8, 16])
            .map(|v| v.max(1))
    }

    fn title(&self) -> String {
        let page = self.app.page();
        let Some(path) = page.path else {
            return i18n::tr!("app-video-name");
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let name = ui::terminal_safe_text(&name);
        if page.count > 1 {
            format!("{}/{}  {name}", page.index + 1, page.count)
        } else {
            name.into_owned()
        }
    }

    fn report(&mut self, window: &mut HostWindow) {
        let Some(stream) = self.stream.as_ref().filter(|stream| {
            let state = stream.view.playback;
            !state.failed && state.position < state.duration
        }) else {
            if self.last_report.take().is_some() {
                window.output.push_back(AppToShell::MusicPlayback(None));
            }
            return;
        };
        let state = stream.view.playback;
        let track = self.app.page().index;
        let paused = !state.playing;
        // Limit panel updates to four per media second while forwarding pauses and seeks.
        if self.last_report.as_ref().is_some_and(|last| {
            last.track == track
                && last.paused == paused
                && (last.position == state.position
                    || (state.playing
                        && last.position.as_millis() / 250 == state.position.as_millis() / 250))
        }) {
            return;
        }
        self.last_report = Some(MusicPlayback {
            track,
            title: self.title(),
            paused,
            position: state.position,
            duration: Some(state.duration),
        });
        window
            .output
            .push_back(AppToShell::MusicPlayback(self.last_report.clone()));
    }

    pub fn poll(
        &mut self,
        area: Rect,
        window: &mut HostWindow,
        notifications: &mut session_core::NotificationCenter,
    ) -> bool {
        let mut changed = false;
        if let Some(result) = self.loader.take() {
            match result {
                Ok(source) => {
                    let mut stream = Stream::new(source);
                    if let Some(previous) = self.previous_playback.take() {
                        let state = &mut stream.view.playback;
                        state.muted = previous.muted;
                        state.volume = previous.volume;
                        state.speed_percent = previous.speed_percent;
                    }
                    let page = self.app.page();
                    stream.view.previous = page.index > 0;
                    stream.view.next = page.index + 1 < page.count;
                    self.stream = Some(stream);
                    notifications.resolve_alert(DEFAULT_ALERT_KEY);
                }
                Err(error) => self.load_error = Some(error),
            }
            changed = true;
        }
        let [w, h] = self.cell_size().map(u32::from);
        if let Some(stream) = &mut self.stream {
            let canvas = ui::video::layout(area).canvas;
            let bounds = [
                u32::from(canvas.width.max(1)) * w,
                u32::from(canvas.height.max(1)) * h,
            ];
            let playing = stream.view.playback.playing;
            match stream.poll(bounds, &self.group, self.jpeg_height) {
                Ok(updated) => {
                    changed |= updated;
                    if updated {
                        notifications.resolve_alert(DEFAULT_ALERT_KEY);
                    }
                    if playing && !stream.view.playback.playing {
                        self.update(VideoEvent::Finished);
                    }
                }
                Err(error) => {
                    stream.apply(Command::Failed);
                    self.load_error = Some(error);
                }
            }
        }
        if let Some(error) = self.load_error.take() {
            notify(notifications, Notification::Error(message(error).into()));
            changed = true;
        }
        self.report(window);
        changed
    }

    pub fn cancel_pointer(&mut self) {
        self.open_pressed = false;
        if let Some(stream) = &mut self.stream {
            stream.cancel_pointer();
        }
        if let Some(form) = &mut self.help {
            form.interaction.cancel_pointer();
        }
    }

    pub fn focus(&self) -> (bool, Option<(u16, u16)>) {
        self.stream
            .as_ref()
            .map_or((true, None), |s| (!s.view.pointer_focus, s.view.pointer))
    }

    pub fn refresh_help(&mut self) {
        if let Some(form) = &mut self.help {
            let help = ui::page_help(ui::PageHelpScreen::Video);
            form.title = help.title;
            form.message = help
                .sections
                .iter()
                .flat_map(|s| &s.rows)
                .map(|r| format!("{}  {}", r.keys, r.description))
                .collect::<Vec<_>>()
                .join("\n");
        }
    }

    pub fn input(&mut self, event: InputEvent, area: Rect) {
        if let InputEvent::Key(key) = &event {
            if !key.phase.is_press_like() {
                return;
            }
            self.cancel_pointer();
            if key.key == InputKey::F(1) && key.is_unmodified_action_key() {
                if key.phase == InputPhase::Press && self.help.take().is_none() {
                    let mut form = FormDialog::new("video.help", "", Vec::new());
                    form.dismiss_only = true;
                    self.help = Some(form);
                    self.refresh_help();
                }
                return;
            }
        }
        if let Some(form) = &mut self.help {
            if matches!(form.handle_event(event, area), FormEvent::Action(_)) {
                self.help = None;
            }
            return;
        }
        let action = match event {
            InputEvent::Key(key)
                if key.phase == InputPhase::Press
                    && matches!(key.key, InputKey::Char('o' | 'O'))
                    && (!key.has_non_shift_modifier()
                        || key.modifiers.is_control()
                        || key.modifiers.super_key) =>
            {
                Some(Open)
            }
            InputEvent::Key(key) if !key.has_non_shift_modifier() => match key.key {
                InputKey::PageUp | InputKey::Media(MediaKey::TrackPrevious) => {
                    return self.update(VideoEvent::Previous);
                }
                InputKey::PageDown | InputKey::Media(MediaKey::TrackNext) => {
                    return self.update(VideoEvent::Next);
                }
                InputKey::Enter if self.stream.is_none() && key.phase == InputPhase::Press => {
                    Some(Open)
                }
                _ => self.stream.as_mut().and_then(|s| s.keyboard(&key)),
            },
            InputEvent::Mouse(mouse) => {
                let layout = ui::video::layout(area);
                if let Some(stream) = &mut self.stream {
                    stream.pointer(&layout, mouse)
                } else {
                    let open = matches!(layout.hit(mouse.coordinates()), Some((Open, _)));
                    match mouse.kind {
                        MouseEventKind::Down(PointerButton::Left) => {
                            self.open_pressed = open;
                            None
                        }
                        MouseEventKind::Up(PointerButton::Left) => {
                            (std::mem::take(&mut self.open_pressed) && open).then_some(Open)
                        }
                        MouseEventKind::Click(PointerButton::Left) => open.then_some(Open),
                        _ => {
                            self.open_pressed &= open;
                            None
                        }
                    }
                }
            }
            _ => None,
        };
        match action {
            Some(Open) => self.update(VideoEvent::Pick),
            Some(Previous) => self.update(VideoEvent::Previous),
            Some(Next) => self.update(VideoEvent::Next),
            Some(action) => {
                if let Some(stream) = &mut self.stream {
                    stream.activate(action)
                }
            }
            None => {}
        }
    }

    pub fn render(
        &mut self,
        capture: &ui::automation::FrameCapture,
        frame: &mut ratatui::Frame<'_>,
        area: Rect,
        context: &ui::RenderContext,
    ) {
        if self.init.image_cell_size.is_some() && self.help.is_none() {
            self.images.capture_workspace(area);
        }
        let title = self.title();
        let cell = self.cell_size();
        let page = match &self.stream {
            Some(stream) => ui::video::Page::Playback(&stream.view),
            None => ui::video::Page::Idle {
                message: if self.loader.busy() {
                    i18n::tr!("ui-editor-video-loading")
                } else {
                    i18n::tr!("app-video-empty")
                },
                open: ui::components::ComponentState::default()
                    .focused(true)
                    .active(self.open_pressed),
            },
        };
        ui::video::render(frame, area, &title, page, cell, context, &mut self.images);
        if let Some(form) = &self.help {
            capture.set_group("modal", "dialog", area, false);
            ui::dim_modal_backdrop(frame.buffer_mut(), area, context);
            form.render_frame(frame, area, context);
        }
    }
}

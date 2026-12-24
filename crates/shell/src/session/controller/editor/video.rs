use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU8, AtomicU16, Ordering},
};
use ui::{
    EditorVideoAction::{self, *},
    EditorVideoViewModel, MediaKey, MouseEventKind,
};
use video_runtime::{Error, Frame, Request, Source};

use super::tasks::next_editor_task_id;
use crate::process_host::registry::DOCUMENT;
use crate::session::*;
use tundra_sdk::document::video::{Command, Effect};

#[cfg(test)]
#[path = "../../../../tests/unit/session/controller/editor/video_tests.rs"]
mod tests;

pub(super) fn message(error: Error) -> String {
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

// A page snapshot must not consume frames from the running player.
impl Clone for Playback {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl PartialEq for Playback {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for Playback {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::session) struct EditorVideoPreview {
    source: Source,
    pub(super) view: EditorVideoViewModel,
    task: Playback,
}

impl EditorVideoPreview {
    pub(super) fn new(source: Source) -> Self {
        Self {
            view: EditorVideoViewModel::new(next_editor_task_id(), source.duration, source.audio),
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
        match (DOCUMENT.video)(&mut self.view.playback, command) {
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
            self.view.image = Some((next_editor_task_id(), frame));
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

    fn activate(&mut self, action: EditorVideoAction) {
        if self.view.enabled(action) {
            self.apply(match action {
                Toggle | Canvas | Seek => Command::Toggle,
                Back => Command::Back,
                Forward => Command::Forward,
                Slower => Command::Slower,
                Faster => Command::Faster,
                Mute | Volume => Command::Mute,
                Open => return,
            });
        }
    }

    pub(in crate::session) fn cancel_pointer(&mut self) {
        self.view.pressed = None;
        self.view.hover = None;
        self.view.seek_preview = None;
        self.view.volume_preview = None;
    }

    fn keyboard(&mut self, key: &KeyInput) -> Option<EditorVideoAction> {
        self.cancel_pointer();
        self.view.pointer_focus = false;
        let pressed = key.phase == InputPhase::Press;
        match key.key {
            InputKey::Tab | InputKey::BackTab => {
                let backwards = key.modifiers.shift || key.key == InputKey::BackTab;
                let order = EditorVideoAction::CONTROLS;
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
        layout: &ui::EditorVideoLayout,
        mouse: MouseInput,
    ) -> Option<EditorVideoAction> {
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

impl ShellSession {
    pub(in crate::session) fn poll_editor_video(&mut self, visible: bool) -> bool {
        if self.pages.editor.editor_video.is_none() {
            return false;
        }
        let canvas = ui::editor_video_canvas(self.editor_content_rect());
        let [w, h] = self.terminal_image_cell_size.map(u32::from);
        let jpeg_height = self.jpeg_height;
        let active = visible
            && !canvas.is_empty()
            && self.content_screen() == ShellScreen::Editor
            && self.pages.editor.editor_load_state.is_none();
        let session = &mut self.ui;
        let video = session.pages.editor.editor_video.as_mut().unwrap();
        if !active {
            video.cancel();
            return false;
        }
        let Some(group) = session.editor_task_runtime.shared.task_group.as_ref() else {
            return false;
        };
        match video.poll(
            [u32::from(canvas.width) * w, u32::from(canvas.height) * h],
            group,
            jpeg_height,
        ) {
            Ok(changed) => {
                if !video.view.playback.failed
                    && self.page_alert_message_for_key("editor.preview").is_some()
                {
                    self.resolve_page_alert("editor.preview");
                    return true;
                }
                changed
            }
            Err(error) => {
                video.apply(Command::Failed);
                self.notify_page_alert_with_key(
                    "editor.preview",
                    message(error),
                    ui::NotificationTone::Error,
                );
                true
            }
        }
    }

    pub(super) fn handle_editor_video_key(&mut self, key: &KeyInput, platform: &dyn Platform) {
        if !key.phase.is_press_like() {
            return;
        }
        if key.modifiers.is_control()
            || (platform.kind() == PlatformKind::Macos && key.modifiers.super_key)
        {
            if key.phase == InputPhase::Press && matches!(key.key, InputKey::Char('o' | 'O')) {
                self.open_editor_picker(platform);
            }
            return;
        }
        if !key.has_non_shift_modifier() {
            let action = self
                .pages
                .editor
                .editor_video
                .as_mut()
                .unwrap()
                .keyboard(key);
            self.activate_video_action(action, platform);
        }
    }

    pub(super) fn handle_editor_video_pointer(
        &mut self,
        mouse: MouseInput,
        platform: &dyn Platform,
    ) {
        if let Some(layout) = self.editor_current_layout().video {
            let action = self
                .pages
                .editor
                .editor_video
                .as_mut()
                .unwrap()
                .pointer(&layout, mouse);
            self.activate_video_action(action, platform);
        }
    }

    fn activate_video_action(
        &mut self,
        action: Option<EditorVideoAction>,
        platform: &dyn Platform,
    ) {
        match action {
            Some(Open) => self.open_editor_picker(platform),
            Some(action) => self
                .pages
                .editor
                .editor_video
                .as_mut()
                .unwrap()
                .activate(action),
            None => {}
        }
    }
}

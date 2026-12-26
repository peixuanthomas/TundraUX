use super::*;
use i18n::LocalizedText;
use ui::NotificationPanelAction as Action;
use workspace_protocol::{MusicCommand, MusicPlayback, SessionId};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    id: u64,
    window: Option<SessionId>,
    source: LocalizedText,
    report: session_core::NotificationReport,
    log: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct NotificationHistory {
    entries: Vec<Entry>,
    music: Vec<(SessionId, MusicPlayback)>,
    sequence: u64,
    pub(super) pending_dismissals: BTreeMap<SessionId, Vec<u64>>,
    pub(super) focus: Option<Action>,
    pub(super) pressed: Option<Action>,
}

impl NotificationHistory {
    pub(super) fn music_window(&self) -> Option<SessionId> {
        self.music.last().map(|(id, _)| *id)
    }

    pub(super) fn update_music(&mut self, id: SessionId, playback: Option<MusicPlayback>) {
        let previous = self.music_window();
        let index = self.music.iter().position(|(owner, _)| *owner == id);
        let mut track_changed = false;
        match (index, playback) {
            (None, None) => return,
            (Some(i), None) => {
                self.music.remove(i);
            }
            (None, Some(new)) => self.music.push((id, new)),
            (Some(i), Some(new)) => {
                let old = &self.music[i].1;
                track_changed = previous == Some(id)
                    && (old.track != new.track
                        || old.title != new.title
                        || old.duration != new.duration);
                // A background progress tick must not take the controls away from another player.
                if old.paused && !new.paused {
                    self.music.remove(i);
                    self.music.push((id, new));
                } else {
                    self.music[i].1 = new;
                }
            }
        }
        let current = self.music_window();
        // Showing or hiding the player moves the card buttons.
        if previous.is_some() != current.is_some()
            || ((previous != current || track_changed)
                && self.pressed.is_some_and(Action::is_music))
        {
            self.pressed = None;
        }
        if (self.music.is_empty() && self.focus.is_some_and(Action::is_music))
            || (self.focus == Some(Action::MusicSeek)
                && self
                    .music
                    .last()
                    .is_none_or(|(_, music)| music.duration.is_none()))
        {
            self.focus = None;
        }
    }

    pub(super) fn add(
        &mut self,
        window: Option<SessionId>,
        source: LocalizedText,
        report: session_core::NotificationReport,
        log: Option<PathBuf>,
    ) {
        self.sequence += 1;
        self.entries.push(Entry {
            id: self.sequence,
            window,
            source,
            report,
            log,
        });
    }

    pub(super) fn window_report(
        &self,
        window: SessionId,
        report: u64,
    ) -> Option<&session_core::NotificationReport> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.window == Some(window) && entry.report.id == report)
            .map(|entry| &entry.report)
    }

    pub(super) fn panel(&self, can_open_logs: bool) -> ui::NotificationPanelModel {
        let cards = self
            .entries
            .iter()
            .rev()
            .map(|entry| ui::NotificationCard {
                id: entry.id,
                tone: entry.report.tone,
                source: entry.source.render_current(),
                title: entry
                    .report
                    .title
                    .as_ref()
                    .map(LocalizedText::render_current),
                message: entry.report.message.render_current(),
                open_log: can_open_logs && entry.log.is_some(),
            })
            .collect();
        ui::NotificationPanelModel {
            cards,
            focus: self.focus,
            music: self.music.last().map(|(_, music)| music.clone()),
            pointer: None,
            seeking: self.pressed == Some(Action::MusicSeek),
        }
    }
}

impl ShellSession {
    pub(super) fn collect_desktop_reports(&mut self) {
        if !self.window_owner.is_view() {
            for report in self.app.take_notification_reports() {
                self.notification_history.add(
                    None,
                    i18n::msg!("notification-source-desktop").into(),
                    report,
                    None,
                );
            }
        }
    }

    pub(super) fn previous_session_report(&mut self, crashed: bool, log: Option<PathBuf>) {
        let message = if crashed {
            i18n::msg!("notification-previous-crash")
        } else {
            i18n::msg!("notification-previous-unclean")
        };
        self.notification_history.add(
            None,
            i18n::msg!("notification-source-desktop").into(),
            session_core::NotificationReport {
                id: 0,
                tone: ui::NotificationTone::Critical,
                title: None,
                message: message.into(),
            },
            log,
        );
    }

    fn panel_layout(&self) -> Option<ui::NotificationPanelLayout> {
        let model = self.notification_active_modal_view_model()?;
        let panel = model.panel.as_ref()?;
        Some(ui::NotificationPanelLayout::new(
            self.shell_modal_area(),
            &model,
            panel,
        ))
    }

    pub(super) fn move_panel_focus(&mut self, back: bool) {
        if let Some(layout) = self.panel_layout() {
            let (focus, offset) = layout.move_focus(self.notification_history.focus, back);
            self.notification_history.focus = Some(focus);
            self.pages.common.notification_message_scroll = offset;
        }
    }

    pub(super) fn panel_seek_step(&self, forward: bool) -> Option<Duration> {
        let (_, music) = self.notification_history.music.last()?;
        let duration = music.duration?;
        let step = Duration::from_secs(5);
        Some(if forward {
            (music.position + step).min(duration)
        } else {
            music.position.saturating_sub(step)
        })
    }

    pub(super) fn control_panel_music(&mut self, command: MusicCommand) -> ShellAction {
        if self.status_details_visible()
            && let Some(window) = self.notification_history.music_window()
        {
            self.window_launches
                .push_back(WindowRequest::ControlMusic { window, command });
        }
        ShellAction::Redraw
    }

    pub(super) fn panel_mouse_command(&mut self, mouse: MouseInput) -> ShellCommand {
        let Some(layout) = self.panel_layout() else {
            return ShellCommand::CaptureOverlayInput;
        };
        let point = mouse.coordinates();
        let target = if layout.area.contains(point.into()) {
            layout.action_at(point)
        } else {
            Some(Action::Close)
        };
        match mouse.kind {
            ui::MouseEventKind::Down(PointerButton::Left) => {
                self.notification_history.pressed = target;
                self.notification_history.focus = target;
            }
            ui::MouseEventKind::Up(PointerButton::Left) => {
                if let Some(pressed) = self.notification_history.pressed.take()
                    && (target == Some(pressed)
                        || matches!(
                            (pressed, target),
                            (Action::Clear(_), Some(Action::Clear(_)))
                        ))
                {
                    if pressed == Action::MusicSeek {
                        if let Some((_, music)) = self.notification_history.music.last()
                            && let Some(duration) = music.duration
                            && let Some(position) = layout.seek_position(point, duration)
                        {
                            return ShellCommand::NotificationMusicSeek(position);
                        }
                        return ShellCommand::CaptureOverlayInput;
                    }
                    return ShellCommand::NotificationPanelAction(pressed);
                }
            }
            ui::MouseEventKind::Drag(PointerButton::Left)
                if target == Some(Action::MusicSeek)
                    && self.notification_history.pressed == target => {}
            ui::MouseEventKind::Moved if target == self.notification_history.pressed => {}
            ui::MouseEventKind::Scroll(ScrollDirection::Up | ScrollDirection::Down) => {
                self.notification_history.pressed = None;
                return ShellCommand::NotificationScrollMessage {
                    delta: if matches!(mouse.kind, ui::MouseEventKind::Scroll(ScrollDirection::Up))
                    {
                        -1
                    } else {
                        1
                    },
                    page: false,
                };
            }
            _ => self.notification_history.pressed = None,
        }
        ShellCommand::CaptureOverlayInput
    }

    pub(super) fn activate_panel_action(&mut self, action: Action) -> ShellAction {
        if !self.status_details_visible() {
            return ShellAction::Redraw;
        }
        match action {
            Action::Close => return self.activate_notification_action(0),
            Action::MusicPrevious => return self.control_panel_music(MusicCommand::Previous),
            Action::MusicToggle => return self.control_panel_music(MusicCommand::Toggle),
            Action::MusicNext => return self.control_panel_music(MusicCommand::Next),
            Action::MusicSeek => {}
            Action::OpenMusic => {
                if let Some(window) = self.notification_history.music_window() {
                    self.activate_notification_action(0);
                    self.window_launches
                        .push_back(WindowRequest::ShowPlayer(window));
                }
            }
            Action::Open(id) => {
                if self.diagnostics_can_view_details()
                    && let Some(path) = self
                        .notification_history
                        .entries
                        .iter()
                        .find(|e| e.id == id)
                        .and_then(|e| e.log.clone())
                {
                    self.activate_notification_action(0);
                    if let Err(error) =
                        self.open_diagnostics_editor(EditorReloadPolicy::DiagnosticsReport { path })
                    {
                        self.notify_alert_with_tone(error, ui::NotificationTone::Error);
                    }
                }
            }
            Action::Dismiss(_) | Action::Clear(_) => {
                let history = &mut self.ui.notification_history;
                for entry in history.entries.extract_if(.., |entry| match action {
                    Action::Dismiss(id) => entry.id == id,
                    Action::Clear(through) => entry.id <= through,
                    _ => false,
                }) {
                    if entry.report.title.is_none() && entry.report.id != 0 {
                        if let Some(window) = entry.window {
                            history
                                .pending_dismissals
                                .entry(window)
                                .or_default()
                                .push(entry.report.id);
                        } else {
                            self.app.dismiss_notification_report(entry.report.id);
                        }
                    }
                }
                history.focus = None;
                history.pressed = None;
            }
        }
        ShellAction::Redraw
    }
}

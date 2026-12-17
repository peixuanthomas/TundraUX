use super::*;
use audio_runtime::Status;
use tundra_sdk::media::Player;
use ui::music::music_layout;
use ui::player::capacity as music_capacity;

const AREA: Rect = Rect::new(1, 2, 106, 16);

#[test]
fn playback_failures_report_once_until_the_player_recovers() {
    let mut session = ShellSession::new(ShellLaunchConfig::default(), (108, 20));
    session.open_music(Vec::new());
    let failed = Snapshot {
        error: Some(AudioError::Worker),
        ..Default::default()
    };
    session.update_music(failed.clone());
    session.update_music(failed.clone());
    assert_eq!(session.notification_history.panel(false).cards.len(), 1);
    assert!(session.to_shell_chrome_view_model().status.error.is_some());
    session.update_music(Snapshot::default());
    assert!(session.to_shell_chrome_view_model().status.error.is_none());
    session.update_music(failed);
    assert_eq!(session.notification_history.panel(false).cards.len(), 2);
}

fn music() -> MusicView {
    MusicView {
        player: Player {
            snapshot: Snapshot {
                queue: std::sync::Arc::new((0..15).map(|i| format!("{i}.mp3").into()).collect()),
                current: Some(0),
                status: Status::Playing,
                duration: Some(Duration::from_secs(120)),
                devices: vec!["USB".into()],
                ..Default::default()
            },
            ..Default::default()
        },
        ..Default::default()
    }
}

fn target(view: &MusicView, control: Control) -> Rect {
    music_layout(AREA, view)
        .into_iter()
        .find(|(id, _)| *id == control)
        .unwrap()
        .1
}

#[test]
fn keyboard_opens_files_and_folders_and_navigates_a_long_queue() {
    let mut view = music();
    let mut key = |k| input(&mut view, AREA, InputEvent::key(k));
    assert_eq!(key(InputKey::Enter), Some(Action::Pick(false)));
    key(InputKey::Tab);
    assert_eq!(key(InputKey::Enter), Some(Action::Pick(true)));
    key(InputKey::End);
    assert_eq!(
        key(InputKey::Enter),
        Some(Action::Playback(Command::Play(14)))
    );
    assert_eq!(
        key(InputKey::Delete),
        Some(Action::Playback(Command::Remove(14)))
    );
    assert_eq!(
        key(InputKey::Char(' ')),
        Some(Action::Playback(Command::Toggle))
    );
    assert_eq!(view.controls.focus, Control::Track(14));
    assert_eq!(view.controls.offset, 15 - music_capacity(AREA));
    assert!(!target(&view, Control::Track(14)).is_empty());
}

#[test]
fn release_inside_and_drag_update_the_actual_slider_and_cancel_on_focus_loss() {
    let mut view = music();
    let seek = target(&view, Control::Seek);
    let end = seek.right() - 1;
    let mut pointer = |m| input(&mut view, AREA, InputEvent::Mouse(m));
    assert_eq!(
        pointer(MouseInput::down(seek.x, seek.y, PointerButton::Left)),
        None
    );
    assert_eq!(
        pointer(MouseInput::drag(end, seek.y, PointerButton::Left)),
        None
    );
    assert_eq!(
        pointer(MouseInput::up(end, seek.y, PointerButton::Left)),
        Some(Action::Playback(Command::Seek(Duration::from_secs(120))))
    );
    let volume = target(&view, Control::Volume);
    input(
        &mut view,
        AREA,
        InputEvent::Mouse(MouseInput::down(volume.x, volume.y, PointerButton::Left)),
    );
    input(&mut view, AREA, InputEvent::FocusLost);
    assert_eq!(
        input(
            &mut view,
            AREA,
            InputEvent::Mouse(MouseInput::up(volume.x, volume.y, PointerButton::Left))
        ),
        None
    );
    assert!(view.controls.pressed.is_none());
    assert!(view.controls.preview_percent.is_none());
}

#[test]
fn output_selection_and_touch_cancellation_do_not_require_hover() {
    let mut view = music();
    let outputs = target(&view, Control::Output);
    let mut pointer = |m| input(&mut view, AREA, InputEvent::Mouse(m));
    pointer(MouseInput::down(outputs.x, outputs.y, PointerButton::Left));
    pointer(MouseInput::drag(0, 0, PointerButton::Left));
    assert_eq!(
        pointer(MouseInput::up(outputs.x, outputs.y, PointerButton::Left)),
        None
    );
    pointer(MouseInput::down(outputs.x, outputs.y, PointerButton::Left));
    assert_eq!(
        pointer(MouseInput::up(outputs.x, outputs.y, PointerButton::Left)),
        Some(Action::Playback(Command::RefreshDevices))
    );
    assert!(view.player.devices_open);
    let device = target(&view, Control::Device(1));
    input(
        &mut view,
        AREA,
        InputEvent::Mouse(MouseInput::down(device.x, device.y, PointerButton::Left)),
    );
    let command = input(
        &mut view,
        AREA,
        InputEvent::Mouse(MouseInput::up(device.x, device.y, PointerButton::Left)),
    );
    assert_eq!(command, Some(Action::Playback(Command::SetDevice(Some(0)))));
    assert!(!view.player.devices_open);
    assert_eq!(view.controls.focus, Control::Output);
}

#[test]
fn output_refresh_follows_the_active_device_and_cancels_a_stale_click() {
    let mut view = music();
    view.player.snapshot.device = Some(0);
    activate(&mut view, AREA, Control::Output);
    let row = target(&view, Control::Device(1));
    let down = MouseInput::down(row.x, row.y, PointerButton::Left);
    input(&mut view, AREA, InputEvent::Mouse(down));
    let mut state = view.player.snapshot.clone();
    state.devices = (0..14).map(|_| "USB".into()).collect();
    state.device = Some(13);
    apply_snapshot(&mut view, AREA, state);
    assert!(view.controls.pressed.is_none());
    assert_eq!(view.controls.focus, Control::Device(14));
    assert!(!target(&view, Control::Device(14)).is_empty());

    let mut state = view.player.snapshot.clone();
    state.device = Some(0);
    apply_snapshot(&mut view, AREA, state);
    assert_eq!(view.controls.focus, Control::Device(1));
    assert_eq!(view.controls.device_offset, 1);
    input(&mut view, AREA, InputEvent::key(InputKey::Down));
    let mut state = view.player.snapshot.clone();
    state.position = Duration::from_secs(1);
    apply_snapshot(&mut view, AREA, state);
    assert_eq!(
        input(&mut view, AREA, InputEvent::key(InputKey::Enter)),
        Some(Action::Playback(Command::SetDevice(Some(1))))
    );
}

#[test]
fn queue_changes_cancel_stale_presses_and_progress_preserves_selection() {
    let mut view = music();
    let row = target(&view, Control::Track(3));
    let down = MouseInput::down(row.x, row.y, PointerButton::Left);
    input(&mut view, AREA, InputEvent::Mouse(down));
    let mut state = view.player.snapshot.clone();
    std::sync::Arc::make_mut(&mut state.queue).remove(1);
    apply_snapshot(&mut view, AREA, state);
    assert!(view.controls.pressed.is_none());
    input(&mut view, AREA, InputEvent::key(InputKey::End));
    let mut state = view.player.snapshot.clone();
    state.position = Duration::from_secs(1);
    apply_snapshot(&mut view, AREA, state);
    assert_eq!(view.player.selected, 13);
}

#[test]
fn moving_tracks_keeps_the_selection_and_an_empty_queue_keeps_toolbar_focus() {
    let mut view = music();
    view.player.selected = 1;
    assert_eq!(
        activate(&mut view, AREA, Control::MoveUp),
        Some(Action::Playback(Command::Move { from: 1, to: 0 }))
    );
    let mut state = view.player.snapshot.clone();
    std::sync::Arc::make_mut(&mut state.queue).swap(0, 1);
    state.current = Some(1);
    apply_snapshot(&mut view, AREA, state);
    assert_eq!(view.player.selected, 0);
    view.controls.focus = Control::Mode;
    apply_snapshot(&mut view, AREA, Snapshot::default());
    assert_eq!(view.controls.focus, Control::Mode);
}

#[test]
fn shared_button_capture_delivers_mute_only_on_release() {
    let mut session = ShellSession::new(ShellLaunchConfig::default(), (120, 36));
    session.open_music(Vec::new());
    let ui::ShellLayout::Full { main, .. } = session.shell_layout_for(Rect::new(0, 0, 120, 36))
    else {
        panic!("expected full layout");
    };
    let area = music_layout(main, &session.pages.music.view)
        .into_iter()
        .find(|(control, _)| *control == Control::Mute)
        .unwrap()
        .1;
    session.button_regions.push(ui::components::ButtonRegion {
        id: "music.mute".into(),
        area,
        disabled: false,
    });
    let point = (area.x, area.y);
    for event in [
        InputEvent::mouse_down(PointerButton::Left, point),
        InputEvent::mouse_up(PointerButton::Left, point),
    ] {
        assert!(session.pages.music.commands.is_empty());
        if let Some(input) = session.prepare_button_input(event, Instant::now()) {
            session.handle_music_input(input);
        }
    }
    assert_eq!(session.pages.music.commands, [Command::Mute]);
}

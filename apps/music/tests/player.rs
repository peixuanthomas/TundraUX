use app_music::{RESOURCES, create};
use std::{sync::Arc, time::Duration};
use tundra_sdk::media::{
    AudioError, Command, Control, Effect, Event, Mode, Picker, Snapshot, Status,
};
use tundra_sdk::{App, Close, Launch, Notification};

fn playing() -> Snapshot {
    Snapshot {
        queue: Arc::new(vec!["冬日.wav".into(), "Café e\u{301}.flac".into()]),
        status: Status::Playing,
        current: Some(0),
        duration: Some(Duration::from_secs(120)),
        ..Snapshot::default()
    }
}

#[test]
fn catalog_and_player_are_localized_without_shell() {
    RESOURCES.validate().unwrap();
    let mut app = create();
    app.start(Launch::default());
    app.update(Event::Playback(playing()));
    for (code, pause, mode) in [
        ("en-US", "Pause", "In order"),
        ("zh-CN", "暂停", "顺序播放"),
    ] {
        RESOURCES
            .with_language(code, || {
                app.update(Event::LanguageChanged);
                let page = app.page();
                assert_eq!(page.labels.toggle.render_current(), pause);
                assert!(page.labels.mode.render_current().contains(mode));
                assert_eq!(page.player.snapshot.current, Some(0));
            })
            .unwrap();
    }
    assert_eq!(app.request_close(), Close::Allow);
}

#[test]
fn only_the_pending_picker_can_append_files_or_a_folder() {
    let mut app = create();
    assert_eq!(
        app.update(Event::Activate(Control::Open)),
        [Effect::Pick(
            1,
            Picker::Files {
                multiple: true,
                accept: ".mp3,.wav,.flac,.ogg,.m4a,.aac".into()
            }
        )]
    );
    assert!(app.update(Event::Activate(Control::Folder)).is_empty());
    assert!(app.update(Event::Picked(1, vec![])).is_empty());
    assert_eq!(
        app.update(Event::Activate(Control::Folder)),
        [Effect::Pick(2, Picker::Folder)]
    );
    assert!(app.update(Event::Picked(1, vec!["late".into()])).is_empty());
    assert_eq!(
        app.update(Event::Picked(2, vec!["冬日".into()])),
        [Effect::Playback(Command::AddFolder("冬日".into()))]
    );
    assert!(
        app.update(Event::Picked(2, vec!["again".into()]))
            .is_empty()
    );
    let paths = playing().queue.as_ref().clone();
    app.update(Event::Activate(Control::Open));
    for event in [Event::Picked(3, paths.clone()), Event::Open(paths.clone())] {
        assert_eq!(
            app.update(event),
            [Effect::Playback(Command::Open(paths.clone()))]
        );
    }
}

#[test]
fn progress_and_queue_moves_preserve_the_selected_track() {
    let mut app = create();
    for control in [
        Control::Toggle,
        Control::Remove,
        Control::MoveUp,
        Control::Track(0),
        Control::Clear,
    ] {
        assert!(app.update(Event::Activate(control)).is_empty());
    }
    app.update(Event::Playback(Snapshot {
        scanning: true,
        ..Default::default()
    }));
    assert_eq!(
        app.update(Event::Activate(Control::Clear)),
        [Effect::Playback(Command::Clear)]
    );
    let mut state = playing();
    app.update(Event::Playback(state.clone()));
    app.update(Event::Select(1));
    state.position = Duration::from_secs(4);
    app.update(Event::Playback(state.clone()));
    assert_eq!(app.page().player.selected, 1);
    assert_eq!(
        app.update(Event::Activate(Control::MoveUp)),
        [Effect::Playback(Command::Move { from: 1, to: 0 })]
    );
    Arc::make_mut(&mut state.queue).swap(0, 1);
    state.current = Some(1);
    app.update(Event::Playback(state));
    assert_eq!(app.page().player.selected, 0);
    assert_eq!(
        app.update(Event::Activate(Control::Remove)),
        [Effect::Playback(Command::Remove(0))]
    );
}

#[test]
fn playback_checks_controls_and_bounds_before_dispatch() {
    let mut app = create();
    assert!(app.update(Event::Seek(Duration::ZERO)).is_empty());
    app.update(Event::Playback(playing()));
    for (control, command) in [
        (Control::Track(1), Command::Play(1)),
        (Control::Previous, Command::Previous),
        (Control::Toggle, Command::Toggle),
        (Control::Next, Command::Next),
        (Control::Stop, Command::Stop),
        (Control::Mode, Command::SetMode(Mode::Shuffle)),
        (Control::Mute, Command::Mute),
    ] {
        assert_eq!(
            app.update(Event::Activate(control)),
            [Effect::Playback(command)]
        );
    }
    assert_eq!(
        app.update(Event::Volume(123)),
        [Effect::Playback(Command::Volume(100))]
    );
    assert_eq!(
        app.update(Event::Seek(Duration::from_secs(250))),
        [Effect::Playback(Command::Seek(Duration::from_secs(120)))]
    );
}

#[test]
fn output_refresh_tracks_device_and_recovery_allows_a_new_report() {
    let mut app = create();
    let mut state = playing();
    state.error = Some(AudioError::DeviceLost);
    let failed = Event::Playback(state.clone());
    assert!(matches!(
        app.update(failed.clone()).as_slice(),
        [Effect::Notify(Notification::Error(_))]
    ));
    assert!(app.update(failed.clone()).is_empty());
    assert_eq!(
        app.update(Event::Activate(Control::Output)),
        [Effect::Playback(Command::RefreshDevices)]
    );
    state.devices = vec!["USB".into(), "耳机".into()];
    state.device = Some(1);
    state.error = None;
    assert_eq!(app.update(Event::Playback(state)), [Effect::ResolveError]);
    assert_eq!(app.page().player.selected_device, 2);
    assert!(app.update(Event::Activate(Control::Device(3))).is_empty());
    assert_eq!(
        app.update(Event::Activate(Control::Device(0))),
        [Effect::Playback(Command::SetDevice(None))]
    );
    assert!(!app.page().player.devices_open);
    assert_eq!(app.update(failed).len(), 1);
}

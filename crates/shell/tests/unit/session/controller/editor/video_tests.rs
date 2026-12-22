use super::*;

const PLATFORM: platform::mock::UnsupportedPlatform = platform::mock::UnsupportedPlatform;

fn poll_until(state: &mut ShellSession, done: impl Fn(&EditorVideoViewModel) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        state.poll_editor_background_tasks(&PLATFORM);
        state.poll_editor_video(true);
        if let Some(video) = &state.pages.editor.editor_video {
            assert!(
                !video.view.playback.failed,
                "{:?}",
                state.to_shell_chrome_view_model().status.error
            );
            if done(&video.view) {
                return;
            }
        }
        assert!(Instant::now() < deadline, "video did not settle");
        std::thread::yield_now();
    }
}

fn key(state: &mut ShellSession, key: InputKey) {
    state.handle_editor_key(KeyInput::new(key), &PLATFORM);
}

#[test]
fn video_file_opens_read_only_and_only_the_latest_seek_can_replace_a_paused_frame() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap().join("短片 1.MP4");
    std::fs::write(
        &path,
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../video-runtime/tests/fixtures/clip.mp4"
        )),
    )
    .unwrap();
    let mut state = ShellSession::new_for_home_mode(
        ShellLaunchConfig::default(),
        (108, 20),
        ShellHomeMode::User,
    );
    state.jpeg_height = Some(12);
    state.open_editor();
    state
        .begin_editor_open_task(path.clone(), EditorTaskAccess::ReadOnly, None, false)
        .unwrap();
    poll_until(&mut state, |v| v.playback.position > Duration::ZERO);
    let moving = state.to_editor_view_model().video.unwrap().image.unwrap().1;
    assert!(moving.jpeg.is_some());
    assert_eq!(moving.size[1], 12);
    assert!(!state.editor_vim_available());
    assert!(state.app.editor_state().unwrap().is_read_only());
    assert!(state.pages.editor.editor_fingerprint.is_none());
    assert!(state.to_editor_view_model().cursor.is_none());
    key(&mut state, InputKey::Space);
    let paused = state.to_editor_view_model().video.unwrap();
    assert!(paused.playback.audio);
    let unavailable = paused.image.unwrap().1.audio_unavailable;
    poll_until(&mut state, |v| {
        v.image
            .as_ref()
            .is_some_and(|(_, f)| f.jpeg.is_none() && f.size[1] > 12)
    });
    state.handle_editor_paste("ignored".to_string());
    assert!(!state.app.editor_state().unwrap().is_dirty());

    for k in [
        InputKey::Home,
        InputKey::Right,
        InputKey::Char('l'),
        InputKey::Char('j'),
    ] {
        key(&mut state, k);
        state.poll_editor_video(true);
    }
    let five = Duration::from_secs(5);
    poll_until(&mut state, |v| {
        !v.playback.playing && v.image.as_ref().is_some_and(|(_, f)| f.position == five)
    });
    let image = state.to_editor_view_model().video.unwrap().image.unwrap();
    assert_eq!(image.1.audio_unavailable, unavailable);
    let layout = state.editor_current_layout().video.unwrap();
    let seek = layout.controls.iter().find(|(a, _)| *a == Seek).unwrap().1;
    let drag = |state: &mut ShellSession, x, kind| {
        state.handle_editor_pointer(MouseInput::new(x, seek.y, kind), &PLATFORM);
    };
    drag(
        &mut state,
        seek.x,
        MouseEventKind::Down(PointerButton::Left),
    );
    drag(
        &mut state,
        seek.right() - 1,
        MouseEventKind::Drag(PointerButton::Left),
    );
    assert_eq!(
        state.to_editor_view_model().video.unwrap().seek_preview,
        Some(Duration::from_secs(20))
    );
    state.cancel_pointer_gestures_for_modal();
    drag(
        &mut state,
        seek.right() - 1,
        MouseEventKind::Up(PointerButton::Left),
    );
    let view = state.to_editor_view_model().video.unwrap();
    assert_eq!(view.playback.position, five);
    assert_eq!(view.image.unwrap().0, image.0);
    assert!(view.seek_preview.is_none());

    key(&mut state, InputKey::End);
    poll_until(&mut state, |v| {
        v.image.as_ref().unwrap().1.position == v.playback.duration
    });
    for _ in 0..6 {
        key(&mut state, InputKey::Char(']'));
    }
    key(&mut state, InputKey::Char('k'));
    poll_until(&mut state, |v| {
        v.playback.playing
            && v.playback.position > Duration::ZERO
            && v.playback.position < v.playback.duration
    });
    assert_eq!(
        state
            .to_editor_view_model()
            .video
            .unwrap()
            .playback
            .speed_percent,
        200
    );
    state.poll_editor_video(false);
    assert!(
        state
            .pages
            .editor
            .editor_video
            .as_ref()
            .unwrap()
            .task
            .size
            .is_none()
    );
    state.advance_editor_document_generation();
    assert!(state.pages.editor.editor_video.is_none());
}

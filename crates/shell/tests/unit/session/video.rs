use super::*;
use ui::video::{VideoAction, VideoViewModel};
use workspace_protocol::{MusicCommand, MusicPlayback, NativePath};

fn view(host: &AppHost<Controls>) -> Option<&VideoViewModel> {
    let Content::Video(video) = &host.view.content else {
        panic!()
    };
    video.stream.as_ref().map(|stream| &stream.view)
}

fn poll_until(host: &mut AppHost<Controls>, done: impl Fn(&VideoViewModel) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        host.poll(Instant::now()).unwrap();
        assert!(
            host.view.notifications.active_report_id().is_none(),
            "{}",
            host.view.notifications.status().render_current()
        );
        if view(host).is_some_and(&done) {
            return;
        }
        assert!(Instant::now() < deadline, "video did not settle");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn latest(host: &AppHost<Controls>) -> &MusicPlayback {
    host.window
        .output
        .iter()
        .rev()
        .find_map(|msg| match msg {
            AppToShell::MusicPlayback(report) => Some(report.as_ref()),
            _ => None,
        })
        .unwrap()
        .unwrap()
}

#[test]
fn video_picker_and_help_are_local_to_the_player() {
    with_host(Entry::Video.registered(), |host| {
        let now = Instant::now();
        host.poll(now).unwrap();
        let frame = host.frame(now).unwrap().unwrap();
        assert_eq!(frame.page, "video");
        assert!(
            frame
                .controls
                .iter()
                .any(|c| c.id.ends_with("video.open") && c.enabled)
        );
        host.receive(key(1, 1, InputKey::F(1))).unwrap();
        assert!(host.frame(Instant::now()).unwrap().unwrap().modal);
        host.receive(key(1, 2, InputKey::Escape)).unwrap();
        host.receive(key(1, 3, InputKey::Char('o'))).unwrap();
        let picker = &host.view.picker.as_ref().unwrap().page.view.state;
        assert!(
            matches!(&picker.pages.explorer.explorer_purpose, ExplorerPurpose::Pick(tundra_sdk::files::PickMode::Files {multiple:true,accept}) if accept.contains(".mp4") && !accept.contains(".mp3"))
        );
        host.receive(key(1, 4, InputKey::Escape)).unwrap();
        assert!(host.view.picker.is_none());
    });
}

#[test]
fn video_decodes_while_hidden_and_mini_player_controls_the_same_stream() {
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
    with_host(Entry::Video.registered(), |host| {
        let Content::Video(video) = &mut host.view.content else {
            panic!()
        };
        video.init.image_cell_size = Some([8, 16]);
        video.jpeg_height = Some(12);
        host.receive(ShellToApp::OpenVideo(vec![
            NativePath(path.clone()),
            NativePath(path),
        ]))
        .unwrap();
        poll_until(host, |v| v.playback.position > Duration::ZERO);
        assert!(view(host).unwrap().playback.audio);
        let moving = &view(host).unwrap().image.as_ref().unwrap().1;
        assert!(moving.jpeg.is_some());
        assert_eq!(moving.size[1], 12);
        let start = moving.position;
        let unavailable = moving.audio_unavailable;
        let frame = host.frame(Instant::now()).unwrap().unwrap();
        assert!(frame.media.is_some());
        let viewport = |generation, visible| ShellToApp::Viewport {
            layout: LayoutGeneration(generation),
            size: Some(MIN_CONTENT_SIZE),
            visible,
            focused: visible,
        };
        host.receive(viewport(2, false)).unwrap();
        poll_until(host, |v| {
            v.playback.position > start + Duration::from_millis(350)
        });
        assert!(host.frame(Instant::now()).unwrap().is_none());
        assert!(latest(host).position > start);
        assert!(latest(host).title.contains("短片 1.MP4"));
        let control = ShellToApp::ControlMusic;
        host.receive(control(MusicCommand::Toggle)).unwrap();
        poll_until(host, |v| {
            !v.playback.playing
                && v.image
                    .as_ref()
                    .is_some_and(|(_, f)| f.jpeg.is_none() && f.size[1] > 12)
        });
        assert!(latest(host).paused);
        for seconds in [2, 15, 5] {
            host.receive(control(MusicCommand::Seek(Duration::from_secs(seconds))))
                .unwrap();
            host.poll(Instant::now()).unwrap();
        }
        let five = Duration::from_secs(5);
        poll_until(host, |v| v.image.as_ref().unwrap().1.position == five);
        assert_eq!(latest(host).position, five);
        assert_eq!(
            view(host)
                .unwrap()
                .image
                .as_ref()
                .unwrap()
                .1
                .audio_unavailable,
            unavailable
        );
        host.receive(viewport(3, true)).unwrap();
        assert!(
            !host
                .frame(Instant::now())
                .unwrap()
                .unwrap()
                .images
                .is_empty()
        );
        let layout = ui::video::layout(host.area());
        let seek = layout
            .controls
            .iter()
            .find(|(a, _)| *a == VideoAction::Seek)
            .unwrap()
            .1;
        let drag = |host: &mut AppHost<Controls>, x, kind| {
            host.input(InputEvent::Mouse(MouseInput::new(x, seek.y, kind)), false)
                .unwrap()
        };
        drag(host, seek.x, ui::MouseEventKind::Down(PointerButton::Left));
        drag(
            host,
            seek.right() - 1,
            ui::MouseEventKind::Drag(PointerButton::Left),
        );
        assert_eq!(
            view(host).unwrap().seek_preview,
            Some(Duration::from_secs(20))
        );
        host.clear_pointer();
        drag(
            host,
            seek.right() - 1,
            ui::MouseEventKind::Up(PointerButton::Left),
        );
        assert_eq!(view(host).unwrap().playback.position, five);
        assert!(view(host).unwrap().seek_preview.is_none());
        host.receive(key(3, 1, InputKey::End)).unwrap();
        poll_until(host, |v| {
            v.image.as_ref().unwrap().1.position == v.playback.duration
        });
        for serial in 2..8 {
            host.receive(key(3, serial, InputKey::Char(']'))).unwrap();
        }
        host.receive(key(3, 8, InputKey::Char('k'))).unwrap();
        poll_until(host, |v| {
            v.playback.playing
                && v.playback.position > Duration::ZERO
                && v.playback.position < v.playback.duration
        });
        assert_eq!(view(host).unwrap().playback.speed_percent, 200);
        host.receive(key(3, 9, InputKey::Char('m'))).unwrap();
        host.receive(control(MusicCommand::Next)).unwrap();
        poll_until(host, |v| v.image.is_some());
        assert_eq!(latest(host).track, 1);
        assert!(view(host).unwrap().playback.muted);
        assert_eq!(view(host).unwrap().playback.speed_percent, 200);
        host.receive(control(MusicCommand::Previous)).unwrap();
        poll_until(host, |v| v.image.is_some());
        assert_eq!(latest(host).track, 0);
        host.receive(ShellToApp::RequestClose).unwrap();
        assert!(view(host).is_none());
    });
}

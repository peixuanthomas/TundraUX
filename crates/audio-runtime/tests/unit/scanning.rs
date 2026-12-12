use super::*;
use crate::support::{test_runtime, wav};
use std::{fs, thread};

fn hold_scan(player: &mut Player, tasks: &ManagedTaskGroup, id: &str) -> ThreadCancellation {
    let (started, ready) = mpsc::channel();
    let scan = tasks
        .spawn_thread_with_cancellation(
            TaskSpec::one_shot(TaskId::new(id).unwrap()),
            move |cancel| {
                let worker = thread::current();
                cancel.on_cancel(move || worker.unpark());
                started.send(cancel).unwrap();
                thread::park_timeout(Duration::from_secs(5));
                Ok(vec!["late.mp3".into()])
            },
        )
        .unwrap();
    player.pending.push_back((Addition::Scanning(scan), false));
    ready.recv_timeout(Duration::from_secs(5)).unwrap()
}

#[test]
fn stalled_scan_does_not_starve_audio_and_is_cancelled_on_clear_or_exit() {
    let dir = tempfile::tempdir().unwrap();
    let (runtime, app) = test_runtime(&dir);
    let tasks = app.task_group("music");
    let mut player = Player::default();
    player.outputs = Outputs::virtual_device();
    player
        .apply(Command::Open(vec![wav(&dir, 44_100, 2)]))
        .unwrap();
    assert!(player.process_additions(&tasks).unwrap());
    let scan = hold_scan(&mut player, &tasks, "stalled");
    player.apply(Command::Volume(15)).unwrap();
    assert_eq!(player.state.volume, 15);
    // Playback must advance beyond the initial 250 ms buffer while the scan is blocked.
    let deadline = Instant::now() + Duration::from_secs(3);
    while player.state.position < Duration::from_millis(350) {
        assert!(Instant::now() < deadline);
        assert!(!player.process_additions(&tasks).unwrap());
        player.pump().unwrap();
        thread::sleep(Duration::from_millis(10));
    }
    player
        .apply(Command::Open(vec!["later.mp3".into()]))
        .unwrap();
    player.apply(Command::Clear).unwrap();
    assert!(scan.is_cancelled());
    assert!(!player.process_additions(&tasks).unwrap());
    assert!(player.state.queue.is_empty());
    assert_eq!(player.state.status, Status::Stopped);
    let scan = hold_scan(&mut player, &tasks, "closing");
    drop(player);
    assert!(scan.is_cancelled());
    runtime.shutdown().unwrap();
}

#[test]
fn scans_and_files_keep_request_order_without_overriding_a_later_stop() {
    let dir = tempfile::tempdir().unwrap();
    let (runtime, app) = test_runtime(&dir);
    let tasks = app.task_group("music");
    let mut player = Player::default();
    let first = dir.path().join("first");
    let second = dir.path().join("second");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    for name in ["b.MP3", "a.flac", "notes.txt"] {
        fs::write(first.join(name), []).unwrap();
    }
    fs::write(second.join("d.ogg"), []).unwrap();
    player.apply(Command::AddFolder(first.clone())).unwrap();
    assert!(!player.process_additions(&tasks).unwrap());
    player.apply(Command::Open(vec!["c.wav".into()])).unwrap();
    player.apply(Command::AddFolder(second.clone())).unwrap();
    player.apply(Command::Stop).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while !player.pending.is_empty() {
        assert!(Instant::now() < deadline);
        player.process_additions(&tasks).unwrap();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        player.state.queue.as_slice(),
        [
            first.join("a.flac"),
            first.join("b.MP3"),
            "c.wav".into(),
            second.join("d.ogg"),
        ]
    );
    assert_eq!(player.state.status, Status::Stopped);
    runtime.shutdown().unwrap();
}

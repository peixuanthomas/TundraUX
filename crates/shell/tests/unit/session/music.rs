use super::*;
use tundra_sdk::media::{
    Command, Control, Effect, Event, Picker, PlayerTemplate, Snapshot, Status,
};
use ui::player::{PlayerController, capacity as music_capacity};

const AREA: Rect = Rect::new(1, 2, 106, 16);

struct MusicView {
    app: tundra_sdk::Instance<PlayerTemplate>,
    controls: PlayerController,
}

fn music() -> MusicView {
    let Factory::Player(create) = Entry::Music.registered().factory else {
        panic!()
    };
    let mut view = MusicView {
        app: create(),
        controls: PlayerController::default(),
    };
    view.app.start(Launch::default());
    apply_snapshot(
        &mut view,
        AREA,
        Snapshot {
            queue: Arc::new((0..15).map(|i| format!("{i}.mp3").into()).collect()),
            current: Some(0),
            status: Status::Playing,
            duration: Some(Duration::from_secs(120)),
            devices: vec!["USB".into()],
            ..Default::default()
        },
    );
    view
}

fn apply_snapshot(view: &mut MusicView, area: Rect, state: Snapshot) {
    view.app.update(Event::Playback(state));
    view.controls.sync(view.app.page().player, area);
}

fn input(view: &mut MusicView, area: Rect, input: InputEvent) -> Option<Effect> {
    let event = view.controls.handle_event(&view.app.page(), input, area)?;
    let effects = view.app.update(event);
    view.controls.sync(view.app.page().player, area);
    assert!(effects.len() <= 1);
    effects.into_iter().next()
}

fn target(view: &MusicView, control: Control) -> Rect {
    ui::player::layout(AREA, view.app.page().player, &view.controls)
        .into_iter()
        .find(|(id, _)| *id == control)
        .unwrap()
        .1
}

#[test]
fn keyboard_opens_files_and_folders_and_navigates_a_long_queue() {
    let mut view = music();
    let mut key = |k| {
        let effect = input(&mut view, AREA, InputEvent::key(k));
        if let Some(Effect::Pick(id, _)) = effect {
            view.app.update(Event::Picked(id, Vec::new()));
        }
        effect
    };
    assert!(matches!(
        key(InputKey::Enter),
        Some(Effect::Pick(1, Picker::Files { multiple: true, .. }))
    ));
    key(InputKey::Tab);
    assert_eq!(key(InputKey::Enter), Some(Effect::Pick(2, Picker::Folder)));
    key(InputKey::End);
    assert_eq!(
        key(InputKey::Enter),
        Some(Effect::Playback(Command::Play(14)))
    );
    assert_eq!(
        key(InputKey::Delete),
        Some(Effect::Playback(Command::Remove(14)))
    );
    assert_eq!(
        key(InputKey::Char(' ')),
        Some(Effect::Playback(Command::Toggle))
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
        Some(Effect::Playback(Command::Seek(Duration::from_secs(120))))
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
        Some(Effect::Playback(Command::RefreshDevices))
    );
    assert!(view.app.page().player.devices_open);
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
    assert_eq!(command, Some(Effect::Playback(Command::SetDevice(Some(0)))));
    assert!(!view.app.page().player.devices_open);
    assert_eq!(view.controls.focus, Control::Output);
}

#[test]
fn output_refresh_follows_the_active_device_and_cancels_a_stale_click() {
    let mut view = music();
    let mut state = view.app.page().player.snapshot.clone();
    state.device = Some(0);
    apply_snapshot(&mut view, AREA, state);
    view.app.update(Event::Activate(Control::Output));
    view.controls.sync(view.app.page().player, AREA);
    let row = target(&view, Control::Device(1));
    let down = MouseInput::down(row.x, row.y, PointerButton::Left);
    input(&mut view, AREA, InputEvent::Mouse(down));
    let mut state = view.app.page().player.snapshot.clone();
    state.devices = (0..14).map(|_| "USB".into()).collect();
    state.device = Some(13);
    apply_snapshot(&mut view, AREA, state);
    assert!(view.controls.pressed.is_none());
    assert_eq!(view.controls.focus, Control::Device(14));
    assert!(!target(&view, Control::Device(14)).is_empty());

    let mut state = view.app.page().player.snapshot.clone();
    state.device = Some(0);
    apply_snapshot(&mut view, AREA, state);
    assert_eq!(view.controls.focus, Control::Device(1));
    assert_eq!(view.controls.device_offset, 1);
    input(&mut view, AREA, InputEvent::key(InputKey::Down));
    let mut state = view.app.page().player.snapshot.clone();
    state.position = Duration::from_secs(1);
    apply_snapshot(&mut view, AREA, state);
    assert_eq!(
        input(&mut view, AREA, InputEvent::key(InputKey::Enter)),
        Some(Effect::Playback(Command::SetDevice(Some(1))))
    );
}

#[test]
fn queue_changes_cancel_stale_presses_and_progress_preserves_selection() {
    let mut view = music();
    let row = target(&view, Control::Track(3));
    let down = MouseInput::down(row.x, row.y, PointerButton::Left);
    input(&mut view, AREA, InputEvent::Mouse(down));
    let mut state = view.app.page().player.snapshot.clone();
    std::sync::Arc::make_mut(&mut state.queue).remove(1);
    apply_snapshot(&mut view, AREA, state);
    assert!(view.controls.pressed.is_none());
    input(&mut view, AREA, InputEvent::key(InputKey::End));
    let mut state = view.app.page().player.snapshot.clone();
    state.position = Duration::from_secs(1);
    apply_snapshot(&mut view, AREA, state);
    assert_eq!(view.app.page().player.selected, 13);
}

#[test]
fn moving_tracks_keeps_the_selection_and_an_empty_queue_keeps_toolbar_focus() {
    let mut view = music();
    view.app.update(Event::Select(1));
    assert_eq!(
        view.app.update(Event::Activate(Control::MoveUp)).pop(),
        Some(Effect::Playback(Command::Move { from: 1, to: 0 }))
    );
    let mut state = view.app.page().player.snapshot.clone();
    std::sync::Arc::make_mut(&mut state.queue).swap(0, 1);
    state.current = Some(1);
    apply_snapshot(&mut view, AREA, state);
    assert_eq!(view.app.page().player.selected, 0);
    view.controls.focus = Control::Mode;
    apply_snapshot(&mut view, AREA, Snapshot::default());
    assert_eq!(view.controls.focus, Control::Mode);
}

#[test]
fn modal_cancels_a_slider_and_buttons_only_fire_on_release() {
    let mut view = music();
    let seek = target(&view, Control::Seek);
    let mute = target(&view, Control::Mute);
    let mut send = |event| input(&mut view, AREA, event);
    assert_eq!(
        send(InputEvent::mouse_down(
            PointerButton::Left,
            (seek.x, seek.y)
        )),
        None
    );
    assert_eq!(send(InputEvent::key(InputKey::F(1))), None);
    assert_eq!(
        send(InputEvent::mouse_up(PointerButton::Left, (seek.x, seek.y))),
        None
    );
    send(InputEvent::key(InputKey::Escape));
    assert_eq!(
        send(InputEvent::mouse_down(
            PointerButton::Left,
            (mute.x, mute.y)
        )),
        None
    );
    assert_eq!(
        send(InputEvent::mouse_up(PointerButton::Left, (mute.x, mute.y))),
        Some(Effect::Playback(Command::Mute))
    );
    assert!(view.controls.preview_percent.is_none());
}

#[test]
fn playback_failures_report_once_until_the_player_recovers() {
    with_host(Entry::Music.registered(), |host| {
        let Content::Player(player) = &mut host.view.content else {
            panic!()
        };
        for (error, count) in [(true, 1), (true, 0), (false, 0), (true, 1)] {
            let snapshot = Snapshot {
                error: error.then_some(tundra_sdk::media::AudioError::Worker),
                ..Default::default()
            };
            player.update(Event::Playback(snapshot), &mut host.view.notifications);
            assert_eq!(host.view.notifications.take_reports().len(), count);
        }
    });
}

#[test]
fn music_controls_match_visible_targets_in_both_languages_and_palettes() {
    use ui::{
        ColorCapability, RenderCapabilities, RenderContext, TundraTheme, automation::FrameCapture,
    };
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    let state = Snapshot {
        queue: Arc::new(
            (0..100)
                .map(|n| format!("{n} 冬日 Café e\u{301}.flac").into())
                .collect(),
        ),
        current: Some(1),
        title: "春夏 e\u{301}".into(),
        artist: "Artist".into(),
        album: "Album".into(),
        status: Status::Playing,
        devices: vec!["扬声器".into(), "Headphones".into()],
        position: Duration::from_secs(84),
        duration: Some(Duration::from_secs(276)),
        ..Default::default()
    };
    for language in ["en-US", "zh-CN"] {
        let mut snapshot = i18n::LanguageSnapshot::load(&assets, language, 1)
            .unwrap()
            .snapshot;
        add_resources(&mut snapshot).unwrap();
        let _language = i18n::enter_snapshot(Arc::new(snapshot));
        for color in [ColorCapability::TrueColor, ColorCapability::Ansi] {
            let context = RenderContext::from_theme(
                &TundraTheme::default_dark(),
                Default::default(),
                RenderCapabilities {
                    color,
                    ..Default::default()
                },
            );
            for (width, height) in [(108, 20), (120, 36), (180, 50), (48, 20), (48, 48)] {
                let screen = Rect::new(0, 0, width, height);
                let area = Rect::new(1, 2, width - 2, height - 4);
                for (devices_open, page_id) in [
                    (false, "music"),
                    (true, "music"),
                    (false, "podcast"),
                    (true, "podcast"),
                ] {
                    let mut view = music();
                    apply_snapshot(&mut view, area, state.clone());
                    view.app.update(Event::Select(1));
                    if devices_open {
                        view.app.update(Event::Activate(Control::Output));
                    }
                    let mut model = view.app.page();
                    model.id = page_id;
                    view.controls.sync(model.player, area);
                    let controls = ui::player::layout(area, model.player, &view.controls);
                    let capture = FrameCapture::begin(screen, page_id);
                    let prefix = format!("screen/{page_id}.");
                    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                    terminal
                        .draw(|frame| view.controls.render(&model, frame, area, &context))
                        .unwrap();
                    let snapshot = capture.finish(terminal.backend().buffer());
                    let text = snapshot.lines.join("\n");
                    assert!(!text.contains("[app-music-"), "{text}");
                    assert!(text.contains("01:24 / 04:36"), "{text}");
                    assert!(
                        text.contains(if language == "zh-CN" {
                            "正在播放"
                        } else {
                            "Now playing"
                        }),
                        "{text}"
                    );
                    assert!(
                        text.contains(if devices_open { "Headphones" } else { "Café" }),
                        "{text}"
                    );
                    for (index, (control, rect)) in controls.iter().enumerate() {
                        assert_eq!(rect.intersection(area), *rect);
                        for (other, bounds) in &controls[..index] {
                            assert!(
                                rect.intersection(*bounds).is_empty(),
                                "{control:?} {other:?}"
                            );
                        }
                        if *control == Control::Scroll {
                            continue;
                        }
                        let node = snapshot
                            .nodes
                            .iter()
                            .find(|node| {
                                node.id.starts_with(&prefix)
                                    && node.rect.x == rect.x
                                    && node.rect.y == rect.y
                            })
                            .unwrap_or_else(|| panic!("{control:?} {rect:?} {text}"));
                        assert_eq!(node.rect.width, rect.width);
                        assert_eq!(node.enabled, model.player.enabled(*control));
                        assert_eq!(node.actionable, node.enabled);
                        if !matches!(control, Control::Track(_) | Control::Device(_)) {
                            assert!(
                                text.contains(node.name.as_str()),
                                "{control:?} {}\n{text}",
                                node.name
                            );
                        }
                        if *control == Control::MoveDown {
                            let point = (node.rect.x, node.rect.y);
                            let mut send = |event| view.controls.handle_event(&model, event, area);
                            assert_eq!(
                                send(InputEvent::mouse_down(PointerButton::Left, point)),
                                None
                            );
                            let expected = Some(Event::Activate(Control::MoveDown));
                            assert_eq!(
                                send(InputEvent::mouse_up(PointerButton::Left, point)),
                                expected
                            );
                            assert_eq!(send(InputEvent::key(InputKey::Enter)), expected);
                        }
                    }
                }
            }
        }
    }
}

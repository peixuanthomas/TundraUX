use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use std::{path::Path, sync::Arc, time::Duration};
use tundra_sdk::media::{Player, Snapshot, Status};
use ui::{
    ColorCapability, RenderCapabilities, RenderContext, TundraTheme,
    automation::FrameCapture,
    music::{MusicControl, MusicView, music_layout, render_music},
};

#[test]
fn music_controls_match_visible_targets_in_both_languages_and_palettes() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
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
        let _language = i18n::enter_snapshot(Arc::new(
            i18n::LanguageSnapshot::load(&assets, language, 1)
                .unwrap()
                .snapshot,
        ));
        for color in [ColorCapability::TrueColor, ColorCapability::Ansi] {
            let context = RenderContext::from_theme(
                &TundraTheme::default_dark(),
                Default::default(),
                RenderCapabilities {
                    color,
                    ..Default::default()
                },
            );
            for (width, height) in [(108, 20), (120, 36), (180, 50)] {
                let screen = Rect::new(0, 0, width, height);
                let area = Rect::new(1, 2, width - 2, height - 4);
                for devices_open in [false, true] {
                    let model = MusicView {
                        player: Player {
                            snapshot: state.clone(),
                            devices_open,
                            selected: 1,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let controls = music_layout(area, &model);
                    let capture = FrameCapture::begin(screen, "music");
                    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                    terminal
                        .draw(|frame| render_music(frame, area, &model, &context))
                        .unwrap();
                    let snapshot = capture.finish(terminal.backend().buffer());
                    let text = snapshot.lines.join("\n");
                    assert!(!text.contains("[music-"), "{text}");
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
                        if *control == MusicControl::Scroll {
                            continue;
                        }
                        let node = snapshot
                            .nodes
                            .iter()
                            .find(|node| {
                                node.id.starts_with("screen/music.")
                                    && node.rect.x == rect.x
                                    && node.rect.y == rect.y
                            })
                            .unwrap_or_else(|| panic!("{control:?} {rect:?} {text}"));
                        assert_eq!(node.rect.width, rect.width);
                        assert_eq!(node.enabled, model.player.enabled(*control));
                        assert_eq!(node.actionable, node.enabled);
                        if !matches!(control, MusicControl::Track(_) | MusicControl::Device(_)) {
                            assert!(
                                text.contains(node.name.as_str()),
                                "{control:?} {}\n{text}",
                                node.name
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn clear_can_cancel_the_first_folder_before_a_track_is_discovered() {
    let mut view = MusicView::default();
    assert!(!view.player.enabled(MusicControl::Clear));
    view.player.snapshot.scanning = true;
    assert!(view.player.enabled(MusicControl::Clear));
    assert!(!view.player.enabled(MusicControl::Toggle));
    assert!(!view.player.enabled(MusicControl::Remove));
}

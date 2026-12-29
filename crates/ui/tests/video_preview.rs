use std::{path::Path, sync::Arc, time::Duration};

use ratatui::{Terminal, backend::TestBackend, layout::Rect};
use ui::{
    ColorCapability, RenderCapabilities, RenderContext, TerminalImageCache, TundraTheme,
    video::{self, VideoAction, VideoViewModel},
};

fn preview(audio: bool) -> VideoViewModel {
    let mut video = VideoViewModel::new(42, Duration::from_secs(3668), audio);
    video.playback.position = Duration::from_secs(65);
    video.playback.speed_percent = 125;
    video.image = Some((
        43,
        video_runtime::Frame {
            size: [16, 9],
            rgba: Arc::from([90, 120, 150, 255].repeat(16 * 9)),
            jpeg: None,
            position: video.playback.position,
            audio_unavailable: false,
        },
    ));
    video
}

#[test]
fn video_preview_keeps_the_picture_clear_of_controls_in_both_languages() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ascii-assets/assets");
    for language in ["en-US", "zh-CN"] {
        let snapshot = i18n::LanguageSnapshot::load(&assets, language, 1)
            .unwrap()
            .snapshot;
        let _language = i18n::enter_snapshot(Arc::new(snapshot));
        for (width, height) in [(108, 20), (120, 36), (180, 50)] {
            let area = Rect::new(1, 2, width - 2, height - 4);
            let model = preview(true);
            let layout = video::layout(area);
            assert_eq!(layout.canvas.height, area.height - 3);
            assert_eq!(layout.controls.len(), VideoAction::CONTROLS.len() + 1);
            for &(action, rect) in &layout.controls {
                assert_eq!(rect.intersection(area), rect);
                assert_eq!(layout.hit((rect.x, rect.y)), Some((action, rect)));
                assert_eq!(
                    layout.hit((rect.right() - 1, rect.bottom() - 1)),
                    Some((action, rect))
                );
                if action != VideoAction::Canvas {
                    assert!(rect.intersection(layout.canvas).is_empty());
                }
            }
            for color in [ColorCapability::TrueColor, ColorCapability::Ansi] {
                let context = RenderContext::from_theme(
                    &TundraTheme::default_dark(),
                    Default::default(),
                    RenderCapabilities {
                        color,
                        ..Default::default()
                    },
                );
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                let mut images = TerminalImageCache::default();
                terminal
                    .draw(|frame| {
                        images.capture_workspace(area);
                        video::render(
                            frame,
                            area,
                            "短片 e\u{301}.MP4",
                            video::Page::Playback(&model),
                            [8, 16],
                            &context,
                            &mut images,
                        );
                    })
                    .unwrap();
                let picture = images.take_workspace_images().pop().unwrap();
                assert_eq!(picture.preview_id, Some(42));
                let buffer = terminal.backend().buffer();
                let mut text = String::new();
                for y in [area.y, layout.status_bar.y, area.bottom() - 1] {
                    let mut x = area.x;
                    while x < area.right() {
                        let symbol = buffer[(x, y)].symbol();
                        text.push_str(symbol);
                        x += unicode_width::UnicodeWidthStr::width(symbol).max(1) as u16;
                    }
                }
                for label in [
                    "短片",
                    "01:05 / 1:01:08",
                    "1.25×",
                    "75%",
                    &i18n::tr!("music-pause"),
                    &i18n::tr!("ui-editor-video-forward"),
                ] {
                    assert!(text.contains(label), "{language} {label} {text}");
                }
            }
        }
    }
}

#[test]
fn compact_video_controls_fit_a_split_window() {
    let area = Rect::new(0, 0, 46, 16);
    let layout = video::layout(area);
    assert!(layout.canvas.height > 0);
    assert_eq!(layout.controls.len(), VideoAction::CONTROLS.len() + 1);
    for (index, (action, rect)) in layout.controls.iter().enumerate() {
        assert_eq!(rect.intersection(area), *rect);
        for (_, other) in &layout.controls[..index] {
            assert!(rect.intersection(*other).is_empty(), "{action:?}");
        }
    }
}

#[test]
fn silent_videos_disable_audio_and_state_changes_do_not_move_click_targets() {
    use VideoAction::*;
    let mut model = preview(false);
    let area = Rect::new(1, 2, 106, 16);
    let layout = video::layout(area);
    let video = &mut model;
    assert!(!video.enabled(Volume) && !video.enabled(Mute));
    video.playback.playing = false;
    video.playback.position = video.playback.duration;
    video.playback.speed_percent = 200;
    assert!(!video.enabled(Forward) && !video.enabled(Faster));
    assert_eq!(layout, video::layout(area));
}

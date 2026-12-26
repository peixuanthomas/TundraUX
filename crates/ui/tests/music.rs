use ratatui::layout::Rect;
use tundra_sdk::media::{Control, Player, Snapshot};
use ui::player::{PlayerController, layout};

#[test]
fn clear_can_cancel_the_first_folder_before_a_track_is_discovered() {
    let mut player = Player::default();
    assert!(!player.enabled(Control::Clear));
    player.snapshot.scanning = true;
    assert!(player.enabled(Control::Clear));
    assert!(!player.enabled(Control::Toggle));
    assert!(!player.enabled(Control::Remove));
}

#[test]
fn visible_queue_tracks_and_scrolling_share_the_current_viewport() {
    let mut player = Player::default();
    player.replace(Snapshot {
        queue: (0..100)
            .map(|n| format!("曲目{n}.mp3").into())
            .collect::<Vec<_>>()
            .into(),
        ..Default::default()
    });
    player.selected = 94;
    let mut view = PlayerController::default();
    for (width, height) in [
        (106, 16),
        (118, 32),
        (178, 46),
        (46, 16),
        (46, 44),
        (106, 16),
    ] {
        let area = Rect::new(1, 2, width, height);
        view.sync(&player, area);
        let controls = layout(area, &player, &view);
        assert!(controls.iter().any(|(id, _)| *id == Control::Track(94)));
        assert!(controls.iter().any(|(id, _)| *id == Control::Scroll));
        assert_eq!(
            controls
                .iter()
                .filter(|(id, _)| matches!(id, Control::Track(_)))
                .count(),
            ui::player::capacity(area)
        );
        assert!(
            controls
                .iter()
                .all(|(_, bounds)| area.intersection(*bounds) == *bounds)
        );
    }
}

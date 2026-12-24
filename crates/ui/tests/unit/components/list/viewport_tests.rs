use super::{List, ListNavigation, ListViewport};

#[test]
fn automatic_viewport_boundaries() {
    assert_eq!(List::automatic_viewport_start(5, 4), 2);
    assert_eq!(List::automatic_viewport_start(5, 0), 0);
    assert_eq!(List::automatic_viewport_start(3, 4), 0);
}

#[test]
fn viewport_scroll_and_record_reveal_are_independent() {
    let viewport = ListViewport::new(14, 4, 6);
    assert_eq!(viewport.range(), 6..10);
    assert_eq!(viewport.at(3), Some(9));
    assert_eq!(viewport.at(4), None);
    assert_eq!(viewport.reveal(6), viewport);
    assert_eq!(viewport.reveal(3).range(), 3..7);
    assert_eq!(viewport.reveal(11).range(), 8..12);
    assert_eq!(ListViewport::new(3, 7, 80).range(), 0..3);
    assert!(ListViewport::new(3, 0, 2).range().is_empty());
}

#[test]
fn navigation_can_skip_non_selectable_rows_and_use_measured_pages() {
    let selectable = |index| [2, 5, 6, 11].contains(&index);
    assert_eq!(
        ListNavigation::Previous.target(5, 13, 3, selectable),
        Some(2)
    );
    assert_eq!(ListNavigation::Next.target(2, 13, 3, selectable), Some(5));
    assert_eq!(ListNavigation::Next.target(11, 13, 3, selectable), None);
    assert_eq!(
        ListNavigation::PageUp.target(11, 13, 3, selectable),
        Some(6)
    );
    assert_eq!(ListNavigation::PageUp.target(6, 13, 7, selectable), Some(2));
    assert_eq!(
        ListNavigation::PageDown.target(5, 13, 3, selectable),
        Some(11)
    );
    assert_eq!(ListNavigation::First.target(6, 13, 3, selectable), Some(2));
    assert_eq!(ListNavigation::Last.target(6, 13, 3, selectable), Some(11));
    assert_eq!(ListNavigation::PageDown.index(6, 14, 4), 10);
    assert_eq!(ListNavigation::PageDown.index(10, 14, 4), 13);
    assert_eq!(ListNavigation::Next.index(10, 0, 0), 0);
}

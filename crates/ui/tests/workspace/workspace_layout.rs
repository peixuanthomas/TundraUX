use ratatui::layout::Rect;
use ui::{WorkspaceLayout, WorkspacePaneLayout, WorkspaceSplitMode as Axis, WorkspaceTree};
use workspace_protocol::{MIN_CONTENT_SIZE, SessionId, Size};

fn layout(width: u16, height: u16, tree: &WorkspaceTree, focused: SessionId) -> WorkspaceLayout {
    WorkspaceLayout::new(
        Rect::new(0, 0, width, height),
        Rect::new(0, 1, width, height - 2),
        &[],
        &tree.ids(),
        Some(focused),
        Some(tree),
    )
}

#[test]
fn capacity_respects_the_terminal_floor_window_frames_and_gaps() {
    for (width, height, capacity) in [
        (107, 20, 0),
        (108, 19, 0),
        (108, 20, 2),
        (145, 20, 2),
        (146, 20, 3),
        (108, 38, 2),
        (108, 39, 4),
        (217, 39, 4),
        (1000, 500, 4),
    ] {
        let tree = WorkspaceTree::Window(SessionId(1));
        assert_eq!(
            layout(width, height, &tree, SessionId(1)).capacity,
            capacity
        );
    }
    let tree = WorkspaceTree::Window(SessionId(1));
    let pane = layout(108, 20, &tree, SessionId(1)).panes[0];
    assert_eq!(pane.content, Rect::new(1, 2, 106, 16));
    assert_eq!(pane.controls.close.y, pane.area.y);
}

#[test]
fn incremental_split_keeps_the_other_pane_and_stops_at_four() {
    let (a, b, c, d) = (SessionId(1), SessionId(2), SessionId(3), SessionId(4));
    for (first, second) in [
        (Axis::LeftRight, Axis::TopBottom),
        (Axis::TopBottom, Axis::LeftRight),
    ] {
        let mut tree = WorkspaceTree::Window(a);
        assert!(tree.split(a, b, first));
        let before = layout(217, 39, &tree, a);
        assert!(tree.split(a, c, second));
        assert!(!tree.split(a, SessionId(5), first));
        assert!(!tree.split(b, SessionId(5), first));
        let after = layout(217, 39, &tree, c);
        assert_eq!(
            before.panes.iter().find(|pane| pane.id == b),
            after.panes.iter().find(|pane| pane.id == b)
        );
        assert!(tree.split(b, d, second));
        assert!(!tree.split(d, SessionId(5), first));
        assert!(!tree.split(d, SessionId(5), second));
        let grid = layout(217, 39, &tree, d);
        assert_eq!(grid.panes.len(), 4);
        for pane in &grid.panes {
            assert_eq!((pane.content.width, pane.content.height), (106, 16));
        }
        for (i, pane) in grid.panes.iter().enumerate() {
            for other in grid.panes.iter().skip(i + 1) {
                assert!(pane.area.intersection(other.area).is_empty());
            }
        }
        let small = layout(108, 39, &tree, d);
        assert_eq!(small.panes.len(), 4);
        for pane in &small.panes {
            assert!(pane.content.width >= 46);
            assert_eq!(pane.content.height, 16);
        }
    }
}

#[test]
fn cancel_removes_only_the_pending_leaf_and_minimize_can_restore_its_position() {
    let (a, b, c) = (SessionId(1), SessionId(2), SessionId(3));
    let mut tree = WorkspaceTree::Window(a);
    tree.split(a, b, Axis::LeftRight);
    let previous = tree.clone();
    tree.split(a, c, Axis::TopBottom);
    assert_eq!(tree.without(c), Some(previous.clone()));
    let minimized = previous.without(b).unwrap();
    assert_eq!(minimized.restore(&previous, b), Some(previous));
}

#[test]
fn resizing_a_grid_to_one_row_keeps_the_focused_window() {
    let (a, b, c, d) = (SessionId(1), SessionId(2), SessionId(3), SessionId(4));
    let mut tree = WorkspaceTree::Window(a);
    tree.split(a, b, Axis::LeftRight);
    tree.split(a, c, Axis::TopBottom);
    tree.split(b, d, Axis::TopBottom);
    let full = layout(217, 39, &tree, d);
    let small = layout(108, 20, &tree, d);
    assert_eq!(small.panes.len(), 2);
    assert!(small.panes.iter().any(|pane| pane.id == d));
    assert_eq!(layout(217, 39, &tree, d), full);
    let wide = layout(217, 20, &tree, d);
    assert_eq!(wide.panes.len(), 2);
    assert!(wide.panes.iter().any(|pane| pane.id == d));
}

#[test]
fn repeated_left_right_splits_make_three_even_columns_from_either_side() {
    let [a, b, c, d] = [1, 2, 3, 4].map(SessionId);
    for (source, order) in [(a, [a, c, b]), (b, [a, b, c])] {
        let mut tree = WorkspaceTree::Window(a);
        assert!(tree.split(a, b, Axis::LeftRight));
        let pair = tree.clone();
        assert!(!layout(145, 48, &tree, source).can_split(&tree, source, Axis::LeftRight));
        assert!(layout(146, 20, &tree, source).can_split(&tree, source, Axis::LeftRight));
        assert!(tree.split(source, c, Axis::LeftRight));
        assert_eq!(tree.ids(), order);
        assert_eq!(tree.without(c), Some(pair));
        for id in order {
            assert_eq!(
                tree.without(id).unwrap().restore(&tree, id),
                Some(tree.clone())
            );
            assert!(!tree.split(id, d, Axis::LeftRight));
            assert!(!tree.split(id, d, Axis::TopBottom));
            let small = layout(145, 48, &tree, id);
            assert_eq!(small.panes.len(), 2);
            assert!(small.panes.iter().any(|pane| pane.id == id));
        }
        for (width, height) in [(146, 20), (146, 48), (147, 48), (148, 48), (180, 50)] {
            let result = layout(width, height, &tree, c);
            assert_eq!(result.panes.len(), 3);
            let mut x = 0;
            for (pane, id) in result.panes.iter().zip(order) {
                assert_eq!(pane.id, id);
                assert_eq!((pane.area.x, pane.area.y), (x, 1));
                assert!(((width - 2) / 3..=(width - 2).div_ceil(3)).contains(&pane.area.width));
                assert_eq!(
                    pane.content,
                    Rect::new(x + 1, 2, pane.area.width - 2, height - 4)
                );
                x = pane.area.right() + 1;
            }
            assert_eq!(x - 1, width);
        }
    }
}

#[test]
fn larger_background_minimum_still_limits_splits_and_resize() {
    let [a, b, c] = [1, 2, 3].map(SessionId);
    let mut tree = WorkspaceTree::Window(a);
    tree.split(a, b, Axis::LeftRight);
    tree.split(b, c, Axis::LeftRight);
    let layout = |width| {
        WorkspaceLayout::new(
            Rect::new(0, 0, width, 48),
            Rect::new(0, 1, width, 46),
            &[(SessionId(4), Size::new(80, 24))],
            &tree.ids(),
            Some(c),
            Some(&tree),
        )
    };
    assert_eq!(
        layout(146).panes.iter().map(|p| p.id).collect::<Vec<_>>(),
        [c]
    );
    assert_eq!(layout(165).panes.len(), 2);
    assert_eq!(layout(248).panes.len(), 3);
}

#[test]
fn background_minimums_still_block_content_and_leave_window_controls_available() {
    let (a, background) = (SessionId(1), SessionId(2));
    let tree = WorkspaceTree::Window(a);
    let result = WorkspaceLayout::new(
        Rect::new(0, 0, 108, 20),
        Rect::new(0, 1, 108, 18),
        &[(a, MIN_CONTENT_SIZE), (background, Size::new(130, 25))],
        &[a],
        Some(a),
        Some(&tree),
    );
    assert!(result.blocked);
    assert_eq!(result.size_needed, Size::new(132, 29));
    assert!(WorkspacePaneLayout::for_blocked_window(a, result.available).is_some());
}

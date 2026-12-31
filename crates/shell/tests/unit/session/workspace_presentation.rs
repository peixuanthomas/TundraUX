use super::close_tests::{connected_window, shell_state, window};
use super::*;
use ratatui::{Terminal, backend::TestBackend};

fn startup(requested: Instant) -> WindowStartup {
    WindowStartup {
        requested,
        accepted: None,
        starting_presented: false,
        app_started: None,
        init_queued: None,
        process_spawn_us: 0,
        guardian_ready_wait_us: 0,
        app_timings: None,
    }
}

fn workspace(width: u16, height: u16) -> (Workspace, SessionId) {
    let mut workspace = Workspace::new(None, false);
    let id = SessionId(1);
    workspace.windows.insert(id, window(Size::new(106, 16)));
    workspace.selection.open(id);
    relayout(&mut workspace, width, height);
    (workspace, id)
}

#[test]
fn focused_package_window_requests_a_draft_in_the_launcher_host() {
    let (mut workspace, id) = workspace(108, 20);
    let mut shell = shell_state();
    shell.app.dispatch_at(
        crate::host_state::SessionCommand::SetAuthSession(Some(AuthSession {
            source: identity::IdentitySource::SystemCurrentProcess,
            session_id: "package".into(),
            username: "alice".into(),
            user_id: "alice".into(),
            role: UserRole::User,
            started_at_epoch_ms: 1,
        })),
        Instant::now(),
    );
    let dir = tempfile::tempdir().unwrap();
    shell.storage_manager = Some(
        StorageManager::open(platform::build_binary_dir_app_paths(dir.path()).unwrap())
            .unwrap()
            .manager,
    );
    let mut package = shell.clone();
    package.window_owner = super::super::window_launch::WindowOwner::View(
        WindowLaunch::for_builtin("packages").unwrap().application(),
    );
    package.open_package_launcher_form("Demo".into(), "/usr/bin/demo".into());
    let request = package.window_launches.pop_front().unwrap();
    workspace
        .receive(id, AppToShell::OpenApp(request.clone()), &mut shell)
        .unwrap();
    assert!(shell.pages.launcher.launcher_run_settings.is_none());
    workspace.windows.get_mut(&id).unwrap().launch = WindowLaunch::for_builtin("packages").unwrap();
    workspace
        .receive(id, AppToShell::OpenApp(request), &mut shell)
        .unwrap();
    assert!(shell.pages.launcher.launcher_run_settings.is_none());
    let Some(WindowRequest::AddLauncherCommand { name, command }) =
        shell.window_launches.pop_front()
    else {
        panic!("missing launcher request")
    };
    assert!(shell.window_launches.is_empty());
    let mut launcher = shell.clone();
    launcher.window_owner = super::super::window_launch::WindowOwner::View(
        super::super::window_launch::WindowApplication::Launcher,
    );
    WindowLaunch::Launcher {
        select: None,
        command: Some((name, command)),
    }
    .activate(&mut launcher, platform::native_platform().as_ref());
    let form = launcher
        .pages
        .launcher
        .launcher_run_settings
        .as_ref()
        .unwrap();
    assert_eq!(form.name.value(), "Demo");
    assert_eq!(form.arguments.value(), "/usr/bin/demo");
    assert!(
        shell
            .storage_manager
            .as_ref()
            .unwrap()
            .load_config()
            .unwrap()
            .launcher
            .entries
            .is_empty()
    );
}

fn relayout(workspace: &mut Workspace, width: u16, height: u16) {
    workspace.relayout(
        Rect::new(0, 0, width, height),
        Rect::new(0, 1, width, height - 2),
        false,
    );
}

fn three_windows(second: WorkspaceSplitMode) -> Workspace {
    let mut workspace = Workspace::new(None, false);
    let [a, b, c] = [1, 2, 3].map(SessionId);
    for id in [a, b, c] {
        workspace
            .windows
            .insert(id, window(workspace_protocol::MIN_CONTENT_SIZE));
    }
    let selection = &mut workspace.selection;
    selection.open(a);
    selection.split(a, WorkspaceSplitMode::LeftRight);
    selection.open(b);
    selection.split(b, second);
    selection.open(c);
    selection.focus(b);
    relayout(&mut workspace, 146, 48);
    workspace
}

#[test]
fn taskbar_focuses_then_minimizes_and_restores_the_same_split() {
    let mut ws = three_windows(WorkspaceSplitMode::TopBottom);
    let mut state = shell_state();
    let original = ws.layout.panes.clone();
    let id = original[0].id;
    ws.taskbar_order = ws.selection.visible();
    let mut terminal = Terminal::new(TestBackend::new(146, 48)).unwrap();
    let mut click = |ws: &mut Workspace| {
        terminal
            .draw(|frame| {
                ws.render_taskbar(
                    frame,
                    Some(Rect::new(0, 47, 146, 1)),
                    &ui::RenderContext::default(),
                    None,
                    false,
                )
            })
            .unwrap();
        let entry = ws.taskbar.as_ref().unwrap().title_area(id).unwrap();
        let point = (entry.x, entry.y);
        let before = ws.selection.focused();
        ws.input(
            &InputEvent::mouse_down(PointerButton::Left, point),
            &mut state,
        )
        .unwrap();
        assert_eq!(ws.selection.focused(), before);
        ws.input(
            &InputEvent::mouse_up(PointerButton::Left, point),
            &mut state,
        )
        .unwrap();
        relayout(ws, 146, 48);
    };
    click(&mut ws);
    assert_eq!(ws.selection.focused(), Some(id));
    assert_eq!(ws.layout.panes, original);
    click(&mut ws);
    assert!(!ws.selection.includes(id));
    assert_eq!(ws.layout.panes.len(), 2);
    click(&mut ws);
    assert_eq!(ws.selection.focused(), Some(id));
    assert_eq!(ws.layout.panes, original);
}

#[test]
fn divider_drag_only_previews_frames_until_release_and_never_activates_the_drop() {
    let mut state = shell_state();
    let left = PointerButton::Left;
    for capabilities in [
        ui::RenderCapabilities::default(),
        ui::RenderCapabilities::ansi(),
    ] {
        let mut ws = three_windows(WorkspaceSplitMode::TopBottom);
        for id in ws.selection.visible() {
            let frame = app_frame(&ws, id, "VISIBLE");
            ws.receive(id, AppToShell::Frame(frame), &mut state)
                .unwrap();
        }
        let context = ui::RenderContext::from_theme(
            &ui::TundraTheme::default(),
            Default::default(),
            capabilities,
        );
        let mut terminal = Terminal::new(TestBackend::new(146, 48)).unwrap();
        let mut draw =
            |ws: &mut Workspace| render(ws, &mut terminal, &context, None, &mut HashMap::new());
        let before = draw(&mut ws);
        ws.did_present(&state, 0);
        let generation = ws.generation;
        let panes = ws.layout.panes.clone();
        let gap = (panes[0].area.right(), 10);
        assert!(
            before
                .nodes
                .iter()
                .any(|node| node.id.contains("workspace.divider.")
                    && node.rect.x == gap.0
                    && node.actions == ["drag"])
        );
        ws.input(&InputEvent::mouse_down(left, gap), &mut state)
            .unwrap();
        let close = panes[0].controls.close;
        for point in [(85, 10), (close.x, close.y)] {
            ws.input(&InputEvent::mouse_drag(left, point), &mut state)
                .unwrap();
            relayout(&mut ws, 146, 48);
            let preview = draw(&mut ws);
            assert_eq!(ws.generation, generation);
            assert_eq!(ws.layout.panes, panes);
            assert_eq!(ws.cursor_shape(), None);
            assert_eq!(ws.back_action(), Some(BackAction::Cancel));
            assert!(!preview.lines.join("").contains("VISIBLE"));
            assert!(!preview.nodes.iter().any(|node| node.actionable));
            assert!(
                preview.lines[5]
                    .chars()
                    .nth(usize::from(point.0 - 1))
                    .is_some_and(|c| !c.is_whitespace())
            );
            ws.did_present(&state, 0);
        }
        ws.input(&InputEvent::mouse_up(left, (close.x, close.y)), &mut state)
            .unwrap();
        relayout(&mut ws, 146, 48);
        assert_eq!(ws.generation.0, generation.0 + 1);
        assert_eq!(ws.layout.panes[0].area.right(), close.x);
        assert_eq!(ws.input_focus, Some(SessionId(2)));
        assert!(
            ws.windows
                .values()
                .all(|w| w.close == CloseProgress::Idle && w.queued.is_empty())
        );
        let restored = draw(&mut ws);
        assert_eq!(restored.lines.join("").matches("VISIBLE").count(), 3);
        assert!(
            restored
                .nodes
                .iter()
                .filter(|node| node.name == "VISIBLE")
                .all(|node| !node.actionable)
        );
        let id = SessionId(2);
        let frame = app_frame(&ws, id, "FRESH");
        ws.receive(id, AppToShell::Frame(frame), &mut state)
            .unwrap();
        assert!(
            draw(&mut ws)
                .nodes
                .iter()
                .any(|node| node.name == "FRESH" && node.actionable)
        );
    }
}

#[test]
fn divider_drag_cancels_on_escape_focus_loss_and_resize() {
    let mut state = shell_state();
    let left = PointerButton::Left;
    for event in [
        InputEvent::key(InputKey::Escape),
        InputEvent::FocusLost,
        InputEvent::resize(147, 48),
    ] {
        let mut ws = three_windows(WorkspaceSplitMode::TopBottom);
        let original = ws.selection.tree.clone();
        let gap = (100, ws.layout.panes[1].area.bottom());
        ws.input(&InputEvent::mouse_down(left, gap), &mut state)
            .unwrap();
        ws.input(&InputEvent::mouse_drag(left, (100, 28)), &mut state)
            .unwrap();
        assert!(ws.dragged_divider().is_some());
        if let InputEvent::Resize { width, height } = event {
            relayout(&mut ws, width, height);
        } else {
            ws.input(&event, &mut state).unwrap();
        }
        assert!(ws.capture.is_none());
        ws.input(&InputEvent::mouse_up(left, (100, 28)), &mut state)
            .unwrap();
        assert_eq!(ws.selection.tree, original);
        assert_eq!(ws.selection.focused(), Some(SessionId(2)));
    }
}

#[test]
fn title_drag_swaps_slots_and_follows_the_dragged_window_across_sizes() {
    let mut state = shell_state();
    let left = PointerButton::Left;
    let [a, b, c] = [1, 2, 3].map(SessionId);
    for axis in [WorkspaceSplitMode::LeftRight, WorkspaceSplitMode::TopBottom] {
        let mut ws = three_windows(axis);
        let panes = ws.layout.panes.clone();
        let title = panes[2].title.unwrap();
        let point = (panes[0].content.x + 2, panes[0].content.bottom() - 1);
        for input in [
            InputEvent::mouse_down(left, (title.x, title.y)),
            InputEvent::mouse_drag(left, (panes[1].area.x - 1, title.y)),
            InputEvent::mouse_drag(left, point),
        ] {
            assert!(ws.input(&input, &mut state).unwrap());
            assert_eq!(ws.selection.visible(), [a, b, c]);
        }
        assert!(
            ws.input(&InputEvent::mouse_up(left, point), &mut state)
                .unwrap()
        );
        relayout(&mut ws, 146, 48);
        assert_eq!(ws.selection.visible(), [c, b, a]);
        assert_eq!(ws.input_focus, Some(c));
        for (new, old) in ws.layout.panes.iter().zip(panes) {
            assert_eq!(new.area, old.area);
            let window = &ws.windows[&new.id];
            let expected = Size::new(old.content.width, old.content.height);
            assert!(
                matches!(window.viewport, Some(ShellToApp::Viewport { size: Some(size), .. }) if size == expected)
            );
            assert!(window.queued.is_empty());
        }
        ws.selection.minimize(c);
        ws.selection.restore(c, &ws.layout);
        assert_eq!(ws.selection.visible(), [c, b, a]);
    }
}

#[test]
fn title_drag_previews_only_the_source_and_current_target_and_escape_cancels() {
    let mut state = shell_state();
    let left = PointerButton::Left;
    for capabilities in [
        ui::RenderCapabilities::default(),
        ui::RenderCapabilities::ansi(),
    ] {
        let context = ui::RenderContext::from_theme(
            &ui::TundraTheme::default(),
            Default::default(),
            capabilities,
        );
        let mut ws = three_windows(WorkspaceSplitMode::TopBottom);
        let panes = ws.layout.panes.clone();
        let mut terminal = Terminal::new(TestBackend::new(146, 48)).unwrap();
        let mut draw = |ws: &mut Workspace| {
            render(ws, &mut terminal, &context, None, &mut HashMap::new());
            terminal.backend().buffer().clone()
        };
        let before = draw(&mut ws);
        let title = panes[2].title.unwrap();
        let source = (title.x, title.y);
        ws.input(&InputEvent::mouse_down(left, source), &mut state)
            .unwrap();
        for index in [1, 0] {
            let target = panes[index].content;
            let drag = InputEvent::mouse_drag(left, (target.x, target.y));
            ws.input(&drag, &mut state).unwrap();
            let preview = draw(&mut ws);
            assert_ne!(preview[source].style(), before[source].style());
            for (i, pane) in panes[..2].iter().enumerate() {
                let corner = (pane.area.x, pane.area.y);
                assert_eq!(preview[corner].bg != before[corner].bg, i == index);
            }
        }
        assert_eq!(ws.back_action(), Some(BackAction::Cancel));
        assert!(
            ws.input(&InputEvent::key(InputKey::Escape), &mut state)
                .unwrap()
        );
        ws.input(&InputEvent::mouse_up(left, (2, 3)), &mut state)
            .unwrap();
        assert_eq!(draw(&mut ws), before);
        assert_eq!(ws.selection.focused(), Some(SessionId(2)));
        assert_eq!(
            ws.selection.visible(),
            [SessionId(1), SessionId(2), SessionId(3)]
        );
    }
}

#[test]
fn title_drag_cancels_over_gaps_on_resize_and_on_focus_loss() {
    let mut state = shell_state();
    let left = PointerButton::Left;
    let destination = (100, 4);
    let gap = (48, 3);
    for (cancel, release) in [
        (InputEvent::mouse_drag(left, gap), gap),
        (InputEvent::resize(147, 48), destination),
        (InputEvent::FocusLost, destination),
    ] {
        let mut ws = three_windows(WorkspaceSplitMode::LeftRight);
        let order = ws.selection.visible();
        ws.input(&InputEvent::mouse_down(left, (1, 1)), &mut state)
            .unwrap();
        ws.input(&InputEvent::mouse_drag(left, destination), &mut state)
            .unwrap();
        assert_eq!(ws.dragged_window(), Some(SessionId(1)));
        if let InputEvent::Resize { width, height } = cancel {
            relayout(&mut ws, width, height);
        } else {
            ws.input(&cancel, &mut state).unwrap();
        }
        ws.input(&InputEvent::mouse_up(left, release), &mut state)
            .unwrap();
        assert!(ws.capture.is_none());
        assert_eq!(ws.selection.visible(), order);
        assert_eq!(ws.selection.focused(), Some(SessionId(2)));
    }
}

#[test]
fn only_a_title_can_start_a_swap_and_dropping_on_a_button_never_activates_it() {
    let mut state = shell_state();
    let mut ws = three_windows(WorkspaceSplitMode::TopBottom);
    ws.windows
        .insert(SessionId(4), window(workspace_protocol::MIN_CONTENT_SIZE));
    ws.selection
        .split(SessionId(1), WorkspaceSplitMode::TopBottom);
    ws.selection.open(SessionId(4));
    relayout(&mut ws, 108, 39);
    let order = ws.selection.visible();
    let pane = ws.layout.panes[0];
    let close = ws.layout.panes[3].controls.close;
    let left = PointerButton::Left;
    let drop = (close.x, close.y);
    let title = pane.title.unwrap();
    let controls = pane.controls;
    for start in [controls.minimize, controls.split, controls.close, title] {
        for event in [
            InputEvent::mouse_down(left, (start.x, start.y)),
            InputEvent::mouse_drag(left, drop),
            InputEvent::mouse_up(left, drop),
        ] {
            ws.input(&event, &mut state).unwrap();
        }
        if start != title {
            assert_eq!(ws.selection.visible(), order);
        }
        assert!(ws.split_window.is_none());
        assert!(ws.windows.values().all(|w| w.close == CloseProgress::Idle));
    }
    assert_eq!(
        ws.selection.visible(),
        [order[3], order[1], order[2], order[0]]
    );
}

fn press(
    workspace: &mut Workspace,
    state: &mut ShellSession,
    point: CellPosition,
) -> Option<PointerTarget> {
    workspace
        .input(&InputEvent::mouse_down(PointerButton::Left, point), state)
        .unwrap();
    let target = workspace.capture.map(|capture| capture.target);
    workspace.cancel_capture();
    target
}

fn app_frame(workspace: &Workspace, id: SessionId, label: &str) -> WindowFrame {
    let pane = workspace
        .layout
        .panes
        .iter()
        .find(|pane| pane.id == id)
        .unwrap();
    let mut frame = WindowFrame::new(
        workspace.generation,
        Size::new(pane.content.width, pane.content.height),
    );
    let cells = Arc::make_mut(&mut frame.cells);
    for (cell, symbol) in cells.iter_mut().zip(label.chars()) {
        cell.symbol = symbol.to_string().into();
    }
    cells.last_mut().unwrap().symbol = "Z".into();
    frame.cursor = Some(workspace_protocol::Cursor {
        x: 0,
        y: 0,
        shape: CursorShape::SteadyBar,
    });
    frame.controls.push(workspace_protocol::ControlNode {
        id: "page/old-button".into(),
        parent: Some("page".into()),
        role: "button".into(),
        name: label.into(),
        text: String::new(),
        rect: workspace_protocol::Rect {
            x: 0,
            y: 0,
            width: 4,
            height: 1,
        },
        focused: true,
        selected: false,
        enabled: true,
        actionable: true,
        sensitive: false,
        actions: vec!["click".into()],
    });
    frame
}

#[test]
fn minimize_and_restore_follow_the_taskbar_button_and_motion_preference() {
    let (mut ws, id) = workspace(108, 20);
    let mut state = shell_state();
    while state.notification_dismiss_active_modal_without_response() {}
    let mut home = window(workspace_protocol::MIN_CONTENT_SIZE);
    home.launch = WindowLaunch::Home;
    let desktop = SessionId(2);
    ws.windows.insert(desktop, home);
    ws.windows
        .insert(SessionId(3), window(workspace_protocol::MIN_CONTENT_SIZE));
    ws.taskbar_order = vec![SessionId(3), id];
    let app = app_frame(&ws, id, "DOCUMENT");
    ws.windows.get_mut(&id).unwrap().frame = Some(Arc::new(app));
    let mut terminal = Terminal::new(TestBackend::new(108, 20)).unwrap();
    let mut compositor = ScreenCompositor::default();
    compositor.capture_enabled = true;
    let host = CommandLineHost::new(default_editor_watchdog().unwrap());
    let mut draw = |ws: &mut Workspace, state: &mut ShellSession, ms, reduced| {
        let mut context = ui::RenderContext::default();
        context.motion.now = Duration::from_millis(ms);
        context.motion.reduced_motion = reduced;
        let prepared = compositor.prepare(
            state,
            &host,
            Instant::now(),
            Default::default(),
            context,
            None,
        );
        terminal
            .draw(|frame| {
                compositor.render(frame, state, &prepared, None, Some(ws));
            })
            .unwrap();
        ws.did_present(state, 0);
        let snapshot = compositor.snapshot.take().unwrap();
        assert_eq!(
            snapshot.animation_running,
            compositor.next_redraw_in().is_some()
        );
        snapshot
    };
    let click = |ws: &mut Workspace, state: &mut ShellSession, area: Rect| {
        let point = (area.x, area.y);
        for event in [
            InputEvent::mouse_down(PointerButton::Left, point),
            InputEvent::mouse_up(PointerButton::Left, point),
        ] {
            assert!(ws.input(&event, state).unwrap());
        }
    };
    let first = draw(&mut ws, &mut state, 0, false);
    assert!(first.lines[2].contains("DOCUMENT"));
    let pane = ws.layout.panes[0];
    let bar = ws.taskbar.as_ref().unwrap();
    let title = bar.title_area(id).unwrap();
    let middle = bar.window_preview_area(id, pane.area, 500).unwrap();
    click(&mut ws, &mut state, pane.controls.minimize);
    assert_eq!(ws.foreground(), Some(desktop));
    assert!(draw(&mut ws, &mut state, 10, false).animation_running);
    let home_frame = app_frame(&ws, desktop, "DESKTOP");
    ws.windows.get_mut(&desktop).unwrap().frame = Some(Arc::new(home_frame));
    let half = draw(&mut ws, &mut state, 90, false);
    let row = usize::from(middle.y + 1);
    assert_eq!(
        half.lines[row]
            .find("DOCUMENT")
            .map(|i| half.lines[row][..i].chars().count()),
        Some(usize::from(middle.x + 1))
    );
    assert!(half.lines[1].contains("DESKTOP"));
    assert!(
        half.nodes
            .iter()
            .all(|node| node.name != "DOCUMENT" || !node.actionable)
    );
    click(&mut ws, &mut state, title);
    let reverse = draw(&mut ws, &mut state, 95, false);
    assert!(reverse.lines[1].contains("DESKTOP"));
    assert_eq!(reverse.lines[row], half.lines[row]);
    let full = draw(&mut ws, &mut state, 255, false);
    assert!(!full.animation_running);
    assert!(full.lines[2].contains("DOCUMENT"));
    click(&mut ws, &mut state, title);
    assert!(draw(&mut ws, &mut state, 260, false).animation_running);
    let minimized = draw(&mut ws, &mut state, 300, true);
    assert!(!minimized.animation_running);
    assert!(!minimized.lines.join("").contains("DOCUMENT"));
    click(&mut ws, &mut state, title);
    let restored = draw(&mut ws, &mut state, 310, true);
    assert!(!restored.animation_running);
    assert!(restored.lines[2].contains("DOCUMENT"));
    assert!(ws.window_motion.is_none());
}

#[test]
fn retiring_launcher_keeps_a_press_in_the_new_window_until_release() {
    let (mut workspace, id) = workspace(120, 36);
    let launcher = SessionId(2);
    let mut closing = window(Size::new(106, 16));
    closing.launch = WindowLaunch::Launcher {
        select: None,
        command: None,
    };
    closing.close = CloseProgress::Exiting;
    workspace.windows.insert(launcher, closing);
    workspace.capture = Some(PointerCapture {
        target: PointerTarget::Pane(id),
        generation: workspace.generation,
        button: PointerButton::Left,
    });

    workspace.remove(launcher);
    relayout(&mut workspace, 120, 36);
    let capture = workspace
        .capture
        .expect("the pressed pane is still current");
    assert_eq!(capture.target, PointerTarget::Pane(id));
    assert_eq!(capture.generation, workspace.generation);
    assert_eq!(workspace.suppress_release, None);

    workspace.remove(id);
    assert!(workspace.capture.is_none());
    assert_eq!(workspace.suppress_release, Some(PointerButton::Left));
}

#[test]
fn only_hover_within_the_current_front_pane_skips_shell_redraw() {
    let (mut workspace, id) = workspace(120, 36);
    let pane = &workspace.layout.panes[0];
    let inside = (pane.content.x, pane.content.y);
    let next = (inside.0 + 1, inside.1);
    let outside = (pane.area.x, pane.area.y);
    let frame = Arc::new(app_frame(&workspace, id, "current frame"));
    workspace.windows.get_mut(&id).unwrap().presented = Some(frame);

    let move_inside = InputEvent::mouse_moved(next);
    assert!(!workspace.is_same_pane_hover(&move_inside));
    workspace.hovered_pane = Some(id);
    assert!(workspace.is_same_pane_hover(&move_inside));
    assert!(!workspace.is_same_pane_hover(&InputEvent::mouse_moved(outside)));
    assert!(!workspace.is_same_pane_hover(&InputEvent::mouse_down(PointerButton::Left, next)));

    workspace.split_window = Some(id);
    assert!(!workspace.is_same_pane_hover(&move_inside));
    workspace.split_window = None;
    workspace.invalidate_layout();
    assert!(!workspace.is_same_pane_hover(&move_inside));
}

#[test]
#[cfg_attr(not(feature = "native-tests"), ignore = "requires local socket access")]
fn pointer_leaves_focused_pane_when_entering_another_pane_or_toast() {
    let (mut workspace, id) = workspace(240, 36);
    let other = SessionId(2);
    let (connected, _peer, _listener) = connected_window(Size::new(106, 16));
    workspace.windows.get_mut(&id).unwrap().stream = connected.stream;
    workspace.windows.insert(other, window(Size::new(106, 16)));
    assert!(workspace.selection.split(id, WorkspaceSplitMode::LeftRight));
    workspace.selection.open(other);
    workspace.selection.focus(id);
    relayout(&mut workspace, 240, 36);
    let pane = *workspace
        .layout
        .panes
        .iter()
        .find(|pane| pane.id == id)
        .unwrap();
    let other_pane = workspace
        .layout
        .panes
        .iter()
        .find(|pane| pane.id == other)
        .unwrap();
    let inside = (pane.content.x, pane.content.y);
    let outside = (other_pane.content.x, other_pane.content.y);
    let inside_toast = (inside.0 + 2, inside.1);
    let frame = Arc::new(app_frame(&workspace, id, "current frame"));
    let other_frame = Arc::new(app_frame(&workspace, other, "unfocused frame"));
    workspace.windows.get_mut(&id).unwrap().presented = Some(frame);
    workspace.windows.get_mut(&other).unwrap().presented = Some(other_frame);
    let mut state = shell_state();
    while state.notification_dismiss_active_modal_without_response() {}

    for point in [inside, outside, outside, inside] {
        workspace
            .input(&InputEvent::mouse_moved(point), &mut state)
            .unwrap();
    }
    workspace.toast_area = Some(Rect::new(inside_toast.0, inside_toast.1, 2, 1));
    workspace
        .input(&InputEvent::mouse_moved(inside_toast), &mut state)
        .unwrap();
    assert_eq!(workspace.input_focus, Some(id));
    assert!(workspace.capture.is_none());
    assert!(workspace.hovered_pane.is_none());
    let sent: Vec<_> = workspace.windows[&id]
        .queued
        .iter()
        .filter(|message| {
            matches!(
                message,
                ShellToApp::Input { .. } | ShellToApp::CancelPointer { .. }
            )
        })
        .collect();
    assert!(matches!(
        &sent[..],
        [
            ShellToApp::Input { .. },
            ShellToApp::CancelPointer { .. },
            ShellToApp::Input { .. },
            ShellToApp::CancelPointer { .. }
        ]
    ));
}

#[test]
fn image_scrolling_is_limited_to_an_uncovered_full_width_pane() {
    let (mut workspace, id) = workspace(240, 40);
    let scroll = workspace_protocol::ImageScroll {
        top: 2,
        height: 10,
        first_line: 30,
    };
    let mut frame = app_frame(&workspace, id, "editor");
    frame.image_scroll = Some(scroll);
    workspace.windows.get_mut(&id).unwrap().frame = Some(Arc::new(frame));
    let screen_top = workspace.layout.panes[0].content.y + scroll.top;
    assert_eq!(
        workspace.image_scroll(),
        Some((
            id,
            workspace_protocol::ImageScroll {
                top: screen_top,
                ..scroll
            }
        ))
    );

    workspace.split_window = Some(id);
    assert_eq!(workspace.image_scroll(), None);
    workspace.split_window = None;
    let other = SessionId(2);
    workspace.windows.insert(other, window(Size::new(106, 16)));
    assert!(workspace.selection.split(id, WorkspaceSplitMode::LeftRight));
    workspace.selection.open(other);
    workspace.selection.focus(id);
    relayout(&mut workspace, 240, 40);
    let mut frame = app_frame(&workspace, id, "editor");
    frame.image_scroll = Some(scroll);
    workspace.windows.get_mut(&id).unwrap().frame = Some(Arc::new(frame));
    assert_eq!(workspace.image_scroll(), None);
}

#[test]
fn workspace_back_follows_the_focused_pane_and_pending_split_menu() {
    let (mut workspace, first) = workspace(240, 40);
    let second = SessionId(2);
    workspace.windows.insert(second, window(Size::new(106, 16)));
    assert!(
        workspace
            .selection
            .split(first, WorkspaceSplitMode::LeftRight)
    );
    workspace.selection.open(second);
    workspace.selection.focus(first);
    relayout(&mut workspace, 240, 40);

    let mut first_frame = app_frame(&workspace, first, "previous page");
    first_frame.back_action = Some(BackAction::PreviousPage);
    workspace.windows.get_mut(&first).unwrap().frame = Some(Arc::new(first_frame));
    assert_eq!(workspace.back_action(), Some(BackAction::PreviousPage));

    workspace.selection.focus(second);
    relayout(&mut workspace, 240, 40);
    let second_frame = app_frame(&workspace, second, "tool root");
    workspace.windows.get_mut(&second).unwrap().frame = Some(Arc::new(second_frame));
    assert_eq!(workspace.back_action(), None);

    let windows_before = workspace.selection.visible();
    let mut state = shell_state();
    while state.notification_dismiss_active_modal_without_response() {}
    state.terminal_size = (240, 40);
    state.refresh_hit_map();
    for pointer in [true, false] {
        workspace.split_window = Some(second);
        let layout = ui::ShellFrameLayout::new(Rect::new(0, 0, 240, 40), None)
            .with_back_button(true, Some(BackAction::Cancel));
        workspace.remember_chrome(layout, None);
        assert_eq!(workspace.back_action(), Some(BackAction::Cancel));
        if pointer {
            let area = layout.back_button.unwrap();
            let point = (area.x, area.y);
            assert!(
                workspace
                    .input(
                        &InputEvent::mouse_down(PointerButton::Left, point),
                        &mut state
                    )
                    .unwrap()
            );
            assert!(
                !workspace
                    .input(
                        &InputEvent::mouse_drag(PointerButton::Left, (0, 0)),
                        &mut state
                    )
                    .unwrap()
            );
            assert!(
                workspace
                    .input(
                        &InputEvent::mouse_up(PointerButton::Left, point),
                        &mut state
                    )
                    .unwrap()
            );
            assert!(workspace.split_window.is_some());
            assert!(
                workspace
                    .input(
                        &InputEvent::mouse_down(PointerButton::Left, point),
                        &mut state
                    )
                    .unwrap()
            );
            assert!(workspace.split_window.is_some());
            assert!(
                workspace
                    .input(
                        &InputEvent::mouse_up(PointerButton::Left, point),
                        &mut state
                    )
                    .unwrap()
            );
        } else {
            assert!(
                workspace
                    .input(&InputEvent::key(InputKey::Escape), &mut state)
                    .unwrap()
            );
        }
        assert!(workspace.split_window.is_none());
        assert_eq!(workspace.selection.visible(), windows_before);
        assert_eq!(workspace.selection.focused(), Some(second));
    }
}

#[test]
fn workspace_chrome_highlights_on_the_first_frame_after_leaving_a_pane() {
    let (mut workspace, id) = workspace(120, 36);
    let mut state = shell_state();
    while state.notification_dismiss_active_modal_without_response() {}
    let mut config = state.app.storage_config().clone();
    config.top_bar.show_help = true;
    config.top_bar.show_esc = true;
    state.replace_storage_config(config);

    let mut visible = app_frame(&workspace, id, "Clock");
    visible.back_action = Some(BackAction::PreviousPage);
    visible.keyboard_available = true;
    let visible = Arc::new(visible);
    let window = workspace.windows.get_mut(&id).unwrap();
    window.frame = Some(Arc::clone(&visible));
    window.presented = Some(visible);

    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    let mut compositor = ScreenCompositor::default();
    let host = CommandLineHost::new(default_editor_watchdog().unwrap());
    let mut draw = |terminal: &mut Terminal<TestBackend>,
                    state: &mut ShellSession,
                    workspace: &mut Workspace| {
        let prepared = compositor.prepare(
            state,
            &host,
            Instant::now(),
            Default::default(),
            ui::RenderContext {
                motion: ui::MotionFrame::reduced(Duration::ZERO),
                ..Default::default()
            },
            None,
        );
        terminal
            .draw(|frame| {
                compositor.render(frame, state, &prepared, None, Some(workspace));
            })
            .unwrap();
    };
    let center = |area: Rect| (area.x + area.width / 2, area.y);
    draw(&mut terminal, &mut state, &mut workspace);
    let layout = state.frame_layout.unwrap();
    let pane = workspace.layout.panes[0].content;
    let in_pane = (pane.x, pane.y);
    for area in [
        layout.help_button,
        layout.back_button,
        layout.keyboard_launcher,
    ] {
        let point = center(area.unwrap());
        assert!(
            workspace
                .input(&InputEvent::mouse_moved(in_pane), &mut state)
                .unwrap()
        );
        draw(&mut terminal, &mut state, &mut workspace);
        let normal = terminal.backend().buffer()[point].bg;
        let moved = InputEvent::mouse_moved(point);
        assert!(!workspace.is_same_pane_hover(&moved));
        assert!(workspace.input(&moved, &mut state).unwrap());
        draw(&mut terminal, &mut state, &mut workspace);
        assert_ne!(terminal.backend().buffer()[point].bg, normal, "{point:?}");
    }

    workspace
        .input(&InputEvent::mouse_moved(in_pane), &mut state)
        .unwrap();
    workspace.split_window = Some(id);
    draw(&mut terminal, &mut state, &mut workspace);
    let layout = state.frame_layout.unwrap();
    let back = center(layout.back_button.unwrap());
    let inactive_back = terminal.backend().buffer()[back].bg;
    assert!(
        workspace
            .input(&InputEvent::mouse_moved(back), &mut state)
            .unwrap()
    );
    draw(&mut terminal, &mut state, &mut workspace);
    assert_ne!(terminal.backend().buffer()[back].bg, inactive_back);

    let moved = InputEvent::mouse_moved(center(layout.title));
    assert!(!workspace.input(&moved, &mut state).unwrap());
    state.apply_input(moved);
    draw(&mut terminal, &mut state, &mut workspace);
    assert_eq!(terminal.backend().buffer()[back].bg, inactive_back);
}

#[test]
fn power_title_suspends_the_workspace_split_menu_and_restores_it_after_cancel() {
    let (mut workspace, id) = workspace(240, 40);
    let mut state = shell_state();
    while state.notification_dismiss_active_modal_without_response() {}
    state.terminal_size = (240, 40);
    state.refresh_hit_map();
    let mut compositor = ScreenCompositor::default();
    compositor.capture_enabled = true;
    let mut terminal = Terminal::new(TestBackend::new(240, 40)).unwrap();
    let host = CommandLineHost::new(default_editor_watchdog().unwrap());
    let mut draw = |state: &mut ShellSession, workspace: &mut Workspace| {
        let context = ui::RenderContext {
            motion: ui::MotionFrame::reduced(Duration::ZERO),
            ..Default::default()
        };
        let prepared = compositor.prepare(
            state,
            &host,
            Instant::now(),
            Default::default(),
            context,
            None,
        );
        terminal
            .draw(|frame| {
                compositor.render(frame, state, &prepared, None, Some(workspace));
            })
            .unwrap();
        compositor.snapshot.clone().unwrap()
    };
    workspace.split_window = Some(id);
    let snapshot = draw(&mut state, &mut workspace);
    let title = snapshot
        .nodes
        .iter()
        .find(|node| node.id == "chrome/shell.power")
        .unwrap();
    assert!(title.actionable);
    let point = (title.rect.x, title.rect.y);
    for event in [
        InputEvent::mouse_down(PointerButton::Left, point),
        InputEvent::mouse_up(PointerButton::Left, point),
    ] {
        assert!(!workspace.input(&event, &mut state).unwrap());
        state.apply_input(event);
    }
    assert_eq!(state.active_screen(), ShellScreen::ExitConfirm);
    draw(&mut state, &mut workspace);
    assert_eq!(workspace.split_window, Some(id));
    let escape = InputEvent::key(InputKey::Escape);
    assert!(!workspace.input(&escape, &mut state).unwrap());
    state.apply_input(escape);
    let snapshot = draw(&mut state, &mut workspace);
    assert_eq!(state.active_screen(), ShellScreen::Home);
    assert_eq!(workspace.split_window, Some(id));
    assert!(
        snapshot
            .nodes
            .iter()
            .any(|node| node.id == "chrome/shell.back" && node.actionable)
    );
}

fn render(
    workspace: &mut Workspace,
    terminal: &mut Terminal<TestBackend>,
    context: &ui::RenderContext,
    picker: Option<&ui::EditorImagePicker>,
    caches: &mut HashMap<SessionId, PaneImages>,
) -> shell_control::Snapshot {
    let mut snapshot = None;
    terminal
        .draw(|frame| {
            let capture = ui::automation::FrameCapture::begin(frame.area(), "workspace");
            let layout = ui::ShellFrameLayout::new(frame.area(), None).with_workspace_taskbar(true);
            workspace.render_panes(
                frame,
                layout,
                context,
                Some(&capture),
                false,
                picker,
                caches,
                &mut Vec::new(),
                false,
            );
            snapshot = Some(capture.finish(frame.buffer_mut()));
        })
        .unwrap();
    snapshot.unwrap()
}

#[test]
fn first_window_waits_over_100ms_before_showing_starting() {
    let requested = Instant::now();
    let mut window = window(Size::new(106, 16));
    window.startup = Some(startup(requested));
    for millis in [0, 99, 100] {
        assert_eq!(
            window.initial_placeholder(requested + Duration::from_millis(millis)),
            WorkspacePanePlaceholder::Pending,
        );
    }
    assert_eq!(
        window.initial_placeholder(requested + Duration::from_millis(101)),
        WorkspacePanePlaceholder::Starting,
    );
}

#[test]
fn starting_deadlines_follow_color_capability_and_reduced_motion() {
    for (color, reduced_motion, interval) in [
        (ui::ColorCapability::TrueColor, false, Some(50)),
        (ui::ColorCapability::Ansi, false, Some(80)),
        (ui::ColorCapability::TrueColor, true, None),
    ] {
        let (mut workspace, id) = workspace(120, 36);
        workspace.windows.get_mut(&id).unwrap().startup =
            Some(startup(Instant::now() - Duration::from_secs(1)));
        let mut context = ui::RenderContext::default();
        context.motion.reduced_motion = reduced_motion;
        context.capabilities.color = color;
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        let before = Instant::now();
        let snapshot = render(
            &mut workspace,
            &mut terminal,
            &context,
            None,
            &mut HashMap::new(),
        );
        let after = Instant::now();
        let starting = snapshot
            .nodes
            .iter()
            .find(|node| node.id.ends_with("workspace.starting"))
            .unwrap();
        assert!(!starting.actionable);
        assert_eq!(workspace.animating(), interval.is_some());
        match interval {
            Some(ms) => {
                let deadline = workspace.placeholder_redraw_at.unwrap();
                assert!(deadline >= before + Duration::from_millis(ms));
                assert!(deadline <= after + Duration::from_millis(ms));
                assert!(!workspace.placeholder_redraw_due(deadline - Duration::from_nanos(1)));
                assert!(workspace.placeholder_redraw_due(deadline));
                assert!(!workspace.placeholder_redraw_due(deadline));
            }
            None => assert!(workspace.placeholder_redraw_at.is_none()),
        }
        assert!(
            !workspace.windows[&id]
                .startup
                .as_ref()
                .unwrap()
                .starting_presented
        );
        workspace.did_present(&shell_state(), 0);
        assert!(
            workspace.windows[&id]
                .startup
                .as_ref()
                .unwrap()
                .starting_presented
        );
    }
}

#[test]
fn initial_background_and_starting_are_replaced_on_the_first_frame() {
    let (mut workspace, id) = workspace(120, 36);
    let requested = Instant::now() + Duration::from_secs(1);
    workspace.windows.get_mut(&id).unwrap().startup = Some(startup(requested));
    let context = ui::RenderContext::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    let mut caches = HashMap::new();
    let snapshot = render(&mut workspace, &mut terminal, &context, None, &mut caches);
    assert!(
        !snapshot
            .nodes
            .iter()
            .any(|node| node.id.ends_with("workspace.starting"))
    );
    assert_eq!(
        workspace.placeholder_redraw_at,
        Some(requested + STARTING_DELAY + Duration::from_nanos(1))
    );
    let pane = workspace.layout.panes[0];
    assert_eq!(
        terminal.backend().buffer()[(pane.content.x, pane.content.y)].symbol(),
        " "
    );

    workspace
        .windows
        .get_mut(&id)
        .unwrap()
        .startup
        .as_mut()
        .unwrap()
        .requested = Instant::now() - Duration::from_secs(1);
    render(&mut workspace, &mut terminal, &context, None, &mut caches);
    workspace.did_present(&shell_state(), 0);
    let frame = app_frame(&workspace, id, "READY");
    let mut state = shell_state();
    workspace
        .receive(id, AppToShell::Frame(frame), &mut state)
        .unwrap();
    let snapshot = render(&mut workspace, &mut terminal, &context, None, &mut caches);
    assert!(
        !snapshot
            .nodes
            .iter()
            .any(|node| node.id.ends_with("workspace.starting"))
    );
    assert_eq!(
        terminal.backend().buffer()[(pane.content.x, pane.content.y)].symbol(),
        "R"
    );
    assert!(workspace.placeholder_redraw_at.is_none());
    assert!(workspace.windows[&id].presented.is_none());
    workspace.did_present(&state, 0);
    assert!(workspace.windows[&id].presented.is_some());
    assert!(workspace.windows[&id].startup.is_none());
    assert!(!workspace.animating());
}

#[test]
fn failure_and_close_states_bypass_the_starting_delay() {
    for placeholder in [
        WorkspacePanePlaceholder::Unresponsive,
        WorkspacePanePlaceholder::Closing,
        WorkspacePanePlaceholder::Unavailable,
    ] {
        let (mut workspace, id) = workspace(120, 36);
        let window = workspace.windows.get_mut(&id).unwrap();
        window.startup = Some(startup(Instant::now() + Duration::from_secs(1)));
        let text = match placeholder {
            WorkspacePanePlaceholder::Unresponsive => {
                window.state = ProcessState::Unresponsive;
                i18n::tr!("ui-workspace-unresponsive")
            }
            WorkspacePanePlaceholder::Closing => {
                window.close = CloseProgress::Requested(Instant::now());
                i18n::tr!("ui-workspace-closing")
            }
            WorkspacePanePlaceholder::Unavailable => {
                window.launch_error = true;
                i18n::tr!("ui-components-unavailable")
            }
            _ => unreachable!(),
        };
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        let snapshot = render(
            &mut workspace,
            &mut terminal,
            &ui::RenderContext::default(),
            None,
            &mut HashMap::new(),
        );
        assert!(snapshot.lines.join("\n").contains(&text));
        assert!(
            !snapshot
                .nodes
                .iter()
                .any(|node| node.id.ends_with("workspace.starting"))
        );
        assert!(workspace.placeholder_redraw_at.is_none());
    }
}

#[test]
fn panes_update_independently_and_keep_content_through_fullscreen_and_restore() {
    let (mut workspace, first) = workspace(217, 39);
    let second = SessionId(2);
    workspace.windows.insert(second, window(Size::new(106, 16)));
    workspace
        .selection
        .split(first, WorkspaceSplitMode::LeftRight);
    workspace.selection.open(second);
    relayout(&mut workspace, 217, 39);
    let context = ui::RenderContext::default();
    let mut terminal = Terminal::new(TestBackend::new(217, 39)).unwrap();
    let mut caches = HashMap::new();
    let mut state = shell_state();
    for (id, label) in [(first, "FIRST"), (second, "SECOND")] {
        let frame = app_frame(&workspace, id, label);
        workspace
            .receive(id, AppToShell::Frame(frame), &mut state)
            .unwrap();
    }
    render(&mut workspace, &mut terminal, &context, None, &mut caches);
    workspace.did_present(&state, 0);
    relayout(&mut workspace, 239, 41);
    terminal.backend_mut().resize(239, 41);
    let frame = app_frame(&workspace, first, "FRESH");
    workspace
        .receive(first, AppToShell::Frame(frame), &mut state)
        .unwrap();
    let snapshot = render(&mut workspace, &mut terminal, &context, None, &mut caches);
    let text = snapshot.lines.join("\n");
    assert!(text.contains("FRESH") && text.contains("SECOND"));
    assert!(!workspace.external_snapshot_ready());
    let second_button = snapshot
        .nodes
        .iter()
        .find(|node| node.name == "SECOND")
        .unwrap();
    assert!(!second_button.actionable);
    workspace.did_present(&state, 0);

    workspace.selection.fullscreen(first);
    relayout(&mut workspace, 239, 41);
    let snapshot = render(&mut workspace, &mut terminal, &context, None, &mut caches);
    assert!(snapshot.lines.join("\n").contains("FRESH"));
    workspace.selection.restore(second, &workspace.layout);
    relayout(&mut workspace, 239, 41);
    let snapshot = render(&mut workspace, &mut terminal, &context, None, &mut caches);
    assert!(snapshot.lines.join("\n").contains("SECOND"));
    assert!(
        !snapshot
            .nodes
            .iter()
            .any(|node| node.id.ends_with("workspace.starting"))
    );
}

#[test]
#[cfg_attr(not(feature = "native-tests"), ignore = "requires local socket access")]
fn resize_retains_only_the_last_presented_complete_frame_and_freezes_its_controls() {
    let (mut workspace, id) = workspace(120, 36);
    let (connected, _peer, _listener) = connected_window(Size::new(106, 16));
    workspace.windows.get_mut(&id).unwrap().stream = connected.stream;
    let context = ui::RenderContext::default();
    let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
    let mut caches = HashMap::new();
    let mut state = shell_state();
    let frame = app_frame(&workspace, id, "OLD");
    workspace
        .receive(id, AppToShell::Frame(frame), &mut state)
        .unwrap();
    render(&mut workspace, &mut terminal, &context, None, &mut caches);
    workspace.did_present(&state, 0);
    let original = Arc::clone(workspace.windows[&id].presented.as_ref().unwrap());
    let old_pane = workspace.layout.panes[0];
    workspace
        .input(
            &InputEvent::mouse_down(
                PointerButton::Left,
                (old_pane.content.x, old_pane.content.y),
            ),
            &mut state,
        )
        .unwrap();
    assert!(workspace.capture.is_some());
    assert!(workspace.windows[&id].queued.iter().any(|message| matches!(
        message,
        ShellToApp::Input { layout, .. } if *layout == original.layout
    )));
    let mut newer = app_frame(&workspace, id, "UNPRESENTED");
    newer.animation_running = true;
    workspace
        .receive(id, AppToShell::Frame(newer), &mut state)
        .unwrap();

    relayout(&mut workspace, 108, 20);
    assert!(workspace.capture.is_none());
    assert_eq!(workspace.suppress_release, Some(PointerButton::Left));
    assert!(workspace.windows[&id].queued.iter().any(|message| matches!(
        message,
        ShellToApp::CancelPointer { layout } if *layout == original.layout
    )));
    terminal.backend_mut().resize(108, 20);
    let snapshot = render(&mut workspace, &mut terminal, &context, None, &mut caches);
    let pane = workspace.layout.panes[0];
    assert_eq!(
        terminal.backend().buffer()[(pane.content.x, pane.content.y)].symbol(),
        "O"
    );
    let old = snapshot
        .nodes
        .iter()
        .find(|node| node.id == "page/old-button")
        .unwrap();
    assert!(!old.actionable && !old.focused && old.actions.is_empty());
    assert_eq!(
        press(&mut workspace, &mut state, (pane.content.x, pane.content.y)),
        None
    );
    assert_eq!(
        press(
            &mut workspace,
            &mut state,
            (pane.controls.close.x, pane.controls.close.y)
        ),
        Some(PointerTarget::WindowButton(
            id,
            WorkspaceWindowAction::Close
        ))
    );
    assert_eq!(workspace.cursor_shape(), None);
    assert!(!workspace.animating());
    assert!(!workspace.external_snapshot_ready());
    let delayed = app_frame(&workspace, id, "DELAYED");
    workspace.did_present(&state, 0);
    assert!(Arc::ptr_eq(
        &original,
        workspace.windows[&id].presented.as_ref().unwrap()
    ));

    relayout(&mut workspace, 130, 40);
    terminal.backend_mut().resize(130, 40);
    assert!(
        !workspace
            .receive(id, AppToShell::Frame(delayed), &mut state)
            .unwrap()
    );
    render(&mut workspace, &mut terminal, &context, None, &mut caches);
    let pane = workspace.layout.panes[0];
    let old_corner = (
        pane.content.x + original.size.width - 1,
        pane.content.y + original.size.height - 1,
    );
    assert_eq!(terminal.backend().buffer()[old_corner].symbol(), "Z");
    let new_corner = (pane.content.right() - 1, pane.content.bottom() - 1);
    assert_eq!(terminal.backend().buffer()[new_corner].symbol(), " ");
    assert_eq!(
        terminal.backend().buffer()[new_corner].bg,
        context.theme.canvas
    );

    let mut wrong_size = app_frame(&workspace, id, "WRONG");
    wrong_size.size.width -= 1;
    wrong_size.cells = Arc::new(vec![
        workspace_protocol::Cell::default();
        wrong_size.size.area()
    ]);
    assert!(
        !workspace
            .receive(id, AppToShell::Frame(wrong_size), &mut state)
            .unwrap()
    );
    let latest = app_frame(&workspace, id, "CURRENT");
    workspace
        .receive(id, AppToShell::Frame(latest), &mut state)
        .unwrap();
    render(&mut workspace, &mut terminal, &context, None, &mut caches);
    assert_eq!(
        terminal.backend().buffer()[(pane.content.x, pane.content.y)].symbol(),
        "C"
    );
    assert_eq!(
        press(&mut workspace, &mut state, (pane.content.x, pane.content.y)),
        None
    );
    workspace.did_present(&state, 0);
    assert_eq!(
        press(&mut workspace, &mut state, (pane.content.x, pane.content.y)),
        Some(PointerTarget::Pane(id))
    );
    assert!(workspace.external_snapshot_ready());
}

#[test]
fn native_image_encoding_presents_visible_batch_results_and_discards_stale_ones() {
    use watchdog::{WatchdogConfig, WatchdogRuntime};
    let dir = tempfile::tempdir().unwrap();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        dir.path().join("reports"),
        dir.path().join("fallback"),
        dir.path().join("data"),
        "workspace-images",
        "test",
    ))
    .unwrap();
    let app = process
        .register_app(watchdog::AppDescriptor::new(
            watchdog::AppId::from_static("shell"),
            "Shell",
            "test",
            watchdog::AppCriticality::Optional,
        ))
        .unwrap();
    let group = app.task_group("images");
    let probe = ui::TerminalGraphicsProbe::from_terminal_capabilities(
        ui::EditorGraphicsProtocol::Iterm2,
        2,
        2,
        false,
        false,
    );
    let mut terminal = Terminal::new(TestBackend::new(15, 2)).unwrap();
    let mut pane = PaneImages::default();
    let image_at = |x| {
        let area = workspace_protocol::Rect {
            x,
            y: 0,
            width: 1,
            height: 1,
        };
        workspace_protocol::Image {
            image_id: u64::from(x),
            preview_id: None,
            rows: None,
            width: 2,
            height: 2,
            rgba: Arc::from([255_u8; 16]),
            source: [0, 0, 2, 2],
            padding: [0; 4],
            cell_size: [2, 2],
            area,
            visible: vec![area],
            z_index: 0,
        }
    };
    let invalid_at = |x| workspace_protocol::Image {
        rgba: Arc::from([255_u8; 4]),
        ..image_at(x)
    };
    let warm = image_at(1);
    let first_attempt = [invalid_at(3), warm.clone(), image_at(11)];
    let previous = [
        warm.clone(),
        image_at(5),
        image_at(7),
        image_at(9),
        invalid_at(13),
    ];
    let current = [
        warm,
        previous[2].clone(),
        previous[3].clone(),
        previous[4].clone(),
        image_at(11),
    ];
    let positions = [1, 3, 5, 7, 9, 11, 13];
    let fallback = ["A", "B", "C", "D", "E", "F", "G"];
    let mut present = |pane: &mut PaneImages, images: &[workspace_protocol::Image]| {
        terminal
            .draw(|frame| {
                for (x, symbol) in positions.into_iter().zip(fallback) {
                    frame.buffer_mut()[(x, 0)].set_symbol(symbol);
                }
                pane.render(
                    frame,
                    frame.area(),
                    images,
                    probe.picker().unwrap(),
                    ratatui::style::Color::Black,
                    Some(&group),
                );
            })
            .unwrap();
        positions.map(|x| terminal.backend().buffer()[(x, 0)].symbol().to_string())
    };
    let wait = |pane: &PaneImages| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !pane.ready() {
            assert!(Instant::now() < deadline, "native image was not prepared");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let native = |symbol: &str| symbol.contains("\x1b]1337;File=");
    assert_eq!(present(&mut pane, &first_attempt), fallback);
    wait(&pane);
    assert_eq!(present(&mut pane, &first_attempt), fallback);
    wait(&pane);
    let warmed = present(&mut pane, &first_attempt);
    assert!(native(&warmed[0]));
    assert_eq!(warmed[1], "B");
    assert!(native(&warmed[5]));

    let pending = present(&mut pane, &previous);
    assert_eq!(&pending[1..], &fallback[1..]);
    wait(&pane);
    let cells = present(&mut pane, &current);
    assert_eq!(cells[2], "C");
    assert!(native(&cells[3]));
    assert!(native(&cells[4]));
    assert_eq!(cells[5], "F");
    assert_eq!(cells[6], "G");
    wait(&pane);
    let cells = present(&mut pane, &current);
    assert!(native(&cells[5]));
    assert_eq!(present(&mut pane, &current)[6], "G");
    assert!(!pane.ready());
    drop(pane);
    runtime.shutdown().unwrap();
}

#[test]
fn split_cancel_keeps_the_complete_frame_and_native_image() {
    let (mut workspace, id) = workspace(217, 39);
    let context = ui::RenderContext::default();
    let mut terminal = Terminal::new(TestBackend::new(217, 39)).unwrap();
    let mut caches = HashMap::new();
    let mut state = shell_state();
    let mut frame = app_frame(&workspace, id, "ORIGINAL");
    let image_area = workspace_protocol::Rect {
        x: 104,
        y: 1,
        width: 4,
        height: 1,
    };
    frame.images.push(workspace_protocol::Image {
        image_id: 1,
        preview_id: None,
        rows: None,
        width: 8,
        height: 2,
        rgba: Arc::from([25, 100, 200, 255].repeat(16)),
        source: [0, 0, 8, 2],
        padding: [0; 4],
        cell_size: [2, 2],
        area: image_area,
        visible: vec![image_area],
        z_index: 0,
    });
    workspace
        .receive(id, AppToShell::Frame(frame), &mut state)
        .unwrap();
    let probe = ui::TerminalGraphicsProbe::from_terminal_capabilities(
        ui::EditorGraphicsProtocol::Iterm2,
        2,
        2,
        false,
        false,
    );
    render(
        &mut workspace,
        &mut terminal,
        &context,
        probe.picker(),
        &mut caches,
    );
    workspace.did_present(&state, 0);
    let original = Arc::clone(workspace.windows[&id].presented.as_ref().unwrap());
    workspace.begin_split(id, WorkspaceSplitMode::LeftRight, &state);
    render(
        &mut workspace,
        &mut terminal,
        &context,
        probe.picker(),
        &mut caches,
    );
    let pane = workspace
        .layout
        .panes
        .iter()
        .find(|pane| pane.id == id)
        .unwrap();
    assert_eq!(pane.content.width, 106);
    assert!(
        terminal.backend().buffer()[(pane.content.x + 104, pane.content.y + 1)]
            .symbol()
            .contains("\x1b]1337;File=")
    );
    assert!(caches.contains_key(&id));
    workspace.did_present(&state, 0);
    assert!(Arc::ptr_eq(
        &original,
        workspace.windows[&id].presented.as_ref().unwrap()
    ));
    workspace.cancel_chooser();
    relayout(&mut workspace, 217, 39);
    render(
        &mut workspace,
        &mut terminal,
        &context,
        probe.picker(),
        &mut caches,
    );
    let pane = workspace.layout.panes[0];
    assert_eq!(
        terminal.backend().buffer()[(pane.content.right() - 1, pane.content.bottom() - 1)].symbol(),
        "Z"
    );
    assert!(!workspace.animating());
}

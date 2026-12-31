use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
};
use ui::{
    RenderCapabilities, RenderContext, TundraTheme, automation, capture_workspace_controls,
    capture_workspace_frame, render_workspace_frame,
};
use workspace_protocol::{Color as WireColor, LayoutGeneration, SessionId, Size};

#[test]
fn frame_cells_translate_and_clip_at_wide_character_boundaries() {
    let content = Rect::new(3, 4, 5, 1);
    let mut source = Buffer::empty(content);
    source.set_string(
        3,
        4,
        "中e\u{0301}文",
        Style::default()
            .fg(Color::LightCyan)
            .add_modifier(Modifier::BOLD),
    );
    let mut frame = capture_workspace_frame(LayoutGeneration(8), &source, content, None);
    assert_eq!(frame.size, Size::new(5, 1));
    assert_eq!(frame.cells[0].foreground, WireColor::Indexed(14));
    assert!(frame.cells[1].skip);
    assert!(frame.validate().is_ok());
    std::sync::Arc::make_mut(&mut frame.cells)[2].foreground = WireColor::Rgb(100, 240, 240);
    let context = RenderContext::from_theme(
        &TundraTheme::default(),
        Default::default(),
        RenderCapabilities::ansi(),
    );
    let mut terminal = Terminal::new(TestBackend::new(9, 3)).unwrap();
    terminal
        .draw(|target| {
            target.buffer_mut()[(6, 1)].set_symbol("N");
            render_workspace_frame(
                target,
                Rect::new(2, 1, 4, 1),
                &frame,
                &context,
                true,
                SessionId(1),
            );
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(2, 1)].symbol(), "中");
    assert_eq!(buffer[(4, 1)].symbol(), "e\u{0301}");
    assert_eq!(buffer[(5, 1)].symbol(), " ");
    assert_eq!(buffer[(6, 1)].symbol(), "N");
    assert_eq!(buffer[(2, 1)].fg, Color::LightCyan);
    assert!(!matches!(buffer[(4, 1)].fg, Color::Rgb(..)));
    assert!(buffer[(4, 1)].modifier.contains(Modifier::BOLD));
}

#[test]
fn frame_dto_keeps_pane_snapshot_ids_and_password_masks() {
    let area = Rect::new(0, 1, 8, 2);
    let mut source = Buffer::empty(area);
    source.set_string(0, 1, "secret", Style::default());
    source.set_string(0, 2, "Open", Style::default());
    let capture = automation::FrameCapture::begin(area, "Editor");
    capture.set_group("page", "page", area, false);
    let mut password = automation::node("password", "textbox", "Password", Rect::new(0, 1, 6, 1));
    password.sensitive = true;
    automation::record(password);
    capture.set_group("modal", "dialog", area, false);
    let mut button = automation::node("open", "button", "Open", Rect::new(0, 2, 4, 1));
    button.focused = true;
    button.actions.push("click".into());
    automation::record(button);
    capture.set_group("chrome", "toolbar", area, false);
    automation::record(automation::node(
        "back",
        "button",
        "Back",
        Rect::new(0, 1, 4, 1),
    ));
    let controls = capture.finish_controls();
    assert!(controls.lines.is_empty());
    let mut frame = capture_workspace_frame(LayoutGeneration(9), &source, area, None);
    capture_workspace_controls(&mut frame, area, &controls.nodes, &[]);
    assert_eq!(frame.masks.len(), 1);
    assert_eq!(frame.cells[0].symbol, "s");
    assert!(
        !frame
            .controls
            .iter()
            .any(|node| node.text.contains("secret") || node.id.contains("chrome"))
    );

    let mut terminal = Terminal::new(TestBackend::new(30, 5)).unwrap();
    let mut snapshot = None;
    terminal
        .draw(|target| {
            let capture = automation::FrameCapture::begin(target.area(), "Editor");
            let active = Rect::new(1, 2, 8, 2);
            let other = Rect::new(10, 2, 8, 2);
            let context = RenderContext::default();
            capture.set_group("page", "page", active, false);
            render_workspace_frame(target, active, &frame, &context, true, SessionId(8));
            capture.set_group("session/9", "page", other, false);
            render_workspace_frame(target, other, &frame, &context, false, SessionId(9));
            snapshot = Some(capture.finish(target.buffer_mut()));
        })
        .unwrap();
    let snapshot = snapshot.unwrap();
    let password = snapshot
        .nodes
        .iter()
        .find(|node| node.id == "page/password")
        .unwrap();
    assert_eq!(password.text, "••••");
    assert_eq!((password.rect.x, password.rect.y), (1, 2));
    let open = snapshot
        .nodes
        .iter()
        .find(|node| node.id == "modal/open")
        .unwrap();
    assert_eq!(open.parent.as_deref(), Some("modal"));
    assert_eq!(open.text, "Open");
    assert!(open.actionable && open.focused);
    let inactive = snapshot
        .nodes
        .iter()
        .find(|node| node.id == "session/9/modal/open")
        .unwrap();
    assert!(!inactive.actionable && !inactive.focused);
    assert!(!snapshot.lines.join("\n").contains("secret"));

    terminal
        .draw(|target| {
            let capture = automation::FrameCapture::begin(target.area(), "Home");
            let buffer = target.buffer_mut();
            buffer.set_string(3, 2, "中", Style::default());
            buffer.set_string(15, 2, "文", Style::default());
            ui::render_workspace_preview(
                target,
                Rect::new(4, 1, 12, 4),
                Some((SessionId(8), "编辑器")),
                Some(&frame),
                &RenderContext::default(),
            );
            let preview = capture.finish(target.buffer_mut());
            assert!(preview.lines[1].contains("编辑器"));
            assert_eq!(target.buffer_mut()[(3, 2)].symbol(), " ");
            assert_eq!(target.buffer_mut()[(16, 2)].symbol(), " ");
            assert!(!preview.lines.join("").contains("secret"));
            assert!(!preview.nodes.iter().any(|node| node.actionable));
        })
        .unwrap();
}

#[test]
fn terminal_reports_keep_session_ids_across_focus_and_project_independent_masks() {
    let context = RenderContext::default();
    let content = Rect::new(1, 1, 10, 2);
    let bounds = Rect::new(0, 0, 32, 8);
    let secret = "secret";
    let worker = |mouse_reporting| {
        let mut output = ui::CommandLineTerminalSnapshot::blank(content.width, content.height);
        output.mouse_reporting = mouse_reporting;
        output.sensitive_regions = [Rect::new(0, 1, 6, 1)].into();
        let open = ui::TerminalControl {
            id: "open".into(),
            name: "Open".into(),
            role: "text".into(),
            rect: Rect::new(4, 0, 4, 1),
            enabled: true,
            actionable: true,
            sensitive: false,
            focused: true,
        };
        output.controls = [
            ui::TerminalControl {
                id: "group".into(),
                role: "group".into(),
                rect: Rect::new(0, 0, 10, 1),
                actionable: false,
                focused: false,
                ..open.clone()
            },
            open,
        ]
        .into();
        let model = ui::CommandLineViewModel::new(output);
        let mut worker = Terminal::new(TestBackend::new(bounds.width, bounds.height)).unwrap();
        let capture = automation::FrameCapture::begin(bounds, "command_line");
        capture.set_group("page", "page", content, false);
        worker
            .draw(|frame| {
                ui::render_command_line_content(frame, content, Some(content), &model, &context);
                frame
                    .buffer_mut()
                    .set_string(content.x, content.y + 1, secret, Style::default());
            })
            .unwrap();
        assert!(capture.has_sensitive_regions());
        let masks = capture.take_masks();
        let controls = capture.finish_controls();
        let buffer = worker.backend().buffer();
        let mut frame = capture_workspace_frame(LayoutGeneration(9), buffer, content, None);
        capture_workspace_controls(&mut frame, content, &controls.nodes, &masks);
        assert_eq!(
            frame.masks,
            [workspace_protocol::Rect {
                x: 0,
                y: 1,
                width: 6,
                height: 1
            }]
        );
        assert_eq!(frame.cells[usize::from(content.width)].symbol, "s");
        frame
    };
    let keyboard_only = worker(false);
    let mouse = worker(true);

    for (focus, second_width, second_current, control_width, control_actionable) in [
        (SessionId(8), 10, true, 4, true),
        (SessionId(9), 10, true, 4, true),
        (SessionId(9), 6, true, 2, false),
        (SessionId(9), 10, false, 4, false),
    ] {
        let mut shell = Terminal::new(TestBackend::new(bounds.width, bounds.height)).unwrap();
        let capture = automation::FrameCapture::begin(bounds, "command_line");
        let first_area = Rect::new(2, 3, 10, 2);
        let second_area = Rect::new(16, 3, second_width, 2);
        shell
            .draw(|frame| {
                for (id, area, source, current) in [
                    (SessionId(8), first_area, &keyboard_only, true),
                    (SessionId(9), second_area, &mouse, second_current),
                ] {
                    let group = if id == focus {
                        "page".into()
                    } else {
                        format!("session/{id}")
                    };
                    capture.set_group(&group, "page", area, false);
                    render_workspace_frame(frame, area, source, &context, current, id);
                }
            })
            .unwrap();
        assert!(capture.has_sensitive_regions());
        let snapshot = capture.finish(shell.backend().buffer());
        let get = |id: &str| snapshot.nodes.iter().find(|node| node.id == id).unwrap();
        let first = get("session/8/terminal/control.open");
        assert_eq!(first.role, "text");
        assert_eq!(
            first.parent.as_deref(),
            Some(if focus == SessionId(8) {
                "page/terminal"
            } else {
                "session/8/terminal"
            })
        );
        assert_eq!(
            (first.rect.x, first.rect.y),
            (first_area.x + 4, first_area.y)
        );
        assert_eq!(first.focused, focus == SessionId(8));
        assert!(!first.actionable);
        let second = get("session/9/terminal/control.open");
        assert_eq!(
            second.parent.as_deref(),
            Some(if focus == SessionId(9) {
                "page/terminal"
            } else {
                "session/9/terminal"
            })
        );
        assert_eq!(
            (second.rect.x, second.rect.y),
            (second_area.x + 4, second_area.y)
        );
        assert_eq!(second.rect.width, control_width);
        assert_eq!(second.actionable, control_actionable);
        assert_eq!(second.focused, focus == SessionId(9) && control_actionable);
        assert_eq!(snapshot.lines[4].matches("******").count(), 2);
        assert!(
            !snapshot
                .nodes
                .iter()
                .any(|node| node.text.contains(secret) || node.name.contains(secret))
        );
    }
}

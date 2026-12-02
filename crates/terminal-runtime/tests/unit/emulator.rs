use super::*;

#[derive(Clone)]
struct RecordingWriter(Arc<Mutex<Vec<u8>>>);

impl Write for RecordingWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn terminal(rows: u16, columns: u16) -> (Emulator, SharedWriter, Arc<Mutex<Vec<u8>>>) {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let writer: SharedWriter = Arc::new(Mutex::new(Box::new(RecordingWriter(bytes.clone()))));
    (
        Emulator::new(rows, columns, 20, writer.clone()),
        writer,
        bytes,
    )
}

fn text(terminal: &mut Emulator) -> String {
    terminal
        .snapshot()
        .cells
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|cell| cell.text)
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect()
}

#[test]
fn queries_reply_at_their_position_in_the_stream_and_survive_split_sequences() {
    let (mut terminal, _writer, replies) = terminal(4, 20);
    terminal.process(b"ab\x1b[6ncd\x1b[6n");
    assert_eq!(&*replies.lock().unwrap(), b"\x1b[1;3R\x1b[1;5R");
    replies.lock().unwrap().clear();
    for byte in b"\x1b[2;4H\x1b[6n" {
        terminal.process(&[*byte]);
    }
    assert_eq!(&*replies.lock().unwrap(), b"\x1b[2;4R");
}

#[test]
fn iterm_cell_queries_report_the_current_virtual_pixel_geometry() {
    let (mut terminal, _writer, replies) = terminal(4, 20);
    terminal.process(b"\x1b]1337;ReportCellSize\x07");
    assert_eq!(
        &*replies.lock().unwrap(),
        b"\x1b]1337;ReportCellSize=16.0;8.0\x1b\\"
    );
    replies.lock().unwrap().clear();
    terminal.set_cell_size(10, 20);
    terminal.process(b"\x1b]1337;ReportCellSize\x1b\\");
    assert_eq!(
        &*replies.lock().unwrap(),
        b"\x1b]1337;ReportCellSize=20.0;10.0\x1b\\"
    );
}

#[test]
fn clipboard_title_and_unknown_osc_cannot_escape_or_enter_history() {
    let (mut terminal, _writer, replies) = terminal(4, 20);
    let history = terminal
        .process(b"safe\x1b]52;c;YmxvY2tlZA==\x07\x1b]2;blocked\x1b\\\x1b]999;blocked\x07end");
    assert_eq!(history, b"safeend");
    assert_eq!(text(&mut terminal), "safeend");
    assert!(replies.lock().unwrap().is_empty());
}

#[test]
fn minimum_size_reports_are_consumed_without_rendering_or_recording() {
    let (mut terminal, _writer, replies) = terminal(4, 20);
    let report = b"\x1b]1337;SetUserVar=TUNDRA_MIN_SIZE=MTIweDQw\x1b\\";
    for byte in &report[..report.len() - 2] {
        assert!(terminal.process(&[*byte]).is_empty());
        assert_eq!(terminal.reported_minimum_size(), None);
    }
    assert!(terminal.process(&report[report.len() - 2..]).is_empty());
    assert_eq!(terminal.reported_minimum_size(), Some((120, 40)));
    assert!(terminal.process(report).is_empty());
    assert_eq!(terminal.reported_minimum_size(), Some((120, 40)));

    assert_eq!(
        terminal.process(b"before\x1b]1337;SetUserVar=TUNDRA_MIN_SIZE=ODB4MjQ=\x07after"),
        b"beforeafter"
    );
    assert_eq!(terminal.reported_minimum_size(), Some((80, 24)));
    assert_eq!(text(&mut terminal), "beforeafter");
    assert!(replies.lock().unwrap().is_empty());

    assert!(
        terminal
            .process(b"\x1b]1337;SetUserVar=TUNDRA_MIN_SIZE=\x07")
            .is_empty()
    );
    assert_eq!(terminal.reported_minimum_size(), None);
    assert_eq!(text(&mut terminal), "beforeafter");

    terminal.process(report);
    assert!(terminal.finish_output());
    terminal.process(report);
    assert_eq!(terminal.reported_minimum_size(), None);
}

#[test]
fn invalid_minimum_size_reports_and_other_variables_preserve_the_latest_size() {
    let (mut terminal, _writer, replies) = terminal(4, 20);
    terminal.process(b"\x1b]1337;SetUserVar=TUNDRA_MIN_SIZE=NjU1MzV4NjU1MzU=\x07");
    let previous = Some((u16::MAX, u16::MAX));
    assert_eq!(terminal.reported_minimum_size(), previous);
    for invalid in [
        "#",            // Bad Base64.
        "/w==",         // Invalid UTF-8.
        "MHgyNA==",     // 0x24
        "ODB4MA==",     // 80x0
        "NjU1MzZ4MjQ=", // 65536x24
        "ODB4NjU1MzY=", // 80x65536
        "KzgweDI0",     // +80x24
        "ODBYMjQ=",     // 80X24
        "IDgweDI0",     // Leading space.
        "ODB4MjQK",     // Trailing newline.
        "ODB4MjR4NQ==", // 80x24x5
        "ODA=",         // 80
        "ODB4",         // 80x
        "77yY77yQeDI0", // ８０x24
    ] {
        let sequence = format!("\x1b]1337;SetUserVar=TUNDRA_MIN_SIZE={invalid}\x07");
        assert!(
            terminal.process(sequence.as_bytes()).is_empty(),
            "{invalid}"
        );
        assert_eq!(terminal.reported_minimum_size(), previous, "{invalid}");
    }
    assert!(terminal.process(b"\x1b]1337;SetUserVar=TUNDRA_MIN_SIZE_OTHER=ODB4MjQ=\x07\x1b]1337;SetUserVar=tundra_min_size=\x1b\\").is_empty());
    assert_eq!(terminal.reported_minimum_size(), previous);
    assert!(text(&mut terminal).is_empty());
    assert!(replies.lock().unwrap().is_empty());
}

fn controls_osc(json: &[u8], terminator: &str) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    format!(
        "\x1b]1337;SetUserVar=TUNDRA_UI_CONTROLS={}{terminator}",
        STANDARD.encode(json)
    )
}

#[test]
fn reported_controls_replace_the_previous_report_without_becoming_output() {
    let (mut terminal, _writer, replies) = terminal(4, 20);
    let report = controls_osc(
        br#"{"version":1,"controls":[{"id":"primary","name":"Open","role":"button","rect":{"x":1,"y":2,"width":5,"height":1}}]}"#,
        "\x1b\\",
    );
    for chunk in report.as_bytes()[..report.len() - 2].chunks(3) {
        assert!(terminal.process(chunk).is_empty());
        assert!(terminal.snapshot().controls.is_empty());
    }
    assert!(
        terminal
            .process(&report.as_bytes()[report.len() - 2..])
            .is_empty()
    );
    let actual = terminal.snapshot();
    assert_eq!(actual.controls.len(), 1);
    let control = &actual.controls[0];
    assert_eq!(control.id, "primary");
    assert_eq!(control.name, "Open");
    assert_eq!(control.role, "button");
    assert_eq!(control.rect, ratatui::layout::Rect::new(1, 2, 5, 1));
    assert!(control.enabled && control.actionable);
    assert!(!control.focused && !control.sensitive && !actual.mouse_reporting);
    assert_eq!(
        terminal.ui_snapshot(),
        crate::snapshot::to_ui_snapshot(&actual)
    );

    let report = controls_osc(
        "{\"version\":1,\"controls\":[{\"id\":\"other\",\"name\":\"选项\",\"role\":\"host-window\",\"enabled\":false,\"actionable\":false,\"focused\":true,\"rect\":{\"x\":18,\"y\":2,\"width\":4,\"height\":2}},{\"id\":\"offscreen\",\"name\":\"Offscreen\",\"role\":\"button\",\"rect\":{\"x\":22,\"y\":0,\"width\":2,\"height\":1}}]}".as_bytes(),
        "\x07",
    );
    assert_eq!(
        terminal.process(format!("left{report}right").as_bytes()),
        b"leftright"
    );
    assert_eq!(text(&mut terminal), "leftright");
    assert!(replies.lock().unwrap().is_empty());
    let snapshot = terminal.ui_snapshot();
    assert_eq!(snapshot.controls.len(), 1);
    let control = &snapshot.controls[0];
    assert_eq!(control.id, "other");
    assert_eq!(control.name, "选项");
    assert_eq!(control.role, "host-window");
    assert_eq!(
        control.rect.right(),
        22,
        "preserve partial clipping evidence for UI"
    );
    assert!(!control.enabled && !control.actionable && control.focused);
    for clear in [br#"{"version":1,"controls":[]}"#.as_slice(), b""] {
        terminal.process(report.as_bytes());
        assert!(
            terminal
                .process(controls_osc(clear, "\x07").as_bytes())
                .is_empty()
        );
        assert!(terminal.snapshot().controls.is_empty());
    }
}

#[test]
fn malformed_and_oversize_reports_do_not_replace_existing_metadata() {
    let (mut terminal, _writer, _) = terminal(4, 20);
    let make_control = |id: &str| {
        format!(
            r#"{{"id":{id},"name":"OK","role":"button","rect":{{"x":0,"y":0,"width":2,"height":1}}}}"#
        )
    };
    let wrap = |controls: &str| format!(r#"{{"version":1,"controls":[{controls}]}}"#);
    let control = make_control(r#""old""#);
    let json = wrap(&control);
    let report = controls_osc(json.as_bytes(), "\x07");
    terminal.process(report.as_bytes());
    let initial = terminal.snapshot();
    let many = |count: u32| {
        (0..count)
            .map(|i| make_control(&format!(r#""id{i}""#)))
            .collect::<Vec<_>>()
            .join(",")
    };
    terminal.process(controls_osc(wrap(&many(64)).as_bytes(), "\x07").as_bytes());
    assert_eq!(terminal.snapshot().controls.len(), 64);
    terminal.process(report.as_bytes());
    let mut oversized = json.clone();
    oversized.extend(std::iter::repeat_n(' ', 16 * 1024));
    for invalid in [
        "{".into(),
        json.replace("\"version\":1", "\"version\":2"),
        json.replace("\"version\":1", "\"version\":1,\"version\":1"),
        json.replace("\"button\"", "\"BUTTON\""),
        json.replace("\"OK\"", "\"\\u001b[31m\""),
        json.replace("\"OK\"", &format!("\"{}\"", "a".repeat(257))),
        json.replace("\"width\":2", "\"width\":0"),
        json.replace("\"width\":2", "\"width\":2,\"width\":2"),
        json.replace("\"x\":0", "\"x\":65535"),
        json.replace("\"y\":0", "\"y\":-1"),
        json.replace("\"role\":", "\"enabled\":\"yes\",\"role\":"),
        json.replace("\"role\":", "\"host_action\":\"quit\",\"role\":"),
        wrap(&make_control(r#""host:close""#)),
        wrap(&make_control(&format!("\"{}\"", "a".repeat(65)))),
        wrap(&format!("{control},{control}")),
        wrap(&many(65)),
        oversized,
    ] {
        assert!(
            terminal
                .process(controls_osc(invalid.as_bytes(), "\x07").as_bytes())
                .is_empty()
        );
        assert_eq!(
            terminal.snapshot(),
            initial,
            "accepted malformed report: {invalid:.120}"
        );
    }
    assert!(
        terminal
            .process(b"\x1b]1337;SetUserVar=TUNDRA_UI_CONTROLS=!\x07")
            .is_empty()
    );
    assert!(
        terminal
            .process(controls_osc(&[0xff], "\x07").as_bytes())
            .is_empty()
    );
    assert_eq!(terminal.snapshot(), initial);
}

#[test]
fn reported_metadata_tracks_published_screen_and_the_actual_mouse_mode() {
    let (mut terminal, _writer, _replies) = terminal(4, 20);
    let report = controls_osc(
        br#"{"version":1,"controls":[{"id":"button","name":"Open","role":"button","rect":{"x":1,"y":0,"width":5,"height":1}}]}"#,
        "\x07",
    );
    terminal.process(b"before\x1b[?2026h\r\x1b[2Kafter\x1b[?1000;1002h\x1b[?1000l");
    terminal.process(report.as_bytes());
    let frozen = terminal.snapshot();
    assert!(frozen.controls.is_empty());
    assert!(!frozen.mouse_reporting);
    assert_eq!(text(&mut terminal), "before");
    terminal.process(b"\x1b[?2026l");
    assert_eq!(text(&mut terminal), "after");
    assert_eq!(terminal.snapshot().controls[0].id, "button");
    assert!(terminal.ui_snapshot().mouse_reporting);
    assert!(
        !terminal
            .send_mouse(ui::MouseEvent::down(20, 0, ui::MouseButton::Left))
            .unwrap()
    );
    terminal.process(b"\x1b[?1002l");
    assert_eq!(terminal.snapshot().controls.len(), 1);
    assert!(!terminal.ui_snapshot().mouse_reporting);

    terminal.process(b"\x1b[?2026h");
    terminal.process(controls_osc(b"", "\x07").as_bytes());
    assert_eq!(terminal.ui_snapshot().controls.len(), 1);
    terminal.synchronized = Some(Instant::now() - SYNC_TIMEOUT);
    assert!(terminal.refresh_sync());
    assert!(terminal.ui_snapshot().controls.is_empty());
}

#[test]
fn history_is_noninteractive_but_contains_correct_automation_masks() {
    let (mut terminal, _writer, _) = terminal(3, 20);
    terminal.process(b"history\r\nprivate\r\nbottom\x1b[?1000h");
    let report = controls_osc(
        br#"{"version":1,"controls":[{"id":"private","name":"private name","role":"textbox","sensitive":true,"rect":{"x":0,"y":1,"width":7,"height":1}}]}"#,
        "\x07",
    );
    terminal.process(report.as_bytes());
    let live = terminal.snapshot();
    assert!(live.controls[0].name.is_empty());
    assert!(live.mouse_reporting);
    let declared = ratatui::layout::Rect::new(0, 1, 7, 1);
    assert!(live.sensitive_regions.contains(&declared));
    assert_eq!(text(&mut terminal), "historyprivatebottom");
    terminal.process(b"\r\nnext");
    assert!(terminal.set_scrollback(1));
    let history = terminal.ui_snapshot();
    assert!(history.controls.is_empty());
    assert!(!history.mouse_reporting);
    assert_eq!(history.sensitive_regions.as_ref(), &[declared]);
    assert!(
        !terminal
            .send_mouse(ui::MouseEvent::down(0, 0, ui::MouseButton::Left))
            .unwrap()
    );
    assert!(terminal.set_scrollback(0));
    assert_eq!(terminal.snapshot().controls.len(), 1);

    assert!(terminal.finish_output());
    terminal.process(report.as_bytes());
    let retained = terminal.ui_snapshot();
    assert!(retained.controls.is_empty());
    assert!(!retained.mouse_reporting);
    assert!(
        retained
            .sensitive_regions
            .contains(&ratatui::layout::Rect::new(0, 0, 7, 1))
    );
    assert!(!terminal.finish_output());
}

#[test]
fn terminal_resize_reset_and_screen_switch_invalidate_declarations() {
    let (mut terminal, _writer, _) = terminal(4, 20);
    let report = controls_osc(
        br#"{"version":1,"controls":[{"id":"editor","name":"Edit","role":"editor","rect":{"x":1,"y":0,"width":5,"height":1}}]}"#,
        "\x07",
    );
    terminal.process(report.as_bytes());
    terminal.set_cell_size(12, 18);
    assert_eq!(terminal.ui_snapshot().controls.len(), 1);
    terminal.resize(19, 4);
    assert!(terminal.snapshot().controls.is_empty());
    for reset in [
        b"\x1b[?1049h".as_slice(),
        b"\x1b[?1049l",
        b"\x1bc",
        b"\x1b[777;0z",
        b"\x1b[777;1;0z",
        b"\x1b[777;1;1z",
    ] {
        terminal.process(report.as_bytes());
        assert_eq!(terminal.snapshot().controls.len(), 1);
        terminal.process(reset);
        assert!(terminal.ui_snapshot().controls.is_empty());
    }
}

#[test]
fn annotated_cells_stay_masked_after_resize_exit_and_alternate_screen() {
    let (mut terminal, _writer, _) = terminal(3, 20);
    let report = controls_osc(
        br#"{"version":1,"controls":[{"id":"secret","name":"Secret","role":"textbox","sensitive":true,"rect":{"x":0,"y":0,"width":9,"height":1}}]}"#,
        "\x07",
    );
    terminal.process(report.as_bytes());
    terminal.process("pass秘密!".as_bytes());
    terminal.process(b"\x1b[777;1;0z\x1b[?1049h");
    assert!(terminal.snapshot().sensitive_regions.is_empty());
    terminal.process(b"\x1b[?1049l");
    let sensitive = |snapshot: &TerminalSnapshot| {
        for (y, row) in snapshot.cells.iter().enumerate() {
            for (x, cell) in row.iter().enumerate() {
                if !cell.text.trim().is_empty() {
                    let width = if cell.wide { 2 } else { 1 };
                    assert!(
                        snapshot.sensitive_regions.iter().any(|rect| {
                            rect.top() <= y as u16
                                && (y as u16) < rect.bottom()
                                && rect.left() <= x as u16
                                && x as u16 + width <= rect.right()
                        }),
                        "unmasked cell {x},{y}: {cell:?}"
                    );
                }
            }
        }
    };
    assert!(terminal.snapshot().controls.is_empty());
    sensitive(&terminal.snapshot());
    terminal.resize(5, 3);
    sensitive(&terminal.snapshot());
    terminal.finish_output();
    sensitive(&terminal.snapshot());
}

#[test]
fn final_buffered_reports_mask_output_without_reviving_controls() {
    let (mut terminal, _writer, _) = terminal(3, 20);
    let report = controls_osc(
        br#"{"version":1,"controls":[{"id":"secret","name":"Secret","role":"textbox","sensitive":true,"rect":{"x":0,"y":0,"width":5,"height":1}}]}"#,
        "\x07",
    );
    terminal.finish_output();
    terminal.process(format!("{report}\x1b[?1000hfinal").as_bytes());
    terminal.finish_output();
    let snapshot = terminal.ui_snapshot();
    assert!(snapshot.controls.is_empty());
    assert!(!snapshot.mouse_reporting);
    assert_eq!(
        snapshot.sensitive_regions.as_ref(),
        &[ratatui::layout::Rect::new(0, 0, 5, 1)]
    );
    assert_eq!(text(&mut terminal), "final");
}

#[test]
fn sensitive_text_scrolled_in_the_same_read_retains_its_mask() {
    let report = controls_osc(
        br#"{"version":1,"controls":[{"id":"secret","name":"Secret","role":"textbox","sensitive":true,"rect":{"x":0,"y":0,"width":5,"height":1}}]}"#,
        "\x07",
    );
    for (columns, output) in [
        (20, "final\r\nother\r\nscroll\r\nlast"),
        (5, "finalotherjustkeepprinting"),
    ] {
        let (mut terminal, _writer, _) = terminal(2, columns);
        terminal.process(format!("{report}{output}").as_bytes());
        assert!(terminal.set_scrollback(usize::MAX));
        let snapshot = terminal.ui_snapshot();
        assert!(snapshot.controls.is_empty());
        assert!(
            snapshot
                .sensitive_regions
                .contains(&ratatui::layout::Rect::new(0, 0, 5, 1))
        );
        assert_eq!(
            snapshot.cells[..5]
                .iter()
                .map(|cell| cell.symbol.as_str())
                .collect::<String>(),
            "final"
        );
    }
}

#[test]
fn kitty_input_negotiation_preserves_phase_and_legacy_restores_after_pop() {
    let (mut terminal, _writer, replies) = terminal(4, 20);
    terminal.process(b"\x1b[>11u\x1b[?u");
    terminal
        .send_key(&ui::KeyEvent::new(ui::Key::Char('a')))
        .unwrap();
    terminal
        .send_key(&ui::KeyEvent::new(ui::Key::Char('a')).repeated())
        .unwrap();
    terminal
        .send_key(&ui::KeyEvent::new(ui::Key::Char('a')).released())
        .unwrap();
    assert_eq!(
        &*replies.lock().unwrap(),
        b"\x1b[?11u\x1b[97;1u\x1b[97;1:2u\x1b[97;1:3u"
    );
    replies.lock().unwrap().clear();
    terminal.process(b"\x1b[<u");
    terminal
        .send_key(&ui::KeyEvent::new(ui::Key::Char('a')))
        .unwrap();
    terminal
        .send_key(&ui::KeyEvent::new(ui::Key::Char('a')).released())
        .unwrap();
    assert_eq!(&*replies.lock().unwrap(), b"a");
}

#[test]
fn focus_and_mouse_release_are_delivered_only_when_requested() {
    let (mut terminal, _writer, replies) = terminal(4, 20);
    assert!(
        !terminal
            .send_mouse(ui::MouseEvent::down(2, 1, ui::MouseButton::Left))
            .unwrap()
    );
    terminal.process(b"\x1b[?1004h\x1b[?1000h\x1b[?1006h");
    terminal.send_focus(false);
    terminal.send_focus(true);
    assert!(
        terminal
            .send_mouse(ui::MouseEvent::down(2, 1, ui::MouseButton::Left))
            .unwrap()
    );
    assert!(
        terminal
            .send_mouse(ui::MouseEvent::up(2, 1, ui::MouseButton::Left))
            .unwrap()
    );
    let bytes = replies.lock().unwrap();
    assert!(bytes.windows(6).any(|part| part == b"\x1b[O\x1b[I"));
    assert!(bytes.ends_with(b"\x1b[<0;3;2M\x1b[<0;3;2m"));
}

#[test]
fn synchronized_frames_publish_on_reset_or_timeout() {
    let (mut terminal, _writer, _replies) = terminal(4, 20);
    terminal.process(b"before\x1b[?2026h\r\x1b[2Kafter");
    assert_eq!(text(&mut terminal), "before");
    terminal.process(b"\x1b[?2026l");
    assert_eq!(text(&mut terminal), "after");
    terminal.process(b"\x1b[?2026hmore");
    terminal.synchronized = Some(Instant::now() - SYNC_TIMEOUT);
    assert!(terminal.refresh_sync());
    assert_eq!(text(&mut terminal), "aftermore");
}

#[test]
fn command_status_follows_cells_through_scrollback_and_resize() {
    let (mut terminal, _writer, _replies) = terminal(2, 20);
    terminal.process("○\x1b[777;0z user >> command\r\noutput\r\nmore\r\n".as_bytes());
    terminal.process(b"\x1b[?1049hchild\x1b[?1049l\x1b[777;1;0z");
    terminal.resize(16, 3);
    terminal.set_scrollback(usize::MAX);
    let snapshot = terminal.snapshot();
    assert!(
        snapshot
            .cells
            .iter()
            .flatten()
            .any(|cell| cell.command_status == Some(Some(true)))
    );
    terminal.process(b"\x1b[3J\x1b[2J\x1b[H");
    assert!(
        terminal
            .snapshot()
            .cells
            .iter()
            .flatten()
            .all(|cell| cell.command_status.is_none())
    );
}

#[test]
fn repeated_prompt_redraws_keep_marker_metadata_bounded_and_history_statuses() {
    let (mut terminal, _writer, _replies) = terminal(2, 20);
    terminal.process("○\x1b[777;0z saved\r\n\x1b[777;1;0z".as_bytes());
    for _ in 0..2000 {
        terminal.process("\r\x1b[2K○\x1b[777;0z draft".as_bytes());
    }
    assert!(terminal.markers.len() <= 480);
    terminal.process(b"\x1b[?1049h\x1b[?1049l\x1b[777;1;1z");
    let snapshot = terminal.snapshot();
    let statuses = snapshot
        .cells
        .iter()
        .flatten()
        .filter_map(|cell| cell.command_status)
        .collect::<Vec<_>>();
    assert_eq!(statuses, vec![Some(true), Some(false)]);
}

#[test]
fn kitty_and_sixel_images_become_structured_pixels_and_do_not_enter_history() {
    let (mut terminal, _writer, _replies) = terminal(8, 20);
    let kitty = b"\x1b_Ga=T,f=32,s=2,v=1,i=1,c=2,r=1;/wAA/wD/AP8=\x1b\\";
    assert!(terminal.process(kitty).is_empty());
    let images = terminal.ui_snapshot().images;
    assert!(!images.is_empty());
    assert_eq!((images[0].width, images[0].height), (2, 1));
    assert_eq!(&*images[0].rgba, &[255, 0, 0, 255, 0, 255, 0, 255]);
    terminal.process(b"\x1b_Ga=d,d=A\x1b\\");
    assert!(terminal.ui_snapshot().images.is_empty());
    assert!(
        terminal
            .process(b"\x1bPq\"1;1;2;6#1;2;100;0;0!2~\x1b\\")
            .is_empty()
    );
    let images = terminal.ui_snapshot().images;
    assert!(!images.is_empty());
    assert!(
        images
            .iter()
            .all(|image| image.width == 2 && image.height == 6)
    );
}

#[test]
fn retained_terminal_does_not_keep_the_pty_writer_alive() {
    let (mut terminal, writer, replies) = terminal(4, 20);
    drop(writer);
    assert!(
        terminal
            .send_key(&ui::KeyEvent::new(ui::Key::Char('a')))
            .is_err()
    );
    assert!(replies.lock().unwrap().is_empty());
}

#[test]
fn direct_and_compatibility_snapshots_agree_on_blank_cells_spaces_cursor_and_wide_text() {
    let (mut terminal, _writer, _replies) = terminal(4, 20);
    for bytes in [&b""[..], "a 中 z".as_bytes(), b"\x1b[3;8H", b"\x1b[?25l"] {
        terminal.process(bytes);
        assert_eq!(
            terminal.ui_snapshot(),
            crate::snapshot::to_ui_snapshot(&terminal.snapshot())
        );
    }
}

#[test]
fn emoji_variation_selectors_and_combining_text_use_the_same_width_as_ratatui() {
    let (mut terminal, _writer, _replies) = terminal(4, 20);
    let text = "❤️e\u{301}X";
    terminal.process(text.as_bytes());
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cells[0][0].text, "❤️");
    assert!(snapshot.cells[0][0].wide);
    assert!(snapshot.cells[0][1].wide_continuation);
    assert_eq!(snapshot.cells[0][2].text, "e\u{301}");
    assert_eq!(snapshot.cells[0][3].text, "X");
    assert_eq!(
        usize::from(snapshot.cursor_column),
        ratatui::text::Span::raw(text).width()
    );
    assert_eq!(
        terminal.ui_snapshot(),
        crate::snapshot::to_ui_snapshot(&snapshot)
    );
}

#[test]
fn iterm_inline_images_are_decoded_and_download_requests_are_not_host_operations() {
    let (mut terminal, _writer, _replies) = terminal(8, 20);
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGP4z8DwHwQBEPgD/U6VwW8AAAAASUVORK5CYII=";
    let sequence =
        format!("\x1b]1337;File=inline=1;width=2;height=1;preserveAspectRatio=0:{png}\x07");
    for bytes in sequence.as_bytes().chunks(7) {
        assert!(terminal.process(bytes).is_empty());
    }
    let images = terminal.ui_snapshot().images;
    assert!(!images.is_empty());
    assert_eq!((images[0].width, images[0].height), (2, 1));
    assert_eq!(&*images[0].rgba, &[255, 0, 0, 255, 0, 255, 0, 255]);
    terminal.process(format!("\x1b]1337;File=inline=0;name=blocked:{png}\x07").as_bytes());
    assert_eq!(terminal.ui_snapshot().images, images);
}

#[test]
fn centered_iterm_icon_keeps_all_its_pixels_inside_the_tile() {
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let probe = ui::TerminalGraphicsProbe::from_terminal_capabilities(
        ui::EditorGraphicsProtocol::Iterm2,
        4,
        8,
        false,
        false,
    );
    let tile = Rect::new(3, 2, 8, 4);
    let icon = probe
        .picker()
        .unwrap()
        .prepare_rgba(16, 16, [30, 100, 210, 255].repeat(16 * 16), tile)
        .unwrap();
    let mut screen = Terminal::new(TestBackend::new(20, 10)).unwrap();
    screen
        .draw(|frame| icon.render_centered(frame, tile))
        .unwrap();
    let expected = Rect::new(5, 3, 4, 2);
    let packet = screen.backend().buffer()[(expected.x, expected.y)].symbol();

    let (mut terminal, _writer, _replies) = terminal(10, 20);
    for scale in 1..=if cfg!(windows) { 3 } else { 1 } {
        terminal.set_cell_size(4 * scale, 8 * scale);
        terminal.process(b"\x1b[2J\x1b[?25l");
        terminal.process(b"\x1b[?2026h\x1b[4;6H");
        for chunk in packet.as_bytes().chunks(5) {
            terminal.process(chunk);
            assert!(
                !terminal.snapshot().cursor_visible,
                "cursor appeared while drawing an icon"
            );
        }
        assert!(terminal.ui_snapshot().images.is_empty());
        terminal.process(b"\x1b[?2026l");
        assert!(terminal.synchronized.is_none());
        let images = terminal.ui_snapshot().images;
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].area, expected);
        assert_eq!(images[0].source, [0, 0, 16, 16]);

        terminal.process(b"\x1b[2;12H\x1b[?25h");
        let snapshot = terminal.snapshot();
        assert!(snapshot.cursor_visible);
        assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (1, 11));
    }
}

#[test]
fn interrupted_inline_image_releases_the_display_for_the_returning_prompt() {
    let (mut terminal, _writer, _replies) = terminal(4, 20);
    terminal.process(b"\x1b[?25l\x1b[?2026h\x1b[?25h\x1b]1337;File=inline=1:");
    assert!(terminal.synchronized.is_some());

    let mut output = Vec::new();
    crate::session::finish_pending_update(&mut output).unwrap();
    terminal.process(&output);
    terminal.process(b"\x1b[2;1H> \x1b[?25h");
    assert!(terminal.synchronized.is_none());
    let snapshot = terminal.snapshot();
    assert!(snapshot.cursor_visible);
    assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (1, 2));
}

#[test]
fn image_padding_preserves_native_pixels_and_kitty_offsets_after_coalescing() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAABEAAAARCAYAAAA7bUf6AAAAG0lEQVR4nGP4z8Dwn1LMMGrIqCGjhowaQiVDAFqpP932QbKOAAAAAElFTkSuQmCC";
    for (offsets, expected_padding) in [("", [0, 0, 7, 15]), (",X=3,Y=4", [3, 4, 4, 11])] {
        let (mut terminal, _writer, _replies) = terminal(8, 20);
        terminal.process(format!("\x1b_Ga=T,f=100,i=2{offsets};{png}\x1b\\").as_bytes());
        let images = terminal.ui_snapshot().images;
        assert_eq!(images.len(), 1, "continuous cells should encode one image");
        assert_eq!(images[0].source, [0, 0, 17, 17]);
        assert_eq!(images[0].area, ratatui::layout::Rect::new(0, 0, 3, 2));
        assert_eq!(images[0].cell_size, [8, 16]);
        assert_eq!(images[0].padding, expected_padding);
    }
}

#[test]
fn unicode_graphemes_are_independent_of_pty_chunk_boundaries() {
    for (output, columns) in [
        ("e\u{301}X", 20),
        ("❤️X", 20),
        ("中\u{301}X", 20),
        ("👩\u{200d}💻X", 20),
        ("🇨🇳X", 20),
        ("👍🏽X", 20),
        ("ab❤️X", 4),
        ("abc❤️X", 4),
        ("abc中\u{301}X", 4),
        ("\x1b[4h❤️X", 20),
        ("\x1b[4habc❤️X", 4),
    ] {
        let (mut whole, _writer, _replies) = terminal(3, columns);
        whole.process(output.as_bytes());
        let expected = whole.snapshot();
        for split in 0..=output.len() {
            let (mut fragmented, _writer, _replies) = terminal(3, columns);
            fragmented.process(&output.as_bytes()[..split]);
            fragmented.process(&output.as_bytes()[split..]);
            assert_eq!(
                fragmented.snapshot(),
                expected,
                "output {output:?}, split {split}"
            );
        }
        let (mut one_byte, _writer, _replies) = terminal(3, columns);
        for byte in output.as_bytes() {
            one_byte.process(&[*byte]);
        }
        assert_eq!(one_byte.snapshot(), expected, "bytewise output {output:?}");
    }
}

#[test]
fn unicode_combining_marks_keep_the_base_cell_attributes() {
    let (mut terminal, _writer, _replies) = terminal(3, 20);
    terminal.process("\x1b[31me".as_bytes());
    terminal.process("\x1b[34m\u{301}X".as_bytes());
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cells[0][0].text, "e\u{301}");
    assert_eq!(
        snapshot.cells[0][0].foreground,
        crate::snapshot::TerminalColor::Indexed(1)
    );
    assert_eq!(snapshot.cells[0][1].text, "X");
    assert_eq!(
        snapshot.cells[0][1].foreground,
        crate::snapshot::TerminalColor::Indexed(4)
    );
}

#[test]
fn unicode_width_expansion_wraps_cleanly_at_the_right_margin() {
    let (mut terminal, _writer, _replies) = terminal(3, 4);
    terminal.process("abc❤".as_bytes());
    terminal.process("\u{fe0f}X".as_bytes());
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.cells[0][3].text, " ");
    assert!(!snapshot.cells[0][3].wide);
    assert_eq!(snapshot.cells[1][0].text, "❤️");
    assert!(snapshot.cells[1][0].wide);
    assert!(snapshot.cells[1][1].wide_continuation);
    assert_eq!(snapshot.cells[1][2].text, "X");
    assert_eq!((snapshot.cursor_row, snapshot.cursor_column), (1, 3));
}

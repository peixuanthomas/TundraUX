use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use workspace_protocol::transport::Framed;
use workspace_protocol::{
    AppStartupTimings, Color, Cursor, CursorShape, Heading, Hello, Image, ImageRows, ImageScroll,
    LayoutGeneration, MIN_CONTENT_SIZE, ProcessGeneration, Rect, RunId, ServiceError, ServiceReply,
    SessionId, Size, WindowFrame, WorkerId, WorkerRole, WorkerToSupervisor,
};

type AppToShell = workspace_protocol::AppToShell<(), ()>;
type ShellToApp = workspace_protocol::ShellToApp<()>;
type WindowInit = workspace_protocol::WindowInit<()>;

#[test]
fn media_round_trips_and_rejects_invalid_bounds_or_incomplete_images() {
    let mut frame = WindowFrame::new(LayoutGeneration(1), MIN_CONTENT_SIZE);
    frame.media = Some(workspace_protocol::JpegFrame {
        area: Rect {
            x: 1,
            y: 1,
            width: 40,
            height: 10,
        },
        jpeg: Arc::from([0xff, 0xd8, 0xff, 0xff, 0xd9]),
    });
    frame.validate().unwrap();
    let bytes = serde_json::to_vec(&frame).unwrap();
    let restored: WindowFrame = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(restored.media, frame.media);
    frame.media.as_mut().unwrap().area.x = u16::MAX;
    assert!(frame.validate().is_err());
    frame.media.as_mut().unwrap().area.x = 1;
    frame.media.as_mut().unwrap().jpeg = Arc::from([0xff, 0xd8, 0xff]);
    assert!(frame.validate().is_err());
}

#[test]
fn the_explicit_debug_panic_is_a_distinct_reliable_control_message() {
    let message = AppToShell::ShellAction(workspace_protocol::ShellAction::DebugPanicRequested);
    let bytes = serde_json::to_vec(&message).unwrap();
    assert_eq!(
        serde_json::from_slice::<AppToShell>(&bytes).unwrap(),
        message
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        serde_json::json!({"shell_action": "debug_panic_requested"})
    );
    assert_eq!(workspace_protocol::WATCHDOG_PROTOCOL_VERSION, 1);
}

#[test]
fn initialization_tracks_the_latest_viewport_before_session_construction() {
    let mut init = WindowInit {
        launch: (),
        profile: None,
        language: None,
        size: MIN_CONTENT_SIZE,
        layout: LayoutGeneration(1),
        focused: false,
        image_cell_size: None,
        inline_jpeg: false,
        text_sizing: false,
        ansi_colors: true,
    };
    init.update_viewport(&ShellToApp::Viewport {
        layout: LayoutGeneration(3),
        size: Some(Size::new(215, 35)),
        visible: true,
        focused: true,
    });
    init.update_viewport(&ShellToApp::Viewport {
        layout: LayoutGeneration(2),
        size: Some(MIN_CONTENT_SIZE),
        visible: true,
        focused: false,
    });
    assert_eq!(init.layout, LayoutGeneration(3));
    assert_eq!(init.size, Size::new(215, 35));
    assert!(init.focused);
    init.update_viewport(&ShellToApp::Viewport {
        layout: LayoutGeneration(3),
        size: None,
        visible: false,
        focused: false,
    });
    assert_eq!(init.size, Size::new(215, 35));
    assert!(!init.focused);
    assert!(init.ansi_colors);
}

#[test]
fn initialization_shares_language_data_without_changing_its_json_object() {
    use std::sync::Arc;
    let language = serde_json::json!({
        "snapshot": { "code": "en-US", "generation": 3, "current": [], "english": ["ok = OK"] },
        "catalog": { "options": [] }
    });
    let init = WindowInit {
        launch: (),
        profile: None,
        language: Some(Arc::new(language.clone())),
        size: MIN_CONTENT_SIZE,
        layout: LayoutGeneration(1),
        focused: true,
        image_cell_size: None,
        inline_jpeg: false,
        text_sizing: false,
        ansi_colors: true,
    };
    assert!(Arc::ptr_eq(
        init.language.as_ref().unwrap(),
        init.clone().language.as_ref().unwrap()
    ));
    let wire = serde_json::to_value(ShellToApp::Init(init)).unwrap();
    assert_eq!(wire["init"]["language"], language);
    assert_eq!(wire["init"]["ansi_colors"], true);
    for field in ["text_sizing", "ansi_colors"] {
        let mut incomplete = wire.clone();
        incomplete["init"].as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<ShellToApp>(incomplete).is_err(),
            "{field}"
        );
    }
    let ShellToApp::Init(received) = serde_json::from_value(wire).unwrap() else {
        panic!("initialization expected");
    };
    assert!(received.ansi_colors);
    let received = Arc::try_unwrap(received.language.unwrap()).unwrap();
    assert_eq!(received, language);
}

#[test]
fn handshake_preserves_full_run_and_worker_identity() {
    let run = RunId(u128::MAX);
    let worker = WorkerId {
        run,
        role: WorkerRole::App(SessionId(17)),
        generation: ProcessGeneration(3),
    };
    let message = WorkerToSupervisor::Hello(Hello::new(worker));
    let json = serde_json::to_string(&message).unwrap();
    assert!(json.contains("\"ffffffffffffffffffffffffffffffff\""));
    assert_eq!(
        serde_json::from_str::<WorkerToSupervisor>(&json).unwrap(),
        message
    );
    assert_eq!(run.to_string().parse::<RunId>().unwrap(), run);
    assert!("+8".parse::<RunId>().is_err());
    assert_eq!("17".parse::<SessionId>().unwrap(), SessionId(17));
}

#[test]
fn frame_round_trips_styled_text_cursor_and_pixels() {
    let mut frame = WindowFrame::new(LayoutGeneration(15), MIN_CONTENT_SIZE);
    let cells = Arc::make_mut(&mut frame.cells);
    cells[0].symbol = "中".into();
    cells[0].foreground = Color::Rgb(80, 160, 242);
    cells[0].background = Color::Indexed(8);
    cells[1].skip = true;
    cells[2].symbol = "e\u{301}".into();
    frame.cursor = Some(Cursor {
        x: 3,
        y: 0,
        shape: CursorShape::SteadyBar,
    });
    frame.images.push(Image {
        image_id: 1,
        preview_id: Some(9),
        rows: Some(ImageRows { first: 0, total: 1 }),
        width: 4097,
        height: 1,
        rgba: [0, 128, 168, 255].repeat(4097).into(),
        source: [0, 0, 1, 1],
        padding: [0; 4],
        cell_size: [1, 1],
        area: Rect {
            x: 0,
            y: 1,
            width: 1,
            height: 1,
        },
        visible: vec![Rect {
            x: 0,
            y: 1,
            width: 1,
            height: 1,
        }],
        z_index: 0,
    });
    frame.headings.push(Heading {
        area: Rect {
            x: 4,
            y: 2,
            width: 10,
            height: 2,
        },
        text: "标题".into(),
        level: 1,
        foreground: Color::Indexed(3),
    });
    frame.image_scroll = Some(ImageScroll {
        top: 1,
        height: 3,
        first_line: 99,
    });
    frame.validate().unwrap();
    let mut legacy = serde_json::to_value(&frame.images[0]).unwrap();
    legacy.as_object_mut().unwrap().remove("preview_id");
    legacy.as_object_mut().unwrap().remove("rows");
    let expected = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        &frame.images[0].rgba,
    );
    assert_eq!(legacy["rgba"], expected);
    let decoded: Image = serde_json::from_value(legacy).unwrap();
    assert_eq!(decoded.preview_id, None);
    assert_eq!(decoded.rows, None);
    assert_eq!(decoded.rgba, frame.images[0].rgba);
    let message = AppToShell::Frame(frame);
    let bytes = serde_json::to_vec(&message).unwrap();
    assert_eq!(
        serde_json::from_slice::<AppToShell>(&bytes).unwrap(),
        message
    );
}

#[test]
fn startup_timings_round_trip_and_are_omitted_from_normal_frames() {
    let mut frame = WindowFrame::new(LayoutGeneration(1), Size::new(1, 1));
    let normal = serde_json::to_value(&frame).unwrap();
    assert!(normal.get("startup_timings").is_none());
    assert_eq!(
        serde_json::from_value::<WindowFrame>(normal).unwrap(),
        frame
    );

    frame.startup_timings = Some(AppStartupTimings {
        services_setup_us: 1,
        resources_us: 2,
        session_init_us: 3,
        session_build_us: 8,
        language_load_us: 9,
        launch_activate_us: 10,
        session_sync_us: 4,
        first_frame_ready_us: 5,
        first_poll_us: 6,
        first_draw_us: 7,
    });
    let message = AppToShell::Frame(frame);
    assert_eq!(
        serde_json::from_value::<AppToShell>(serde_json::to_value(&message).unwrap()).unwrap(),
        message
    );
}

#[test]
fn frame_rejects_terminal_control_symbols_and_invalid_geometry() {
    let mut frame = WindowFrame::new(LayoutGeneration(1), Size::new(2, 1));
    Arc::make_mut(&mut frame.cells)[0].symbol = "\x1b[1A".into();
    assert_eq!(
        frame.validate().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    Arc::make_mut(&mut frame.cells)[0].symbol = "a".into();
    frame.cursor = Some(Cursor {
        x: 2,
        y: 0,
        shape: CursorShape::Default,
    });
    assert_eq!(
        frame.validate().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    frame.cursor = None;
    Arc::make_mut(&mut frame.cells).pop();
    assert_eq!(
        frame.validate().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}

#[test]
fn repeated_color_cells_compress_before_transport() {
    let mut frame = WindowFrame::new(LayoutGeneration(1), Size::new(120, 34));
    for (position, cell) in Arc::make_mut(&mut frame.cells).iter_mut().enumerate() {
        cell.symbol = char::from(b'a' + (position % 26) as u8).to_string().into();
        cell.foreground = Color::Rgb(130, 184, 211);
        cell.background = Color::Rgb(19, 39, 48);
        cell.modifiers = 1;
    }
    let original_size = serde_json::to_vec(&frame.cells).unwrap().len();
    let bytes = serde_json::to_vec(&frame).unwrap();
    assert!(
        bytes.len() < original_size / 20,
        "{} of {original_size} bytes",
        bytes.len()
    );
    assert_eq!(
        serde_json::from_slice::<WindowFrame>(&bytes).unwrap(),
        frame
    );
}

#[test]
fn frame_rejects_corrupted_compressed_cells() {
    let frame = WindowFrame::new(LayoutGeneration(1), Size::new(1, 1));
    let mut json = serde_json::to_value(frame).unwrap();
    let mut compressed = STANDARD.decode(json["cells"].as_str().unwrap()).unwrap();
    let checksum = compressed.len() - 8;
    compressed[checksum] ^= 1;
    json["cells"] = STANDARD.encode(compressed).into();
    assert!(serde_json::from_value::<WindowFrame>(json).is_err());
}

#[test]
fn shared_operations_preserve_native_paths_and_errors() {
    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct Paths(#[serde(with = "workspace_protocol::native_paths")] Vec<PathBuf>);

    #[cfg(unix)]
    let path = {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(vec![b'/', b'a', 0xff, b'b'])
    };
    #[cfg(windows)]
    let path = {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[b'a' as u16, 0xd800, b'b' as u16])
    };
    let paths = Paths(vec![PathBuf::from(path), PathBuf::from("目录")]);
    let bytes = serde_json::to_vec(&paths).unwrap();
    assert_eq!(serde_json::from_slice::<Paths>(&bytes).unwrap(), paths);
    let reply = ServiceReply {
        id: 22,
        result: Err(ServiceError::OperationFailed {
            message: serde_json::json!({"key": "app-explorer-undo-changed"}),
        }),
    };
    let bytes = serde_json::to_vec(&reply).unwrap();
    assert_eq!(
        serde_json::from_slice::<ServiceReply>(&bytes).unwrap(),
        reply
    );
}

#[test]
fn framing_preserves_split_headers_bodies_and_final_message_before_eof() {
    let wire = [0, 0, 0, 3, b'"', b'z', b'"', 0, 0, 0, 2, b'4', b'2'];
    let input = VecDeque::from([
        Some(wire[..2].to_vec()),
        None,
        Some(wire[2..5].to_vec()),
        None,
        Some(wire[5..].to_vec()),
        Some(Vec::new()),
    ]);
    let mut stream = Framed::new(
        ScriptedIo {
            input,
            output: Vec::new(),
            blocked_writes: 0,
        },
        20,
    );
    assert!(stream.poll::<serde_json::Value>().unwrap().is_empty());
    assert!(stream.poll::<serde_json::Value>().unwrap().is_empty());
    assert_eq!(
        stream.poll::<serde_json::Value>().unwrap(),
        [serde_json::json!("z"), serde_json::json!(42)]
    );
    assert_eq!(
        stream.poll::<serde_json::Value>().unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
}

#[test]
fn framing_bounds_the_write_queue_and_recovers_after_drain() {
    let mut stream = Framed::new(
        ScriptedIo {
            blocked_writes: 1,
            ..Default::default()
        },
        8,
    );
    assert_eq!(
        stream.queue(&"1234567").unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert!(!stream.pending_write());
    stream.queue(&"123456").unwrap();
    assert!(stream.pending_write());
    assert_eq!(
        stream.queue(&"next").unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    assert!(stream.poll::<String>().unwrap().is_empty());
    assert!(!stream.pending_write());
    stream.queue(&"next").unwrap();
    assert!(!stream.pending_write());
    stream.poll::<String>().unwrap();
    assert!(!stream.pending_write());
}

#[test]
fn framing_rejects_oversized_and_truncated_messages() {
    let stream = ScriptedIo {
        input: VecDeque::from([Some(vec![0, 0, 0, 21])]),
        output: Vec::new(),
        blocked_writes: 0,
    };
    assert_eq!(
        Framed::new(stream, 20).poll::<String>().unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    let stream = ScriptedIo {
        input: VecDeque::from([Some(vec![0, 0, 0, 3, b'"']), Some(Vec::new())]),
        output: Vec::new(),
        blocked_writes: 0,
    };
    assert_eq!(
        Framed::new(stream, 20).poll::<String>().unwrap_err().kind(),
        io::ErrorKind::UnexpectedEof
    );
}

#[derive(Default)]
struct ScriptedIo {
    input: VecDeque<Option<Vec<u8>>>,
    output: Vec<u8>,
    blocked_writes: usize,
}

impl Read for ScriptedIo {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(Some(bytes)) = self.input.pop_front() else {
            return Err(io::ErrorKind::WouldBlock.into());
        };
        buf[..bytes.len()].copy_from_slice(&bytes);
        Ok(bytes.len())
    }
}

impl Write for ScriptedIo {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.blocked_writes != 0 {
            self.blocked_writes -= 1;
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let size = bytes.len().min(3);
        self.output.extend_from_slice(&bytes[..size]);
        Ok(size)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn window_frame_requires_explicit_input_and_animation_state() {
    let mut frame = workspace_protocol::WindowFrame::new(
        workspace_protocol::LayoutGeneration(1),
        workspace_protocol::Size::new(2, 2),
    );
    frame.ctrl_w_passthrough = true;
    let encoded = serde_json::to_value(&frame).unwrap();
    let decoded: WindowFrame = serde_json::from_value(encoded.clone()).unwrap();
    assert!(decoded.ctrl_w_passthrough);
    for field in [
        "confirmed_input_fence",
        "page",
        "animation_running",
        "keyboard_available",
        "status",
        "ctrl_w_passthrough",
    ] {
        let mut incomplete = encoded.clone();
        incomplete.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<WindowFrame>(incomplete).is_err(),
            "{field}"
        );
    }
}

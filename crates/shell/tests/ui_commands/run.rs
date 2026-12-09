use super::*;
use std::io::Write;
use std::process::{Command, Stdio};

fn script_command(fixture: &Fixture, script: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tundra-shell"));
    command
        .current_dir(&fixture.root)
        .args(["ui", "run", script])
        .env("XDG_CACHE_HOME", &fixture.root)
        .env("XDG_CONFIG_HOME", fixture.root.join("config"))
        .env("XDG_DATA_HOME", fixture.root.join("data"))
        .env("XDG_STATE_HOME", fixture.root.join("logs"))
        .env("XDG_RUNTIME_DIR", &fixture.root);
    command
}

#[test]
fn reports_missing_python_on_stderr() {
    let fixture = Fixture::new();
    std::fs::create_dir(&fixture.root).unwrap();
    let output = script_command(&fixture, "flow.py")
        .env("PATH", fixture.root.join("empty-path"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("Python 3")
    );
}

#[test]
#[cfg_attr(
    not(feature = "native-tests"),
    ignore = "requires local IPC and Python 3"
)]
fn runs_python_with_bound_snapshots_normal_streams_and_no_replayed_input() {
    let fixture = Fixture::new();
    let server = MockServer::start(
        &fixture.root.join("TundraUX/shell-control"),
        |info, _, count| match count {
            11 => Some(Response::failure("stale_snapshot", "changed")),
            13 => None,
            14 => Some(Response::closed()),
            _ => {
                let mut frame = snapshot(info, count as u64);
                let mut node = Node::new(
                    "save",
                    "button",
                    "Save",
                    Rect {
                        x: 2,
                        y: 3,
                        width: 8,
                        height: 1,
                    },
                );
                node.actionable = count != 9;
                frame.nodes.push(node);
                Some(Response::success(frame))
            }
        },
    );
    let script = "flows/with spaces.py";
    std::fs::create_dir(fixture.root.join("flows")).unwrap();
    std::fs::write(fixture.root.join("flows/sibling.py"), "label = 'worked'\n").unwrap();
    std::fs::write(
        fixture.root.join(script),
        r#"import sys
from sibling import label
from tundra_ui import ui, UIError

assert __name__ == "__main__"
assert sys.argv == ["flows/with spaces.py", "--session", "with spaces", "--", "", "😀"]
frame = ui.current
assert ui.session == frame.session
assert frame.number == 1 and frame.rows == frame.lines == ["example"]
assert frame.nodes[0].id == "save"
assert frame.nodes[0].rect.x == 2 and frame.nodes[0].rect.height == 1
assert ui.wake().number == 2
assert ui.click(id="save", button="right", double=True, snapshot=42).number == 3
assert ui.move(x=12, y=5).number == 4
assert ui.drag(from_id="save", to_x=1, to_y=0, duration=25, button="middle").number == 5
assert ui.scroll(x=1, y=0, direction="down", count=3).number == 6
assert ui.key("-", modifiers=("ctrl", "shift"), phase="repeat").number == 7
assert ui.text(sys.stdin.buffer.read().decode("utf-8")).number == 8
assert ui.wait(id="save", timeout=2000).number == 10
try:
    ui.click(x=40, y=12)
except UIError as error:
    assert error.code == "stale_snapshot" and error.message == "changed"
    assert ui.current.number == 10
else:
    raise AssertionError("expected stale snapshot")
assert ui.snapshot(snapshot=7).number == 12
try:
    ui.key("tab", timeout=120)
except UIError as error:
    assert error.code == "timeout"
    assert ui.current.number == 12
else:
    raise AssertionError("expected input timeout")
session = ui.session
assert ui.key("enter") is None and ui.current is None and ui.session == session
print(label)
print("from stderr", file=sys.stderr)
sys.exit(37)
"#,
    )
    .unwrap();
    let input = "--leading dash, 中文 and 😀\r\n".repeat(2000);
    let mut child = script_command(&fixture, script)
        .args(["--", "--session", "with spaces", "--", "", "😀"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(37),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"worked\n");
    assert_eq!(output.stderr, b"from stderr\n");

    let requests = server.requests.try_iter().collect::<Vec<_>>();
    let id = || Target::Id { id: "save".into() };
    let position = |x, y| Target::Position { x, y };
    let expected = [
        (None, Action::Snapshot),
        (Some(1), Action::Wake),
        (
            Some(42),
            Action::Click {
                target: id(),
                button: Button::Right,
                double: true,
            },
        ),
        (
            Some(3),
            Action::Move {
                target: position(12, 5),
            },
        ),
        (
            Some(4),
            Action::Drag {
                from: id(),
                to: position(1, 0),
                duration_ms: 25,
                button: Button::Middle,
            },
        ),
        (
            Some(5),
            Action::Scroll {
                target: position(1, 0),
                direction: "down".into(),
                count: 3,
            },
        ),
        (
            Some(6),
            Action::Key {
                key: "-".into(),
                modifiers: vec!["ctrl".into(), "shift".into()],
                phase: Phase::Repeat,
            },
        ),
        (Some(7), Action::Text { text: input }),
        (None, Action::Snapshot),
        (None, Action::Snapshot),
        (
            Some(10),
            Action::Click {
                target: position(40, 12),
                button: Button::Left,
                double: false,
            },
        ),
        (Some(7), Action::Snapshot),
        (
            Some(12),
            Action::Key {
                key: "tab".into(),
                modifiers: vec![],
                phase: Phase::Press,
            },
        ),
        (
            Some(12),
            Action::Key {
                key: "enter".into(),
                modifiers: vec![],
                phase: Phase::Press,
            },
        ),
    ];
    assert_eq!(requests.len(), expected.len());
    for (request, (number, action)) in requests.into_iter().zip(expected) {
        assert_eq!(request.snapshot, number);
        assert_eq!(request.action, action);
    }
    for directory in ["config", "data", "logs"] {
        assert!(!fixture.root.join(directory).exists());
    }
}

#[test]
#[cfg_attr(
    not(feature = "native-tests"),
    ignore = "requires local IPC and Python 3"
)]
fn requires_a_session_before_running_and_reports_python_source_errors() {
    let fixture = Fixture::new();
    let script = "flow.py";
    std::fs::create_dir(&fixture.root).unwrap();
    std::fs::write(
        fixture.root.join(script),
        "from tundra_ui import ui\nassert ui.snapshot().session == ui.session\nraise RuntimeError('script marker')\n",
    )
    .unwrap();
    let directory = fixture.root.join("TundraUX/shell-control");
    let start_session = || {
        MockServer::start(&directory, |info, _, count| {
            Some(Response::success(snapshot(info, count as u64)))
        })
    };
    let output = script_command(&fixture, script).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("no_session:")
    );
    let first = start_session();
    let second = start_session();
    let output = script_command(&fixture, script).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("session_required:")
    );
    assert_eq!(first.requests.try_iter().count(), 0);
    assert_eq!(second.requests.try_iter().count(), 0);

    let output = script_command(&fixture, script)
        .args(["--session", &second.info.session])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("flow.py\", line 3,"), "{stderr}");
    assert!(stderr.contains("RuntimeError: script marker"), "{stderr}");
    assert_eq!(first.requests.try_iter().count(), 0);
    assert_eq!(second.requests.try_iter().count(), 2);
}

use std::path::PathBuf;
use std::time::{Duration, Instant};
use vim_runtime::{BufferInput, SaveResult, VimConfig, VimHost, VimPoll};
use watchdog::{AppCriticality, AppDescriptor, AppId, WatchdogConfig, WatchdogRuntime};

fn until(host: &mut VimHost, predicate: impl Fn(&VimPoll) -> bool) -> VimPoll {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut saves = Vec::new();
    let mut line_changes =
        std::collections::BTreeMap::<u32, Vec<vim_runtime::VimLineChange>>::new();
    loop {
        let mut poll = host.poll().expect("poll real Vim");
        saves.append(&mut poll.save_requests);
        poll.save_requests = saves.clone();
        for buffer in &mut std::sync::Arc::make_mut(&mut poll.state).buffers {
            let changes = line_changes.entry(buffer.number).or_default();
            changes.extend(buffer.line_changes.iter().cloned());
            buffer.line_changes = changes.clone();
        }
        if predicate(&poll) {
            return poll;
        }
        assert!(
            Instant::now() < deadline,
            "Vim did not reach expected state: {:?}\ncontrols: {:?}\n{}",
            poll.state,
            poll.terminal.controls,
            poll.terminal
                .cells
                .chunks(usize::from(poll.terminal.columns))
                .map(|row| row
                    .iter()
                    .map(|cell| cell.symbol.as_str())
                    .collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn export(host: &mut VimHost) -> VimPoll {
    let command = host.request_export().unwrap();
    until(host, |poll| poll.state.last_command >= command)
}

fn buffer_text(poll: &VimPoll, host_id: u64) -> &str {
    &poll
        .state
        .buffers
        .iter()
        .find(|buffer| buffer.host_id == Some(host_id))
        .unwrap()
        .text
}

#[test]
#[ignore = "requires a full bundled Vim and PTY/loopback access"]
fn real_vim_reports_live_editing_windows() {
    use ratatui::layout::Rect;
    use terminal_types::{MouseButton, MouseEvent};

    let root = tempfile::tempdir().unwrap();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        root.path().join("reports"),
        root.path().join("fallback"),
        root.path().join("data"),
        "vim-runtime-controls-test",
        env!("CARGO_PKG_VERSION"),
    ))
    .unwrap();
    let app = process
        .register_app(AppDescriptor::new(
            AppId::from_static("vim-runtime-controls-test"),
            "Vim controls test",
            env!("CARGO_PKG_VERSION"),
            AppCriticality::Optional,
        ))
        .unwrap();
    let tasks = app.task_group("vim");
    let program = std::env::var_os("TUNDRA_TEST_VIM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/vim/vim")
        });
    let mut config = VimConfig::new(&program);
    config.runtime_path = Some(program.parent().unwrap().join("runtime"));
    config.user_config = false;
    let mut input = BufferInput::new(10, "first window\n".repeat(24));
    input.path = Some(root.path().join("first-中文.txt"));
    config.initial_buffers.push(input);
    let mut host = VimHost::spawn(config, &tasks).unwrap();

    let one = until(&mut host, |poll| {
        poll.terminal.controls.len() == 1 && poll.terminal.controls[0].name == "first-中文.txt"
    });
    let original = &one.terminal.controls[0];
    assert!(original.id.starts_with("vim-window-"));
    assert_eq!(original.role, "editor");
    assert_eq!(original.rect, Rect::new(0, 0, 108, 18));
    assert!(original.focused && original.enabled && !original.sensitive);

    if cfg!(unix) {
        let focused = |poll: &VimPoll, actionable| {
            poll.terminal.controls.first().is_some_and(|control| {
                control.id == original.id && control.focused && control.actionable == actionable
            })
        };
        for (keys, finish, column, row) in [
            (":silent !true\r3G", None, 0, 2),
            (":silent !true\r5", Some("G"), 0, 4),
            (":silent !true\rf", Some("w"), 6, 4),
        ] {
            host.send_bytes(keys.as_bytes()).unwrap();
            if let Some(rest) = finish {
                until(&mut host, |poll| focused(poll, false));
                host.send_bytes(rest.as_bytes()).unwrap();
            }
            until(&mut host, |poll| {
                focused(poll, true)
                    && poll
                        .terminal
                        .cell(column, row)
                        .is_some_and(|cell| cell.cursor)
            });
        }
    }

    host.send_bytes(b":rightbelow vnew second.txt\r").unwrap();
    let split = until(&mut host, |poll| {
        poll.terminal.controls.len() == 2
            && poll.terminal.controls[1].name == "second.txt"
            && poll.terminal.controls[1].focused
    });
    let (left, right) = (&split.terminal.controls[0], &split.terminal.controls[1]);
    assert_eq!(left.id, original.id);
    assert!(!left.focused);
    assert_eq!(left.rect, Rect::new(0, 0, 53, 18));
    assert_eq!(right.rect, Rect::new(54, 0, 54, 18));

    if cfg!(unix) {
        let target = left.rect;
        let (x, y) = (target.x + target.width / 2, target.y + target.height / 2);
        let ready = until(&mut host, |poll| poll.terminal.mouse_reporting);
        assert!(ready.terminal.controls[0].actionable);
        assert!(
            host.send_mouse(
                &MouseEvent::down(x, y, MouseButton::Left),
                Rect::new(0, 0, 108, 20)
            )
            .unwrap()
        );
        assert!(
            host.send_mouse(
                &MouseEvent::up(x, y, MouseButton::Left),
                Rect::new(0, 0, 108, 20)
            )
            .unwrap()
        );
    } else {
        host.send_bytes(b"\x17h").unwrap();
    }
    until(&mut host, |poll| {
        poll.terminal
            .controls
            .first()
            .is_some_and(|control| control.focused)
    });

    host.send_bytes(b"\x17K").unwrap();
    let moved = until(&mut host, |poll| {
        poll.terminal.controls.len() == 2 && poll.terminal.controls[0].rect.width == 108
    });
    assert_eq!(moved.terminal.controls[0].id, original.id);
    assert_eq!(moved.terminal.controls[1].id, right.id);
    assert!(moved.terminal.controls[1].rect.y >= moved.terminal.controls[0].rect.bottom());

    host.send_bytes(b":set mouse=\r").unwrap();
    until(&mut host, |poll| {
        poll.terminal.controls.len() == 2
            && poll
                .terminal
                .controls
                .iter()
                .all(|control| !control.actionable)
    });
    host.send_bytes(b":set mouse=a\r").unwrap();
    until(&mut host, |poll| {
        poll.terminal.controls.len() == 2
            && poll
                .terminal
                .controls
                .iter()
                .all(|control| control.actionable)
    });

    host.send_bytes(b":let g:test_popup = popup_create('overlay', {'line': 2, 'col': 1})\r")
        .unwrap();
    until(&mut host, |poll| {
        poll.terminal.controls.len() == 2
            && !poll.terminal.controls[0].actionable
            && poll.terminal.controls[1].actionable
    });
    host.send_bytes(b":call popup_close(g:test_popup)\r:tabnew third.txt\r")
        .unwrap();
    let new_tab = until(&mut host, |poll| {
        poll.terminal.controls.len() == 1 && poll.terminal.controls[0].name == "third.txt"
    });
    assert_eq!(new_tab.terminal.controls[0].rect, Rect::new(0, 1, 108, 17));
    assert!(new_tab.terminal.controls[0].focused);

    host.resize(124, 36).unwrap();
    let resized = until(&mut host, |poll| {
        poll.terminal
            .controls
            .first()
            .is_some_and(|control| control.rect.width == 124)
    });
    assert_eq!(
        resized.terminal.controls[0].id,
        new_tab.terminal.controls[0].id
    );
    assert_eq!(resized.terminal.controls[0].rect, Rect::new(0, 1, 124, 33));
    host.send_bytes(b"gT").unwrap();
    until(&mut host, |poll| {
        poll.terminal.controls.len() == 2
            && poll.terminal.controls[0].id == original.id
            && poll.terminal.controls[1].id == right.id
    });
    host.send_bytes(b":close\r").unwrap();
    until(&mut host, |poll| {
        poll.terminal.controls.len() == 1 && poll.terminal.controls[0].id == right.id
    });

    host.request_close(true).unwrap();
    let exited = until(&mut host, |poll| poll.exit.is_some());
    assert!(exited.exit.unwrap().success);
    assert!(exited.terminal.controls.is_empty());
    drop(host);
    drop(tasks);
    runtime.shutdown().unwrap();
}

#[test]
#[ignore = "requires a full bundled Vim and PTY/loopback access"]
fn real_vim_owns_buffers_undo_and_acknowledged_writes() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        root.path().join("reports"),
        root.path().join("fallback"),
        root.path().join("data"),
        "vim-runtime-test",
        env!("CARGO_PKG_VERSION"),
    ))
    .unwrap();
    let app = process
        .register_app(AppDescriptor::new(
            AppId::from_static("vim-runtime-test"),
            "Vim runtime test",
            env!("CARGO_PKG_VERSION"),
            AppCriticality::Optional,
        ))
        .unwrap();
    let tasks = app.task_group("vim");
    let program = std::env::var_os("TUNDRA_TEST_VIM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/vim/vim")
        });
    let mut config = VimConfig::new(&program);
    config.runtime_path = Some(program.parent().unwrap().join("runtime"));
    config.user_config = false;
    let path = root.path().join("unsaved.txt");
    let mut input = BufferInput::new(10, "alpha beta gamma\nsecond line\nthird line\n");
    input.path = Some(path.clone());
    config.initial_buffers.push(input.clone());
    let mut host = VimHost::spawn(config, &tasks).unwrap();
    until(&mut host, |poll| {
        poll.state.ready && poll.state.last_command >= 1
    });

    host.send_key(&terminal_types::KeyEvent::with_modifiers(
        terminal_types::Key::Char('v'),
        terminal_types::KeyModifiers::CTRL,
    ))
    .unwrap();
    until(&mut host, |poll| poll.state.mode == "\u{16}");
    host.send_key(&terminal_types::KeyEvent::with_modifiers(
        terminal_types::Key::Char('c'),
        terminal_types::KeyModifiers::CTRL,
    ))
    .unwrap();
    until(&mut host, |poll| poll.state.mode == "n");

    let before_ping = until(&mut host, |poll| poll.state.mode == "n");
    host.request_ping(u64::MAX).unwrap();
    let ping = until(&mut host, |poll| poll.ping_ids.contains(&u64::MAX));
    assert_eq!(ping.ping_ids, [u64::MAX]);
    assert_eq!(ping.state.last_command, before_ping.state.last_command);
    assert_eq!(ping.state.active_buffer, before_ping.state.active_buffer);
    assert_eq!(buffer_text(&ping, 10), input.text);
    assert!(ping.save_requests.is_empty());
    assert!(host.poll().unwrap().ping_ids.is_empty());

    host.send_bytes(b"u").unwrap();
    assert_eq!(
        buffer_text(&export(&mut host), 10),
        input.text,
        "import must not create a user undo entry"
    );
    host.send_bytes(b"gg0$x").unwrap();
    until(&mut host, |poll| {
        buffer_text(poll, 10) == "alpha beta gamm\nsecond line\nthird line\n"
    });
    host.send_bytes(b"u").unwrap();
    until(&mut host, |poll| buffer_text(poll, 10) == input.text);

    host.send_bytes(b"gg0i123\x1b").unwrap();
    until(&mut host, |poll| {
        poll.state.mode == "n" && buffer_text(poll, 10).starts_with("123alpha")
    });
    let other = host.open_buffer(BufferInput::new(20, "other\n")).unwrap();
    until(&mut host, |poll| poll.state.last_command >= other);
    let activate = host.activate_buffer(10).unwrap();
    until(&mut host, |poll| poll.state.last_command >= activate);
    host.send_bytes(b"u").unwrap();
    until(&mut host, |poll| buffer_text(poll, 10) == input.text);
    host.send_bytes(b"\x12").unwrap();
    until(&mut host, |poll| {
        buffer_text(poll, 10).starts_with("123alpha")
    });

    host.send_bytes(b":w\r").unwrap();
    let save = until(&mut host, |poll| !poll.save_requests.is_empty())
        .save_requests
        .remove(0);
    assert!(save.text.starts_with("123alpha"));
    assert!(
        !path.exists(),
        "Vim must not write the destination before host approval"
    );
    host.respond_save(save.id, Err("denied by test".into()))
        .unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let failed = export(&mut host);
    assert!(
        failed
            .state
            .buffers
            .iter()
            .find(|b| b.host_id == Some(10))
            .unwrap()
            .modified
    );
    assert!(failed.exit.is_none());
    host.send_bytes(b"\r:wq\r").unwrap();
    let save = until(&mut host, |poll| !poll.save_requests.is_empty())
        .save_requests
        .remove(0);
    std::fs::write(&path, &save.text).unwrap();
    host.respond_save(save.id, Ok(SaveResult { path: path.clone() }))
        .unwrap();
    let exited = until(&mut host, |poll| poll.exit.is_some());
    assert!(exited.exit.unwrap().success);
    assert!(exited.state.exiting);
    assert!(!exited.state.discard_modified_on_exit);
    assert!(
        std::fs::read_to_string(path)
            .unwrap()
            .starts_with("123alpha")
    );
    drop(host);
    drop(tasks);
    runtime.shutdown().unwrap();
}

#[test]
#[ignore = "requires a full bundled Vim and PTY/loopback access"]
fn real_vim_preserves_encoded_bytes_write_policies_and_forced_discard() {
    let root = tempfile::tempdir().unwrap();
    let (runtime, process) = WatchdogRuntime::start_isolated(WatchdogConfig::new(
        root.path().join("reports"),
        root.path().join("fallback"),
        root.path().join("data"),
        "vim-runtime-byte-test",
        env!("CARGO_PKG_VERSION"),
    ))
    .unwrap();
    let app = process
        .register_app(AppDescriptor::new(
            AppId::from_static("vim-runtime-byte-test"),
            "Vim byte test",
            env!("CARGO_PKG_VERSION"),
            AppCriticality::Optional,
        ))
        .unwrap();
    let tasks = app.task_group("vim");
    let program = std::env::var_os("TUNDRA_TEST_VIM")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/vim/vim")
        });
    let mut config = VimConfig::new(&program);
    config.runtime_path = Some(program.parent().unwrap().join("runtime"));
    config.user_config = false;
    let path = root.path().join("encoded.txt");
    let mut input = BufferInput::new(30, "中文\r\n🙂\r\n");
    input.path = Some(path.clone());
    input.encoding = "utf-16le".into();
    input.line_ending = vim_runtime::LineEnding::Dos;
    input.bom = true;
    input.protected = true;
    input.modified = true;
    config.initial_buffers.push(input.clone());
    let mut host = VimHost::spawn(config, &tasks).unwrap();
    until(&mut host, |poll| {
        poll.state.ready && poll.state.last_command >= 1
    });
    host.send_bytes(b":w\r").unwrap();
    let save = until(&mut host, |poll| !poll.save_requests.is_empty())
        .save_requests
        .remove(0);
    let expected = [
        vec![0xff, 0xfe],
        input
            .text
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect(),
    ]
    .concat();
    assert_eq!(save.bytes, expected);
    assert!(save.protected);
    assert!(save.whole_buffer);
    assert!(!path.exists());
    std::fs::write(&path, &save.bytes).unwrap();
    host.respond_save(save.id, Ok(SaveResult { path: path.clone() }))
        .unwrap();
    until(&mut host, |poll| !poll.state.buffers[0].modified);

    input.encoding = "utf-16".into();
    let command = host.open_buffer(input.clone()).unwrap();
    until(&mut host, |poll| poll.state.last_command >= command);
    host.send_bytes(b":w\r").unwrap();
    let save = until(&mut host, |poll| !poll.save_requests.is_empty())
        .save_requests
        .remove(0);
    let expected = [
        vec![0xfe, 0xff],
        input
            .text
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect(),
    ]
    .concat();
    assert_eq!(
        save.bytes, expected,
        "generic utf-16 follows Vim's big-endian file encoding, not iconv's native-endian BOM behavior"
    );
    host.respond_save(save.id, Ok(SaveResult { path: path.clone() }))
        .unwrap();
    input.encoding = "utf-16le".into();
    let command = host.open_buffer(input.clone()).unwrap();
    until(&mut host, |poll| poll.state.last_command >= command);

    let appended = root.path().join("appended.txt");
    std::fs::write(&appended, b"prefix").unwrap();
    host.send_bytes(format!(":1,1w >> {}\r", appended.display()).as_bytes())
        .unwrap();
    let save = until(&mut host, |poll| !poll.save_requests.is_empty())
        .save_requests
        .remove(0);
    assert!(save.append);
    assert!(!save.whole_buffer);
    assert!(!save.bom);
    assert_eq!(
        save.bytes,
        "中文\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    );
    assert_eq!(save.current_path.as_deref(), Some(path.as_path()));
    assert_eq!(std::fs::read(&appended).unwrap(), b"prefix");
    host.respond_save(
        save.id,
        Ok(SaveResult {
            path: appended.clone(),
        }),
    )
    .unwrap();
    let barrier = host.request_export().unwrap();
    until(&mut host, |poll| poll.state.last_command >= barrier);
    host.send_bytes(format!(":w {}\r", appended.display()).as_bytes())
        .unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let rejected = export(&mut host);
    assert!(
        rejected.save_requests.is_empty(),
        "existing other files require ! before any host write request"
    );
    assert_eq!(std::fs::read(&appended).unwrap(), b"prefix");

    host.send_bytes(format!("\r:file {}\r:w\r", appended.display()).as_bytes())
        .unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let renamed = export(&mut host);
    assert!(
        renamed.save_requests.is_empty(),
        ":file must not bypass Vim's existing-but-never-read E13 protection"
    );
    assert_eq!(std::fs::read(&appended).unwrap(), b"prefix");
    host.send_bytes(b"\r:w!\r").unwrap();
    let save = until(&mut host, |poll| !poll.save_requests.is_empty())
        .save_requests
        .remove(0);
    assert!(save.force);
    assert_eq!(save.current_path.as_deref(), Some(appended.as_path()));
    assert_eq!(save.path.as_deref(), Some(appended.as_path()));
    host.respond_save(
        save.id,
        Ok(SaveResult {
            path: appended.clone(),
        }),
    )
    .unwrap();
    let barrier = host.request_export().unwrap();
    until(&mut host, |poll| poll.state.last_command >= barrier);
    host.send_bytes(b":w\r").unwrap();
    let save = until(&mut host, |poll| !poll.save_requests.is_empty())
        .save_requests
        .remove(0);
    assert!(
        !save.force,
        "a successful current-path write establishes the read baseline"
    );
    host.respond_save(
        save.id,
        Ok(SaveResult {
            path: appended.clone(),
        }),
    )
    .unwrap();

    host.send_bytes(b"\r").unwrap();
    let nul = BufferInput::new(35, "A\0B\n");
    let mut nul = nul;
    nul.path = Some(root.path().join("nul.txt"));
    let command = host.open_buffer(nul).unwrap();
    let imported = until(&mut host, |poll| poll.state.last_command >= command);
    assert_eq!(buffer_text(&imported, 35), "A\0B\n");
    host.send_bytes(b":w\r").unwrap();
    let save = until(&mut host, |poll| !poll.save_requests.is_empty())
        .save_requests
        .remove(0);
    assert_eq!(save.text, "A\0B\n");
    assert_eq!(save.bytes, b"A\0B\n");
    host.respond_save(
        save.id,
        Ok(SaveResult {
            path: save.path.unwrap(),
        }),
    )
    .unwrap();
    let command = host.open_buffer(BufferInput::new(36, "\n")).unwrap();
    let blank = until(&mut host, |poll| poll.state.last_command >= command);
    assert_eq!(
        buffer_text(&blank, 36),
        "\n",
        "one blank line differs from an empty buffer"
    );
    let command = host.open_buffer(BufferInput::new(37, "")).unwrap();
    let blank = until(&mut host, |poll| poll.state.last_command >= command);
    assert_eq!(buffer_text(&blank, 37), "");

    let mut binary = BufferInput::new(38, "AB");
    binary.path = Some(root.path().join("binary.bin"));
    binary.line_ending = vim_runtime::LineEnding::Dos;
    binary.encoding = "utf-16le".into();
    binary.bom = true;
    let command = host.open_buffer(binary).unwrap();
    until(&mut host, |poll| poll.state.last_command >= command);
    host.send_bytes(b":set binary\r:w\r").unwrap();
    let save = until(&mut host, |poll| !poll.save_requests.is_empty())
        .save_requests
        .remove(0);
    assert_eq!(save.bytes, b"A\0B\0");
    assert!(!save.bom);
    assert!(!save.end_of_line);
    assert_eq!(save.line_ending, vim_runtime::LineEnding::Unix);
    host.respond_save(
        save.id,
        Ok(SaveResult {
            path: save.path.unwrap(),
        }),
    )
    .unwrap();

    let mut read_only = BufferInput::new(40, "immutable log\n");
    read_only.read_only = true;
    read_only.path = Some(root.path().join("log.txt"));
    let command = host.open_buffer(read_only).unwrap();
    until(&mut host, |poll| poll.state.last_command >= command);
    host.send_bytes(b"iX\x1b").unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(buffer_text(&export(&mut host), 40), "immutable log\n");

    let command = host
        .open_buffer(BufferInput::new(60, "one\ntwo\nthree\n"))
        .unwrap();
    let imported = until(&mut host, |poll| poll.state.last_command >= command);
    assert!(
        imported
            .state
            .buffers
            .iter()
            .find(|buffer| buffer.host_id == Some(60))
            .unwrap()
            .line_changes
            .is_empty()
    );
    host.send_bytes(b"ggOinserted\x1b").unwrap();
    let inserted = until(&mut host, |poll| {
        buffer_text(poll, 60) == "inserted\none\ntwo\nthree\n"
    });
    assert!(
        inserted
            .state
            .buffers
            .iter()
            .find(|buffer| buffer.host_id == Some(60))
            .unwrap()
            .line_changes
            .iter()
            .any(|change| change.start_line == 1 && change.added == 1)
    );
    host.send_bytes(b"2G2dd").unwrap();
    let deleted = until(&mut host, |poll| {
        buffer_text(poll, 60) == "inserted\nthree\n"
    });
    assert_eq!(
        deleted
            .state
            .buffers
            .iter()
            .find(|buffer| buffer.host_id == Some(60))
            .unwrap()
            .line_changes
            .iter()
            .map(|change| change.added)
            .sum::<i64>(),
        -2
    );
    host.send_bytes(b"u").unwrap();
    let undone = until(&mut host, |poll| {
        buffer_text(poll, 60) == "inserted\none\ntwo\nthree\n"
    });
    assert_eq!(
        undone
            .state
            .buffers
            .iter()
            .find(|buffer| buffer.host_id == Some(60))
            .unwrap()
            .line_changes
            .iter()
            .map(|change| change.added)
            .sum::<i64>(),
        2
    );
    assert!(
        host.poll()
            .unwrap()
            .state
            .buffers
            .iter()
            .all(|buffer| buffer.line_changes.is_empty()),
        "later polls must not replay already delivered edits"
    );

    let mut dirty = BufferInput::new(50, "unsaved protected draft\n");
    dirty.modified = true;
    dirty.protected = true;
    let command = host.open_buffer(dirty).unwrap();
    until(&mut host, |poll| poll.state.last_command >= command);
    let close = host.request_close(false).unwrap();
    let refused = until(&mut host, |poll| poll.state.last_command >= close);
    assert!(refused.exit.is_none());
    assert!(
        refused
            .state
            .error
            .as_ref()
            .is_some_and(|error| error.contains("E37"))
    );
    host.request_close(true).unwrap();
    let discarded = until(&mut host, |poll| poll.exit.is_some());
    assert!(discarded.exit.unwrap().success);
    assert!(discarded.state.discard_modified_on_exit);
    drop(host);
    drop(tasks);
    runtime.shutdown().unwrap();
}

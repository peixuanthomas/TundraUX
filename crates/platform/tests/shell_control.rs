use interprocess::local_socket::Stream;
use platform::shell_control::{Server, connect, exchange, sessions};
use shell_control::{Action, Request, Response};
use std::fs;
use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn async_connection_rejects_an_unexpected_server_process() {
    use platform::shell_control::{AsyncLocalConnection, AsyncLocalListener};
    let root = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    let endpoint = root
        .path()
        .join("async.sock")
        .to_string_lossy()
        .into_owned();
    #[cfg(windows)]
    let endpoint = format!(
        "tundra-async-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let listener = {
        let _runtime = runtime.enter();
        AsyncLocalListener::bind(&endpoint).unwrap()
    };
    let result = runtime.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(2),
            AsyncLocalConnection::connect(&endpoint, std::process::id() + 1),
        )
        .await
        .unwrap()
    });
    assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::PermissionDenied));
    drop(listener);
    drop(root);
}

fn server() -> (tempfile::TempDir, Server) {
    #[cfg(unix)]
    let temp = fs::canonicalize("/tmp").unwrap();
    #[cfg(windows)]
    let temp = std::env::temp_dir();
    let root = tempfile::tempdir_in(temp).unwrap();
    let server = Server::start(&root.path().join("control")).unwrap();
    (root, server)
}

fn close(stream: Stream) {
    #[cfg(windows)]
    {
        let Stream::NamedPipe(pipe) = &stream;
        pipe.inner().assume_flushed();
    }
    drop(stream);
}

fn send_request(server: &mut Server) -> (Stream, u64) {
    let mut stream = connect(&server.info).unwrap();
    let mut bytes = serde_json::to_vec(&Request::new(Action::Snapshot)).unwrap();
    bytes.push(b'\n');
    stream.write_all(&bytes).unwrap();
    let start = Instant::now();
    loop {
        if let Some((id, _)) = server.poll().into_iter().next() {
            return (stream, id);
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn separate_process_discovers_and_exchanges_fragmented_messages() {
    let (root, mut server) = server();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "subprocess_client", "--nocapture"])
        .env("TUNDRA_CONTROL_TEST_DIRECTORY", root.path().join("control"))
        .env("TUNDRA_CONTROL_TEST_SESSION", &server.info.session)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let mut received = false;
    loop {
        for (id, bytes) in server.poll() {
            let request: Request = serde_json::from_slice(&bytes).unwrap();
            let Action::Text { text } = request.action else {
                panic!("expected text request");
            };
            assert_eq!(text, "界".repeat(90_000));
            received = true;
            server.respond(id, &Response::failure("echo", text));
        }
        if let Some(status) = child.try_wait().unwrap() {
            let output = child.wait_with_output().unwrap();
            assert!(
                status.success(),
                "request received: {received}; {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(received);
            break;
        }
        if start.elapsed() > Duration::from_secs(10) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("client process did not finish");
        }
        thread::sleep(Duration::from_millis(1));
    }
    let registration = root
        .path()
        .join("control")
        .join(format!("{}.json", server.info.session));
    assert!(!fs::read_to_string(registration).unwrap().contains('界'));
}

#[test]
fn subprocess_client() {
    let Some(directory) = std::env::var_os("TUNDRA_CONTROL_TEST_DIRECTORY") else {
        return;
    };
    let discovered = sessions(std::path::Path::new(&directory)).unwrap();
    let expected = std::env::var("TUNDRA_CONTROL_TEST_SESSION").unwrap();
    let info = discovered
        .into_iter()
        .find(|info| info.session == expected)
        .unwrap();
    let response = exchange(
        &info,
        &Request::new(Action::Text {
            text: "界".repeat(90_000),
        }),
        Duration::from_secs(8),
    )
    .unwrap();
    assert_eq!(response.error.unwrap().message, "界".repeat(90_000));
}

#[test]
fn incomplete_and_disconnected_requests_do_not_reach_shell() {
    let (_root, mut server) = server();
    let mut stream = connect(&server.info).unwrap();
    assert!(server.poll().is_empty());
    stream.write_all(b"{\"protocol\":1").unwrap();
    assert!(server.poll().is_empty());
    close(stream);
    assert!(server.poll().is_empty());

    let mut stream = connect(&server.info).unwrap();
    stream.write_all(b"{}\n{}\n").unwrap();
    assert!(server.poll().is_empty());
    close(stream);

    let mut stream = connect(&server.info).unwrap();
    stream.write_all(b"{}\n").unwrap();
    close(stream);
    assert!(server.poll().is_empty());
}

#[test]
fn slow_reader_does_not_block_other_clients_and_disconnect_is_observed() {
    let (_root, mut server) = server();
    let (slow, slow_id) = send_request(&mut server);
    server.respond(
        slow_id,
        &Response::failure("large", "x".repeat(2 * 1024 * 1024)),
    );
    let start = Instant::now();
    for _ in 0..128 {
        assert!(server.poll().is_empty());
    }
    assert!(start.elapsed() < Duration::from_secs(2));
    assert!(server.connected(slow_id));

    let info = server.info.clone();
    let client = thread::spawn(move || {
        exchange(
            &info,
            &Request::new(Action::Snapshot),
            Duration::from_secs(3),
        )
    });
    while !client.is_finished() {
        for (id, _) in server.poll() {
            server.respond(id, &Response::failure("ready", "ready"));
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(client.join().unwrap().unwrap().error.unwrap().code, "ready");
    close(slow);
    server.poll();
    assert!(!server.connected(slow_id));
}

#[test]
fn client_deadline_covers_busy_connection_and_unresponsive_server() {
    let (_root, server) = server();
    let occupied = connect(&server.info).unwrap();
    let start = Instant::now();
    let error = exchange(
        &server.info,
        &Request::new(Action::Snapshot),
        Duration::from_millis(100),
    )
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(start.elapsed() < Duration::from_secs(2));
    close(occupied);
}

#[test]
fn wrong_server_pid_is_rejected_and_exit_removes_registration() {
    let (root, server) = server();
    let mut wrong = server.info.clone();
    wrong.pid += 1;
    assert_eq!(
        connect(&wrong).unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
    let registration = root
        .path()
        .join("control")
        .join(format!("{}.json", server.info.session));
    assert!(registration.exists());
    let endpoint = server.info.endpoint.clone();
    drop(server);
    assert!(!registration.exists());
    #[cfg(unix)]
    assert!(!std::path::Path::new(&endpoint).exists());
    #[cfg(windows)]
    let _ = endpoint;
    assert!(sessions(&root.path().join("control")).unwrap().is_empty());
}

#[test]
fn oversized_client_request_is_rejected_before_connecting() {
    let (_root, server) = server();
    let request = Request::new(Action::Text {
        text: "x".repeat(shell_control::MAX_REQUEST_BYTES),
    });
    assert_eq!(
        exchange(&server.info, &request, Duration::from_secs(1))
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidInput
    );
}

#[cfg(unix)]
#[test]
fn unix_directory_socket_and_registration_are_private() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let (root, server) = server();
    let directory = root.path().join("control");
    let registration = directory.join(format!("{}.json", server.info.session));
    for (path, mode) in [
        (directory.as_path(), 0o700),
        (std::path::Path::new(&server.info.endpoint), 0o600),
        (registration.as_path(), 0o600),
    ] {
        let metadata = fs::symlink_metadata(path).unwrap();
        // SAFETY: geteuid has no preconditions.
        assert_eq!(metadata.uid(), unsafe { libc::geteuid() });
        assert_eq!(metadata.permissions().mode() & 0o777, mode);
    }
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        sessions(&directory).unwrap_err().kind(),
        io::ErrorKind::PermissionDenied
    );
}

#[cfg(unix)]
const WATCHDOG_LIVE: &str = "11111111111111111111111111111111";
#[cfg(unix)]
const WATCHDOG_DEAD: &str = "22222222222222222222222222222222";
#[cfg(unix)]
const WATCHDOG_OTHER: &str = "33333333333333333333333333333333";

#[cfg(unix)]
fn start_watchdog(
    root: &std::path::Path,
    run: &str,
) -> (platform::shell_control::WatchdogSockets, Server) {
    let sockets = platform::shell_control::WatchdogSockets::create(root, run).unwrap();
    let server = Server::start_watchdog(
        &root.join("watchdog"),
        run.to_owned(),
        sockets.path().join("watchdog").to_str().unwrap().to_owned(),
    )
    .unwrap();
    (sockets, server)
}

#[cfg(unix)]
#[test]
fn watchdog_cleanup_subprocess() {
    let Some(root) = std::env::var_os("TUNDRA_WATCHDOG_CLEANUP_TEST") else {
        return;
    };
    let run = std::env::var("TUNDRA_WATCHDOG_CLEANUP_RUN").unwrap();
    let (_sockets, _server) = start_watchdog(std::path::Path::new(&root), &run);
    io::stdin().read_line(&mut String::new()).unwrap();
}

#[cfg(unix)]
#[test]
fn unix_watchdog_removes_only_verified_stale_runs() {
    use platform::shell_control::watchdog_sessions;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::os::unix::net::UnixListener;

    let root = tempfile::tempdir_in(fs::canonicalize("/tmp").unwrap()).unwrap();
    let (live_sockets, live_server) = start_watchdog(root.path(), WATCHDOG_LIVE);
    let registry = root.path().join("watchdog");
    let registration = |run| registry.join(format!("{run}.json"));
    let sockets = |run| root.path().join(format!(".tux-{run}"));
    let discover = || {
        watchdog_sessions(&registry)
            .unwrap()
            .into_iter()
            .map(|info| info.session)
            .collect::<Vec<_>>()
    };
    let kill_watchdog = |run| {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "watchdog_cleanup_subprocess"])
            .env("TUNDRA_WATCHDOG_CLEANUP_TEST", root.path())
            .env("TUNDRA_WATCHDOG_CLEANUP_RUN", run)
            .env("TMPDIR", root.path())
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !registration(run).is_file() {
            assert!(child.try_wait().unwrap().is_none());
            assert!(Instant::now() < deadline, "watchdog did not start");
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(discover(), [WATCHDOG_LIVE, run]);
        // wait() closes stdin, which could let the child clean up before the kill takes effect.
        let _stdin = child.stdin.take().unwrap();
        child.kill().unwrap();
        assert!(!child.wait().unwrap().success());
        assert!(registration(run).is_file());
        assert!(sockets(run).join("watchdog").exists());
        child.id()
    };

    let symlink_run = "44444444444444444444444444444444";
    symlink(live_sockets.path(), sockets(symlink_run)).unwrap();
    symlink(registration(WATCHDOG_LIVE), registration(symlink_run)).unwrap();

    let wrong_run = "55555555555555555555555555555555";
    fs::create_dir(sockets(wrong_run)).unwrap();
    fs::set_permissions(sockets(wrong_run), fs::Permissions::from_mode(0o700)).unwrap();
    let marker = sockets(wrong_run).join("guardian.lock");
    fs::write(&marker, WATCHDOG_LIVE).unwrap();
    fs::set_permissions(&marker, fs::Permissions::from_mode(0o600)).unwrap();
    fs::copy(registration(WATCHDOG_LIVE), registration(wrong_run)).unwrap();

    let endpoint = std::path::Path::new(&live_server.info.endpoint);
    let moved = live_sockets.path().join("moved");
    fs::rename(endpoint, &moved).unwrap();
    assert!(discover().is_empty());
    assert!(registration(WATCHDOG_LIVE).is_file());
    let duplicate = Server::start_watchdog(
        &registry,
        WATCHDOG_LIVE.to_owned(),
        live_server.info.endpoint.clone(),
    );
    assert!(matches!(duplicate, Err(error) if error.kind() == io::ErrorKind::AlreadyExists));
    assert!(registration(WATCHDOG_LIVE).is_file());
    fs::rename(&moved, endpoint).unwrap();

    let dead_pid = kill_watchdog(WATCHDOG_DEAD);
    assert_eq!(discover(), [WATCHDOG_LIVE]);
    assert!(!registration(WATCHDOG_DEAD).exists());

    let unmarked = "66666666666666666666666666666666";
    let unlocked = "77777777777777777777777777777777";
    let records = [unmarked, unlocked].map(|run| {
        let directory = sockets(run);
        fs::create_dir(&directory).unwrap();
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
        let endpoint = directory.join("watchdog");
        drop(UnixListener::bind(&endpoint).unwrap());
        fs::set_permissions(&endpoint, fs::Permissions::from_mode(0o600)).unwrap();
        let mut info = serde_json::json!({
            "session": run,
            "pid": dead_pid,
            "endpoint": endpoint,
        });
        if run == unlocked {
            info["guardian_lock"] = false.into();
        }
        let bytes = serde_json::to_vec(&info).unwrap();
        fs::write(registration(run), &bytes).unwrap();
        fs::set_permissions(registration(run), fs::Permissions::from_mode(0o600)).unwrap();
        (run, bytes)
    });

    kill_watchdog(WATCHDOG_OTHER);
    assert!(!sockets(WATCHDOG_DEAD).exists());
    for (run, bytes) in records {
        assert_eq!(fs::read(registration(run)).unwrap(), bytes);
        assert!(sockets(run).join("watchdog").exists());
    }

    let (replacement_sockets, replacement_server) = start_watchdog(root.path(), WATCHDOG_DEAD);
    assert!(!registration(WATCHDOG_OTHER).exists());
    assert!(!sockets(WATCHDOG_OTHER).exists());
    assert_eq!(discover(), [WATCHDOG_LIVE, WATCHDOG_DEAD]);
    assert!(
        fs::symlink_metadata(sockets(symlink_run))
            .unwrap()
            .is_symlink()
    );
    assert!(
        fs::symlink_metadata(registration(symlink_run))
            .unwrap()
            .is_symlink()
    );
    assert!(sockets(wrong_run).is_dir());
    assert!(registration(wrong_run).is_file());

    drop(replacement_server);
    drop(replacement_sockets);
    assert!(!registration(WATCHDOG_DEAD).exists());
    assert!(!sockets(WATCHDOG_DEAD).exists());
    assert_eq!(discover(), [WATCHDOG_LIVE]);
}

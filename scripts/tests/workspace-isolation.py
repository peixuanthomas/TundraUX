#!/usr/bin/env python3
"""Check shared reminders, browser settings and a blocked document in a real Linux desktop."""
from contextlib import contextmanager
import importlib.util
import json
import os
from pathlib import Path
import resource
import signal
import socket
import sys
import tempfile
import time

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "workspace_performance", Path(__file__).with_name("workspace-performance.py")
)
performance = importlib.util.module_from_spec(spec)
spec.loader.exec_module(performance)


def ready(frame, suffix):
    return any(n["id"].endswith(suffix) and n["actionable"] for n in frame["nodes"])


def workers(session):
    return {p["app_session"]: p["pid"] for p in session.resources()["processes"] if "app_session" in p}


@contextmanager
def stopped(pid):
    # Pin the test worker even if it exits before the test releases it.
    descriptor = os.pidfd_open(pid)
    try:
        signal.pidfd_send_signal(descriptor, signal.SIGSTOP)
        yield
    finally:
        try:
            signal.pidfd_send_signal(descriptor, signal.SIGCONT)
        except ProcessLookupError:
            pass  # Force Close already removed this worker.
        finally:
            os.close(descriptor)


def countdown_after_close(session):
    current, _ = session.open_app("Clock", timed=False)
    owner = performance.smoke.selected_window(current)
    session.tap(current, "clock.new")
    seconds = "management.field.clock.create.2"
    current = session.until(lambda f: ready(f, seconds))
    session.tap(current, seconds)
    session.send(b"06")
    current = session.until(lambda f: performance.node(f, seconds)["text"].strip().startswith("06"))
    started = time.monotonic()
    session.tap(current, "management.countdown.clock.create")
    current = session.until(lambda f: ready(f, "clock.manage") and any(
        "clock.entry." in n["id"] for n in f["nodes"]))
    session.tap(current, "clock.manage")
    current = session.until(lambda f: ready(f, ".action.toggle-strong"))
    session.tap(current, ".action.toggle-strong")
    current = session.until(lambda f: ready(f, "clock.new") and not session.has_modal(f))
    session.tap(current, f"workspace.close.{owner}")
    session.wait_for_home(owner)
    assert not workers(session) and time.monotonic() - started < 5
    current = session.until(lambda f: ready(f, ".action.dismiss") and
                            "Countdown reminder" in "\n".join(f["lines"]), timeout=8)
    elapsed = time.monotonic() - started
    assert 5.5 <= elapsed < 8, f"Six-second reminder arrived after {elapsed:.3f} seconds"
    session.tap(current, ".action.dismiss")
    session.until(lambda f: performance.home_ready(f) and not session.has_modal(f))
    current, _ = session.open_app("Clock", timed=False)
    assert not any("clock.entry." in n["id"] for n in current["nodes"])
    owner = performance.smoke.selected_window(current)
    session.tap(current, f"workspace.close.{owner}")
    session.wait_for_home(owner)
    print(f"PASS: Shell delivered the six-second reminder after {elapsed:.3f}s with Clock closed", flush=True)


def command_after_descriptor_pressure(session):
    record, = Path(session.env["XDG_CACHE_HOME"]).rglob("shell-watchdog/*.json")
    guardian = json.loads(record.read_text())
    pid = session.child.pid
    assert guardian["pid"] == pid
    endpoint = Path(guardian["endpoint"]).with_name("resources")
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as pending:
        limit = resource.prlimit(pid, resource.RLIMIT_NOFILE)
        try:
            # Only this test's guardian runs out of descriptors while accepting the connection.
            resource.prlimit(pid, resource.RLIMIT_NOFILE, (3, limit[1]))
            pending.connect(str(endpoint))
            time.sleep(0.15)
        finally:
            resource.prlimit(pid, resource.RLIMIT_NOFILE, limit)
    current, _ = session.open_app("CommandLine", timed=False, terminal_marker=">>")
    session.send(b"exit\r")
    session.wait_for_home(performance.smoke.selected_window(current))
    print("PASS: Command Line registered after the guardian recovered its file descriptors", flush=True)


def browser_preferences(session):
    current, _ = session.open_app("Settings", timed=False)
    owner = performance.smoke.selected_window(current)
    for target in ["settings.category.applications", "settings.application.browser"]:
        current = session.until(lambda f: ready(f, target))
        session.tap(current, target)
    toggle = "settings.field.browser(restoretabs)"
    current = session.until(lambda f: ready(f, toggle))
    expected = not performance.node(current, toggle)["selected"]
    session.tap(current, toggle)
    saved = session.until(lambda f: ready(f, toggle) and performance.node(f, toggle)["selected"] == expected)
    records = list(Path(session.env["XDG_DATA_HOME"]).rglob("browser-*.v1.json"))
    assert len(records) == 1 and json.loads(records[0].read_text())["data"]["restore_tabs"] == expected
    assert not workers(session) and len(performance.titles(saved)) == 1
    session.tap(saved, f"workspace.close.{owner}")
    session.wait_for_home(owner)
    print("PASS: Settings saved browser preferences without a browser window or worker", flush=True)


def force_close(session):
    settings, _ = session.open_app("Settings", timed=False)
    neighbor = performance.smoke.selected_window(settings)
    session.send(b"\x17v")
    performance.choose(session, "Editor", ".editor")
    editor = session.until(lambda f: len(performance.titles(f)) == 2 and ready(f, "editor.menu.File"))
    editing = performance.smoke.selected_window(editor)
    processes = workers(session)
    assert editing != neighbor and set(processes) == {editing}
    with stopped(processes[editing]):
        session.tap(editor, f"workspace.close.{editing}")
        force = f"workspace.force-kill.{editing}"
        session.tap(session.until(lambda f: ready(f, force)), force)
        settings = session.until(lambda f: ready(f, "settings.category.applications")
                                 and not ready(f, f"workspace.taskbar.{editing}") and not workers(session))
    assert performance.smoke.selected_window(settings) == neighbor
    session.tap(settings, "settings.category.applications")
    settings = session.until(lambda f: ready(f, "settings.application.browser"))
    session.tap(settings, f"workspace.close.{neighbor}")
    session.wait_for_home(neighbor)
    print("PASS: forcing a stalled editor closed left the same Settings pane interactive", flush=True)


def blocked_document(session, root):
    folder = root / "大文件"
    folder.mkdir()
    document = folder / "blocked.txt"
    with document.open("wb") as stream:
        stream.write(b"isolated document\n")
        block = (b"0123456789abcdef" * 7 + b"\n") * 8192
        for _ in range(20):
            stream.write(block)

    assert not workers(session), "Home started an application"
    explorer, _ = session.open_app("Explorer", timed=False)
    files = performance.smoke.selected_window(explorer)
    session.send(b"\x0c")
    session.until(lambda f: "Absolute path" in "\n".join(f["lines"]))
    session.send(b"\x01\x1b[200~" + os.fsencode(folder) + b"\x1b[201~\r")
    session.until(lambda f: document.name in "\n".join(f["lines"]))
    session.send(b"\r")
    editor = session.until(lambda f: f["page"] == "Editor" and "isolated document" in "\n".join(f["lines"])
                           and ready(f, "editor.menu.File"))
    editing = performance.smoke.selected_window(editor)
    processes = workers(session)
    assert set(processes) == {files, editing} and files != editing, processes
    assert len(performance.titles(editor)) == 2
    print("PASS: Explorer and a large document have isolated workers", flush=True)

    with stopped(processes[editing]):
        session.tap(editor, f"workspace.minimize.{editing}")
        neighbor = session.until(lambda f: f["page"] == "Explorer" and ready(f, "explorer.address.edit"))
        session.send(b"\x0c")
        session.until(lambda f: "Absolute path" in "\n".join(f["lines"]))
        session.send(b"\x1b")
        neighbor = session.until(lambda f: ready(f, f"workspace.minimize.{files}")
                                 and "Absolute path" not in "\n".join(f["lines"]))
        session.tap(neighbor, f"workspace.minimize.{files}")
        session.until(performance.home_ready)
        clock, _ = session.open_app("Clock", timed=False)
        clock_id = performance.smoke.selected_window(clock)
        assert workers(session) == processes
        session.tap(clock, f"workspace.close.{clock_id}")
        session.wait_for_home(clock_id)
        assert workers(session) == processes
        print("PASS: Explorer, Home and Clock work while the editor is stopped", flush=True)

    session.tap(session.snapshot(), f"workspace.taskbar.{editing}")
    restored = session.until(lambda f: f["page"] == "Editor" and ready(f, "editor.menu.File")
                             and "isolated document" in "\n".join(f["lines"]))
    assert performance.smoke.selected_window(restored) == editing
    session.tap(restored, f"workspace.close.{editing}")
    session.until(lambda f: editing not in workers(session))
    assert set(workers(session)) == {files}
    print("PASS: the same document resumes and closes independently")


def main():
    if sys.platform != "linux":
        raise SystemExit("This test requires Linux pidfds.")
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/tundra-shell").resolve()
    with tempfile.TemporaryDirectory(prefix="tundra-isolation-") as temp:
        root = Path(temp)
        session = performance.Session(binary, root, "isolation", 217, 39, motion="reduced")
        try:
            countdown_after_close(session)
            command_after_descriptor_pressure(session)
            browser_preferences(session)
            force_close(session)
            blocked_document(session, root)
        except BaseException:
            if session.child.poll() is None:
                print("\n".join(session.snapshot()["lines"]), file=sys.stderr)
            raise
        finally:
            session.close()


if __name__ == "__main__":
    main()

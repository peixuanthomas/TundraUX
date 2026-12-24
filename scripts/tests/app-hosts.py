#!/usr/bin/env python3
"""Open the Linux App catalog in one real, isolated terminal session."""
import fcntl
import importlib.util
import os
from pathlib import Path
import pty
import re
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "shell_smoke", Path(__file__).resolve().parents[1] / "linux-shell-smoke.py"
)
smoke = importlib.util.module_from_spec(spec)
spec.loader.exec_module(smoke)

APPS = {
    "command-line": ("CommandLine", "terminal"),
    "editor": ("Editor", "editor.menu.File"),
    "script-editor": ("Editor", "editor.menu.Script"),
    "explorer": ("Explorer", "explorer.address.edit"),
    "settings": ("Settings", "settings.category.appearance"),
    "system-status": ("SystemStatus", "system-status.widget.Cpu"),
    "music": ("music", "music.open"),
    "browser": ("Browser", "web.settings"),
    "clock": ("Clock", "clock.new"),
    "logs": ("Logs", "logs.category.Ux"),
    "packages": ("packages", "packages.category.installed"),
}
for slug in ("tasks", "users", "services", "processes", "network", "disks", "firewall", "ssh",
             "backups", "scheduled-tasks"):
    kind = slug.title().replace("-", "")
    APPS[slug] = ("Management", f"management.control.Some({kind}).Refresh")


def hosts(guardian):
    # Worker arguments contain the same session ID as workspace.title.<id>.
    result = {}
    # Linux provides ppid in stat even when the optional task/children files are absent.
    for process in Path("/proc").iterdir():
        if not process.name.isdecimal():
            continue
        try:
            fields = (process / "stat").read_bytes().rsplit(b") ", 1)[1].split()
            if int(fields[1]) != guardian:
                continue
            args = (process / "cmdline").read_bytes().split(b"\0")
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
        if args[1:2] == [b"__workspace-worker"] and args[3] not in (b"shell", b"services"):
            result[args[3].decode()] = int(process.name)
    return result


def control(frame, suffix):
    return next((node for node in frame["nodes"]
                 if node["id"].endswith(suffix) and node["actionable"]), None)


def home_ready(frame):
    return frame["page"] == "Home" and control(frame, "home.entry.0")


def window_ready(frame, page, identifier):
    node = control(frame, f"page/{identifier}")
    return (frame["page"] == page and node and node["text"].strip()
            and any("workspace.title." in n["id"] and n["selected"] for n in frame["nodes"]))


def main():
    if sys.platform != "linux":
        raise SystemExit("This test requires Linux.")
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/tundra-shell").resolve()
    image_icons = "--image-icons" in sys.argv[2:]
    with tempfile.TemporaryDirectory(prefix="tundra-app-hosts-") as temporary:
        env = dict(os.environ, TERM="xterm-256color", LC_ALL="C.UTF-8", HOME=temporary)
        if image_icons:
            env["COLORTERM"] = "truecolor"
            env["TERM_PROGRAM"] = ""
            for key in ("LC_TERMINAL", "TMUX", "STY", "ITERM_SESSION_ID", "WEZTERM_PANE", "WEZTERM_EXECUTABLE",
                        "WEZTERM_EXECUTABLE_DIR", "WEZTERM_UNIX_SOCKET"):
                env.pop(key, None)
        for key in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"):
            folder = Path(temporary) / key.lower()
            folder.mkdir(mode=0o700)
            env[key] = str(folder)
        for key, value in [("automation.enabled", "true"), ("language", "en-US"),
                           ("motion", "reduced"), ("icon-mode", "image" if image_icons else "ascii")]:
            subprocess.run([binary, "config", "set", key, value], env=env, check=True,
                           stdout=subprocess.DEVNULL, timeout=15)
        master, slave = pty.openpty()
        before = termios.tcgetattr(slave)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 180, 0, 0))
        os.set_blocking(master, False)
        output = bytearray()
        child = subprocess.Popen([binary], cwd=temporary, env=env, stdin=slave, stdout=slave,
                                 stderr=slave, start_new_session=True)

        def send(value):
            smoke.write_events_while_draining_output(master, (value,), output, 5)

        def until(description, predicate):
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline:
                frame = smoke.control_snapshot(master, output, child, binary, env, timeout=15)
                if predicate(frame):
                    return frame
                smoke.read_available(master, output, 0.03)
            raise AssertionError(f"Timed out waiting for {description} on {frame['page']}, "
                                 f"AppHosts {hosts(child.pid)}\n" + "\n".join(frame["lines"]))

        def tap(frame, suffix):
            node = control(frame, suffix)
            assert node, f"Missing {suffix} on {frame['page']}"
            x, y = smoke.control_position(frame, node["id"])
            send(f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode())

        def require_image(page):
            deadline = time.monotonic() + 5
            while not re.search(rb"\x1b_G[^;]*;[A-Za-z0-9+/]{16}", output):
                assert time.monotonic() < deadline, f"{page} did not send any Kitty image pixels"
                smoke.read_available(master, output, 0.03)
            print(f"PASS: {page} sent native image pixels", flush=True)

        def check_help(app, ready):
            def close_button(node):
                key = node["id"]
                return node["actionable"] and (
                    key.endswith("notification.page-help.action.close")
                    or key.endswith(f"management.cancel.{app}.help")
                )

            send(b"\x1bOP")
            shown = until(f"{app} help", lambda f: any(close_button(n) for n in f["nodes"]))
            assert "app-" + app + "-help" not in "\n".join(shown["lines"])
            send(b"\x1b")
            return until(f"back to {app}", lambda f: ready(f) and not any(close_button(n) for n in f["nodes"]))

        try:
            if os.geteuid() == 0:
                assert smoke.wait_for_output(master, output, b"any other key cancels: ", child, 5)
                send(b"y")
            if image_icons:
                assert smoke.wait_for_output(master, output, b"\x1b[5n", child, 10)
                send(b"\x1b[6;16;8t\x1b_Gi=31;OK\x1b\\\x1b[0n")
            frame = until("initial setup", lambda f: control(f, ".action.continue") or control(f, "setup.continue"))
            if control(frame, ".action.continue"):
                tap(frame, ".action.continue")
            for step, action in [("language.0", "continue"), ("border.square", "continue"), ("icons.ascii", "finish")]:
                frame = until(step, lambda f: f["page"] == "FirstRunSetup" and control(f, f"setup.{step}"))
                if step == "language.0":
                    setup_pid, = hosts(child.pid).values()
                    x, y = smoke.control_position(frame, control(frame, "setup.continue")["id"])
                    send(f"\x1b[<0;{x};{y}M".encode())
                    until("pressed Next", lambda f: f["number"] > frame["number"] and control(f, "setup.language.0"))
                    # No SIGWINCH here. The Shell must cancel the press even when it polls the new size.
                    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 20, 107, 0, 0))
                    small = until("suspended setup", lambda f: f["page"] == "terminal_size")
                    assert not any(n["actionable"] for n in small["nodes"])
                    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 180, 0, 0))
                    until("restored setup", lambda f: control(f, "setup.language.0"))
                    send(f"\x1b[<0;{x};{y}m".encode())
                    smoke.wait_for_output_quiet(master, output, child)
                    frame = smoke.control_snapshot(master, output, child, binary, env)
                    assert control(frame, "setup.language.0"), "stale release advanced setup"
                    launchers = [n["id"] for n in frame["nodes"]
                                 if n["actionable"] and "/input.keyboard" in n["id"]]
                    assert launchers == ["keyboard/input.keyboard"], launchers
                    tap(frame, "input.keyboard")
                    keyboard = until("setup keyboard", lambda f: control(f, "screen-keyboard.toggle"))
                    assert not any("/input.keyboard" in n["id"] for n in keyboard["nodes"])
                    tap(keyboard, "screen-keyboard.toggle")
                    frame = until("closed keyboard", lambda f: control(f, "input.keyboard")
                                  and not control(f, "screen-keyboard.toggle"))
                    assert control(frame, "setup.language.0")
                assert list(hosts(child.pid).values()) == [setup_pid]
                if image_icons and step == "icons.ascii":
                    tap(frame, "setup.icons.image")
                    require_image("Setup")
                    smoke.wait_for_output_quiet(master, output, child)
                    output.clear()
                tap(frame, f"setup.{action}")
            frame = until("first-run guide", lambda f: control(f, "first-run-guide.close") or home_ready(f))
            if control(frame, "first-run-guide.close"):
                tap(frame, "first-run-guide.close")
            frame = until("Home", lambda f: home_ready(f) and not Path(f"/proc/{setup_pid}").exists())
            if image_icons:
                require_image("Home")
                launcher = next(n["id"] for n in frame["nodes"] if "home.entry." in n["id"] and n["name"] == "Launcher")
                smoke.wait_for_output_quiet(master, output, child)
                output.clear()
                tap(frame, launcher)
                until("Launcher", lambda f: f["page"] == "Launcher" and control(f, "launcher.item.builtin.editor"))
                require_image("Launcher")
                smoke.wait_for_output_quiet(master, output, child)
                output.clear()
                send(b"v")
                require_image("Launcher details")
                return
            frame = check_help("home", home_ready)
            home = hosts(child.pid)
            home_pid, = home.values()
            print(f"PASS: Setup PID {setup_pid} exited, Home PID {home_pid} ready", flush=True)
            launcher = next(n["id"] for n in frame["nodes"] if "home.entry." in n["id"] and n["name"] == "Launcher")
            for app, (page, identifier) in APPS.items():
                tap(frame, launcher)
                target = f"page/launcher.item.builtin.{app}"
                frame = until(target, lambda f: f["page"] == "Launcher" and control(f, target))
                active = hosts(child.pid)
                assert home.items() < active.items(), active
                launcher_pid, = set(active.values()) - {home_pid}
                if app == "command-line":
                    frame = check_help("launcher", lambda f: control(f, target))
                tap(frame, target)
                frame = until(app, lambda f: window_ready(f, page, identifier)
                              and not Path(f"/proc/{launcher_pid}").exists())
                window = smoke.selected_window(frame)
                active = hosts(child.pid)
                pid = active[window]
                assert pid not in (launcher_pid, home_pid) and active == {**home, window: pid}, active
                assert "Background tasks are not ready" not in "\n".join(frame["lines"]), app
                if app != "command-line":
                    frame = check_help(app, lambda f: window_ready(f, page, identifier))
                if app == "editor":
                    assert not control(frame, "editor.menu.Script")
                tap(frame, f"workspace.close.{window}")
                # A new script starts with an unsaved shebang. The native terminal has a live shell.
                confirm = ".action.discard" if app == "script-editor" else ".action.stop-and-close"
                frame = until("close window", lambda f: f["page"] == "Home" or control(f, confirm))
                if control(frame, confirm):
                    tap(frame, confirm)
                frame = until(f"close {app}", lambda f: home_ready(f) and hosts(child.pid) == home
                              and not Path(f"/proc/{pid}").exists())
                print(f"PASS: Launcher PID {launcher_pid}, {app} PID {pid}, back to Home PID {home_pid}", flush=True)
        finally:
            if child.poll() is None:
                child.terminate()
                deadline = time.monotonic() + 8
                while child.poll() is None and time.monotonic() < deadline:
                    smoke.read_available(master, output, 0.05)
                smoke.signal_process_group(child, signal.SIGKILL)
                child.wait(timeout=5)
            after = termios.tcgetattr(slave)
            os.close(master)
            os.close(slave)
            assert after == before, "terminal settings were not restored"


if __name__ == "__main__":
    main()

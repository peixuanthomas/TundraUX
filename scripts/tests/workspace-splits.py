#!/usr/bin/env python3
"""Exercise incremental splits and app selection in an isolated Linux or macOS PTY."""
import fcntl
import importlib.util
import json
import os
from pathlib import Path
import pty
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


def main():
    if sys.platform not in ("linux", "darwin"):
        raise SystemExit("This workspace split test requires Linux or macOS.")
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/tundra-shell").resolve()
    cli = binary
    # Keep the macOS home short enough for the Command Line prompt and test input.
    parent = "/private/tmp" if sys.platform == "darwin" else None
    with tempfile.TemporaryDirectory(prefix="tundra-splits-", dir=parent) as temporary:
        env = dict(os.environ, TERM="xterm-256color", LC_ALL="C.UTF-8")
        if sys.platform == "darwin":
            home = Path(temporary)
            (home / ".Trash").mkdir()
            env.update(HOME=str(home), TMPDIR=str(home))
        for key in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"):
            folder = Path(temporary) / key.lower()
            folder.mkdir(mode=0o700)
            env[key] = str(folder)
        for key, value in [("automation.enabled", "true"), ("language", "en-US"), ("motion", "reduced"), ("icon-mode", "ascii")]:
            result = subprocess.run([str(cli), "config", "set", key, value], env=env, capture_output=True, timeout=15)
            assert result.returncode == 0, result.stderr
        if sys.platform == "darwin":
            # The smaller macOS catalog needs extra rows to exercise chooser scrolling.
            for path in ("/bin/echo", "/bin/pwd", "/bin/date", "/bin/ls"):
                result = subprocess.run([str(cli), "launcher", "pin", path], env=env, capture_output=True, timeout=15)
                assert result.returncode == 0, result.stderr
        master, slave = pty.openpty()
        before = termios.tcgetattr(slave)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 39, 217, 0, 0))
        os.set_blocking(master, False)
        output = bytearray()
        child = subprocess.Popen([str(binary)], env=env, stdin=slave, stdout=slave, stderr=slave, start_new_session=True)

        def send(value):
            smoke.write_events_while_draining_output(master, (value,), output, 5)

        def snapshot():
            # Four large panes can take more than 500 ms to transfer on macOS.
            return smoke.control_snapshot(master, output, child, cli, env, timeout=15, request_ms=2500)

        def until(predicate, timeout=15):
            deadline = time.monotonic() + timeout
            current = None
            while time.monotonic() < deadline:
                current = snapshot()
                if predicate(current):
                    return current
                smoke.read_available(master, output, 0.02)
            raise AssertionError(f"UI condition timed out on {current['page']}\n" + "\n".join(current["lines"]))

        def find(frame, suffix):
            return next(node for node in frame["nodes"] if node["id"].endswith(suffix))

        def tap(frame, suffix, button=0):
            node = next(node for node in frame["nodes"] if node["id"].endswith(suffix) and node["actionable"])
            x, y = smoke.control_position(frame, node["id"])
            send(f"\x1b[<{button};{x};{y}M\x1b[<{button};{x};{y}m".encode())

        def titles(frame):
            return [node for node in frame["nodes"] if "workspace.title." in node["id"]]

        def dividers(frame):
            return [node for node in frame["nodes"] if "workspace.divider." in node["id"]]

        def drag_divider(frame, index, dx, dy):
            divider = dividers(frame)[index]
            assert divider["actions"] == ["drag"]
            x, y = smoke.control_position(frame, divider["id"])
            x2, y2 = x + dx, y + dy
            send(f"\x1b[<0;{x};{y}M\x1b[<32;{x2};{y2}M".encode())
            until(lambda f: not titles(f) and not dividers(f))
            send(f"\x1b[<0;{x2};{y2}m".encode())
            return until(lambda f: len(titles(f)) == len(titles(frame)))

        def swap_panes(frame, source, target):
            slots = titles(frame)
            expected = [node["id"] for node in slots]
            dragged = expected[source]
            assert "drag" in slots[source]["actions"]
            x, y = smoke.control_position(frame, dragged)
            tx, ty = smoke.control_position(frame, expected[target])
            ty += 3  # Drop inside the other application, away from its title.
            expected[source], expected[target] = expected[target], expected[source]
            send(f"\x1b[<0;{x};{y}M\x1b[<32;{tx};{ty}M\x1b[<0;{tx};{ty}m".encode())
            frame = until(lambda f: [node["id"] for node in titles(f)] == expected)
            assert titles(frame)[target]["selected"]
            assert [node["rect"] for node in titles(frame)] == [node["rect"] for node in slots]
            return frame

        def chooser(frame):
            return any(node["id"].endswith("workspace.choose.query") for node in frame["nodes"])

        def chooser_scrollbar(frame, part):
            return next(node for node in frame["nodes"]
                        if "workspace.choose" in node["id"]
                        and node["id"].endswith(f"scrollbar.vertical/{part}"))

        def home_ready(frame):
            return frame["page"] == "Home" and any(
                "home.entry." in node["id"] and node["actionable"] for node in frame["nodes"]
            )

        def open_launcher(frame):
            launcher = next(node for node in frame["nodes"] if "home.entry." in node["id"] and node["name"] == "Launcher")
            tap(frame, launcher["id"])
            frame = until(lambda frame: frame["page"] == "Launcher" and any("launcher.item." in node["id"] for node in frame["nodes"]))
            assert not any(node["id"].startswith("workspace/") or "workspace.taskbar." in node["id"] for node in frame["nodes"])
            assert not any("workspace.title." in node["id"] for node in frame["nodes"])
            return frame

        def choose(query, suffix):
            until(chooser)
            send(b"\x1b[200~" + query.encode() + b"\x1b[201~")
            current = until(lambda frame: any(node["id"].endswith(suffix) and node["actionable"] for node in frame["nodes"]))
            tap(current, suffix)
            return until(lambda frame: not chooser(frame))

        def resize(width, height, count):
            fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
            os.kill(shell_pid, signal.SIGWINCH)
            return until(lambda frame: (frame["width"], frame["height"]) == (width, height) and len(titles(frame)) == count)

        try:
            if os.geteuid() == 0:
                assert smoke.wait_for_output(master, output, b"any other key cancels: ", child, 5)
                send(b"y")
            for _ in range(16):
                current = snapshot()
                if home_ready(current):
                    break
                if current["page"] == "Home" and not any(node["id"].startswith("modal/") for node in current["nodes"]):
                    smoke.read_available(master, output, 0.1)
                    continue
                send(b"\x1b[20~" if current["page"] == "FirstRunSetup" and not any(node["id"].startswith("modal/") for node in current["nodes"]) else b"\r")
                smoke.read_available(master, output, 0.1)
            current = until(home_ready)
            sessions = subprocess.run([str(cli), "ui", "sessions"], env=env, capture_output=True, text=True, timeout=15)
            assert sessions.returncode == 0, sessions.stderr
            shell_pid = next(session["pid"] for session in json.loads(sessions.stdout)["sessions"] if session["session"] == current["session"])
            current = open_launcher(current)
            tap(current, "launcher.item.builtin.editor", button=2)
            current = until(lambda frame: any(node["name"] == "Add to Home" and node["actionable"] for node in frame["nodes"]))
            tap(current, next(node["id"] for node in current["nodes"] if node["name"] == "Add to Home"))
            send(b"\x1b")
            current = until(home_ready)
            editor_shortcut = next(node for node in current["nodes"] if "home.entry." in node["id"] and node["name"] == "Editor")
            tap(current, editor_shortcut["id"], button=2)
            current = until(lambda frame: any(node["name"] == "Remove from Home" and node["actionable"] for node in frame["nodes"]))
            tap(current, next(node["id"] for node in current["nodes"] if node["name"] == "Remove from Home"))
            current = until(lambda frame: not any(node["id"] == editor_shortcut["id"] for node in frame["nodes"]))
            current = open_launcher(current)
            assert find(current, "launcher.item.builtin.editor")["actionable"]
            tap(current, "launcher.item.builtin.logs")
            current = until(lambda frame: frame["page"] == "Logs" and len(titles(frame)) == 1)
            source = titles(current)[0]["id"].rsplit(".", 1)[1]
            send(b"\x17b")
            current = open_launcher(until(home_ready))
            send(b"\x1b")
            current = until(home_ready)
            tap(current, f"workspace.taskbar.{source}")
            current = until(lambda frame: frame["page"] == "Logs" and len(titles(frame)) == 1)
            print("PASS: Launcher is a catalog; adding and removing a Home shortcut leaves the app and live windows available")

            original = titles(current)[0]["rect"]
            assert not any("workspace.maximize." in node["id"] for node in current["nodes"])
            send(b"\x17v")
            current = until(chooser)
            assert find(current, "workspace.choose.query")["rect"]["x"] > 108
            send(b"\x1b")
            current = until(lambda frame: not chooser(frame) and len(titles(frame)) == 1)
            assert find(current, f"workspace.title.{source}")["rect"] == original
            print("PASS: Ctrl+W,v opens the right-hand selector and Escape restores the original pane")

            resize(217, 20, 1)
            send(b"\x17v")
            current = until(chooser)
            track = chooser_scrollbar(current, "track")
            thumb = chooser_scrollbar(current, "thumb")
            selected = next(node["id"] for node in current["nodes"] if "workspace.choose" in node["id"] and node["role"] == "listitem" and node["selected"])
            x, y = track["rect"]["x"] + 1, track["rect"]["y"] + 1
            send(f"\x1b[<65;{x};{y}M".encode() * 6)
            until(lambda frame: chooser_scrollbar(frame, "thumb")["rect"]["y"] > thumb["rect"]["y"])
            send(f"\x1b[<64;{x};{y}M".encode() * 6)
            current = until(lambda frame: any(node["id"] == selected and node["selected"] for node in frame["nodes"]))
            assert chooser_scrollbar(current, "thumb")["rect"] == thumb["rect"]
            send(b"\x1b")
            until(lambda frame: not chooser(frame))
            resize(108, 20, 1)
            print("PASS: wheel scrolls the compact app picker and preserves its selection")

            send(b"\x17v")
            current = choose("Settings", "application.settings")
            current = until(lambda frame: len(titles(frame)) == 2 and frame["page"] == "Settings")
            print("PASS: a searched application starts as an independent second pane")
            settings = smoke.selected_window(current)
            current = resize(146, 48, 2)
            tap(current, f"workspace.split.{settings}")
            current = until(lambda frame: any(node["id"].endswith("workspace.left-right") for node in frame["nodes"]))
            assert find(current, "workspace.left-right")["enabled"]
            assert find(current, "workspace.top-bottom")["enabled"]
            tap(current, "workspace.left-right")
            choose("Explorer", "application.explorer")
            current = until(lambda frame: len(titles(frame)) == 3 and frame["page"] == "Explorer")
            windows = [node["id"] for node in titles(current)]
            assert [node["rect"]["x"] for node in titles(current)] == [1, 50, 99]
            send(b"\x17h")
            until(lambda frame: smoke.selected_window(frame) == settings)
            resize(145, 20, 2)
            current = resize(146, 20, 3)
            assert [node["id"] for node in titles(current)] == windows
            assert smoke.selected_window(current) == settings
            tap(current, f"workspace.minimize.{settings}")
            current = until(lambda frame: len(titles(frame)) == 2)
            tap(current, f"workspace.taskbar.{settings}")
            current = until(lambda frame: len(titles(frame)) == 3)
            assert [node["id"] for node in titles(current)] == windows
            current = swap_panes(current, 0, 2)
            current = swap_panes(current, 2, 0)
            print("PASS: dragging across three columns exchanges only the two outer windows")
            tap(current, "workspace.close." + windows[-1].rsplit(".", 1)[1])
            until(lambda frame: len(titles(frame)) == 2)
            print("PASS: three portrait panes preserve order and focus across resize and restore")

            current = resize(108, 39, 2)
            left = find(current, f"workspace.title.{source}")["rect"]
            tap(current, f"workspace.title.{settings}")
            send(b"\x17s")
            current = choose("Explorer", "application.explorer")
            current = until(lambda frame: len(titles(frame)) == 3)
            print("PASS: the second pane splits into a T layout")
            assert find(current, f"workspace.title.{source}")["rect"] == left
            current = swap_panes(current, 2, 0)
            current = swap_panes(current, 0, 2)
            print("PASS: dragging between the bottom-right and full-height left pane keeps the T layout")
            tap(current, f"workspace.title.{source}")
            send(b"\x17s")
            current = choose("Settings", "application.settings")
            current = until(lambda frame: len(titles(frame)) == 4)
            focused = next(node for node in titles(current) if node["selected"])
            focused_id = focused["id"].rsplit(".", 1)[1]
            assert len({node["id"] for node in titles(current)}) == 4
            tap(current, f"workspace.split.{focused_id}")
            current = until(lambda frame: any(node["id"].endswith("workspace.top-bottom") for node in frame["nodes"]))
            assert not find(current, "workspace.left-right")["enabled"]
            assert not find(current, "workspace.top-bottom")["enabled"]
            send(b"\x1b")
            until(lambda frame: not any(node["id"].endswith("workspace.top-bottom") for node in frame["nodes"]))
            resize(108, 20, 2)
            current = resize(217, 39, 4)
            assert any(node["id"].endswith(f"workspace.title.{focused_id}") and node["selected"] for node in titles(current))
            print("PASS: T layout, four independent panes, disabled actions, and resize restoration")

            current = resize(180, 50, 4)
            original = [node["rect"] for node in titles(current)]
            assert len(dividers(current)) == 4
            current = drag_divider(current, 0, 9, 0)
            moved = [node["rect"] for node in titles(current)]
            assert moved[2]["x"] == original[2]["x"] + 9
            assert moved[1::2] == original[1::2] and len(dividers(current)) == 2
            current = drag_divider(current, 0, -8, 0)
            assert [node["rect"] for node in titles(current)] == original
            assert len(dividers(current)) == 4
            current = drag_divider(current, 2, 0, 3)
            moved = [node["rect"] for node in titles(current)]
            assert moved[1]["y"] == original[1]["y"] + 3
            assert moved[2:] == original[2:]
            assert smoke.selected_window(current) == focused_id
            current = resize(217, 39, 4)
            print("PASS: grid dividers resize one pair, snap back into alignment and unlock the other direction")

            tap(current, f"workspace.split.{focused_id}")
            current = until(lambda frame: any(node["id"].endswith(f"workspace.maximize.{focused_id}") for node in frame["nodes"]))
            tap(current, f"workspace.maximize.{focused_id}")
            current = until(lambda frame: len(titles(frame)) == 1)
            tap(current, f"workspace.taskbar.{source}")
            current = until(lambda frame: len(titles(frame)) == 1 and frame["page"] == "Logs")
            send(b"\x17v")
            current = choose("Settings", f"window.{settings}")
            current = until(lambda frame: len(titles(frame)) == 2)
            assert any(node["id"].endswith(f"workspace.title.{settings}") for node in titles(current))
            print("PASS: full screen clears the layout; minimized-window selection restores the same instance")

            send(b"\x17s")
            choose("Command Line", "builtin.command-line")
            until(lambda frame: frame["page"] == "CommandLine")
            send(b"\x17vtundra_native_check")
            current = until(lambda frame: "vtundra_native_check" in "\n".join(frame["lines"]))
            assert not chooser(current)
            assert len(titles(current)) == 3
            send(b"\x1c")
            print("PASS: the native terminal receives Ctrl+W without entering workspace split mode")
        finally:
            if child.poll() is None:
                os.kill(child.pid, signal.SIGTERM)
                deadline = time.monotonic() + 8
                while child.poll() is None and time.monotonic() < deadline:
                    smoke.read_available(master, output, 0.05)
                if child.poll() is None:
                    child.kill()
                child.wait(timeout=5)
            assert termios.tcgetattr(slave) == before, "terminal settings were not restored"
            os.close(master)
            os.close(slave)


if __name__ == "__main__":
    main()

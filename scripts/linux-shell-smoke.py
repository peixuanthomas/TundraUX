#!/usr/bin/env python3
"""Verify mouse flood handling and button releases, then stop the shell cleanly.

This intentionally uses only the Python standard library so Ubuntu CI can verify
keyboard priority, terminal input, and lifecycle without a desktop session or
third-party test harness.
"""

from __future__ import annotations

import fcntl
import json
import os
import pty
import pwd
import re
import select
import shlex
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time
import unicodedata
from pathlib import Path
from typing import Iterable, Optional

MOUSE_CAPTURE_SEQUENCE = b"\x1b[?1003h"
FRAME_BEGIN = b"\x1b[?2026h"
FRAME_END = b"\x1b[?2026l"
# One character gives the Launcher search field an unambiguous output marker
# even when the renderer only writes the cells that changed.
KEYBOARD_SENTINEL = "Ω".encode("utf-8")
KEYBOARD_SENTINEL_SEQUENCE = KEYBOARD_SENTINEL
MOUSE_FLOOD_EVENT_COUNT = int(os.environ.get("TUNDRA_PTY_MOUSE_EVENT_COUNT", "64"))
MOUSE_FLOOD_WRITE_TIMEOUT = 8.0
KEYBOARD_SENTINEL_TIMEOUT = float(
    os.environ.get("TUNDRA_PTY_KEYBOARD_TIMEOUT", "0.25")
)
SHELL_READY_TIMEOUT = 20.0
MAX_CAPTURED_OUTPUT_BYTES = 16 * 1024 * 1024
DIAGNOSTIC_OUTPUT_BYTES = 64 * 1024
CHECK_CRASH_SCREEN = os.environ.get("TUNDRA_PTY_CHECK_CRASH") == "1"


def append_output(output: bytearray, chunk: bytes) -> None:
    if len(output) + len(chunk) > MAX_CAPTURED_OUTPUT_BYTES:
        raise SystemExit(
            "tundra-shell produced more than "
            f"{MAX_CAPTURED_OUTPUT_BYTES // (1024 * 1024)} MiB during PTY smoke; "
            "this usually indicates an unbounded redraw loop"
        )
    output.extend(chunk)


def output_diagnostic(output: bytearray) -> str:
    return bytes(output[-DIAGNOSTIC_OUTPUT_BYTES:]).decode(errors="replace")


def read_available(fd: int, output: bytearray, timeout: float) -> None:
    readable, _, _ = select.select([fd], [], [], timeout)
    if not readable:
        return
    try:
        chunk = os.read(fd, 65536)
    except OSError:
        return
    if chunk:
        append_output(output, chunk)


def wait_for_output(
    fd: int,
    output: bytearray,
    sequence: bytes,
    child: subprocess.Popen,
    timeout: float,
    start_offset: int = 0,
    ignore_spaces: bool = False,
) -> bool:
    deadline = time.monotonic() + timeout
    def contains_sequence() -> bool:
        if output.find(sequence, start_offset) >= 0:
            return True
        # Ratatui can switch styles between a border and its title.
        visible = re.sub(rb"\x1b\[[0-?]*[ -/]*[@-~]", b"", bytes(output[start_offset:]))
        if ignore_spaces:
            # Ratatui can skip already-blank cells with cursor positioning.
            return sequence.replace(b" ", b"") in visible.replace(b" ", b"")
        return sequence in visible

    while not contains_sequence() and time.monotonic() < deadline:
        if child.poll() is not None:
            return False
        read_available(fd, output, 0.1)
    return contains_sequence()


def wait_for_output_quiet(
    fd: int,
    output: bytearray,
    child: subprocess.Popen,
    quiet_period: float = 0.05,
    timeout: float = 2.0,
) -> bool:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if child.poll() is not None:
            return False
        previous_size = len(output)
        read_available(fd, output, quiet_period)
        if len(output) == previous_size:
            return True
    return False


def check_synchronized_repaints(output: bytearray, operation: str) -> None:
    *frames, tail = output.split(FRAME_END)
    for index, frame in enumerate(frames):
        if not frame.startswith(FRAME_BEGIN) or FRAME_BEGIN in frame[len(FRAME_BEGIN):]:
            raise SystemExit(f"{operation} sent a malformed synchronized frame {index}: {frame[:120]!r}")
    if not frames or tail:
        raise SystemExit(f"{operation} did not send complete synchronized frames: {tail[:120]!r}")


def mouse_motion_events(count: int) -> Iterable[bytes]:
    for index in range(count):
        yield (
            f"\x1b[<35;{index % 140 + 1};{(index // 140) % 40 + 1}M".encode(
                "ascii"
            )
        )


def write_events_while_draining_output(
    fd: int,
    events: Iterable[bytes],
    output: bytearray,
    timeout: float,
) -> float:
    started_at = time.monotonic()
    deadline = started_at + timeout
    for event_index, event in enumerate(events):
        offset = 0
        view = memoryview(event)
        while offset < len(event):
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise SystemExit(
                    "tundra-shell did not consume the terminal event stream "
                    f"within {timeout:.1f}s (stalled at event {event_index})"
                )

            readable, writable, _ = select.select(
                [fd], [fd], [], min(0.05, remaining)
            )
            if readable:
                try:
                    chunk = os.read(fd, 65536)
                except BlockingIOError:
                    chunk = b""
                except OSError as error:
                    raise SystemExit(
                        f"could not read shell output during input flood: {error}"
                    ) from error
                if chunk:
                    append_output(output, chunk)
            if writable:
                try:
                    written = os.write(fd, view[offset:])
                except BlockingIOError:
                    continue
                except OSError as error:
                    raise SystemExit(
                        "could not inject terminal event "
                        f"{event_index} at byte {offset}: {error}"
                    ) from error
                offset += written

    return time.monotonic() - started_at


def signal_process_group(child: subprocess.Popen, signal_number: int) -> None:
    if child.poll() is not None:
        return
    try:
        os.killpg(child.pid, signal_number)
    except ProcessLookupError:
        pass


def control_snapshot(master, output, child, cli, env, timeout=5.0):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        request = subprocess.Popen(
            [str(cli), "ui", "snapshot", "--timeout", "500"],
            env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        try:
            while True:
                try:
                    stdout, stderr = request.communicate(timeout=0.02)
                    break
                except subprocess.TimeoutExpired:
                    read_available(master, output, 0)
                if child.poll() is not None or time.monotonic() >= deadline:
                    raise SystemExit("Shell snapshot timed out:\n" + output_diagnostic(output))
            last = json.loads(stdout) if stdout else {"stderr": stderr.decode(errors="replace")}
            if request.returncode == 0 and last.get("ok") and last.get("snapshot", {}).get("nodes"):
                return last["snapshot"]
            read_available(master, output, 0.05)
        finally:
            if request.poll() is None:
                request.kill()
                request.communicate()
    raise SystemExit(f"Shell did not publish a usable snapshot: {last}")


def control_position(snapshot, identifier):
    node = next((node for node in snapshot["nodes"] if node["id"] == identifier), None)
    if node is None or not node["actionable"]:
        raise SystemExit(f"Control {identifier!r} is unavailable: {snapshot}")
    rect = node["rect"]
    return rect["x"] + rect["width"] // 2 + 1, rect["y"] + rect["height"] // 2 + 1


def wait_for_snapshot(master, output, child, cli, env, description, predicate):
    deadline = time.monotonic() + 5.0
    while True:
        frame = control_snapshot(master, output, child, cli, env)
        if predicate(frame):
            return frame
        if time.monotonic() >= deadline:
            raise SystemExit(f"{description}: {json.dumps(frame, ensure_ascii=False)}\n"
                             + output_diagnostic(output))
        read_available(master, output, 0.05)


def selected_window(frame):
    return next(item["id"].rsplit(".", 1)[1] for item in frame["nodes"]
                if "workspace.title." in item["id"] and item["selected"])


def wait_for_terminal_prompt(master, output, child, cli, env, directory=None, window=None):
    username = pwd.getpwuid(os.geteuid()).pw_name

    def ready(frame):
        if frame["page"] != "CommandLine" or (window is not None and selected_window(frame) != window):
            return False
        terminal = next((node for node in frame["nodes"] if node["role"] == "terminal"
                         and node["enabled"] and node["actionable"] and node["focused"]), None)
        if terminal is None:
            return False
        prompt = next((line.strip() for line in reversed(terminal["text"].splitlines())
                       if line.strip()), "")
        if directory is not None:
            return prompt == f"○ {username}@{directory} >>"
        return prompt.startswith(f"○ {username}@/") and prompt.endswith(" >>")

    return wait_for_snapshot(master, output, child, cli, env,
                             f"Command Line did not show a ready prompt for {directory}", ready)


def ready_control_position(master, output, child, cli, env, frame, identifier):
    def owner(snapshot):
        return next((item["id"] for item in snapshot["nodes"]
                     if "workspace.title." in item["id"] and item["selected"]), None)

    expected_owner = owner(frame)
    current = wait_for_snapshot(master, output, child, cli, env,
                                f"Control {identifier} is not ready in its original window",
                                lambda current: current["page"] == frame["page"]
                                and owner(current) == expected_owner
                                and any(item["id"] == identifier and item["enabled"]
                                        and item["actionable"] for item in current["nodes"]))
    return control_position(current, identifier)


def restore_window(master, output, child, cli, env, identifier, page, exited=None):
    # Independent child AppHosts do not restore their caller when they exit.
    def ready(frame):
        return (frame["page"] == page
                and any(item["id"].endswith(f"workspace.title.{identifier}") and item["selected"]
                        for item in frame["nodes"])
                and any(item["id"].startswith("page/") and item["actionable"]
                        for item in frame["nodes"]))

    frame = wait_for_snapshot(master, output, child, cli, env, f"{page} window cannot be restored",
                              lambda frame: (exited is None or not any(item["id"].endswith(
                                  (f"workspace.title.{exited}", f"workspace.taskbar.{exited}"))
                                  for item in frame["nodes"]))
                              and (ready(frame) or any(item["id"].endswith(f"workspace.taskbar.{identifier}")
                                   and item["actionable"] for item in frame["nodes"])))
    if not ready(frame):
        item = next(item for item in frame["nodes"]
                    if item["id"].endswith(f"workspace.taskbar.{identifier}") and item["actionable"])
        x, y = ready_control_position(master, output, child, cli, env, frame, item["id"])
        os.write(master, f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode())
    return wait_for_snapshot(master, output, child, cli, env, f"{page} window did not restore", ready)


def open_home_entry(master, output, child, cli, env, label, page):
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline:
        frame = control_snapshot(master, output, child, cli, env)
        entry = next((item for item in frame["nodes"]
                      if "/home.entry." in item["id"]
                      and item["name"] == label and item["actionable"]), None)
        if frame["page"] == "Home" and entry is not None:
            break
        read_available(master, output, 0.05)
    else:
        raise SystemExit(f"Home entry {label!r} is unavailable: {frame}\n" + output_diagnostic(output))
    x, y = ready_control_position(master, output, child, cli, env, frame, entry["id"])
    os.write(master, f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode())
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline:
        frame = control_snapshot(master, output, child, cli, env)
        if frame["page"] == page:
            return frame
        read_available(master, output, 0.05)
    raise SystemExit(f"Home entry {label!r} did not open its page: {frame}\n" + output_diagnostic(output))


def launcher_ready(frame):
    if frame["page"] != "Launcher":
        return False
    if any("workspace.title." in item["id"] or "workspace.taskbar." in item["id"]
           for item in frame["nodes"]):
        raise SystemExit("Launcher exposed normal workspace windows")
    return (any(item["id"].endswith("/launcher.search") and item["focused"] and item["actionable"]
                for item in frame["nodes"])
            and any(item["id"].endswith("/launcher.item.builtin.command-line")
                    and item["enabled"] and item["actionable"] and item["selected"]
                    for item in frame["nodes"]))


def open_launcher_entry(master, output, child, cli, env, label, page):
    wait_for_snapshot(master, output, child, cli, env, "Home is not ready",
                      lambda frame: frame["page"] == "Home" and any(
                          item["name"] == "Launcher" and item["actionable"]
                          for item in frame["nodes"]))
    os.write(master, b"\x1b[H\x1b[C\r")
    wait_for_snapshot(master, output, child, cli, env, "Launcher search is not ready", launcher_ready)
    os.write(master, label.encode() + b"\r")
    return wait_for_snapshot(master, output, child, cli, env, f"Launcher did not open {label}",
                             lambda frame: frame["page"] == page)


def check_status_details(master, output, child, cli, env):
    frame = control_snapshot(master, output, child, cli, env)
    page = frame["page"]
    x, y = ready_control_position(master, output, child, cli, env, frame, "chrome/shell.status")
    os.write(master, f"\x1b[<0;{x};{y}M".encode())
    read_available(master, output, 0.1)
    frame = control_snapshot(master, output, child, cli, env)
    if frame["page"] != page or any(item["id"].startswith("modal/") for item in frame["nodes"]):
        raise SystemExit(f"status details opened before mouse release: {frame}")
    for keys, opened in [(f"\x1b[<0;{x};{y}m".encode(), True), (b"\x1b", False)]:
        os.write(master, keys)
        deadline = time.monotonic() + 5.0
        while time.monotonic() < deadline:
            frame = control_snapshot(master, output, child, cli, env)
            close = any(item["id"].startswith("modal/notification.")
                        and item["id"].endswith(".action.close") and item["actionable"]
                        for item in frame["nodes"])
            modal = any(item["id"] == "modal" or item["id"].startswith("modal/")
                        for item in frame["nodes"])
            if frame["page"] == page and (
                close and any("Notifications" in line for line in frame["lines"])
                if opened else not modal
            ):
                break
            read_available(master, output, 0.05)
        else:
            raise SystemExit(f"status details did not become open={opened} on {page}: {frame}\n" + output_diagnostic(output))


def painted_screen_lines(data: bytes, columns: int, rows: int) -> list[str]:
    """Read ASCII cells from a complete Ratatui repaint and its later diffs."""
    screen = [[" "] * columns for _ in range(rows)]
    x = y = 0
    for token in re.findall(r"\x1b\[[0-?]*[ -/]*[@-~]|[\s\S]", data.decode(errors="replace")):
        if token.startswith("\x1b["):
            command, raw = token[-1], token[2:-1]
            if not re.fullmatch(r"[0-9;]*", raw):
                continue
            values = [int(value or "0") for value in raw.split(";")]
            amount = values[0] or 1
            if command in "Hf":
                y = amount - 1
                x = ((values[1] if len(values) > 1 else 1) or 1) - 1
            elif command == "G":
                x = amount - 1
            elif command == "d":
                y = amount - 1
            elif command in "ABCD":
                x += amount * ((command == "C") - (command == "D"))
                y += amount * ((command == "B") - (command == "A"))
            elif command == "J" and values[0] in (2, 3):
                screen = [[" "] * columns for _ in range(rows)]
            elif command == "K" and 0 <= y < rows:
                start, end = (0, columns) if values[0] == 2 else ((0, x + 1) if values[0] == 1 else (x, columns))
                for column in range(max(0, start), min(columns, end)):
                    screen[y][column] = " "
        elif token == "\r":
            x = 0
        elif token == "\n":
            y += 1
        elif token.isprintable() and not unicodedata.combining(token):
            width = 2 if unicodedata.east_asian_width(token) in "WF" else 1
            if 0 <= y < rows and 0 <= x < columns:
                screen[y][x] = token if width == 1 else " "
                if width == 2 and x + 1 < columns:
                    screen[y][x + 1] = " "
            x += width
    return ["".join(row) for row in screen]


def painted_label_position(data: bytes, label: str, columns: int, rows: int, first_row: int = 0) -> tuple[int, int]:
    """Locate an ASCII label in a complete Ratatui repaint; return SGR coordinates."""
    screen = painted_screen_lines(data, columns, rows)
    for row, cells in enumerate(screen[first_row:], start=first_row):
        column = cells.find(label)
        if column >= 0:
            return column + 1, row + 1
    raise SystemExit(f"Button {label!r} was not painted:\n" + "\n".join(screen))


def wait_for_painted_text(fd, output, label, child, present=True, timeout=5.0):
    deadline = time.monotonic() + timeout
    columns, rows = os.get_terminal_size(fd)
    while True:
        visible = any(label in line for line in painted_screen_lines(output, columns, rows))
        if visible == present:
            return True
        if child.poll() is not None or time.monotonic() >= deadline:
            return False
        read_available(fd, output, 0.1)


def check_management_menu(master: int, slave: int, output: bytearray, child: subprocess.Popen, cli, env) -> None:
    """Exercise the real Network UI without submitting any system operation."""
    interfaces = json.loads(subprocess.check_output(["ip", "-j", "address", "show"]))
    first_interface = next(
        (entry["ifname"] for entry in interfaces if entry.get("ifname") not in (None, "lo")),
        None,
    )
    if first_interface is None:
        raise SystemExit("management PTY requires a visible network interface")
    open_launcher_entry(master, output, child, cli, env, "Network", "Management")

    def more_button(columns, rows, timeout=10.0):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            frame = control_snapshot(master, output, child, cli, env)
            more = next((item for item in frame["nodes"]
                         if "management.action.Some(Network).more_actions." in item["id"]
                         and item["actionable"]), None)
            if frame["page"] == "Management" and (frame["width"], frame["height"]) == (columns, rows) and more:
                return frame, more
            read_available(master, output, 0.05)
        raise SystemExit(f"Network did not expose More actions at {columns}x{rows}: {frame}\n" + output_diagnostic(output))

    def menu_shown(frame):
        return any(item["role"] == "dialog" and ".more-actions" in item["id"]
                   for item in frame["nodes"])

    more_button(*os.get_terminal_size(master))

    # Read the button from the resized frame: common actions can move it.
    repaint_offset = len(output)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 22, 108, 0, 0))
    os.kill(child.pid, signal.SIGWINCH)
    frame, more = more_button(108, 22, timeout=5.0)
    more_x, more_y = ready_control_position(master, output, child, cli, env, frame, more["id"])
    press_more = f"\x1b[<0;{more_x};{more_y}M".encode()
    release_more = f"\x1b[<0;{more_x};{more_y}m".encode()
    offset = len(output)
    os.write(master, f"\x1b[<35;{more_x};{more_y}M".encode() + press_more)
    read_available(master, output, 0.2)
    if menu_shown(control_snapshot(master, output, child, cli, env)):
        raise SystemExit("More actions opened on mouse-down")
    os.write(master, b"\x1b[<32;108;3M\x1b[<0;108;3m")
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("management drag-out did not settle:\n" + output_diagnostic(output[offset:]))
    if menu_shown(control_snapshot(master, output, child, cli, env)):
        raise SystemExit("dragging out of More actions executed it")
    os.write(master, press_more + release_more)
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline:
        frame = control_snapshot(master, output, child, cli, env)
        if menu_shown(frame):
            break
        read_available(master, output, 0.05)
    else:
        raise SystemExit(f"More actions did not open after release: {frame}\n" + output_diagnostic(output[offset:]))
    offset = len(output)
    os.write(master, b"n")
    if not wait_for_output(master, output, b"TCP port", child, 5.0, offset, ignore_spaces=True):
        raise SystemExit("keyboard menu selection did not open diagnosis fields:\n" + output_diagnostic(output[offset:]))
    # Inspect the painted frame: closing a form need not redraw Search.
    offset = len(output)
    os.write(master, b"\x1b")
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline:
        read_available(master, output, 0.05)
        frame = bytes(output[repaint_offset:])
        try:
            painted_label_position(frame, "Search:", 108, 22)
        except SystemExit:
            continue
        try:
            painted_label_position(frame, "TCP port", 108, 22)
        except SystemExit:
            break
    else:
        raise SystemExit("diagnosis form did not return to the operation page:\n" + output_diagnostic(output[offset:]))
    # Search and clear through the combined input. The query remains read-only.
    offset = len(output)
    os.write(master, b"sunmatched-network-for-pty\r")
    if not wait_for_output(master, output, b"unmatched-network-for-pty", child, 5.0, offset):
        raise SystemExit("management search did not accept keyboard input")
    if not wait_for_output(master, output, b"No matching items", child, 5.0, offset, ignore_spaces=True):
        raise SystemExit("management search did not filter network rows")
    offset = len(output)
    os.write(master, b"\x15")
    if not wait_for_output(master, output, first_interface.encode(), child, 10.0, offset, ignore_spaces=True):
        raise SystemExit("clearing the combined search did not restore network rows")
    offset = len(output)
    os.write(master, b"\x17b")
    if not wait_for_output(master, output, b"Explorer", child, 5.0, offset):
        raise SystemExit("Network did not return to Home")
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("Home did not settle after management verification")


def check_package_and_log_views(master: int, slave: int, output: bytearray, child: subprocess.Popen, cli, env) -> None:
    """Visit read-only package views and the log menu through the real Shell."""
    columns = 140

    def step(keys: bytes, marker: bytes, label: str, timeout: float = 15.0) -> None:
        nonlocal columns
        offset = len(output)
        os.write(master, keys)
        deadline = time.monotonic() + 0.6
        while time.monotonic() < deadline:
            read_available(master, output, 0.05)
        # Force a complete frame: incremental terminal writes can leave the
        # expected title unchanged, especially after dismissing a small menu.
        columns = 139 if columns == 140 else 140
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, columns, 0, 0))
        os.kill(child.pid, signal.SIGWINCH)
        if not wait_for_output(master, output, marker, child, timeout, offset, ignore_spaces=True):
            raise SystemExit(f"{label}:\n" + output_diagnostic(output[offset:]))
        # Let modal entry/exit complete before injecting the next action.
        deadline = time.monotonic() + 0.6
        while time.monotonic() < deadline:
            read_available(master, output, 0.05)

    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 140, 0, 0))
    os.kill(child.pid, signal.SIGWINCH)
    wait_for_output_quiet(master, output, child, quiet_period=0.2)
    def category(keys, identifier, title, row=None):
        step(keys, title, f"Packages did not paint {identifier}", timeout=45.0)
        deadline = time.monotonic() + 45.0
        while time.monotonic() < deadline:
            frame = control_snapshot(master, output, child, cli, env)
            if (frame["page"] == "packages"
                    and any(item["id"].endswith(f"/packages.category.{identifier}")
                            and item["selected"] and item["actionable"] for item in frame["nodes"])
                    and not any(item["role"] == "progressbar" for item in frame["nodes"])
                    and (row is None or any(item["id"].endswith("/cell.0") and item["name"] == row
                                            for item in frame["nodes"]))):
                return
            read_available(master, output, 0.05)
        raise SystemExit(f"Packages did not activate {identifier}: {frame}")

    open_home_entry(master, output, child, cli, env, "Packages", "packages")
    category(b"", "installed", b"Installed")
    # Installed rows must return after leaving the full detail page, even
    # when a detail query targeted only the first package.
    if Path("/usr/bin/dpkg-query").is_file():
        installed = subprocess.check_output([
            "/usr/bin/dpkg-query", "-W", "-f=${db:Status-Abbrev} ${Package}\\n"
        ], env={**os.environ, "LC_ALL": "C.UTF-8"}).decode().splitlines()
        names = sorted({line[4:] for line in installed if line.startswith("ii ")})
        if len(names) >= 2:
            if not wait_for_output(master, output, names[1].encode(), child, 15.0):
                raise SystemExit("Installed package list did not load")
            step(b"\x1bOS", names[0].encode(), "Package detail did not load")
            wait_for_snapshot(master, output, child, cli, env, "Package details did not open",
                              lambda frame: any(item["id"].endswith("/packages.details.heading")
                                                and names[0] in item["name"] for item in frame["nodes"])
                              and not any("/packages.category." in item["id"] for item in frame["nodes"]))
            category(b"\x1bOS", "installed", names[1].encode(), row=names[1])
    for key, identifier, title in ((b"\x1b[17~", "search", b"Search"),
                                   (b"\x1b[19~", "updates", b"Updates"),
                                   (b"\x1b[18~", "installed", b"Installed")):
        category(key, identifier, title)
        if identifier == "search" and Path("/usr/bin/dpkg-query").is_file():
            category(b"GNU Bourne Again\r", "search", b"Bourne Again", row="bash")
    if Path("/usr/bin/dpkg-query").is_file() and len(names) >= 2:
        category(b"\x1b", "installed", names[1].encode(), row=names[1])
    # F3 opens each main category's maintenance page directly, without submitting writes.
    for root, identifier, title in ((b"\x1b[17~", "sources", b"Sources"),
                                    (b"\x1b[18~", "conflicts", b"Configuration conflicts"),
                                    (b"\x1b[19~", "status", b"Status and repair")):
        category(root + b"\x1bOR", identifier, title)
        category(b"\x1b[18~", "installed", b"Installed")
    step(b"\x17b", b"Explorer", "Packages did not return to Home")
    open_launcher_entry(master, output, child, cli, env, "Logs", "Logs")
    step(b"", b"UX log", "Logs did not open")
    step(b"f", b"Service scope", "Visible log filter shortcut did not open its form")
    step(b"\x1b", b"UX log", "Log filter cancellation did not restore its page")
    step(b"\x1b[21~", b"L Level", "Log More actions did not open")
    # End selects the explicit close action, and Space activates it.
    step(b"\x1b[F ", b"UX log", "Log menu close did not restore its page")
    step(b"\x1b[21~", b"L Level", "Log menu did not reopen")
    # Clicking outside the centered menu closes it without opening a covered
    # category or toolbar control. The layout tests check exact bounds/colors.
    step(b"\x1b[<0;3;6M\x1b[<0;3;6m", b"UX log", "Log menu outside click did not close it")
    step(b"\x17b", b"Explorer", "Logs did not return to Home")
    print("PASS: all six package views, detail return, visible log filters, and log menu keyboard/outside-click dismissal")


def check_keyboard_paste(master, output, child, start, cli, env):
    """Repeated pastes from an empty workspace clipboard keep the keyboard usable."""
    def click(*suffixes) -> None:
        current = control_snapshot(master, output, child, cli, env)
        identifier = next(node["id"] for node in current["nodes"]
                          if any(node["id"].endswith("/" + suffix) for suffix in suffixes))
        x, y = ready_control_position(master, output, child, cli, env, current, identifier)
        os.write(master, f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode())
        deadline = time.monotonic() + 0.7
        while time.monotonic() < deadline:
            read_available(master, output, 0.05)

    click("input.keyboard", "screen-keyboard.toggle")
    # Send the next clicks in one burst, including held movement inside each
    # keycap. The real CLI must receive every letter, including the repeated s.
    current = control_snapshot(master, output, child, cli, env)
    terminal_window = selected_window(current)
    positions = {}
    for letter in "asd":
        identifier = f"keyboard/screen-keyboard.letter.{letter}"
        x, y = ready_control_position(master, output, child, cli, env, current, identifier)
        rect = next(node["rect"] for node in current["nodes"] if node["id"] == identifier)
        positions[letter] = x, y, min(x + 1, rect["x"] + rect["width"])
    os.write(master, b"printf 'RAPID_%s\\n' ")
    reports = bytearray()
    for letter in "assd":
        x, y, moved_x = positions[letter]
        reports.extend(
            f"\x1b[<0;{x};{y}M\x1b[<32;{x};{y}M"
            f"\x1b[<32;{moved_x};{y}M\x1b[<0;{moved_x};{y}m".encode()
        )
    offset = len(output)
    os.write(master, reports + b"\r")
    if not wait_for_output(master, output, b"RAPID_assd", child, 5.0, offset):
        raise SystemExit("rapid keyboard clicks lost letters:\n" + output_diagnostic(output[offset:]))
    if not wait_for_output(master, output, b"[system exit code: 0]", child, 5.0, offset, ignore_spaces=True):
        raise SystemExit("rapid keyboard command did not complete")
    current = wait_for_terminal_prompt(master, output, child, cli, env, window=terminal_window)
    columns, rows = os.get_terminal_size(master)
    if any("No text to paste in the clipboard" in line for line in
           current["lines"] + painted_screen_lines(output, columns, rows)):
        raise SystemExit(f"Clipboard status was already visible before Paste: {current}\n"
                         + output_diagnostic(output[start:]))
    for _ in range(3):
        click("screen-keyboard.paste")
    click("input.keyboard", "screen-keyboard.toggle")
    # Ratatui can retain the first letter from the previous status message.
    if not wait_for_painted_text(master, output,
                                 "No text to paste in the clipboard", child):
        frame = control_snapshot(master, output, child, cli, env)
        painted = "\n".join(painted_screen_lines(output, columns, rows))
        raise SystemExit(f"empty paste did not show a clipboard message: {json.dumps(frame, ensure_ascii=False)}\n"
                         f"Painted:\n{painted}\nPTY:\n" + output_diagnostic(output[start:]))
    offset = len(output)
    os.write(master, b"printf 'PASTE_%s\\n' ALIVE\r")
    if not wait_for_output(master, output, b"PASTE_ALIVE", child, 5.0, offset):
        raise SystemExit("terminal stopped accepting commands after Paste")
    if not wait_for_output(master, output, b"[system exit code: 0]", child, 5.0, offset, ignore_spaces=True):
        raise SystemExit("command after Paste did not complete")
    wait_for_terminal_prompt(master, output, child, cli, env, window=terminal_window)
    print("PASS: rapid screen-keyboard clicks with small held movements, repeated empty-clipboard clicks and subsequent terminal command")


def check_crash_screen(master: int, output: bytearray, child: subprocess.Popen, isolated: Path, cli, env) -> None:
    # The existing final check leaves the power dialog open on Home.
    os.write(master, b"\x1b")
    wait_for_output_quiet(master, output, child, quiet_period=0.3)
    open_home_entry(master, output, child, cli, env, "Launcher", "Launcher")
    wait_for_snapshot(master, output, child, cli, env,
                      "Launcher did not offer Command Line for the crash-page test", launcher_ready)
    wait_for_output_quiet(master, output, child, quiet_period=0.3)
    offset = len(output)
    os.write(master, b"\r")
    if not wait_for_output(master, output, b" >>", child, 10.0, offset, ignore_spaces=True):
        raise SystemExit("embedded CLI did not start for crash-page test")
    wait_for_terminal_prompt(master, output, child, cli, env)
    offset = len(output)
    os.write(master, b"/debug test-watchdog-panic\r")
    for marker in (b"PANIC", b"Reason:", b"Version:", b"Component:", b"Location:", b"Full report:", b"R: Restart | Q: Exit"):
        if not wait_for_output(master, output, marker, child, 8.0, offset, ignore_spaces=True):
            raise SystemExit(f"crash page omitted {marker!r}:\n" + output_diagnostic(output[offset:]))
    reports = list(isolated.rglob("crash-*.json"))
    if len(reports) != 1:
        raise SystemExit(f"expected one intentional crash report, got {reports}")
    report = json.loads(reports[0].read_text())
    if report.get("panic", {}).get("payload") != "Intentional watchdog panic test requested from Command Line":
        raise SystemExit(f"unexpected crash: {report}")
    if not report["panic"]["source_line"] or not reports[0].with_suffix(".txt").is_file():
        raise SystemExit("crash page had no saved source location/text report")
    if b"Backtrace:" in output[offset:]:
        raise SystemExit("crash page displayed the full backtrace")
    os.write(master, b"q")
    deadline = time.monotonic() + 5.0
    while child.poll() is None and time.monotonic() < deadline:
        read_available(master, output, 0.05)
    if child.poll() is None:
        raise SystemExit("Q did not exit the crash page")
    print("PASS: crash reason/version/component/location/report, Q exit and saved report")


def check_permission_draft(master, slave, output, child, path, cli, env, explorer_window):
    original = path.stat()
    offset = len(output)
    os.write(master, b"\x1b[21;2~")
    if not wait_for_output(master, output, b"Properties", child, 5.0, offset):
        raise SystemExit("Explorer context menu did not offer Properties")
    wait_for_output_quiet(master, output, child, quiet_period=0.3)
    offset = len(output)
    # The text-file menu starts with Open, Cut, Copy, Rename, Delete, Properties.
    os.write(master, b"\x1b[B" * 5 + b"\r")
    if not wait_for_output(master, output, b"Edit permissions and ownership", child, 5.0, offset):
        raise SystemExit("file Properties did not offer permissions editing:\n" + output_diagnostic(output[offset:]))
    wait_for_output_quiet(master, output, child, quiet_period=0.3)
    offset = len(output)
    os.write(master, b"\r")
    if not wait_for_output(master, output, b"Permissions and ownership", child, 5.0, offset):
        raise SystemExit("Properties did not open the permissions page")
    frame = wait_for_snapshot(master, output, child, cli, env, "Permission editor was not available",
                              lambda frame: frame["page"] == "Management" and any(
                                  "management.action.Some(FilePermissions).change_permissions." in item["id"]
                                  and item["actionable"] for item in frame["nodes"]))
    # Explorer opens permissions beside its own pane. Show the full draft at 116×41.
    permissions_window = selected_window(frame)
    if any(item["id"].endswith(f"workspace.title.{explorer_window}") for item in frame["nodes"]):
        os.write(master, b"\x17o")
        wait_for_snapshot(master, output, child, cli, env, "Permissions did not enter full screen",
                          lambda frame: frame["page"] == "Management"
                          and selected_window(frame) == permissions_window
                          and sum("workspace.title." in item["id"] for item in frame["nodes"]) == 1)
    os.write(master, b"1")
    wait_for_snapshot(master, output, child, cli, env, "Permission draft form did not open",
                      lambda frame: any("management.form." in item["id"] for item in frame["nodes"])
                      and any("Include directory contents" in line for line in frame["lines"])
                      and any("Left/Right" in line for line in frame["lines"]))

    # Resize to obtain a complete repaint before reading incremental cell changes.
    repaint = len(output)
    for columns in (117, 116):
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 41, columns, 0, 0))
        os.kill(child.pid, signal.SIGWINCH)
        wait_for_output_quiet(master, output, child, quiet_period=0.3)

    def screen_after(keys):
        if keys:
            os.write(master, keys)
        deadline = time.monotonic() + 0.75
        while time.monotonic() < deadline:
            if child.poll() is not None:
                raise SystemExit("shell exited during permission draft regression")
            read_available(master, output, 0.05)
        return painted_screen_lines(bytes(output[repaint:]), 116, 41)

    screen = screen_after(b"")
    owner_row = next((i for i, line in enumerate(screen) if "Owner" in line and "[x]" in line), None)
    if owner_row is None:
        raise SystemExit("permission Owner row was not painted:\n" + "\n".join(screen))
    column = screen[owner_row].index("[x]")
    if screen_after(b" ")[owner_row][column:column + 3] != "[ ]":
        raise SystemExit("physical Space did not clear the selected permission box")
    if screen_after(b" ")[owner_row][column:column + 3] != "[x]":
        raise SystemExit("physical Space did not restore the selected permission box")
    directories = next((i for i, line in enumerate(screen) if "Directories" in line), len(screen))
    directory_owner = next((i for i in range(directories + 1, len(screen)) if "Owner" in screen[i]), None)
    if directory_owner is None or "[-]" not in screen[directory_owner]:
        raise SystemExit("directory permission draft was not painted mixed:\n" + "\n".join(screen))
    directory_column = screen[directory_owner].index("[-]")
    screen = screen_after(b"\r ")
    if screen[owner_row][column:column + 3] != "[x]" or screen[directory_owner][directory_column:directory_column + 3] != "[x]":
        raise SystemExit("Enter did not move Space to the directory permission field")
    screen = screen_after(b"\t")
    recursive_row = next((i + 1 for i, line in enumerate(screen[:-1]) if "Include directory contents" in line), None)
    if recursive_row is None or "[ ]" not in screen[recursive_row]:
        raise SystemExit("recursive checkbox was not painted unchecked:\n" + "\n".join(screen))
    column = screen[recursive_row].index("[ ]")
    if screen_after(b" ")[recursive_row][column:column + 3] != "[x]":
        raise SystemExit("physical Space did not enable recursive draft selection")

    def discard_confirmation_visible(frame):
        discard = next((item for item in frame["nodes"]
                        if item["id"].startswith("modal/notification.")
                        and item["id"].endswith(".action.discard")
                        and item["enabled"] and item["actionable"]), None)
        if discard is None or frame["page"] != "Management":
            return False
        notification = discard["id"].removesuffix(".action.discard")
        return (any(item["id"] == notification + ".action.stay"
                    and item["enabled"] and item["actionable"] for item in frame["nodes"])
                and any("The changes in this form have not been applied." in line
                        for line in frame["lines"]))

    offset = len(output)
    os.write(master, b"\x1b")
    deadline = time.monotonic() + 5.0
    while True:
        frame = control_snapshot(master, output, child, cli, env)
        if discard_confirmation_visible(frame):
            break
        if time.monotonic() >= deadline:
            screen = painted_screen_lines(bytes(output[repaint:]), 116, 41)
            raise SystemExit("changed permission draft did not request discard confirmation; snapshot: "
                             + json.dumps(frame, ensure_ascii=False)
                             + "\npainted screen:\n" + "\n".join(screen)
                             + "\nPTY output:\n" + output_diagnostic(output))
        read_available(master, output, 0.05)
    if selected_window(frame) != permissions_window:
        raise SystemExit("Permission confirmation moved to a different window")
    if screen_after(b"\x1b")[recursive_row][column:column + 3] != "[x]":
        raise SystemExit("cancelling discard lost the permission draft")
    if discard_confirmation_visible(control_snapshot(master, output, child, cli, env)):
        raise SystemExit("cancelling discard left its confirmation open")
    os.write(master, b"\x1b")
    frame = wait_for_snapshot(master, output, child, cli, env, "Permission discard did not reopen",
                              discard_confirmation_visible)
    discard = next(item for item in frame["nodes"] if item["id"].endswith(".action.discard")
                   and item["actionable"])
    x, y = ready_control_position(master, output, child, cli, env, frame, discard["id"])
    os.write(master, f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode())
    wait_for_snapshot(master, output, child, cli, env, "Discard did not close the permission draft",
                      lambda frame: frame["page"] == "Management"
                      and selected_window(frame) == permissions_window
                      and not any("/management.form." in item["id"] or item["id"].startswith("modal/notification.")
                                  for item in frame["nodes"]))
    offset = len(output)
    os.write(master, b"\x17b")
    wait_for_snapshot(master, output, child, cli, env, "Permissions did not move to the background",
                      lambda frame: frame["page"] == "Home" and any(
                          item["id"].endswith(f"workspace.taskbar.{permissions_window}")
                          for item in frame["nodes"]))
    restore_window(master, output, child, cli, env, explorer_window, "Explorer")
    if not wait_for_painted_text(master, output, "Quick access", child):
        raise SystemExit("discarded permission draft did not return to Explorer")
    current = path.stat()
    if (current.st_mode, current.st_uid, current.st_gid, current.st_ctime_ns) != (
        original.st_mode, original.st_uid, original.st_gid, original.st_ctime_ns
    ):
        raise SystemExit("permission draft changed filesystem metadata without applying")
    print("PASS: Space toggles permission drafts and Enter advances fields; cancel preserves draft and discard leaves metadata unchanged")


def check_animation_settings(master, output, child, cli, env):
    """Read current control values while exercising real keyboard input."""
    def node(frame, suffix):
        return next((item for item in frame["nodes"]
                     if item["id"].endswith("/" + suffix) and item["actionable"]), None)

    def value(item):
        return item["text"].replace("_", "").strip()

    def wait_frame(description, predicate):
        deadline = time.monotonic() + 5.0
        while True:
            frame = control_snapshot(master, output, child, cli, env)
            if predicate(frame):
                return frame
            if time.monotonic() >= deadline:
                focused = [(item["id"], item["text"]) for item in frame["nodes"] if item["focused"]]
                raise SystemExit(f"{description}; page={frame['page']}, focused={focused}")
            read_available(master, output, 0.05)

    def expect_value(suffix, expected):
        return wait_frame(f"{suffix} did not show {expected}",
                          lambda frame: (item := node(frame, suffix)) is not None and value(item) == expected)

    def select_field(suffix):
        def focus(frame):
            return tuple(item["id"] for item in frame["nodes"]
                         if item["focused"] and item["actionable"])

        frame = wait_frame(f"Keyboard controls are not ready for {suffix}",
                           lambda frame: node(frame, suffix) is not None and focus(frame))
        for _ in range(32):
            if (item := node(frame, suffix)) is not None and item["focused"]:
                return
            previous = focus(frame)
            os.write(master, b"\x1b[B")
            frame = wait_frame(f"Down did not advance keyboard focus toward {suffix}",
                               lambda frame: focus(frame) and focus(frame) != previous)
        raise SystemExit(f"Keyboard navigation did not reach {suffix}")

    fields = [f"management.field.settings.animation.phase-{index}" for index in range(9)]
    advanced = "settings.field.animationadvanced"
    speed = "settings.field.animationspeed"
    number = "management.field.settings.number.number"

    def expect_phases(expected):
        return wait_frame(f"Animation draft did not show all nine values {expected}",
                          lambda frame: all((item := node(frame, suffix)) is not None
                                            and value(item) == str(expected[index])
                                            for index, suffix in enumerate(fields)))

    def close_draft():
        os.write(master, b"\x1b")
        wait_frame("Animation draft did not close", lambda frame: node(frame, advanced) is not None)

    def open_draft():
        select_field(advanced)
        os.write(master, b"\r")
        return wait_frame("Animation timing did not expose all nine fields",
                          lambda frame: all(node(frame, suffix) is not None for suffix in fields))

    def reset_draft(expected):
        os.write(master, b"\t" * 9)
        wait_frame("Tab did not reach Restore animation defaults",
                   lambda frame: (item := node(frame, "management.reset.settings.animation")) is not None
                   and item["focused"])
        os.write(master, b"\r")
        expect_phases(expected)

    frame = open_home_entry(master, output, child, cli, env, "Settings", "Settings")
    assert not any(item["id"] == "page/settings.operating-system" for item in frame["nodes"])
    wait_frame("Settings did not expose its animation controls", lambda frame: node(frame, speed) is not None)
    select_field(speed)
    os.write(master, b"\r")
    expect_value(number, "100")
    os.write(master, b"+")
    expect_value(number, "125")
    os.write(master, b"\x1b[21~")
    expect_value(speed, "125%")

    frame = open_draft()
    defaults = tuple(int(value(node(frame, suffix))) for suffix in fields)
    os.write(master, b"\x01999")
    expect_value(fields[0], "999")
    close_draft()
    open_draft()
    expect_phases(defaults)

    os.write(master, b"\x0199999\x1b[21~")
    wait_frame("Invalid animation duration was not rejected",
               lambda frame: (item := node(frame, fields[0])) is not None
               and item["focused"] and value(item) == "99999"
               and any(all(part in line for part in ("Range:", "1", "2000"))
                       for line in frame["lines"]))
    changed = (41, 82, 43, 46, 92, 47, 31, 62, 33)
    for index, suffix in enumerate(fields):
        wait_frame(f"Tab did not focus phase {index}",
                   lambda frame: (item := node(frame, suffix)) is not None and item["focused"])
        os.write(master, b"\x01" + str(changed[index]).encode())
        expect_value(suffix, str(changed[index]))
        if index < 8:
            os.write(master, b"\t")
    os.write(master, b"\x1b[21~")
    wait_frame("Saving all animation phases did not close the form", lambda frame: node(frame, advanced) is not None)
    open_draft()
    expect_phases(changed)

    reset_draft(defaults)
    close_draft()
    expect_value(speed, "125%")
    open_draft()
    expect_phases(changed)
    reset_draft(defaults)
    os.write(master, b"\x1b[21~")
    expect_value(speed, "100%")
    open_draft()
    expect_phases(defaults)
    close_draft()
    os.write(master, b"\x17b")
    wait_frame("Animation settings did not return to Home", lambda frame: frame["page"] == "Home")
    print("PASS: keyboard numeric input and nine animation phases save, cancel, validate, and reset together")


def check_editor_resize(master, slave, output, child, isolated, cli, env):
    def wait_frame(description, predicate):
        deadline = time.monotonic() + 5.0
        while True:
            frame = control_snapshot(master, output, child, cli, env)
            if predicate(frame):
                return frame
            if time.monotonic() >= deadline:
                raise SystemExit(f"{description}: {json.dumps(frame, ensure_ascii=False)}\n"
                                 + output_diagnostic(output))
            read_available(master, output, 0.05)

    def window_node(frame, identifier):
        return next((item for item in frame["nodes"] if item["id"].endswith(identifier)), {})

    def painted(frame):
        # Wrapped dialog messages include the surrounding frame in snapshots.
        return "".join(char for line in frame["lines"] for char in line
                       if char != " " and not "\u2500" <= char <= "\u257f")

    def tap_control(identifier, page=None):
        deadline = time.monotonic() + 5.0
        while True:
            frame = control_snapshot(master, output, child, cli, env)
            item = next((item for item in frame["nodes"]
                         if item["id"].endswith(identifier) and item["actionable"]), None)
            if item is not None and (page is None or frame["page"] == page):
                x, y = ready_control_position(master, output, child, cli, env, frame, item["id"])
                os.write(master, f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode())
                return
            if time.monotonic() >= deadline:
                raise SystemExit(f"Window control {identifier} is unavailable: {frame}")
            read_available(master, output, 0.05)

    directory = isolated / "resize-workflow"
    directory.mkdir()
    path = directory / "notes.txt"
    original = "resize baseline\n"
    addition = " resize regression unsaved"
    path.write_text(original)

    offset = len(output)
    frame = open_home_entry(master, output, child, cli, env, "Explorer", "Explorer")
    explorer_window = next(item["id"].rsplit(".", 1)[1] for item in frame["nodes"]
                           if "workspace.title." in item["id"] and item["selected"])
    if not wait_for_painted_text(master, output, "Quick access", child):
        raise SystemExit("Explorer did not open for the resize regression")
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("Explorer did not settle before the resize regression")
    offset = len(output)
    os.write(master, b"\x0c")
    if not wait_for_painted_text(master, output, "Absolute path", child):
        raise SystemExit("Explorer address input did not open for the resize regression")
    os.write(master, b"\x01\x1b[200~" + str(directory).encode() + b"\x1b[201~\r")
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("Explorer did not settle at the resize fixture")
    offset = len(output)
    os.write(master, b"\r")
    if not wait_for_output(master, output, b"resize baseline", child, 5.0, offset, ignore_spaces=True):
        raise SystemExit("Editor did not open the resize fixture")
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("Editor did not settle before typing")
    os.write(master, b"\x1b[19~")
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline:
        frame = control_snapshot(master, output, child, cli, env)
        if frame["page"] == "Editor" and any(
            item["role"] == "terminal" and "resize baseline" in item["text"]
            for item in frame["nodes"]
        ):
            break
        read_available(master, output, 0.05)
    else:
        raise SystemExit("Vim did not import the resize fixture into its native viewport:\n" + output_diagnostic(output))
    # Real Vim owns mode feedback; Normal has no label and Insert uses its native prompt.
    # Check the painted buffer because the mode toggle keeps animating while Vim is idle.
    for keys, expected in [
        (b"ggi\x1b[200~Vim regression \x1b[201~",
         [("-- INSERT --", True), ("Vim regression resize baseline", True)]),
        (b"\x1b", [("-- INSERT --", False), ("Vim regression resize baseline", True)]),
        (b"u", [("Vim regression", False), ("resize baseline", True)]),
        (b"\x1b[19~", [("F8 VIM mode disabled", True), ("resize baseline", True)]),
    ]:
        offset = len(output)
        os.write(master, keys)
        for label, present in expected:
            if not wait_for_painted_text(master, output, label, child, present=present):
                raise SystemExit(
                    f"Vim viewport did not show {label!r} ({present}):\n"
                    + output_diagnostic(output[offset:])
                )
    if path.read_text() != original:
        raise SystemExit("Vim mode switching saved the resize fixture")
    print("PASS: real Vim imports the document, shows Insert, exits with Esc, undoes, and returns without saving")
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 41, 116, 0, 0))
    os.kill(child.pid, signal.SIGWINCH)
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("Editor did not settle at 116x41")
    os.write(master, b"\x1b[1;5F\x1b[200~" + addition.encode() + b"\x1b[201~")
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("Editor did not accept the unsaved resize text")
    if path.read_text() != original:
        raise SystemExit("resize fixture was saved before requesting a save")
    deadline = time.monotonic() + 5.0
    while True:
        frame = control_snapshot(master, output, child, cli, env)
        if frame["page"] == "Editor" and any(
            item["id"].startswith("page/") and addition.strip() in item["text"]
            for item in frame["nodes"]
        ):
            break
        if time.monotonic() >= deadline:
            raise SystemExit(f"Editor did not display the unsaved resize text: {frame}")
        read_available(master, output, 0.05)
    editor_window = next(item["id"].rsplit(".", 1)[1] for item in frame["nodes"]
                         if "workspace.title." in item["id"] and item["selected"])
    offset = len(output)
    tap_control(f"workspace.close.{editor_window}", "Editor")
    if not wait_for_output(master, output, b"Unsaved document", child, 5.0, offset, ignore_spaces=True):
        raise SystemExit("dirty Editor did not show its close confirmation")

    offset = len(output)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
    os.kill(child.pid, signal.SIGWINCH)

    def hidden_confirmation(frame):
        return ((frame["width"], frame["height"], frame["page"]) == (80, 24, "terminal_size")
                and window_node(frame, f"workspace.title.{editor_window}").get("selected")
                and window_node(frame, f"workspace.close.{editor_window}").get("enabled") is False
                and not any(item["actionable"] and item["id"].startswith(("page/", "page-overlay/"))
                            for item in frame["nodes"]))

    wait_frame("Small terminal did not explain the hidden close confirmation",
               lambda frame: hidden_confirmation(frame)
               and window_node(frame, "workspace.dismiss").get("actionable")
               and window_node(frame, f"workspace.force-kill.{editor_window}").get("actionable")
               and "Enlargetheterminaltoconfirmsavingorstoppingtasks" in painted(frame)
               and "Ifyouforcequit,youmayloseunsavedwork." in painted(frame))
    os.write(master, b"\x1b")
    wait_frame("Dismissing the size guidance did not retain the paused Editor",
               lambda frame: hidden_confirmation(frame)
               and not window_node(frame, f"workspace.close.{editor_window}").get("actionable")
               and window_node(frame, f"workspace.minimize.{editor_window}").get("actionable")
               and "Enlargetheterminaltoatleast108×20." in painted(frame)
               and "Currentterminal:80×24" in painted(frame))
    os.write(master, b"UNEXPECTED_SMALL_TERMINAL_INPUT\r")
    deadline = time.monotonic() + 0.5
    while time.monotonic() < deadline:
        read_available(master, output, 0.05)
    if child.poll() is not None:
        raise SystemExit("shrinking the terminal exited the shell")
    if path.read_text() != original:
        raise SystemExit("small-terminal input submitted the hidden save dialog")

    offset = len(output)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 41, 116, 0, 0))
    os.kill(child.pid, signal.SIGWINCH)
    if not wait_for_output(master, output, b"Unsaved document", child, 5.0, offset, ignore_spaces=True):
        raise SystemExit("restoring the terminal lost the active close confirmation")
    wait_frame("Restoring the terminal did not restore the original Editor's confirmation",
               lambda frame: frame["page"] == "Editor"
               and window_node(frame, f"workspace.title.{editor_window}").get("selected")
               and "Unsaveddocument" in painted(frame))
    deadline = time.monotonic() + 0.75
    while time.monotonic() < deadline:
        read_available(master, output, 0.05)
    os.write(master, b"\x1b")
    deadline = time.monotonic() + 0.75
    while time.monotonic() < deadline:
        read_available(master, output, 0.05)
    os.write(master, b"\x13")
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline and path.read_text() != original + addition:
        if child.poll() is not None:
            raise SystemExit("shell exited before saving the preserved edit")
        read_available(master, output, 0.05)
    if path.read_text() != original + addition:
        raise SystemExit(
            f"resize save mismatch: expected {original + addition!r}, got {path.read_text()!r}; output:\n"
            + output_diagnostic(output[offset:])
        )
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("Editor did not settle after saving the preserved edit")
    offset = len(output)
    tap_control(f"workspace.close.{editor_window}", "Editor")
    deadline = time.monotonic() + 5.0
    while True:
        frame = control_snapshot(master, output, child, cli, env)
        if not any(item["id"].endswith(f"workspace.taskbar.{editor_window}")
                   for item in frame["nodes"]):
            break
        if time.monotonic() >= deadline:
            raise SystemExit(f"Saved Editor window did not close: {frame}")
        read_available(master, output, 0.05)
    if not (frame["page"] == "Explorer" and any(
        item["id"].endswith(f"workspace.title.{explorer_window}") and item["selected"]
        for item in frame["nodes"]
    )):
        tap_control(f"workspace.taskbar.{explorer_window}")
    if not wait_for_painted_text(master, output, "Quick access", child):
        raise SystemExit("saved Editor did not return to Explorer")
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("Explorer did not settle after the editor save")
    offset = len(output)
    os.write(master, b"\x1bOQ")
    if not wait_for_output(master, output, b"Rename", child, 5.0, offset):
        raise SystemExit("Explorer rename did not open")
    deadline = time.monotonic() + 0.75
    while time.monotonic() < deadline:
        read_available(master, output, 0.05)
    os.write(master, b"\x01renamed.txt\r")
    renamed = directory / "renamed.txt"
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline and not renamed.exists():
        read_available(master, output, 0.05)
    if path.exists() or not renamed.exists() or renamed.read_text() != original + addition:
        raise SystemExit(
            f"Ctrl+A rename did not replace the complete file name: {list(directory.iterdir())}; output:\n"
            + output_diagnostic(output[offset:])
        )
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("Explorer did not settle after renaming")
    check_permission_draft(master, slave, output, child, renamed, cli, env, explorer_window)
    offset = len(output)
    os.write(master, b"\x17b")
    if not wait_for_output(master, output, b"Launcher", child, 5.0, offset):
        raise SystemExit("resize workflow did not return to Home")
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 140, 0, 0))
    os.kill(child.pid, signal.SIGWINCH)
    if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
        raise SystemExit("Home did not settle after the resize workflow")
    print("PASS: 116x41 to 80x24 preserves unsaved text and dialog; restore, save and Ctrl+A rename succeed")


def main() -> int:
    if sys.platform != "linux":
        raise SystemExit("This Shell smoke test requires Linux.")
    binary = Path(sys.argv[1] if len(sys.argv) == 2 else "target/debug/tundra-shell")
    if not binary.is_file() or not os.access(binary, os.X_OK):
        raise SystemExit(f"shell binary is not executable: {binary}")
    cli = binary.resolve()

    isolated = Path(tempfile.mkdtemp(prefix="tundraux-pty-"))
    env = os.environ.copy()
    env["HOME"] = str(isolated)
    if CHECK_CRASH_SCREEN:
        # Exercise the workspace clipboard in a headless terminal session.
        env.pop("DISPLAY", None)
        env.pop("WAYLAND_DISPLAY", None)
    for name in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"):
        directory = isolated / name.lower()
        directory.mkdir(mode=0o700)
        env[name] = str(directory)
    configured = subprocess.run(
        [str(cli), "config", "set", "automation.enabled", "true"],
        env=env, capture_output=True, text=True, timeout=15,
    )
    if configured.returncode != 0:
        raise SystemExit("could not enable isolated UI control: " + configured.stderr)

    master, slave = pty.openpty()
    # The real shell enforces its minimum terminal size before entering the
    # session, so give the PTY a realistic desktop-terminal geometry.
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 140, 0, 0))
    terminal_before = termios.tcgetattr(slave)
    os.set_blocking(master, False)
    output = bytearray()
    child: Optional[subprocess.Popen] = None
    flood_duration = 0.0
    sentinel_latency = 0.0
    try:
        child = subprocess.Popen(
            [str(binary.resolve())],
            stdin=slave,
            stdout=slave,
            stderr=slave,
            env=env,
            start_new_session=True,
        )

        if os.geteuid() == 0:
            if not wait_for_output(
                master, output, b"any other key cancels: ", child, timeout=5.0
            ):
                raise SystemExit("root startup confirmation did not appear")
            if MOUSE_CAPTURE_SEQUENCE in output or b"\x1b[?1049h" in output:
                raise SystemExit("root entered the TUI before confirmation")
            os.write(master, b"y")

        if not wait_for_output(
            master,
            output,
            MOUSE_CAPTURE_SEQUENCE,
            child,
            timeout=10.0,
        ):
            raise SystemExit(
                "tundra-shell did not enter all-motion mouse capture; output:\n"
                f"{output_diagnostic(output)}"
            )

        control_snapshot(master, output, child, cli, env, timeout=SHELL_READY_TIMEOUT)
        if not wait_for_output_quiet(master, output, child):
            raise SystemExit(
                "tundra-shell output did not become idle after the ready frame; "
                f"output:\n{output_diagnostic(output)}"
            )
        first_frame = output.find(FRAME_BEGIN, output.index(MOUSE_CAPTURE_SEQUENCE))
        if first_frame < 0:
            raise SystemExit("the initial Shell frame was not synchronized")
        check_synchronized_repaints(output[first_frame:], "startup")

        # The Shell may show graphics and color warnings over the setup AppHost.
        dismissed = set()
        for _ in range(2):
            frame = wait_for_snapshot(master, output, child, cli, env,
                "first-run setup or terminal warning was not ready",
                lambda current: any(item["actionable"] and item["id"] not in dismissed
                    and item["id"].endswith((".action.continue", "/setup.continue"))
                    for item in current["nodes"]))
            warning = next((item for item in frame["nodes"]
                            if item["actionable"] and item["id"].endswith(".action.continue")), None)
            if warning is None:
                break
            dismissed.add(warning["id"])
            os.write(master, b"\r")

        # Wait for each page before advancing so the same key cannot finish two steps.
        for control in ("setup.language.0", "setup.color.full", "setup.icons.image"):
            advance = "setup.finish" if control == "setup.icons.image" else "setup.continue"
            frame = wait_for_snapshot(
                master, output, child, cli, env, f"missing first-run control {control}",
                lambda current: current["page"] == "FirstRunSetup" and
                any(item["id"].endswith("/" + control) for item in current["nodes"]) and
                any(item["id"].endswith("/" + advance) and item["actionable"] for item in current["nodes"]),
            )
            if any(item["id"] == "chrome/shell.power" or "workspace.taskbar." in item["id"]
                   or "workspace.title." in item["id"]
                   for item in frame["nodes"]):
                raise SystemExit("first-run setup exposed workspace controls")
            if control == "setup.icons.image":
                image = next(item for item in frame["nodes"] if item["id"].endswith("/" + control))
                if image["enabled"] or image["actionable"]:
                    raise SystemExit("a bare PTY offered image icons without a graphics response")
                if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
                    raise SystemExit("First-run setup did not settle before finishing")
                home_offset = len(output)
            os.write(master, b"\x1b[21~")
        frame = wait_for_snapshot(master, output, child, cli, env, "setup did not finish at Home",
                                  lambda current: current["page"] == "Home")
        x, y = ready_control_position(master, output, child, cli, env, frame, "modal/first-run-guide.close")
        os.write(master, f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode())
        wait_for_snapshot(master, output, child, cli, env, "Home did not dismiss the first-run guide",
                          lambda frame: frame["page"] == "Home" and any(
                              "/home.entry." in item["id"] and item["actionable"]
                              for item in frame["nodes"]))
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Home did not settle after setup:\n" + output_diagnostic(output[home_offset:]))
        check_synchronized_repaints(output[home_offset:], "first-run setup to Home")

        launcher_offset = len(output)
        open_home_entry(master, output, child, cli, env, "Launcher", "Launcher")
        os.write(master, b"\x06")
        wait_for_snapshot(master, output, child, cli, env, "Launcher search did not receive focus", launcher_ready)
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Launcher did not settle")
        check_synchronized_repaints(output[launcher_offset:], "Home to Launcher")
        if KEYBOARD_SENTINEL_SEQUENCE in output[launcher_offset:]:
            raise SystemExit("keyboard sentinel unexpectedly appears before typing in Launcher")

        sentinel_offset = len(output)
        flood_duration = write_events_while_draining_output(
            master,
            mouse_motion_events(MOUSE_FLOOD_EVENT_COUNT),
            output,
            MOUSE_FLOOD_WRITE_TIMEOUT,
        )
        sentinel_started_at = time.monotonic()
        write_events_while_draining_output(
            master,
            (KEYBOARD_SENTINEL,),
            output,
            KEYBOARD_SENTINEL_TIMEOUT,
        )
        if not wait_for_output(
            master,
            output,
            KEYBOARD_SENTINEL_SEQUENCE,
            child,
            KEYBOARD_SENTINEL_TIMEOUT,
            start_offset=sentinel_offset,
        ):
            raise SystemExit(
                "tundra-shell did not process the keyboard sentinel after the "
                f"{MOUSE_FLOOD_EVENT_COUNT}-event mouse flood within "
                f"{KEYBOARD_SENTINEL_TIMEOUT:.1f}s; output:\n"
                f"{output_diagnostic(output)}"
            )
        sentinel_latency = time.monotonic() - sentinel_started_at

        os.write(master, b"\x7f")
        wait_for_snapshot(master, output, child, cli, env, "Launcher search did not clear", launcher_ready)
        os.write(master, b"\x1b")
        wait_for_snapshot(master, output, child, cli, env, "Launcher did not return to Home",
                          lambda current: current["page"] == "Home")

        check_animation_settings(master, output, child, cli, env)
        check_editor_resize(master, slave, output, child, isolated, cli, env)
        check_status_details(master, output, child, cli, env)
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Home did not settle after closing status details")

        # Exercise the embedded REPL launched by Shell, not just a
        # standalone REPL. Rebuilding Shell alone can leave an older CLI beside it.
        launcher_offset = len(output)
        open_home_entry(master, output, child, cli, env, "Launcher", "Launcher")
        wait_for_snapshot(master, output, child, cli, env, "Launcher did not offer Command Line", launcher_ready)
        if not wait_for_painted_text(master, output, "Editor", child):
            raise SystemExit("Launcher did not paint the Editor entry")
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Launcher did not settle")
        check_synchronized_repaints(output[launcher_offset:], "Home to Launcher")
        prompt_offset = len(output)
        os.write(master, b"\r")
        username = pwd.getpwuid(os.geteuid()).pw_name
        if not wait_for_output(master, output, f"{username}@/".encode(), child, 10.0, prompt_offset):
            raise SystemExit("embedded CLI did not show an absolute-path prompt")
        frame = wait_for_terminal_prompt(master, output, child, cli, env)
        launcher_terminal = selected_window(frame)
        # Command Line's live cursor can keep painting. Drain through the entry
        # animation rather than requiring the entire terminal to become silent.
        entry_deadline = time.monotonic() + 1.0
        while time.monotonic() < entry_deadline:
            read_available(master, output, 0.1)
        if "○".encode() not in output[prompt_offset:]:
            raise SystemExit("embedded CLI did not render a pending command marker")
        if CHECK_CRASH_SCREEN:
            check_keyboard_paste(master, output, child, prompt_offset, cli, env)
        check_status_details(master, output, child, cli, env)
        command_directory = isolated / "command path 中文 $; ' [x]"
        command_directory.mkdir()
        cd_offset = len(output)
        os.write(master, ("cd " + shlex.quote(str(command_directory)) + "\r").encode())
        if not wait_for_output(master, output, b"[system exit code: 0]", child, 5.0, cd_offset, ignore_spaces=True):
            raise SystemExit("embedded CLI could not change directory:\n" + output_diagnostic(output[cd_offset:]))
        if not wait_for_output(master, output, "●".encode(), child, 5.0, cd_offset):
            raise SystemExit("successful cd did not render a completed command marker")
        wait_for_terminal_prompt(master, output, child, cli, env, command_directory, launcher_terminal)
        # Keep the command and its completion marker in view when /help prints over 40 lines.
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 96, 140, 0, 0))
        os.kill(child.pid, signal.SIGWINCH)
        wait_for_snapshot(master, output, child, cli, env, "Command Line did not expand for /help",
                          lambda frame: frame["height"] == 96 and frame["page"] == "CommandLine"
                          and selected_window(frame) == launcher_terminal)
        wait_for_terminal_prompt(master, output, child, cli, env, command_directory, launcher_terminal)
        help_offset = len(output)
        os.write(master, b"/help\r")
        for marker in (b"Usage: tundra-shell", b"Use <command> --help for subcommands and options.", "●".encode()):
            if not wait_for_output(master, output, marker, child, 5.0, help_offset, ignore_spaces=True):
                frame = control_snapshot(master, output, child, cli, env)
                raise SystemExit(f"embedded CLI help omitted {marker!r}: {json.dumps(frame, ensure_ascii=False)}\n"
                                 + output_diagnostic(output[help_offset:]))
        frame = wait_for_terminal_prompt(master, output, child, cli, env, command_directory, launcher_terminal)
        if not any("●" in line and "/help" in line for line in frame["lines"]):
            raise SystemExit("embedded CLI did not mark /help as complete:\n" + "\n".join(frame["lines"]))
        failure_offset = len(output)
        os.write(master, b"invalid-command\r")
        if not wait_for_output(master, output, "×".encode(), child, 5.0, failure_offset):
            raise SystemExit("invalid command did not render a failure marker")
        wait_for_terminal_prompt(master, output, child, cli, env, command_directory, launcher_terminal)
        # Resize to get a full frame: incremental updates can omit the unchanged
        # username and path prefix, so raw output alone cannot verify that prompt.
        prompt_offset = len(output)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 139, 0, 0))
        os.kill(child.pid, signal.SIGWINCH)
        expected_prompt = f"{username}@{command_directory} >>".encode()
        if not wait_for_output(master, output, expected_prompt, child, 5.0, prompt_offset, ignore_spaces=True):
            raise SystemExit("embedded CLI did not display the new absolute path after cd:\n" + output_diagnostic(output[prompt_offset:]))
        # A full frame also contains old prompts in the scrollback. Let the
        # child finish handling SIGWINCH before sending the next command.
        resize_deadline = time.monotonic() + 0.5
        while time.monotonic() < resize_deadline:
            read_available(master, output, 0.05)
        clear = output.find(b"\x1b[2J", prompt_offset)
        if (clear < 0 or output.rfind(FRAME_BEGIN, prompt_offset, clear) <=
                output.rfind(FRAME_END, prompt_offset, clear)
                or output.find(FRAME_END, clear) < 0):
            raise SystemExit("terminal resize exposed a clear outside the synchronized repaint")
        launcher_offset = len(output)
        os.write(master, b"exit\r")
        wait_for_snapshot(master, output, child, cli, env, "embedded CLI did not return to Home",
                          lambda frame: frame["page"] == "Home"
                          and not any(item["id"].endswith((f"workspace.title.{launcher_terminal}",
                                                          f"workspace.taskbar.{launcher_terminal}"))
                                      for item in frame["nodes"])
                          and any("/home.entry." in item["id"] and item["name"] == "Launcher"
                                  and item["actionable"] for item in frame["nodes"]))
        if not wait_for_painted_text(master, output, "Launcher", child):
            raise SystemExit("Home did not paint the Launcher shortcut:\n" + output_diagnostic(output[launcher_offset:]))
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Home did not settle after CLI exit:\n" + output_diagnostic(output[launcher_offset:]))
        check_management_menu(master, slave, output, child, cli, env)
        check_package_and_log_views(master, slave, output, child, cli, env)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 140, 0, 0))
        os.kill(child.pid, signal.SIGWINCH)
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Home did not settle after CLI verification")

        # Open the same exact directory through Explorer's blank-space menu.
        # Quotes, dollar signs and semicolons must stay part of the directory
        # name: this entry sets the child cwd rather than typing a cd command.
        explorer_offset = len(output)
        frame = open_home_entry(master, output, child, cli, env, "Explorer", "Explorer")
        explorer_window = selected_window(frame)
        if not wait_for_painted_text(master, output, "Quick access", child):
            raise SystemExit("Explorer did not open before terminal directory verification")
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Explorer did not settle before editing its directory")
        address_offset = len(output)
        os.write(master, b"\x0c")
        if not wait_for_painted_text(master, output, "Absolute path", child):
            raise SystemExit("Explorer address editor did not open:\n" + output_diagnostic(output[address_offset:]))
        os.write(master, b"\x01\x1b[200~" + str(command_directory).encode() + b"\x1b[201~\r")
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Explorer did not settle at the requested directory")
        menu_offset = len(output)
        os.write(master, b"\x1b[<2;80;20M\x1b[<2;80;20m")
        if not wait_for_painted_text(master, output, "Open Terminal Here", child):
            raise SystemExit("Explorer blank-space menu did not offer Open Terminal Here:\n" + output_diagnostic(output[menu_offset:]))
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Explorer context menu did not settle")
        # With an empty clipboard, keyboard navigation skips the disabled Paste command.
        os.write(master, b"\x1b[B\x1b[B")
        wait_for_snapshot(master, output, child, cli, env, "Open Terminal Here did not receive focus",
                          lambda frame: any("explorer.context." in item["id"]
                                            and "Open Terminal Here" in item["name"]
                                            and item["selected"] and item["actionable"]
                                            for item in frame["nodes"]))
        prompt_offset = len(output)
        os.write(master, b"\r")
        if not wait_for_output(master, output, f"{username}@/".encode(), child, 10.0, prompt_offset):
            raise SystemExit("Explorer terminal entry did not launch the embedded CLI")
        entry_deadline = time.monotonic() + 1.0
        while time.monotonic() < entry_deadline:
            read_available(master, output, 0.1)
        prompt_offset = len(output)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 139, 0, 0))
        os.kill(child.pid, signal.SIGWINCH)
        if not wait_for_output(master, output, expected_prompt, child, 5.0, prompt_offset, ignore_spaces=True):
            raise SystemExit("Explorer terminal did not start in the exact directory:\n" + output_diagnostic(output[prompt_offset:]))
        resize_deadline = time.monotonic() + 0.5
        while time.monotonic() < resize_deadline:
            read_available(master, output, 0.05)
        frame = wait_for_terminal_prompt(master, output, child, cli, env, command_directory)
        explorer_terminal = selected_window(frame)
        cwd_offset = len(output)
        os.write(master, b"printf 'EXPLORER_CWD=%s\\n' \"$PWD\"\r")
        expected_cwd = f"EXPLORER_CWD={command_directory}".encode()
        if not wait_for_output(master, output, expected_cwd, child, 5.0, cwd_offset, ignore_spaces=True):
            raise SystemExit("Explorer terminal child had the wrong working directory:\n" + output_diagnostic(output[cwd_offset:]))
        if not wait_for_output(master, output, b"[system exit code: 0]", child, 5.0, cwd_offset, ignore_spaces=True):
            raise SystemExit("Explorer working-directory command did not complete:\n" + output_diagnostic(output[cwd_offset:]))
        wait_for_terminal_prompt(master, output, child, cli, env, command_directory, explorer_terminal)
        explorer_offset = len(output)
        os.write(master, b"exit\r")
        restore_window(master, output, child, cli, env, explorer_window, "Explorer", explorer_terminal)
        if not wait_for_painted_text(master, output, "Quick access", child):
            raise SystemExit("Explorer terminal did not return to Explorer")
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Explorer did not settle after terminal exit")
        home_offset = len(output)
        os.write(master, b"\x17b")
        if not wait_for_output(master, output, b"Launcher", child, 5.0, home_offset):
            raise SystemExit("Explorer did not return to Home after terminal verification")
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 140, 0, 0))
        os.kill(child.pid, signal.SIGWINCH)
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Home did not settle after Explorer terminal verification")

        # Reproduce Escape and an SGR report in the same terminal read without
        # activating a Home entry from leftover report bytes.
        for report in (b"\x1b[<35;45;12M", b"\x1b[<35;90;22M"):
            explorer_offset = len(output)
            open_home_entry(master, output, child, cli, env, "Explorer", "Explorer")
            if not wait_for_painted_text(master, output, "Quick access", child):
                raise SystemExit("Explorer did not open before Escape/mouse regression")
            if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
                raise SystemExit("Explorer did not settle")
            mouse_offset = len(output)
            os.write(master, b"\x1b" + report)
            wait_for_output_quiet(master, output, child, quiet_period=0.2)
            frame = control_snapshot(master, output, child, cli, env)
            if frame["page"] != "Explorer" or b"Dashboard" in output[mouse_offset:]:
                raise SystemExit("Escape/mouse changed the active application")
            os.write(master, b"\x17b")
            wait_for_snapshot(master, output, child, cli, env, "Explorer did not minimize",
                              lambda frame: frame["page"] == "Home")

        invalid_offset = len(output)
        # Allow an incomplete report to expire, then deliver its late M. Also
        # inject a zero coordinate and an extra field. None may activate Home.
        os.write(master, b"\x1b[<35;45;")
        deadline = time.monotonic() + 0.5
        while time.monotonic() < deadline:
            read_available(master, output, 0.05)
        os.write(master, b"12M\x1b[<35;0;12M\x1b[<35;45;12;1M")
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("invalid input did not settle")
        if b"Dashboard" in output[invalid_offset:]:
            raise SystemExit("invalid terminal input activated System Status")

        # Keyboard navigation still works immediately after discarded reports.
        status_offset = len(output)
        open_launcher_entry(master, output, child, cli, env, "System Status", "SystemStatus")
        deadline = time.monotonic() + 5.0
        while time.monotonic() < deadline:
            frame = control_snapshot(master, output, child, cli, env)
            if frame["page"] == "SystemStatus" and any("Dashboard" in line for line in frame["lines"]):
                break
            read_available(master, output, 0.05)
        else:
            raise SystemExit(f"System Status navigation was lost after filtering: {frame}\n" + output_diagnostic(output[status_offset:]))
        # Live metrics redraw continuously; allow the page entrance animation
        # to finish while draining output instead of requiring a quiet screen.
        deadline = time.monotonic() + 0.5
        while time.monotonic() < deadline:
            read_available(master, output, 0.05)
        home_offset = len(output)
        os.write(master, b"\x17b")
        if not wait_for_output(master, output, b"Launcher", child, 5.0, home_offset):
            raise SystemExit("System Status did not return to Home")
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("Home did not settle after input validation")

        back_x, back_y = ready_control_position(
            master, output, child, cli, env, control_snapshot(master, output, child, cli, env), "chrome/shell.back"
        )
        pointer_offset = len(output)
        os.write(master, f"\x1b[<35;{back_x};{back_y}M".encode())
        read_available(master, output, 0.2)
        os.write(master, f"\x1b[<0;{back_x};{back_y}M".encode())
        read_available(master, output, 0.2)
        if not wait_for_painted_text(master, output, "Exit TundraUX", child, present=False, timeout=0):
            raise SystemExit("Back activated on mouse-down instead of release")
        os.write(master, b"\x1b[<32;1;4M\x1b[<0;1;4m")
        if not wait_for_output_quiet(master, output, child, quiet_period=0.2):
            raise SystemExit("drag cancellation did not settle")
        if not wait_for_painted_text(master, output, "Exit TundraUX", child, present=False, timeout=0):
            raise SystemExit("dragging out of Back activated it")
        back_pressed_at = time.monotonic()
        os.write(master, f"\x1b[<0;{back_x};{back_y}M".encode())
        read_available(master, output, 0.2)
        back_replay_bytes = len(output)
        back_held_seconds = time.monotonic() - back_pressed_at
        os.write(master, f"\x1b[<0;{back_x};{back_y}m".encode())
        # Replay only the pre-release output after Up so observation cannot
        # extend the physical press beyond the button's 500ms timeout.
        back_replay_started = time.monotonic()
        activated_before_release = not wait_for_painted_text(
            master, output[:back_replay_bytes], "Exit TundraUX", child, present=False, timeout=0
        )
        back_replay_seconds = time.monotonic() - back_replay_started
        if activated_before_release:
            raise SystemExit("second press activated Back before release")
        print(f"Back click held {back_held_seconds:.3f}s; "
              f"replayed {back_replay_bytes} bytes in {back_replay_seconds:.3f}s")
        if not wait_for_painted_text(master, output, "Exit TundraUX", child):
            frame = control_snapshot(master, output, child, cli, env)
            columns, rows = os.get_terminal_size(master)
            painted = "\n".join(painted_screen_lines(output, columns, rows))
            raise SystemExit(f"releasing Back did not open the power dialog; "
                             f"pressed ({back_x}, {back_y}) for {back_held_seconds:.3f}s, "
                             f"replayed {back_replay_bytes} bytes in {back_replay_seconds:.3f}s: "
                             f"{json.dumps(frame, ensure_ascii=False)}\nPainted:\n{painted}\nPTY:\n"
                             + output_diagnostic(output[pointer_offset:]))

        if CHECK_CRASH_SCREEN:
            check_crash_screen(master, output, child, isolated, cli, env)

        if child.poll() is None:
            signal_process_group(child, signal.SIGTERM)

        deadline = time.monotonic() + 10.0
        while time.monotonic() < deadline and child.poll() is None:
            read_available(master, output, 0.1)
        read_available(master, output, 0.1)

        if child.poll() is None:
            signal_process_group(child, signal.SIGKILL)
            raise SystemExit("tundra-shell did not exit after SIGTERM")
        if child.returncode != 0:
            raise SystemExit(
                f"tundra-shell exited with {child.returncode}; "
                f"output:\n{output_diagnostic(output)}"
            )

        incidents = list(isolated.rglob("crash-*.json"))
        if incidents and not CHECK_CRASH_SCREEN:
            raise SystemExit(
                "normal startup/shutdown generated watchdog incidents:\n"
                + "\n".join(path.read_text() for path in incidents)
            )

        input_warnings = []
        for path in isolated.rglob("*.jsonl"):
            for line in path.read_text().splitlines():
                record = json.loads(line)
                if record.get("context", {}).get("module") == "ux.terminal.input":
                    input_warnings.append(record)
        codes = {record.get("error_code") for record in input_warnings}
        if not {"UX_TERMINAL_INPUT_INCOMPLETE", "UX_TERMINAL_INPUT_MALFORMED"} <= codes:
            raise SystemExit(f"missing terminal input warning logs: {codes}")
        if any(record.get("level") != "warning" for record in input_warnings):
            raise SystemExit("discarded terminal input was not logged as a warning")

        terminal_after = termios.tcgetattr(slave)
        # Raw mode changes input/output/local flags and control characters.
        # Comparing those fields catches a process that merely printed the
        # escape sequences but left the PTY in raw mode.
        if terminal_after[:4] != terminal_before[:4] or terminal_after[6] != terminal_before[6]:
            raise SystemExit(
                "terminal attributes were not restored after SIGTERM; "
                f"before={terminal_before!r}, after={terminal_after!r}"
            )

        # Crossterm's LeaveAlternateScreen and Show cursor sequences demonstrate
        # that the fullscreen terminal guard was unwound before process exit.
        for sequence, label in (
            (b"\x1b[?1049l", "leave alternate screen"),
            (b"\x1b[?25h", "show cursor"),
            (b"\x1b[?1003l", "disable all-motion mouse capture"),
        ):
            if sequence not in output:
                raise SystemExit(
                    f"missing terminal restore sequence ({label}); "
                    f"output:\n{output_diagnostic(output)}"
                )
    finally:
        if child is not None and child.poll() is None:
            signal_process_group(child, signal.SIGKILL)
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                pass
        if slave >= 0:
            os.close(slave)
        os.close(master)
        shutil.rmtree(isolated, ignore_errors=True)

    print(
        "Linux PTY management menu/search, status details, Explorer terminal cwd/return, CLI paths/status markers, Escape/mouse, input filtering/logging, button release and keyboard priority smoke passed "
        f"({MOUSE_FLOOD_EVENT_COUNT} queued mouse events before the keyboard sentinel; "
        f"input accepted in {flood_duration:.3f}s; "
        f"sentinel visible in {sentinel_latency:.3f}s)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Exercise the real Shell through its external CLI in an isolated Linux PTY."""
import fcntl
import json
import os
from pathlib import Path
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time


def main():
    if sys.platform != "linux":
        raise SystemExit("This Shell control test requires Linux.")
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/tundra-shell").resolve()
    cli = binary
    with tempfile.TemporaryDirectory(prefix="tundra-ui-control-") as temporary:
        root = Path(temporary)
        env = os.environ.copy()
        env["TERM"] = "xterm-256color"
        for key in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"):
            folder = root / key.lower()
            folder.mkdir(mode=0o700)
            env[key] = str(folder)
        denied = subprocess.run([str(binary), "ui", "key", "Enter"], env=env, capture_output=True)
        assert denied.returncode == 1 and json.loads(denied.stdout)["error"]["code"] == "no_session"
        configured = subprocess.run([str(cli), "config", "set", "automation.enabled", "true"],
            env=env, capture_output=True, text=True, timeout=15)
        assert configured.returncode == 0, configured.stderr
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 140, 0, 0))
        before = termios.tcgetattr(slave)
        output = bytearray()
        stopped = threading.Event()

        def drain():
            while not stopped.is_set():
                if select.select([master], [], [], 0.05)[0]:
                    try:
                        data = os.read(master, 65536)
                    except OSError:
                        return
                    output.extend(data)
                    if len(output) > 2 * 1024 * 1024:
                        del output[:1024 * 1024]

        child = subprocess.Popen([str(binary)], env=env, stdin=slave, stdout=slave, stderr=slave,
            start_new_session=True)
        thread = threading.Thread(target=drain, daemon=True)
        thread.start()

        def ui(*args, okay=True, stdin=None):
            result = subprocess.run([str(cli), "ui", *map(str, args)], env=env,
                input=stdin, capture_output=True, text=True, timeout=10)
            response = json.loads(result.stdout)
            if okay:
                assert result.returncode == 0 and response["ok"], response
            return response

        def snapshot():
            return ui("snapshot")["snapshot"]

        def until(predicate, timeout=15):
            deadline = time.monotonic() + timeout
            last = None
            while time.monotonic() < deadline:
                response = ui("snapshot", okay=False)
                last = response.get("snapshot")
                if last and predicate(last):
                    return last
                assert child.poll() is None, bytes(output[-8000:]).decode(errors="replace")
                time.sleep(0.05)
            raise AssertionError(f"Shell condition timed out: {last and last['page']}")

        def key(name, *options):
            return ui("key", name, *options)["snapshot"]

        def click(identifier, double=False):
            ui("wait", "--id", identifier)
            return ui("click", "--id", identifier, *(["--double"] if double else []))

        def node_by(current, predicate):
            return next(node for node in current["nodes"] if predicate(node))

        def window_action(action):
            frame = snapshot()
            focused = node_by(frame, lambda node: "workspace.taskbar." in node["id"]
                and node["selected"] and not node["id"].endswith(".close"))
            window_id = focused["id"].rsplit(".", 1)[-1]
            button = node_by(frame, lambda node: node["id"].endswith(f"workspace.{action}.{window_id}"))
            return click(button["id"])

        batch_children = []
        try:
            if os.geteuid() == 0:
                deadline = time.monotonic() + 5
                while b"any other key cancels: " not in output and time.monotonic() < deadline:
                    time.sleep(0.02)
                assert b"any other key cancels: " in output
                os.write(master, b"y")
            current = until(lambda current: bool(current["nodes"]))
            if "--dump" in sys.argv:
                print(json.dumps(current, ensure_ascii=False, indent=2))
                return
            # Bare PTYs have no graphics responder, so dismiss that real warning first.
            for _ in range(8):
                current = snapshot()
                if current["page"] == "Home" and not any(node["id"].startswith("modal/") for node in current["nodes"]):
                    break
                if any(node["id"].startswith("modal/") and node["actionable"] for node in current["nodes"]):
                    key("Enter")
                elif current["page"] == "FirstRunSetup":
                    key("F10")
                else:
                    key("Enter")
                time.sleep(0.1)
            current = until(lambda current: current["page"] == "Home")
            config_path = next(Path(env["XDG_CONFIG_HOME"]).rglob("config.toml"))
            saved = config_path.read_text()
            enabled = "[automation]\nenabled = true"
            assert enabled in saved
            try:
                for contents in [saved.replace(enabled, "[automation]\nenabled = false"), saved.replace(enabled, ""), "invalid = ["]:
                    config_path.write_text(contents)
                    options = ["--set", "automation.enabled=true"] if "enabled = false" in contents else []
                    denied = subprocess.run([str(binary), *options,
                        "ui", "key", "Enter"], env=env, capture_output=True, timeout=10)
                    assert denied.returncode == 1, (denied.stdout, denied.stderr)
                    assert json.loads(denied.stdout)["error"]["code"] == "automation_disabled"
            finally:
                config_path.write_text(saved)
            assert snapshot()["page"] == "Home"
            shell_pid = next(session["pid"] for session in ui("sessions")["sessions"]
                if session["session"] == current["session"])
            print("PASS: external CLI completed first-use setup")
            home_names = {node["name"] for node in current["nodes"] if node["id"].startswith("page/home.entry.")}
            assert home_names
            for width, height in [(140, 48), (108, 20), (107, 20), (108, 19), (108, 20), (140, 40)]:
                fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
                os.kill(shell_pid, signal.SIGWINCH)
                valid = width >= 108 and height >= 20
                page = "Home" if valid else "terminal_size"
                current = until(lambda current: current["width"] == width and current["height"] == height and current["page"] == page
                    and (not valid or any(node["actionable"] and node["id"].startswith("page/home.entry.") for node in current["nodes"])))
                if valid:
                    assert {node["name"] for node in current["nodes"] if node["id"].startswith("page/home.entry.")} == home_names
                    text = "\n".join(current["lines"]).replace(" ", "")
                    assert all(name.replace(" ", "") in text for name in home_names)
                else:
                    assert "108×20" in "\n".join(current["lines"]).replace(" ", "")
                    assert not any(node["actionable"] for node in current["nodes"])
            print("PASS: Home fits at 108x20; undersized terminals show the shared minimum and recover")
            packages = node_by(current, lambda node: node["role"] == "button" and "Packages" in node["name"])
            click(packages["id"], double=True)

            def list_rows(current):
                return [node for node in current["nodes"] if node["role"] == "listitem" and node["id"].startswith("page/")]

            current = until(lambda current: current["page"] == "packages" and len(list_rows(current)) >= 3)
            rows = list_rows(current)
            first_id, second_id, third_id = [row["id"] for row in rows[:3]]

            def selected_ids(current):
                return [row["id"] for row in list_rows(current) if row["selected"]]

            assert selected_ids(current) == [first_id]
            second = rows[1]["rect"]
            x, y = second["x"] + 1, second["y"] + 1
            os.write(master, f"\x1b[<4;{x};{y}M\x1b[<4;{x};{y}m".encode())
            current = until(lambda current: selected_ids(current) == [first_id, second_id])
            os.write(master, b"\x1b[13;2u")
            current = until(lambda current: selected_ids(current) == [first_id])
            os.write(master, b"\x1b[B\x1b[13;2u")
            current = until(lambda current: selected_ids(current) == [first_id, third_id])
            key("F1")
            current = until(lambda current: any(node["id"].endswith("management.cancel.packages.help") and node["actionable"] for node in current["nodes"]))
            assert not any(row["actionable"] for row in list_rows(current))
            assert "Shift+Enter" in "\n".join(current["lines"])
            key("Escape")
            current = until(lambda current: any(row["actionable"] for row in list_rows(current)))
            assert selected_ids(current) == [first_id, third_id]
            close = node_by(current, lambda node: "workspace.close." in node["id"] and node["actionable"])
            click(close["id"])
            current = until(lambda current: current["page"] == "Home")
            print("PASS: real Shift+click and Shift+Enter toggled package selection; F1 showed the controls")
            process_filter = f"tundra-selection-{child.pid}"
            batch_children = [subprocess.Popen(["/bin/bash", "-c", f"exec -a {process_filter} /bin/sleep 120"]) for _ in range(2)]
            launcher = node_by(current, lambda node: "home.entry." in node["id"] and node["name"] == "Launcher")
            click(launcher["id"])
            ui("wait", "--id", "page/launcher.search")
            ui("text", "Processes")
            key("Enter")
            until(lambda current: current["page"] == "Management")
            key("/")
            ui("text", process_filter)
            key("Enter")

            def owned_process_rows(current):
                rows = {node["rect"]["y"] for node in current["nodes"] if node["role"] == "cell" and node["id"].endswith("cell.1") and node["text"].strip() in {str(process.pid) for process in batch_children}}
                return [node for node in list_rows(current) if node["rect"]["y"] in rows]

            def process_row(current, process):
                cell = node_by(current, lambda node: node["role"] == "cell" and node["id"].endswith("cell.1") and node["text"].strip() == str(process.pid))
                return node_by(current, lambda node: node["role"] == "listitem" and node["rect"]["y"] == cell["rect"]["y"])

            current = until(lambda current: len(list_rows(current)) == 2
                and len(owned_process_rows(current)) == 2
                and all(row["actionable"] for row in owned_process_rows(current)))
            first = process_row(current, batch_children[0])
            click(first["id"])
            current = snapshot()
            second = process_row(current, batch_children[1])["rect"]
            x, y = second["x"] + 1, second["y"] + 1
            os.write(master, f"\x1b[<4;{x};{y}M\x1b[<4;{x};{y}m".encode())
            current = until(lambda current: len([node for node in owned_process_rows(current) if node["selected"]]) == 2)
            assert len([node for node in list_rows(current) if node["selected"]]) == 2
            for action, paused in [("p", True), ("c", False)]:
                key(action)
                current = until(lambda current: any(node["role"] == "dialog" for node in current["nodes"]))
                assert all(str(process.pid) in "\n".join(current["lines"]) for process in batch_children)
                key("F10")
                until(lambda current: all((Path(f"/proc/{process.pid}/stat").read_text().split(") ", 1)[1][0] == "T") == paused for process in batch_children))
                current = until(lambda current: any(node["id"].endswith("aa.close") and node["actionable"] for node in current["nodes"]))
                click(node_by(current, lambda node: node["id"].endswith("aa.close"))["id"])
            for process in batch_children:
                process.kill()
                process.wait(timeout=5)
            batch_children = []
            close = node_by(snapshot(), lambda node: "workspace.close." in node["id"] and node["actionable"])
            click(close["id"])
            current = until(lambda current: current["page"] == "Home")
            print("PASS: one reviewed batch paused and continued both owned test processes")
            assert current["width"] == 140 and current["height"] == 40
            assert len(current["lines"]) == 40
            ids = [node["id"] for node in current["nodes"]]
            assert len(ids) == len(set(ids))
            old = current["number"]
            time.sleep(1.1)
            ui("move", "--x", 0, "--y", 0, "--snapshot", old)
            os.write(master, b"\x1b[<35;4;4M")
            ui("move", "--x", 0, "--y", 0, "--snapshot", old)
            os.write(master, b"\x1b[F\x1b[D\r")
            for options in [[], ["--snapshot", old]]:
                refused = ui("key", "e", *options, okay=False)
                assert refused["error"]["code"] == "stale_snapshot", refused
                assert "tundra-shell ui snapshot" in refused["error"]["message"]
            current = ui("wait", "--id", "page/settings.category.system")["snapshot"]
            assert current["page"] == "Settings"
            ui("move", "--x", 0, "--y", 0)
            print("PASS: automatic redraw and pointer motion preserved old snapshots; user input required a fresh read")
            click("page/settings.category.system")
            current = ui("wait", "--id", "page/settings.field.automationenabled")["snapshot"]
            toggle = node_by(current, lambda node: node["id"] == "page/settings.field.automationenabled")
            assert toggle["role"] == "checkbox" and toggle["selected"]
            click("page/settings.field.screentimeout")
            key("Home")
            key("Down")
            key("Enter")
            config_path = next(Path(env["XDG_CONFIG_HOME"]).rglob("config.toml"))
            assert "screen_timeout_seconds = 30" in config_path.read_text()
            key("F1")
            until(lambda current: any(node["id"].startswith("modal/") for node in current["nodes"]))
            current = until(lambda current: current["page"] == "screen_saver", timeout=35)
            assert any(node["id"] == "screen_saver/resume" for node in current["nodes"])
            assert "Press any key or tap to resume" in "\n".join(current["lines"])
            current = ui("wake")["snapshot"]
            assert current["page"] == "Settings"
            assert any(node["id"].startswith("modal/") for node in current["nodes"])
            current = ui("wake")["snapshot"]
            assert current["page"] == "Settings"
            assert any(node["id"].startswith("modal/") for node in current["nodes"])
            print("PASS: wake dismissed idle weather and preserved the page and help dialog")
            until(lambda current: current["page"] == "screen_saver", timeout=35)
            os.write(master, b"\x1b")
            current = until(lambda current: current["page"] == "Settings")
            assert any(node["id"].startswith("modal/") for node in current["nodes"])
            assert not termios.tcgetattr(slave)[3] & (termios.ICANON | termios.ECHO)
            os.write(master, b"\x1b")
            until(lambda current: not any(node["id"].startswith("modal/") for node in current["nodes"]))
            print("PASS: configured idle weather and keyboard wake preserved Settings and its help dialog")
            window_action("close")
            until(lambda current: current["page"] == "Home")
            # Leave the terminal before idle weather starts and refocus it while weather is visible.
            os.write(master, b"\x1b[O")
            until(lambda current: current["page"] == "screen_saver", timeout=35)
            os.write(master, b"\x1b[I\r")
            current = until(lambda current: current["page"] == "Home")
            assert not any(node["id"].startswith("modal/") for node in current["nodes"])
            os.write(master, b"\x1b")
            until(lambda current: any(node["id"].endswith(".action.restart") for node in current["nodes"]))
            os.write(master, b"\x1b")
            until(lambda current: not any(node["id"].startswith("modal/") for node in current["nodes"]))
            print("PASS: Esc opened and dismissed the power menu after waking Home")
            key("Home")
            key("Enter")
            until(lambda current: current["page"] == "Explorer")
            document = root / "sample.rs"
            document.write_text("// original\n", encoding="utf-8")
            key("l", "--modifiers", "ctrl")
            key("a", "--modifiers", "ctrl")
            ui("text", str(root))
            key("Enter")
            current = until(lambda current: any(node["role"] == "listitem" and "sample.rs" in node["text"] for node in current["nodes"]))
            explorer_taskbar = node_by(current, lambda node: "workspace.taskbar." in node["id"]
                and node["selected"] and not node["id"].endswith(".close"))["id"]
            row = node_by(current, lambda node: node["role"] == "listitem" and "sample.rs" in node["text"])
            click(row["id"], double=True)
            current = until(lambda current: current["page"] == "Editor" and "// original" in "\n".join(current["lines"]))
            click("page/editor.document")
            key("End", "--modifiers", "ctrl")
            pasted = ui("text", "--stdin", stdin="// 中文 external input\n")["snapshot"]
            assert "中文 external input" in "\n".join(pasted["lines"]), pasted["lines"]
            key("s", "--modifiers", "ctrl")
            until(lambda current: "中文 external input" in document.read_text(encoding="utf-8"))
            print("PASS: ID double click opened a file; UTF-8 stdin text saved through the real editor")
            current = snapshot()
            body = node_by(current, lambda node: node["id"].endswith("/editor.document"))
            area = body["rect"]
            ui("drag", "--from-x", area["x"], "--from-y", area["y"],
                "--to-x", area["x"] + 4, "--to-y", area["y"], "--duration", 160)
            # Scheduled wheel events must not each wait for a full control poll interval.
            ui("scroll", "--x", area["x"], "--y", area["y"], "--direction", "down", "--count", 400)
            key("F1")
            current = until(lambda current: any(node["id"].startswith("modal/") and node["role"] == "button" for node in current["nodes"]))
            blocked = node_by(current, lambda node: node["id"] == body["id"])
            assert not blocked["actionable"]
            refused = ui("click", "--id", blocked["id"], okay=False)
            assert refused["error"]["code"] == "target_unavailable"
            current = key("Escape")
            old = current["number"]
            fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 41, 116, 0, 0))
            os.kill(shell_pid, signal.SIGWINCH)
            current = until(lambda current: current["width"] == 116 and current["height"] == 41)
            refused = ui("key", "F1", "--snapshot", old, okay=False)
            assert refused["error"]["code"] == "stale_snapshot", refused
            assert len(current["lines"]) == 41
            print("PASS: drag, scroll, modal blocking and real terminal resize")
            back = next(node for node in current["nodes"] if node["id"] == "chrome/shell.back")
            assert "Esc" in back["name"] and not back["actionable"]
            window_action("close")
            until(lambda current: current["page"] == "Explorer")
            window_action("minimize")
            until(lambda current: current["page"] == "Home")
            click(explorer_taskbar)
            until(lambda current: current["page"] == "Explorer")
            window_action("minimize")
            until(lambda current: current["page"] == "Home")
            key("Home")
            key("Right")
            key("Enter")
            current = until(lambda current: current["page"] == "Launcher")
            command = node_by(current, lambda node: node["role"] == "button" and "Command Line" in node["name"])
            click(command["id"], double=True)
            until(lambda current: current["page"] == "CommandLine")
            ui("text", "sleep 35; printf 'idle_background_ok\\n'")
            key("Enter")
            until(lambda current: current["page"] == "screen_saver", timeout=35)
            time.sleep(6)
            click("screen_saver/resume")
            current = until(lambda current: current["page"] == "CommandLine")
            assert not termios.tcgetattr(slave)[3] & (termios.ICANON | termios.ECHO)
            assert any(line.strip() == "idle_background_ok"
                for node in current["nodes"] if node["role"] == "terminal"
                for line in node["text"].splitlines())
            print("PASS: pointer wake returned to Command Line while its background process kept running")
            ui("text", "printf 'external_cli_terminal_ok\\n'")
            key("Enter")
            until(lambda current: any("external_cli_terminal_ok" in node["text"] for node in current["nodes"] if node["role"] == "terminal"))
            ui("text", "exit")
            key("Enter")
            until(lambda current: current["page"] == "Home")
            launcher = node_by(snapshot(), lambda node: "home.entry." in node["id"] and node["name"] == "Launcher")
            # Home opens Launcher on the first click; a second click lands inside it.
            click(launcher["id"])
            until(lambda current: current["page"] == "Launcher")
            print("PASS: external input reached the embedded terminal and its output appeared in snapshots")
            click("chrome/shell.back")
            until(lambda current: current["page"] == "Home")
            key("End")
            key("Left")
            key("Enter")
            until(lambda current: current["page"] == "Settings")
            click("page/settings.category.system")
            response = click("page/settings.field.automationenabled")
            assert response.get("closed") and response["ok"]
            for args in [("sessions",), ("snapshot",), ("key", "Enter")]:
                assert ui(*args, okay=False)["error"]["code"] == "no_session"
            config = next(Path(env["XDG_CONFIG_HOME"]).rglob("config.toml")).read_text()
            assert "[automation]\nenabled = false" in config
            print("PASS: disabling control returns a closing response and persists the switch")
        except Exception:
            print("Last snapshot:", json.dumps(locals().get("current"), ensure_ascii=False), file=sys.stderr)
            visible = re.sub(rb"\x1b\[[0-?]*[ -/]*[@-~]", b"", bytes(output[-16000:]))
            print("Shell status:", child.poll(), "\n", visible.decode(errors="replace"), file=sys.stderr)
            raise
        finally:
            for process in batch_children:
                if process.poll() is None:
                    process.kill()
                process.wait(timeout=5)
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGTERM)
                try:
                    child.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    os.killpg(child.pid, signal.SIGKILL)
                    child.wait(timeout=5)
            stopped.set()
            thread.join(timeout=1)
            after = termios.tcgetattr(slave)
            os.close(master)
            os.close(slave)
            assert after == before, "Shell did not restore terminal modes"


if __name__ == "__main__":
    main()

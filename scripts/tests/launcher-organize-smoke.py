#!/usr/bin/env python3
"""Verify Home ordering and launcher workflows in a real Linux PTY."""
import fcntl
import json
import os
from pathlib import Path
import pty
import re
import select
import shlex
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
        raise SystemExit("This Launcher test requires Linux.")
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/tundra-shell").resolve()
    cli = binary
    with tempfile.TemporaryDirectory(prefix="tundra-ui-control-") as temporary:
        root = Path(temporary)
        env = os.environ.copy()
        env["HOME"] = str(root)
        env["TERM"] = "xterm-256color"
        for key in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"):
            folder = root / key.lower()
            folder.mkdir(mode=0o700)
            env[key] = str(folder)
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

        last_snapshot = None

        def ui(*args, okay=True, stdin=None):
            nonlocal last_snapshot
            result = subprocess.run([str(cli), "ui", *map(str, args)], env=env,
                input=stdin, capture_output=True, text=True, timeout=10)
            response = json.loads(result.stdout)
            if response.get("snapshot"):
                last_snapshot = response["snapshot"]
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

        def home_ready(current):
            return current["page"] == "Home" and any(
                "home.entry." in node["id"] and node["actionable"] for node in current["nodes"])

        def settings_ready(current):
            return current["page"] == "Settings" and any(
                node["id"].endswith("/settings.category.appearance") and node["actionable"]
                for node in current["nodes"])

        def close_settings():
            current = until(settings_ready)
            close = node_by(current, lambda node: "workspace.close." in node["id"] and node["actionable"])
            click(close["id"])
            until(home_ready)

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
            def startup_action(current):
                return next((node for node in current["nodes"] if node["actionable"]
                             and node["id"].endswith((".action.continue", "/first-run-guide.close",
                                                      "/setup.defaults"))), None)

            # The Shell can show both graphics and color warnings over the setup AppHost.
            setup_seen = False
            for _ in range(4):
                current = until(lambda frame: home_ready(frame) or startup_action(frame))
                if home_ready(current):
                    break
                control = startup_action(current)["id"]
                if control.endswith("/setup.defaults"):
                    assert current["page"] == "FirstRunSetup"
                    assert not any("workspace.title." in node["id"] or "workspace.taskbar." in node["id"]
                                   for node in current["nodes"])
                    setup_seen = True
                    key("F9")
                else:
                    click(control)
                until(lambda frame: not any(node["id"] == control and node["actionable"]
                                            for node in frame["nodes"]))
            current = until(home_ready)
            assert setup_seen, "An isolated account must complete first-use setup"
            print("PASS: external CLI completed first-use setup")

            def home_items(frame=None):
                return [node for node in (frame or snapshot())["nodes"]
                        if node["role"] == "button" and "home.entry." in node["id"]]

            def home_edit():
                button = node_by(snapshot(), lambda node: node["role"] == "button"
                                 and node["id"].endswith("home.edit"))
                click(button["id"])

            original_home = [node["name"] for node in home_items()]
            home_edit()
            first, second = home_items()[:2]
            click(first["id"])
            assert snapshot()["page"] == "Home"
            target = second["rect"]
            ui("drag", "--from-id", first["id"], "--to-x", target["x"] + target["width"] - 1,
               "--to-y", target["y"] + 1)
            expected_home = [original_home[1], original_home[0], *original_home[2:]]
            until(lambda frame: [node["name"] for node in home_items(frame)] == expected_home)
            state_file = next(root.rglob("state.v1.json"))
            home_orders = [json.loads(value) for name, value in json.loads(state_file.read_text())["values"].items()
                           if name.startswith("home.order.")]
            assert len(home_orders) == 1 and len(home_orders[0]) == len(original_home)
            home_edit()
            key("F2")
            key("Left", "--modifiers", "shift")
            until(lambda frame: [node["name"] for node in home_items(frame)] == original_home)
            key("Escape")
            assert snapshot()["page"] == "Home"
            settings = node_by(snapshot(), lambda node: node["role"] == "button"
                               and "home.entry." in node["id"] and "Settings" in node["name"])
            click(settings["id"])
            until(settings_ready)
            key("Escape")
            assert snapshot()["page"] == "Settings"
            close_settings()
            assert [node["name"] for node in home_items()] == original_home
            print("PASS: Home edit button, touch drag, saved order, keyboard reorder, and normal activation")

            def window_ids(current):
                return {node["id"] for node in current["nodes"] if node["role"] == "button"
                        and "workspace.taskbar." in node["id"] and not node["id"].endswith(".close")}

            before_command = window_ids(snapshot())

            def open_launcher():
                current = until(home_ready)
                launcher = node_by(current, lambda node: "home.entry." in node["id"] and node["name"] == "Launcher")
                click(launcher["id"])
                current = until(lambda current: current["page"] == "Launcher"
                    and any("launcher.item." in node["id"] and node["actionable"] for node in current["nodes"]))
                assert not window_ids(current)
                assert not any("workspace.title." in node["id"] for node in current["nodes"])
                return current

            current = open_launcher()
            ui("text", "Settings")
            until(lambda frame: any(node["id"].endswith("launcher.item.builtin.settings")
                  and node["selected"] for node in frame["nodes"]))
            key("Enter")
            close_settings()
            open_launcher()
            key("Down")

            def toolbar(label):
                def matches(node):
                    return node["role"] == "button" and label in node["name"] and node["actionable"]

                current = until(lambda frame: any(matches(node) for node in frame["nodes"]))
                button = node_by(current, matches)
                click(button["id"])

            def items(frame=None):
                return [node for node in (frame or snapshot())["nodes"]
                        if node["role"] == "button" and "launcher.item." in node["id"]]

            first_page = [node["name"] for node in items()]
            scrollable = any(node["role"] == "scrollbar" for node in snapshot()["nodes"])
            point = items()[0]["rect"]
            ui("scroll", "--x", point["x"], "--y", point["y"], "--direction", "down")
            assert ([node["name"] for node in items()] != first_page) == scrollable
            ui("scroll", "--x", point["x"], "--y", point["y"], "--direction", "up", "--count", 10)
            assert [node["name"] for node in items()] == first_page
            print("PASS: mouse wheel respects launcher scrolling bounds")
            toolbar("Organize")
            cards = items()
            first, second = cards[:2]
            target = second["rect"]
            ui("drag", "--from-id", first["id"], "--to-x", target["x"] + target["width"] - 1,
               "--to-y", target["y"] + 1)
            until(lambda frame: [node["id"] for node in items(frame)[:2]] == [second["id"], first["id"]])
            print("PASS: organize mode drags built-in icons without launching")
            toolbar("Add launcher")
            ui("text", "discarded launcher")
            key("Escape")
            toolbar("Add launcher")
            switch = node_by(snapshot(), lambda node: node["role"] == "checkbox"
                and node["name"] == "Keep screen after exit")
            assert not switch["selected"]
            ui("text", "Custom PTY tool")
            key("Enter")
            ui("text", "printf 'CUSTOM_LAUNCHER_PTY_OK\\n'; exit 75")
            key("Enter")
            key("Space")
            switch = node_by(snapshot(), lambda node: node["role"] == "checkbox"
                and node["name"] == "Keep screen after exit")
            assert switch["selected"]
            key("Enter")
            toolbar("Done organizing")
            key("End")
            current = snapshot()
            assert "Custom PTY tool" in "\n".join(current["lines"])
            import tomllib
            config_file = next(Path(env["XDG_CONFIG_HOME"]).rglob("config.toml"))
            config = tomllib.loads(config_file.read_text())
            custom = next(entry for entry in config["launcher"]["entries"] if entry.get("custom", {}).get("name") == "Custom PTY tool")
            assert custom["custom"]["icon"] == ""
            assert custom["custom"]["wait_for_enter"]
            assert config["launcher"]["order"]
            custom_id = custom["id"]

            def saved_custom():
                config = tomllib.loads(config_file.read_text())
                return next(entry["custom"] for entry in config["launcher"]["entries"] if entry["id"] == custom_id)

            def menu_ready(current):
                return any(node["id"].endswith("/launcher.menu.0") and node["actionable"]
                           for node in current["nodes"])

            def open_context():
                card = next(node for node in items() if f"launcher.item.{custom_id}" in node["id"])
                ui("wait", "--id", card["id"])
                ui("click", "--id", card["id"], "--button", "right")
                return until(menu_ready)

            def context_action(label):
                current = open_context()
                button = node_by(current, lambda node: node["role"] == "button" and node["name"] == label)
                click(button["id"])

            current = open_context()
            switch = node_by(current, lambda node: node["role"] == "checkbox"
                and node["name"] == "Keep screen after exit")
            assert switch["selected"]
            for checked in [False, True]:
                click(switch["id"])
                current = until(lambda current: any(
                    node["id"] == switch["id"] and node["selected"] == checked for node in current["nodes"]))
                switch = node_by(current, lambda node: node["id"] == switch["id"])
                assert switch["selected"] == checked
                saved = next(entry for entry in tomllib.loads(config_file.read_text())["launcher"]["entries"]
                    if entry["id"] == custom_id)
                assert saved["custom"]["wait_for_enter"] == checked
            print("PASS: add form and context menu expose a saved on/off switch")
            ui("click", "--x", 1, "--y", 4)
            current = until(lambda current: any(node["actionable"] for node in items(current))
                and not any("launcher.menu." in node["id"] for node in current["nodes"]))
            assert current["page"] == "Launcher"
            assert not any("launcher.menu." in node["id"] for node in current["nodes"])
            context_action("Change name")
            key("a", "--modifiers", "ctrl")
            ui("text", "Renamed PTY tool")
            key("F10")
            until(lambda current: saved_custom()["name"] == "Renamed PTY tool"
                  and any(node["name"] == "Renamed PTY tool" for node in current["nodes"]))
            context_action("Change launch command")
            key("a", "--modifiers", "ctrl")
            ui("text", "printf 'EDITED_LAUNCHER_PTY_OK\\n'; exit 75")
            key("F10")
            until(lambda current: saved_custom()["command"] == "printf 'EDITED_LAUNCHER_PTY_OK\\n'; exit 75")
            context_action("Draw text icon")
            ui("text", "中文x\n★")
            ui("text", "!")
            assert "Icons allow two rows" in "\n".join(snapshot()["lines"])
            key("F10")
            current = until(lambda current: saved_custom()["icon"] == "中文x\n★"
                            and "中文x" in "\n".join(current["lines"]))
            config = tomllib.loads(config_file.read_text())
            custom = next(entry for entry in config["launcher"]["entries"] if entry["id"] == custom_id)
            assert custom["custom"]["name"] == "Renamed PTY tool"
            assert custom["custom"]["icon"] == "中文x\n★"
            assert custom["custom"]["wait_for_enter"]
            print("PASS: context menu closes outside; name, command and bounded Unicode icon persist")
            key("Enter")
            current = until(lambda current: current["page"] == "CommandLine"
                and "EDITED_LAUNCHER_PTY_OK" in "\n".join(current["lines"])
                and "Press Enter to return." in "\n".join(current["lines"]))
            assert any(node["role"] == "terminal" for node in current["nodes"])
            command_windows = window_ids(current) - before_command
            assert len(command_windows) == 1, "Custom commands require an independent AppHost"
            key("Enter")
            until(lambda current: current["page"] == "Home" and window_ids(current) == before_command)
            current = open_launcher()
            print("PASS: custom settings persist; Enter closes retained PTY output and returns to the workspace")
            for code in [0, 9]:
                toolbar("Organize")
                toolbar("Add launcher")
                ui("text", f"Immediate exit {code}")
                key("Tab")
                marker = root / f"immediate-{code}.txt"
                ui("text", f"printf done > {shlex.quote(str(marker))}; exit {code}")
                key("F10")
                toolbar("Done organizing")
                key("End")
                key("Enter")
                until(lambda current: marker.exists() and current["page"] == "Home" and window_ids(current) == before_command)
                assert marker.read_text() == "done"
                current = open_launcher()
            print("PASS: default custom commands exit without Enter after success and failure")
            key("Down")
            key("End")
            context_action("Add to Home")
            key("Escape")
            until(home_ready)
            key("End")
            current = until(lambda frame: any(node["name"] == "Renamed PTY tool" and node["actionable"]
                                              for node in home_items(frame)))
            shortcut = node_by(current, lambda node: "home.entry." in node["id"] and node["name"] == "Renamed PTY tool")
            click(shortcut["id"])
            until(lambda current: current["page"] == "CommandLine" and "EDITED_LAUNCHER_PTY_OK" in "\n".join(current["lines"]))
            key("Enter")
            until(lambda current: current["page"] == "Home" and window_ids(current) == before_command)
            ui("click", "--id", shortcut["id"], "--button", "right")
            current = until(lambda current: any(node["name"] == "Remove from Home" and node["actionable"] for node in current["nodes"]))
            click(node_by(current, lambda node: node["name"] == "Remove from Home")["id"])
            until(lambda frame: home_ready(frame)
                  and not any(node["name"] == "Renamed PTY tool" for node in home_items(frame)))
            assert any(entry["id"] == custom_id for entry in tomllib.loads(config_file.read_text())["launcher"]["entries"])
            open_launcher()
            key("Down")
            key("End")
            print("PASS: a custom app launches from Home and remains installed after removing its shortcut")
            context_action("Delete")
            key("Escape")
            assert any(entry["id"] == custom_id for entry in tomllib.loads(config_file.read_text())["launcher"]["entries"])
            context_action("Delete")
            key("Enter")
            until(lambda current: not any(entry["id"] == custom_id
                for entry in tomllib.loads(config_file.read_text())["launcher"]["entries"]))
            key("Home")
            ui("click", "--id", items()[0]["id"], "--button", "right")
            current = until(menu_ready)
            menu_labels = [node["name"] for node in current["nodes"] if "launcher.menu." in node["id"]]
            assert menu_labels and not any(label in menu_labels for label in
                ("Change name", "Change launch command", "Draw text icon", "Delete"))
            key("Escape")
            print("PASS: deletion confirms or cancels; built-in entries retain their restrictions")
        except Exception:
            print("Last snapshot:", json.dumps(last_snapshot, ensure_ascii=False), file=sys.stderr)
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

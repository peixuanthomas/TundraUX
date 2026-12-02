#!/usr/bin/env python3
"""Exercise Python UI scripts against real Shell, an embedded PTY, and bundled Vim.

Build matching Shell and CLI binaries and the bundled Vim first:
    python3 scripts/tests/ui-script-smoke.py target/debug/tundra-shell
"""
import argparse
import importlib.util
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time


sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "vim_smoke", Path(__file__).with_name("editor-vim-smoke.py")
)
smoke = importlib.util.module_from_spec(spec)
spec.loader.exec_module(smoke)


def run_script(shell, flow, *arguments):
    with subprocess.Popen(
        [str(shell.cli), "ui", "run", str(flow), *arguments], env=shell.env,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, start_new_session=True,
    ) as process:
        deadline = time.monotonic() + 120
        while time.monotonic() < deadline:
            shell.drain(0.02)
            try:
                output, error = process.communicate(timeout=0.02)
            except subprocess.TimeoutExpired:
                continue
            print(output, end="", flush=True)
            assert process.returncode == 0, f"UI script exited {process.returncode}\n{error}"
            return
        os.killpg(process.pid, signal.SIGKILL)
        output, error = process.communicate()
        raise AssertionError(f"UI script timed out\n{output}{error}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("shell", nargs="?", default="target/debug/tundra-shell", type=Path)
    parser.add_argument("--vim", type=Path, help="override the bundled Vim executable")
    parser.add_argument("--skip-vim", action="store_true", help="only test Shell and embedded PTY")
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("This PTY test requires Linux.")
    binary = args.shell.resolve()
    vim = (args.vim or binary.with_name("vim") / "vim").resolve()
    if not args.skip_vim:
        assert vim.is_file() and os.access(vim, os.X_OK), f"Build bundled Vim first: {vim}"
    fixtures = Path(__file__).resolve().with_name("fixtures")
    flow = fixtures / "ui-script-flow.py"
    with tempfile.TemporaryDirectory(prefix="tundra-ui-script-") as temporary:
        root = Path(temporary)
        files = root / "files"
        files.mkdir()
        home = root / "home"
        home.mkdir()
        os.environ.update(HOME=str(home), LC_ALL="C.UTF-8", COLORTERM="truecolor",
                          TUNDRA_ASCII_ASSETS_DIR=str(fixtures.parents[2] / "crates/ascii-assets/assets"))
        shell = smoke.ShellPty(binary, root, None if args.skip_vim else str(vim))
        try:
            if os.geteuid() == 0:
                shell.wait("any other key cancels:")
                shell.send(b"y")
            frame = shell.until_snapshot(lambda frame: bool(frame["nodes"]))
            for _ in range(12):
                modal = any(node["id"].startswith("modal/") for node in frame["nodes"])
                if frame["page"] == "Home" and not modal:
                    break
                shell.send(b"\x1b[21~" if frame["page"] == "FirstRunSetup" and not modal else b"\r")
                frame = shell.snapshot()
            session = frame["session"]
            run_script(shell, flow, "--", "--probe", session)
            run_script(shell, flow, "--session", session, "--", "--exercise", session,
                       str(files), sys.executable, "skip" if args.skip_vim else "vim", "中文 and spaces")
        except Exception:
            print("LAST PTY SCREEN:\n" + shell.screen(), file=sys.stderr)
            raise
        finally:
            shell.close()


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Run Music, Browser and Explorer together on macOS in a fresh UX account."""

import argparse
import fcntl
import hashlib
import io
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import pty
import re
import secrets
import select
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time
from urllib.parse import quote
import wave


CAPABILITIES = {
    "text": b"",
    "sixel": b"\x1b[?64;4c",
    "kitty": b"\x1b_Gi=31;OK\x1b\\",
    "iterm2": b"\x1b]1337;Capabilities=AFN\x07",
}
IMAGES = {
    "sixel": re.compile(rb"\x1bP[0-9;?]*q"),
    "kitty": re.compile(rb"\x1b_G[^;]*;[A-Za-z0-9+/]{10}"),
    "iterm2": re.compile(rb"\x1b\]1337;File="),
}
PASSWORD = "Fake-password-" + secrets.token_hex(8)
REPO = Path(__file__).resolve().parents[2]
DOCUMENT = "日常测试.docx"
DOCX = REPO / "crates/shell/tests/fixtures/editor/preview.docx"
UPLOAD = "上传.txt"


class Website(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        if self.path == "/article":
            self.send_header("Content-Type", "text/html; charset=utf-8")
            paragraphs = ["<h1>北方之旅</h1>", "<p>漫步雪山</p>",
                          """<input placeholder="记事" oninput="document.querySelector('output').textContent='笔记'+this.value">
                          <output>未输入</output>"""]
            paragraphs.extend(f"<p>站点 {i:03d}</p>" for i in range(130))
            paragraphs.insert(73, "<p>中途驿站</p>")
            paragraphs.append("<p>终点到达</p>")
            body = "".join(paragraphs).encode()
        elif self.path.startswith("/find?q="):
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            body = b""
            if self.path.startswith("/find?q=" + quote("中文")):
                self.server.queried.set()
                body = b"Document download"
        elif self.path == "/media":
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", 'attachment; filename="clip.wav"')
            buffer = io.BytesIO()
            with wave.open(buffer, "wb") as audio:
                audio.setparams((1, 2, 22050, 0, "NONE", "none"))
                audio.writeframes(bytes(30 * 22050 * 2))
            body = buffer.getvalue()
        elif self.path == "/doc":
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", "attachment; filename*=UTF-8''" + quote(DOCUMENT))
            body = DOCX.read_bytes()
        else:
            if self.path.startswith("/ok?search=" + quote("中文")):
                self.server.submitted.set()
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Set-Cookie", "ux=demo")
            body = """<!doctype html><meta charset=utf-8><title>Terminal test</title>
            <button style="position:absolute;left:350px;top:12px;width:160px;height:44px"
             onclick="document.querySelector('output').textContent='JS tapped '+document.cookie"
             tabindex="-1">Run JS</button>
            <h1>Daily apps</h1><output>Ready</output>
            <form action="/ok"><input name=search placeholder="搜索"><input type=password required minlength="20">
            <button>Submit</button></form>
            <button onclick="fetch('/find?q='+encodeURIComponent(document.querySelector('[name=search]').value))
            .then(r=>r.text()).then(t=>document.getElementById('result').textContent=t)">Search files</button>
            <a id="result" href="/doc"></a>
            <input type=file multiple accept=".txt" aria-label="Test upload"
             onchange="this.files[0].text().then(t=>document.querySelector('output').textContent=t)">
            """.encode()
            if self.path.startswith("/ok?"):
                body = b'<a href="/media">Download music</a>' + body
            if self.server.measure:
                body += b"""<script>document.querySelector("button").addEventListener("click", () => {
                  let i = 0;
                  const timer = setInterval(() => {
                    document.querySelector("h1").textContent = "Daily apps " + ++i;
                    if (i === 24) clearInterval(timer);
                  }, 250);
                })</script>"""
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def process_tree(pid):
    rows = {}
    output = subprocess.check_output(["ps", "-axo", "pid=,ppid=,rss=,time="], text=True)
    for line in output.splitlines():
        child, parent, rss, cpu = line.split()
        minutes, seconds = cpu.split(":")[-2:]
        rows[int(child)] = (int(parent), int(rss), 60 * float(minutes) + float(seconds))
    own = {pid}
    while more := {p for p in rows if rows[p][0] in own} - own:
        own.update(more)
    return {p: rows[p] for p in own if p in rows}


def run(args, root, account, user, server):
    env = dict(os.environ, HOME=str(root), TMPDIR=str(root), TERM="xterm-256color",
               TUNDRA_ASCII_ASSETS_DIR=str(REPO / "crates/ascii-assets/assets"))
    env.pop("NO_COLOR", None)
    if args.ansi:
        env.pop("COLORTERM", None)
        env.pop("WT_SESSION", None)
    else:
        env["COLORTERM"] = "truecolor"
    trace = root / "trace.jsonl"
    env["TUNDRA_PERF_TRACE"] = str(trace)
    env["TERM_PROGRAM"] = "iTerm.app" if args.protocol == "iterm2" else ""
    # Inherited WezTerm hints force iTerm2 even if the PTY advertises Kitty or Sixel.
    for key in ("LC_TERMINAL", "KITTY_WINDOW_ID", "TMUX", "STY", "ITERM_SESSION_ID",
                "WEZTERM_PANE", "WEZTERM_EXECUTABLE", "WEZTERM_EXECUTABLE_DIR", "WEZTERM_UNIX_SOCKET"):
        env.pop(key, None)
    for key in ("XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_RUNTIME_DIR"):
        folder = root / key.lower()
        folder.mkdir(mode=0o700)
        env[key] = str(folder)
    shell = [str(args.binary.resolve()), "--user", user]
    downloads = root / "Downloads"
    downloads.mkdir()
    (downloads / DOCUMENT).write_text("Existing file")
    (downloads / UPLOAD).write_text("Confirmed file received")
    with wave.open(str(downloads / "01冬日.wav"), "wb") as audio:
        audio.setparams((2, 2, 44100, 0, "NONE", "none"))
        for _ in range(180):
            audio.writeframes(bytes(44100 * 4))

    def cli(*command):
        return subprocess.run([*shell, *map(str, command)], env=env, cwd=root, timeout=30,
                              capture_output=True, text=True)

    for field, value in (("automation.enabled", "true"), ("language", args.language), ("icon-mode", "ascii")):
        assert cli("config", "set", field, value).returncode == 0, field
    state = account / "state"
    state.mkdir(exist_ok=True)
    subprocess.run(["cp", "-cRp", args.engine.resolve(), state / "browser-engine"], check=True)
    master, slave = pty.openpty()
    before = termios.tcgetattr(slave)
    width, height = map(int, args.size.split("x"))
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, width * 8, height * 16))
    stopped = threading.Event()
    image_received = threading.Event()
    color_received = threading.Event()
    rgb_received = threading.Event()

    def drain():
        tail = b""
        while not stopped.is_set():
            if not select.select([master], [], [], 0.05)[0]:
                continue
            data = tail + os.read(master, 65536)
            if b"\x1b[5n" in data:
                os.write(master, b"\x1b[6;16;8t" + CAPABILITIES[args.protocol] + b"\x1b[0n")
                data = b""
            if re.search(rb"\x1b\[(?:[0-9]+;)*[34]8;2;", data):
                rgb_received.set()
                color_received.set()
            if re.search(rb"\x1b\[(?:[0-9]+;)*(?:[34]8;5;|[349][0-7]m)", data):
                color_received.set()
            if args.protocol in IMAGES and IMAGES[args.protocol].search(data):
                image_received.set()
            tail = data[-64:]

    child = subprocess.Popen(shell, env=env, stdin=slave, stdout=slave, stderr=slave,
                             start_new_session=True, cwd=root)
    thread = threading.Thread(target=drain, daemon=True)
    thread.start()

    def sample(label):
        if not args.measure:
            return
        start = time.monotonic()
        before_sample = process_tree(child.pid)
        time.sleep(3)
        after = process_tree(child.pid)
        cpu = sum(after[p][2] - before_sample[p][2] for p in after.keys() & before_sample.keys())
        rss = sum(row[1] for row in after.values())
        print(f"{label} CPU {100 * cpu / (time.monotonic() - start):.1f}% RSS sum {rss / 1024:.1f} MiB")

    phase = []

    def mark(label):
        phase.append((trace.stat().st_size if trace.exists() else 0, label))

    def ui(*command, required=True):
        result = cli("ui", *command)
        if required:
            assert result.returncode == 0, command[0]
        response = json.loads(result.stdout)
        snap = response.get("snapshot")
        assert PASSWORD not in result.stdout, "password leaked to UI automation"
        return snap

    def wait(description, predicate):
        deadline = time.monotonic() + 30
        last = None
        while time.monotonic() < deadline:
            assert child.poll() is None, "Shell exited early"
            last = ui("snapshot", required=False)
            if last and predicate(last):
                return last
            time.sleep(0.05)
        raise AssertionError(f"Waiting for {description} on {last and last['page']}")

    def page(name):
        return wait(name, lambda s: s["page"] == name)

    def text(s):
        return "\n".join(s["lines"])

    def visible(value):
        return wait(value, lambda s: value in text(s))

    def find(s, suffix):
        return next((node for node in s["nodes"] if node["id"].endswith(suffix)), None)

    def control(suffix):
        return find(wait(suffix, lambda s: find(s, suffix)), suffix)

    def click(suffix):
        def enabled(frame):
            node = find(frame, suffix)
            return node and node["actionable"]

        ui("click", "--id", find(wait(suffix, enabled), suffix)["id"])

    def label(value):
        def match(s):
            return next((n["id"] for n in s["nodes"] if n["actionable"] and value in n.get("text", "")), None)
        ui("click", "--id", match(wait(value, match)))

    def key(name, ctrl=False):
        ui("key", name, *(["--modifiers", "ctrl"] if ctrl else []))

    def home_launcher(frame):
        launcher = "启动器" if args.language == "zh-CN" else "Launcher"
        if frame["page"] == "Home":
            return next((n["id"] for n in frame["nodes"] if "home.entry." in n["id"]
                         and n["name"] == launcher and n["actionable"]), None)

    def launch(app, target):
        click(home_launcher(wait("desktop shortcuts", home_launcher)))
        click("launcher.item.builtin." + app)
        frame = wait(target, lambda s: s["page"] == target and any(
            "workspace.title." in n["id"] and n["selected"] for n in s["nodes"]))
        return next(n["id"].split(".")[-1] for n in frame["nodes"]
                    if "workspace.title." in n["id"] and n["selected"])

    def blank_tab(s):
        tabs = [n for n in s["nodes"] if n["role"] == "tab" and "web.tab" in n["id"]]
        return len(tabs) == 2 and "JS tapped ux=demo" not in text(s)

    def read_article():
        key("l", ctrl=True)
        ui("text", f"http://127.0.0.1:{server.server_port}/article")
        key("Enter")
        article = visible("漫步雪山")
        assert "终点到达" not in text(article)
        note = next(n for n in article["nodes"] if n["role"] == "textbox" and "web.item." in n["id"])
        x = note["rect"]["x"]
        y = next(i for i, line in enumerate(article["lines"]) if "漫步雪山" in line)
        ui("drag", "--from-x", x, "--from-y", y, "--to-x", x + 8, "--to-y", y, "--duration", 300)
        key("c", ctrl=True)
        visible("已复制到工作区剪贴板" if args.language == "zh-CN" else "Copied to the workspace clipboard")
        click(note["id"])
        key("v", ctrl=True)
        visible("笔记漫步雪山")
        key("Escape")
        ui("scroll", "--x", x, "--y", y, "--direction", "down", "--count", 3)
        wait("scroll", lambda s: "漫步雪山" not in text(s) and "站点 010" in text(s))
        ui("scroll", "--x", x, "--y", y, "--direction", "up", "--count", 5)
        visible("漫步雪山")
        key("End")
        visible("终点到达")
        key("Home")
        visible("北方之旅")
        key("f", ctrl=True)
        ui("text", "驿站")
        key("Enter")
        visible("中途驿站")
        key("Escape")
        key("Home")
        visible("笔记漫步雪山")
        print("Chinese selection, clipboard, scrolling and find passed", flush=True)

    def choose_directory(expected=UPLOAD):
        page("Explorer")
        key("l", ctrl=True)
        ui("text", downloads)
        key("Enter")
        wait("isolated directory", lambda s: root.name in text(s) and expected in text(s))

    def elapsed(frame):
        slider = find(frame, "music.seek")
        clock = slider and re.search(r"(\d+):(\d+)", slider["text"])
        return int(clock[1]) * 60 + int(clock[2]) if clock else -1

    try:
        mark("setup")
        def startup_action(frame):
            return next((n["id"] for n in frame["nodes"] if n["actionable"]
                         and n["id"].endswith((".action.continue", "setup.continue",
                                              "setup.finish", "first-run-guide.close"))), None)

        for _ in range(12):
            frame = wait("startup", lambda f: startup_action(f) or home_launcher(f))
            action = startup_action(frame)
            if not action:
                break
            click(action)
        wait("Home", home_launcher)
        assert color_received.wait(2), "missing terminal colors"
        assert rgb_received.is_set() == (not args.ansi), "unexpected terminal color mode"
        mark("music")
        music = launch("music", "music")
        click("music.open")
        choose_directory("01冬日.wav")
        label("01冬日.wav")
        key("F10")
        playing = wait("playback", lambda s: elapsed(s) >= 1)
        assert not list(state.glob("browser-*/chromium"))
        print(f"Playing silent audio in UX {child.pid}", flush=True)
        sample("Music")
        mark("launch browser")
        key("w", ctrl=True)
        key("b")
        page("Home")
        browser = launch("browser", "Browser")
        control("web.address")
        key("l", ctrl=True)
        ui("text", f"http://127.0.0.1:{server.server_port}/")
        key("Enter")
        first = visible("Daily apps")
        assert any(n["role"] == "tab" and "web.tab" in n["id"] for n in first["nodes"])
        sample("Static text with background Music")
        mark("web")
        search = next(n for n in ui("snapshot")["nodes"] if n["role"] == "textbox"
                      and "web.item." in n["id"] and not n.get("sensitive"))
        ui("click", "--id", search["id"])
        ui("text", "中文")
        visible("中文")
        if args.protocol != "text":
            image_received.clear()
            click("web.mode")
            rect = control("web.canvas")["rect"]
            assert image_received.wait(8), "no terminal image"
            ui("text", "图像")
            ui("click", "--x", rect["x"] + 50, "--y", rect["y"] + 2)
            sample("Updating original view with background Music")
            click("web.mode")
            visible("中文图像")
        else:
            click("web.mode")
            assert not find(ui("snapshot"), "web.canvas")
            label("Run JS")
            sample("Updating text with background Music")
        visible("JS tapped ux=demo")
        print("Page, Chinese input, JavaScript and cookie passed", flush=True)
        mark("library")
        click("web.star")
        click("web.apply")
        for section in ("bookmarks", "history"):
            click("web.more")
            click("web." + section)
            ui("text", "127.0.0.1")
            assert str(server.server_port) in control("web.row.0")["text"]
            click("web.close")
        key("t", ctrl=True)
        wait("second tab", blank_tab)
        key("Tab", ctrl=True)
        visible("JS tapped ux=demo")
        key("Tab", ctrl=True)
        wait("second tab", blank_tab)
        read_article()
        click("web.closetab")
        visible("JS tapped ux=demo")
        print("Bookmarks, history and tab switching passed", flush=True)
        mark("transfers")
        label("Search files")
        assert server.queried.wait(5)
        label("Document download")
        click("web.apply")
        choose_directory()
        click("explorer.save")
        control("web.open")
        assert (downloads / DOCUMENT).read_text() == "Existing file"
        copy = downloads / "日常测试 (2).docx"
        assert copy.read_bytes() == DOCX.read_bytes()
        click("web.open")
        page("Editor")
        # Graphics terminals can draw the large heading outside the text snapshot.
        preview = text(visible("通畅"))
        assert "现场记录" in preview
        assert ("[只读]" if args.language == "zh-CN" else "[read-only]") in preview
        ui("text", "NoOverwrite")
        assert "NoOverwrite" not in text(ui("snapshot"))
        assert copy.read_bytes() == DOCX.read_bytes()
        click(f"workspace.taskbar.{browser}")
        click("web.close")
        choose_files = "Choose files" if args.language == "en-US" else "选择文件"
        label(choose_files)
        click("web.apply")
        page("Explorer")
        key("Escape")
        page("Browser")
        visible("JS tapped ux=demo")
        label(choose_files)
        click("web.apply")
        choose_directory()
        label(UPLOAD)
        key("F10")
        visible("Confirmed file received")
        print("Search, save, collision, preview and upload passed", flush=True)
        mark("form")
        password = next(n for n in ui("snapshot")["nodes"] if n.get("sensitive") and "web.item." in n["id"])
        ui("click", "--id", password["id"])
        ui("text", PASSWORD)
        assert any(n.get("sensitive") for n in ui("snapshot")["nodes"])
        key("Enter")
        assert server.submitted.wait(5)
        mark("windows")
        click(f"workspace.taskbar.{music}")
        wait("background playback", lambda s: elapsed(s) > elapsed(playing) + 2)
        print("Form submission, password masking and background playback passed", flush=True)
        mark("audio download")
        click(f"workspace.taskbar.{browser}")
        label("Download music")
        click("web.apply")
        choose_directory()
        click("explorer.save")
        click("web.open")
        replay = wait("playing download", lambda s: s["page"] == "music" and "clip.wav" in text(s)
                      and elapsed(s) >= 1)
        assert find(replay, f"workspace.title.{music}"), "a second player opened"
        assert (downloads / "clip.wav").is_file()
        print("Audio download opened in the existing player", flush=True)
        mark("split")
        if height >= 50:
            click(f"workspace.split.{music}")
            click(f"workspace.maximize.{music}")
            click(f"workspace.split.{music}")
            click("workspace.top-bottom")
            click(f"window.{browser}")
            wait("split", lambda s: find(s, f"workspace.title.{music}") and find(s, f"workspace.title.{browser}"))
            sample("Split")
        pids = set(process_tree(child.pid))
    finally:
        if child.poll() is None:
            child.terminate()
            child.wait(timeout=15)
        stopped.set()
        thread.join(timeout=2)
        restored = termios.tcgetattr(slave) == before
        os.close(master)
        os.close(slave)
        assert restored, "PTY attributes were not restored"

    deadline = time.monotonic() + 5
    while pids:
        live = subprocess.check_output(["ps", "-axo", "pid="], text=True)
        pids.intersection_update(map(int, live.split()))
        assert not pids or time.monotonic() < deadline, f"UX descendants still running {pids}"
        if pids:
            time.sleep(0.1)
    for log in [trace, *account.rglob("*.log"), *account.rglob("*.jsonl")]:
        assert PASSWORD.encode() not in log.read_bytes(), "password leaked into log"
    print("Terminal attributes restored and all observed UX processes stopped")
    events = []
    with trace.open("rb") as file:
        for line in file:
            events.append((file.tell(), json.loads(line)))
    if args.measure:
        highest = 0
        delayed = []
        for _, row in events:
            if row["event"] == "input-presented":
                if row["serial"] < highest:
                    delayed.append(row["total_us"])
                highest = max(row["serial"], highest)
        if delayed:
            print(f"Inputs presented out of order across windows {len(delayed)} "
                  f"(max {max(delayed)/1000:.2f} ms, included below)")
        for (offset, label), (end, _) in zip(phase, phase[1:] + [(trace.stat().st_size, "")]):
            inputs = [row["total_us"] for pos, row in events
                      if offset < pos <= end and row["event"] == "input-presented"]
            if inputs:
                print(f"{label} ({len(inputs)} inputs) max {max(inputs)/1000:.2f} ms")

    for event, field in (("frame-presented", "accepted_to_present_us"),
                         ("frame-presented", "terminal_output_us"),
                         ("input-presented", "total_us")):
        values = sorted(row[field] for _, row in events if row["event"] == event and row.get(field) is not None)
        if values:
            print(f"{event} {field} ({len(values)} samples) p50 {values[(len(values)-1)//2]/1000:.2f} ms "
                  f"p95 {values[(95 * len(values) - 1) // 100]/1000:.2f} ms")


def main():
    if not __debug__:
        raise SystemExit("Run without -O to keep isolation and verification checks enabled.")
    if sys.platform != "darwin":
        raise SystemExit("This end-to-end test needs a macOS PTY and audio output.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("engine", type=Path, help="verified browser-engine directory with versions.json")
    parser.add_argument("--protocol", choices=CAPABILITIES, default="sixel")
    parser.add_argument("--size", choices=["108x20", "120x36", "180x50"], default="180x50")
    parser.add_argument("--ansi", action="store_true")
    parser.add_argument("--measure", action="store_true", help="sample CPU, memory and input times by task")
    parser.add_argument("--language", choices=["zh-CN", "en-US"], default="en-US")
    args = parser.parse_args()
    if not (args.engine / "versions.json").is_file():
        parser.error("missing verified engine installation")
    user = "TundraDaily-" + secrets.token_hex(12)
    with tempfile.TemporaryDirectory(prefix="ux-", dir="/private/tmp") as directory:
        root = Path(directory)
        (root / ".Trash").mkdir()
        account = (root / "Library/Application Support/TundraUX-users" /
                   hashlib.sha256(user.encode()).hexdigest())
        with ThreadingHTTPServer(("127.0.0.1", 0), Website) as server:
            server.submitted = threading.Event()
            server.queried = threading.Event()
            server.measure = args.measure
            threading.Thread(target=server.serve_forever, daemon=True).start()
            account.mkdir(mode=0o700, parents=True)
            try:
                run(args, root, account, user, server)
            finally:
                server.shutdown()


if __name__ == "__main__":
    main()

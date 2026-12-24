"""User-side Python flow executed by tundra-shell ui run, not by the harness."""
from pathlib import Path
import shlex
import sys
import time

from tundra_ui import UIError, ui


def until(predicate, description):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        frame = ui.snapshot()
        if predicate(frame):
            return frame
        time.sleep(0.03)
    raise AssertionError(f"Timed out waiting for {description} on {frame.page}:\n"
                         + "\n".join(frame.lines))


def control(predicate):
    def match(node):
        return node.enabled and node.actionable and predicate(node)

    frame = until(lambda frame: any(map(match, frame.nodes)), "an actionable control")
    return next(filter(match, frame.nodes))


def visible(marker):
    return until(lambda frame: any(marker in line for line in frame.lines), repr(marker))


def click_position(rect):
    ui.click(x=rect.x + rect.width // 2, y=rect.y + rect.height // 2)


def enter(text):
    ui.text(text)
    ui.key("Enter")


def command_prompt():
    return until(lambda frame: frame.page == "CommandLine" and any(
        node.role == "terminal" and node.text.rstrip().endswith(">>") for node in frame.nodes
    ), "the Command Line prompt")


def native():
    initial = ui.snapshot()
    assert initial.page == "Home" and initial.number > 0
    assert len(initial.lines) == initial.height and all(isinstance(line, str) for line in initial.lines)
    settings = control(lambda node: "home.entry." in node.id and node.name == "Settings")
    ready = ui.wait(id=settings.id)
    assert ready.number >= initial.number and any(node.id == settings.id for node in ready.nodes)
    ui.click(id=settings.id)
    changed = until(lambda frame: frame.page == "Settings", "Settings after clicking by ID")
    assert changed.number > initial.number
    close = control(lambda node: "workspace.close." in node.id)
    click_position(close.rect)
    until(lambda frame: frame.page == "Home", "Home after clicking window close coordinates")
    print("PASS: Python snapshot, wait, native ID click, and native coordinate click", flush=True)


def embedded(files, python):
    launcher = control(lambda node: "home.entry." in node.id and node.name == "Launcher")
    ui.click(id=launcher.id)
    until(lambda frame: frame.page == "Launcher", "Launcher")
    command = control(lambda node: node.role == "button" and node.name == "Command Line")
    ui.click(id=command.id, double=True)
    command_prompt()
    child = Path(__file__).with_name("ui-script-child.py")

    def events(mode):
        path = files / f"{mode}.events"
        enter(shlex.join([python, str(child), mode, str(path)]))
        frame = visible(f"PTY_{mode}_READY")
        return path, next(node for node in frame.nodes if node.role == "terminal")

    local_click = b"\x1b[<0;8;4M\x1b[<0;8;4m"
    report, terminal = events("report")
    button = control(lambda node: node.id.endswith("/control.fixture-activate"))
    assert button.parent == terminal.id and button.role == "button" and button.name == "Activate"
    assert button.focused and button.enabled and button.actionable
    assert (button.rect.x, button.rect.y, button.rect.width, button.rect.height) == (
        terminal.rect.x + 3, terminal.rect.y + 3, 8, 1,
    )
    frame = ui.snapshot()
    secret = next(node for node in frame.nodes if node.id.endswith("/control.fixture-secret"))
    assert secret.sensitive and not secret.enabled and not secret.actionable
    assert not any("UNMASKED_FIXTURE_" in line for line in frame.lines)
    assert not any("UNMASKED_FIXTURE_" in node.name + node.text for node in frame.nodes)
    try:
        ui.click(id=secret.id)
    except UIError as error:
        assert error.code == "target_unavailable", error
    else:
        raise AssertionError("A disabled PTY control accepted an ID click")
    ui.click(id=button.id)
    until(lambda _: report.read_bytes() == local_click, "the child's exact ID-click bytes")
    click_position(button.rect)
    until(lambda _: report.read_bytes() == local_click * 2, "the same bytes from a coordinate click")
    ui.key("q")
    ui.wait(id=button.id, state="absent")
    command_prompt()

    plain, fallback = events("plain")
    frame = ui.snapshot()
    assert not any(node.parent == fallback.id and "/control." in node.id for node in frame.nodes)
    assert fallback.actionable and "Activate" in fallback.text
    ui.click(x=fallback.rect.x + 7, y=fallback.rect.y + 3)
    until(lambda _: plain.read_bytes() == local_click, "coordinate input without reported controls")
    ui.key("q")
    command_prompt()
    enter("exit")
    until(lambda frame: frame.page in ("Home", "Launcher"), "leaving Command Line")
    print("PASS: reported PTY control and coordinate click delivered identical local mouse bytes", flush=True)
    print("PASS: terminal text and coordinate input remained available without reports", flush=True)


def vim(files):
    first = files / "first.txt"
    second = files / "second.txt"
    first.write_text("FIRST_FILE\n", encoding="utf-8")
    second.write_text("SECOND_FILE\n", encoding="utf-8")
    explorer = control(lambda node: node.role == "button" and node.name == "Explorer")
    ui.click(id=explorer.id, double=True)
    until(lambda frame: frame.page == "Explorer", "opening Explorer")
    ui.key("l", modifiers=("ctrl",))
    ui.key("a", modifiers=("ctrl",))
    enter(str(files))
    row = control(lambda node: node.role == "listitem" and first.name in node.text)
    ui.click(id=row.id, double=True)
    visible("FIRST_FILE")
    ui.key("F8")
    visible("F8 VIM mode enabled")

    def ex(command):
        ui.key("Escape")
        ui.key(":")
        enter(command)

    def windows(frame):
        return {node.name: node for node in frame.nodes
                if "control.vim-window-" in node.id and node.role == "editor" and node.actionable}

    def focused(document):
        return until(lambda frame: document.name in windows(frame) and windows(frame)[document.name].focused,
                     f"Vim focus in {document.name}")

    def prefix_and_write(prefix):
        for key in "gg0i":
            ui.key(key)
        ui.text(prefix)
        ex("write")

    ex("set mouse=a")
    ex(f"rightbelow vsplit {second}")
    frame = until(lambda frame: set(windows(frame)) == {first.name, second.name}, "two Vim windows")
    left, right = (windows(frame)[path.name] for path in (first, second))
    assert left.rect.width > 0 and left.rect.height > 0 and left.rect.x + left.rect.width < right.rect.x
    assert left.id != right.id and left.parent == right.parent and right.focused and not left.focused
    assert any("FIRST_FILE" in line and "SECOND_FILE" in line for line in frame.lines)

    ui.click(id=left.id)
    focused(first)
    prefix_and_write("LEFT_")
    until(lambda _: first.read_text() == "LEFT_FIRST_FILE\n", "saving inside the left Vim window")
    assert second.read_text() == "SECOND_FILE\n"

    # The file can reach disk before Vim reports its windows as actionable again.
    saved = windows(ui.wait(id=right.id))
    assert saved[second.name].id == right.id
    click_position(saved[second.name].rect)
    frame = focused(second)
    assert windows(frame)[first.name].id == left.id and not windows(frame)[first.name].focused
    prefix_and_write("RIGHT_")
    until(lambda _: second.read_text() == "RIGHT_SECOND_FILE\n", "saving inside the right Vim window")
    assert first.read_text() == "LEFT_FIRST_FILE\n"
    print("PASS: real Vim split reported separate, stable controls and accepted ID/coordinate focus and edits", flush=True)


mode, session, *arguments = sys.argv[1:]
assert ui.session == ui.current.session == session
if mode == "--probe":
    assert not arguments
    print("PASS: selected the sole running Shell without --session", flush=True)
else:
    assert mode == "--exercise"
    working_directory, python, vim_mode, preserved = arguments
    assert preserved == "中文 and spaces", arguments
    files = Path(working_directory)
    native()
    embedded(files, python)
    if vim_mode == "vim":
        vim(files)

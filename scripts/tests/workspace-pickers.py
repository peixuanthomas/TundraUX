#!/usr/bin/env python3
"""Check file selection inside Music and Editor in a real Linux terminal."""
import importlib.util
from pathlib import Path
import sys
import tempfile
import wave

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location(
    "workspace_performance", Path(__file__).with_name("workspace-performance.py")
)
workspace = importlib.util.module_from_spec(spec)
spec.loader.exec_module(workspace)


def visible(frame, suffix):
    return any(n["id"].endswith(suffix) and n["actionable"] for n in frame["nodes"])


def layout(frame):
    return {n["id"]: n["rect"] for n in frame["nodes"]
            if "workspace.title." in n["id"] or "workspace.taskbar." in n["id"]}


def workers(session):
    return {p["app_session"]: p["pid"] for p in session.resources()["processes"] if "app_session" in p}


def picker(session, previous, processes, control="explorer.address.edit"):
    current = session.until(lambda f: f["page"] == "Explorer" and visible(f, control))
    assert workspace.smoke.selected_window(current) == workspace.smoke.selected_window(previous)
    assert layout(current) == layout(previous), "The picker changed the window layout"
    assert workers(session) == processes, "The picker created or replaced a worker"
    return current


def select_file(session, path):
    session.send(b"\x0c")
    session.until(lambda f: "Absolute path" in "\n".join(f["lines"]))
    session.send(b"\x01\x1b[200~" + str(path.parent).encode() + b"\x1b[201~\r")

    def file_row(frame):
        return next((n["id"] for n in frame["nodes"]
                     if n["actionable"] and path.stem in n.get("text", "")), None)

    selected = session.until(file_row)
    session.tap(selected, file_row(selected))


def confirm_track(session, track):
    session.send(b"\x1b[21~")
    return session.until(lambda f: f["page"] == "music" and visible(f, "music.track.0")
                         and track.stem in "\n".join(f["lines"]))


def music_beside(session, app):
    current, _ = session.open_app(app, timed=False)
    neighbor = workspace.smoke.selected_window(current)
    session.send(b"\x17v")
    workspace.choose(session, "Music", ".music")
    current = session.until(lambda f: len(workspace.titles(f)) == 2 and visible(f, "music.open"))
    owner = workspace.smoke.selected_window(current)
    processes = workers(session)
    expected = {owner, neighbor} if app == "Explorer" else {owner}
    assert owner != neighbor and set(processes) == expected
    assert not visible(current, "music.track.0")
    return current, owner, neighbor, processes


def music(session, track):
    current, owner, neighbor, processes = music_beside(session, "Settings")

    session.tap(current, "music.open")
    picker(session, current, processes)
    session.send(b"\x1b")
    returned = session.until(lambda f: f["page"] == "music" and visible(f, "music.open"))
    assert layout(returned) == layout(current)
    session.tap(returned, "music.open")
    current = picker(session, returned, processes)
    session.tap(current, f"workspace.minimize.{owner}")
    hidden = session.until(lambda f: f["page"] == "Settings" and len(workspace.titles(f)) == 1
                           and visible(f, f"workspace.taskbar.{owner}"))
    assert workspace.smoke.selected_window(hidden) == neighbor
    assert not visible(hidden, "explorer.address.edit")
    assert workers(session) == processes
    session.tap(hidden, f"workspace.taskbar.{owner}")
    current = session.until(lambda f: f["page"] == "Explorer" and visible(f, "explorer.address.edit"))
    assert workspace.smoke.selected_window(current) == owner and workers(session) == processes
    select_file(session, track)
    queued = confirm_track(session, track)
    assert workspace.smoke.selected_window(queued) == owner
    assert layout(queued) == layout(current) and workers(session) == processes
    print("PASS: Music received a Unicode audio path through the SDK without opening a file manager window")
    session.tap(queued, "music.open")
    current = picker(session, queued, processes)
    session.tap(current, f"workspace.close.{owner}")
    current = session.until(lambda f: not visible(f, f"workspace.taskbar.{owner}")
                            and not visible(f, "explorer.address.edit") and owner not in workers(session))
    assert not workers(session)
    if not visible(current, f"workspace.close.{neighbor}"):
        session.tap(current, f"workspace.taskbar.{neighbor}")
        current = session.until(lambda f: visible(f, f"workspace.close.{neighbor}"))
    session.tap(current, f"workspace.close.{neighbor}")
    session.wait_for_home(neighbor)
    print("PASS: Music picker preserved the split, focus, taskbar and worker through cancel, minimize and close")


def close_explorer(session, track):
    current, owner, neighbor, processes = music_beside(session, "Explorer")
    session.tap(current, "music.open")
    picker(session, current, processes)
    select_file(session, track)
    session.tap(session.snapshot(), f"workspace.close.{neighbor}")
    current = session.until(lambda f: len(workspace.titles(f)) == 1 and visible(f, "explorer.address.edit")
                            and neighbor not in workers(session))
    assert workspace.smoke.selected_window(current) == owner
    queued = confirm_track(session, track)
    assert workers(session) == {owner: processes[owner]}
    session.tap(queued, f"workspace.close.{owner}")
    session.wait_for_home(owner)
    print("PASS: Music kept its pending selection after the separate Explorer worker exited")


def live_language(session):
    current, owner, neighbor, processes = music_beside(session, "Settings")
    session.tap(current, "music.open")
    current = picker(session, current, processes)
    session.tap(current, f"workspace.title.{neighbor}")
    for target in ("settings.category.regiontime", "settings.field.language"):
        session.tap(session.until(lambda f: visible(f, target)), target)

    def chinese_choice(frame):
        return next((n["id"] for n in frame["nodes"] if "settings.picker." in n["id"]
                     and n["actionable"] and "中文" in n["text"]), None)

    current = session.until(chinese_choice)
    session.tap(current, chinese_choice(current))
    current = session.until(lambda f: "设置" in "\n".join(f["lines"]) and visible(f, f"workspace.title.{owner}"))
    session.tap(current, f"workspace.title.{owner}")
    current = session.until(lambda f: visible(f, "explorer.address.edit")
                            and "编辑路径" in workspace.node(f, "explorer.address.edit")["text"])
    assert workspace.smoke.selected_window(current) == owner and workers(session) == processes
    session.send(b"\x1b")
    player = session.until(lambda f: visible(f, "music.open") and "打开文件" in "\n".join(f["lines"]))
    assert workspace.smoke.selected_window(player) == owner and workers(session) == processes
    print("PASS: the open picker and its Music window followed a live change to Chinese from Settings")


def editor(session):
    current, _ = session.open_app("Editor", timed=False)
    owner = workspace.smoke.selected_window(current)
    processes = workers(session)
    session.send(b"\x0f")
    picker(session, current, processes)
    session.send(b"\x1b")
    current = session.until(lambda f: f["page"] == "Editor" and visible(f, "editor.menu.File"))
    session.send(b"draft")
    current = session.until(lambda f: "draft" in "\n".join(f["lines"]))
    session.send(b"\x13")
    selected = picker(session, current, processes, "explorer.save.cancel")
    session.tap(selected, "explorer.save.cancel")
    current = session.until(lambda f: f["page"] == "Editor" and "draft" in "\n".join(f["lines"]))
    session.tap(current, f"workspace.close.{owner}")
    current = session.until(lambda f: visible(f, ".action.discard"))
    session.tap(current, ".action.discard")
    session.wait_for_home(owner)
    print("PASS: Editor open and first save used the existing window and kept the draft on cancel")


def open_document(session):
    directory = session.output / "documents"
    directory.mkdir()
    document = directory / "笔记.txt"
    contents = "Shared picker opened this file"
    document.write_text(contents, encoding="utf-8")
    current, _ = session.open_app("Editor", timed=False)
    owner = workspace.smoke.selected_window(current)
    processes = workers(session)
    session.send(b"\x0f")
    picker(session, current, processes)
    select_file(session, document)
    session.send(b"\r")
    opened = session.until(lambda f: f["page"] == "Editor" and contents in "\n".join(f["lines"]))
    assert workspace.smoke.selected_window(opened) == owner and workers(session) == processes
    session.tap(opened, f"workspace.close.{owner}")
    session.wait_for_home(owner)
    print("PASS: The picker returned a Unicode filename to the same editor window")


def main():
    if sys.platform != "linux":
        raise SystemExit("This test requires Linux.")
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/tundra-shell").resolve()
    with tempfile.TemporaryDirectory(prefix="tundra-pickers-") as temporary:
        session = workspace.Session(binary, Path(temporary), "pickers", 217, 20, motion="reduced")
        try:
            track = session.output / "audio" / "测试.wav"
            track.parent.mkdir()
            with wave.open(str(track), "wb") as silence:
                silence.setparams((1, 2, 8000, 0, "NONE", "none"))
                silence.writeframes(bytes(16000))
            music(session, track)
            close_explorer(session, track)
            editor(session)
            open_document(session)
            live_language(session)
        except AssertionError:
            print("\n".join(session.snapshot()["lines"]), file=sys.stderr)
            raise
        finally:
            session.close()


if __name__ == "__main__":
    main()

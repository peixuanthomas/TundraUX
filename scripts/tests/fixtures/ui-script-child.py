"""Small embedded terminal app that paints a button and records its real input bytes."""
import base64
import json
import os
from pathlib import Path
import sys
import termios
import tty


mode, log = sys.argv[1:]
terminal = sys.stdin.fileno()
saved = termios.tcgetattr(terminal)
try:
    tty.setraw(terminal)
    sys.stdout.write("\x1b[?1000h\x1b[?1006h\x1b[2J\x1b[4;4HActivate")
    if mode == "report":
        secret = "UNMASKED_FIXTURE_VALUE"
        report = {"version": 1, "controls": [
            {"id": "fixture-activate", "role": "button", "name": "Activate",
             "rect": {"x": 3, "y": 3, "width": 8, "height": 1}, "focused": True},
            {"id": "fixture-secret", "role": "textbox", "name": "UNMASKED_FIXTURE_NAME",
             "rect": {"x": 3, "y": 5, "width": len(secret), "height": 1},
             "enabled": False, "actionable": False, "sensitive": True},
        ]}
        encoded = base64.b64encode(json.dumps(report).encode()).decode()
        sys.stdout.write(f"\x1b]1337;SetUserVar=TUNDRA_UI_CONTROLS={encoded}\x07\x1b[6;4H{secret}")
    with Path(log).open("wb", buffering=0) as events:
        print(f"\x1b[HPTY_{mode}_READY", end="", flush=True)
        while data := os.read(terminal, 4096):
            if data == b"q":
                break
            events.write(data)
finally:
    sys.stdout.write("\x1b[?1000l\x1b[?1006l\x1b[2J\x1b[H")
    if mode == "report":
        sys.stdout.write("\x1b]1337;SetUserVar=TUNDRA_UI_CONTROLS=\x07")
    sys.stdout.flush()
    termios.tcsetattr(terminal, termios.TCSANOW, saved)

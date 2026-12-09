import sys

# Load the bridge before Python can import a file from the script directory.
if sys.path[:1] == [""]:
    del sys.path[0]

import json
import os
import runpy
import subprocess
from types import ModuleType, SimpleNamespace


class UIError(RuntimeError):
    def __init__(self, code, message):
        super().__init__(f"{code}: {message}")
        self.code = code
        self.message = message


class _UI:
    def __init__(self, cli, session):
        self._cli = cli
        self._session = session
        self._current = None
        if self.snapshot() is None:
            raise UIError("no_session", _MESSAGES["no_session"])

    @property
    def session(self):
        return self._session

    @property
    def current(self):
        return self._current

    def _call(self, command, snapshot, timeout, *, value=None, stdin=None, **options):
        if snapshot is None and self._current is not None and command not in ("snapshot", "wait"):
            snapshot = self._current.number
        args = [*self._cli, "ui", command]
        for flag, arg in dict(session=self._session or None, snapshot=snapshot,
                              timeout=timeout, **options).items():
            if flag == "double":
                if arg:
                    args.append("--double")
            elif arg is not None:
                args.extend(("--" + flag.replace("_", "-"), str(arg)))
        if value is not None:
            args.extend(("--", value))
        if stdin is not None:
            args.append("--stdin")
        try:
            result = subprocess.run(args, input=stdin, stdout=subprocess.PIPE,
                                    stdin=subprocess.DEVNULL if stdin is None else None)
        except OSError as error:
            raise UIError("unavailable", _MESSAGES["unavailable"]) from error
        except ValueError:
            raise UIError("invalid_arguments", _MESSAGES["invalid_arguments"]) from None
        try:
            response = json.loads(result.stdout, object_hook=lambda data: SimpleNamespace(**data))
            if response.ok is False and result.returncode in (1, 2):
                raise UIError(response.error.code, response.error.message)
            if response.ok is not True or result.returncode != 0:
                raise ValueError
            if getattr(response, "closed", False):
                self._current = None
                return None
            frame = response.snapshot
            frame.rows = frame.lines
            if self._session and frame.session != self._session:
                raise ValueError
        except (AttributeError, TypeError, ValueError):
            raise UIError("protocol_error", _MESSAGES["protocol_error"]) from None
        self._current = frame
        self._session = frame.session
        return frame

    def snapshot(self, *, snapshot=None, timeout=5000):
        return self._call("snapshot", snapshot, timeout)

    def wake(self, *, snapshot=None, timeout=5000):
        return self._call("wake", snapshot, timeout)

    def click(self, id=None, *, x=None, y=None, button="left", double=False,
              snapshot=None, timeout=5000):
        return self._call("click", snapshot, timeout, id=id, x=x, y=y, button=button, double=double)

    def move(self, id=None, *, x=None, y=None, snapshot=None, timeout=5000):
        return self._call("move", snapshot, timeout, id=id, x=x, y=y)

    def drag(self, from_id=None, to_id=None, *, from_x=None, from_y=None, to_x=None, to_y=None,
             duration=300, button="left", snapshot=None, timeout=5000):
        return self._call("drag", snapshot, timeout, from_id=from_id, from_x=from_x, from_y=from_y,
                          to_id=to_id, to_x=to_x, to_y=to_y, duration=duration, button=button)

    def scroll(self, id=None, *, x=None, y=None, direction, count=1, snapshot=None, timeout=5000):
        return self._call("scroll", snapshot, timeout, id=id, x=x, y=y, direction=direction,
                          count=count)

    def key(self, key, *, modifiers=(), phase="press", snapshot=None, timeout=5000):
        if not isinstance(modifiers, str):
            modifiers = ",".join(modifiers)
        return self._call("key", snapshot, timeout, value=key, modifiers=modifiers or None,
                          phase=phase)

    def text(self, text, *, snapshot=None, timeout=5000):
        return self._call("text", snapshot, timeout, stdin=text.encode("utf-8"))

    def wait(self, id, *, state="actionable", snapshot=None, timeout=5000):
        return self._call("wait", snapshot, timeout, id=id, state=state)


def _run():
    cli, options, session, messages, script, *args = sys.argv[1:]
    global _MESSAGES
    _MESSAGES = json.loads(messages)
    module = ModuleType("tundra_ui")
    module.UIError = UIError
    try:
        module.ui = _UI([cli, *json.loads(options)], session)
    except UIError as error:
        sys.exit(str(error))
    sys.modules[module.__name__] = module
    sys.argv[:] = [script, *args]
    sys.path.insert(0, os.path.dirname(os.path.realpath(script)))
    runpy.run_path(script, run_name="__main__")


_run()

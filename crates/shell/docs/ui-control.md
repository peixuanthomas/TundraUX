# Shell UI commands

Run `tundra-shell ui` for the command list. Enter an action that requires arguments, such as `tundra-shell ui click`, to see its syntax before connecting. Append `--help` to any action for the same instructions.

The UI commands read the interface of a running Shell and send normal keyboard, mouse, and paste input. Page commands, confirmation dialogs, and system authorization use the same interface as local input.

## Enabling control and selecting a session

Enable **Settings → System → Shell UI commands** for immediate effect, or save the configuration before starting Shell:

```sh
tundra-shell config set automation.enabled true
tundra-shell
```

Read sessions and snapshots:

```sh
tundra-shell ui sessions
tundra-shell ui snapshot
tundra-shell ui snapshot --session SESSION_ID
```

A single session is selected automatically; multiple sessions require `--session`. Session IDs change on every startup, and only the same operating-system user can connect.

Only sessions with Shell UI commands enabled accept input. Before applying a request, the target reads its own selected configuration. A disabled, missing, or unreadable setting rejects the request. Help remains available. Disabling control or exiting Shell closes the connections.

## Input commands

Coordinates use terminal character cells, with `(0, 0)` at the top left. Read the target ID or rectangle from a snapshot before sending input; the uppercase names below are placeholders to replace.

| Command | Arguments |
| --- | --- |
| `sessions` | List sessions |
| `snapshot` | Read the control tree and character screen |
| `wake` | Close idle weather and return a snapshot. On ordinary pages, read the current snapshot. |
| `click` | `--id TARGET_ID` or `--x COL --y ROW`, with optional `--button left\|right\|middle` and `--double` |
| `move` | `--id TARGET_ID` or `--x COL --y ROW` |
| `drag` | `--from-id/--from-x/--from-y` specifies the start, `--to-id/--to-x/--to-y` the end; optional `--duration MS` and `--button` |
| `scroll` | A target plus `--direction up\|down\|left\|right`; `--count N` defaults to 1 |
| `key KEY` | A Unicode character or named key, with optional `--modifiers` and `--phase press\|repeat\|release` |
| `text TEXT` | Paste text into the current focus; use `text -- TEXT` for text beginning with a hyphen |
| `text --stdin` | Read UTF-8 text from standard input, preserving newlines |
| `wait --id TARGET_ID` | Wait for `--state present\|absent\|actionable`; defaults to `actionable` |

Drag duration defaults to 300ms, with a range of 16–10000ms; scroll counts range from 1–1000. Modifiers are `ctrl,alt,shift,super,hyper,meta`.

Named keys are case-insensitive and include `enter`, `esc`, `tab`, `backtab`, `backspace`, `space`, `delete`, `insert`, arrow keys, `home`, `end`, `pageup`, `pagedown`, and `F1`–`F24`.

```sh
tundra-shell ui click --id TARGET_ID
tundra-shell ui key s --modifiers ctrl
tundra-shell ui key tab --modifiers shift
tundra-shell ui drag --from-id FROM_ID --to-x 40 --to-y 18 --duration 400
tundra-shell ui scroll --x 40 --y 18 --direction down --count 3
tundra-shell ui text "中文与 emoji 😀"
tundra-shell ui text -- --literal-text
tundra-shell ui wait --id TARGET_ID --state actionable --timeout 10000
```

`present` only requires the target to exist; `absent` requires it to disappear; `actionable` requires it to be enabled and able to receive input. Waiting only reads snapshots; it does not click the target or resend input.

## Snapshot numbers and timeouts

The snapshot and input commands, including `wait`, support:

- `--session ID`: select a Shell session.
- `--snapshot NUMBER`: specify the number of a previously read snapshot.
- `--timeout MS`: total time limit for connection, response, or waiting; defaults to 5000ms.

After real keyboard input, clicks, drags, scrolling, pasting, or window resizing, subsequent control commands return `stale_snapshot` until `snapshot` or `wait` is run again. This check also applies when `--snapshot` is omitted.

Automatic redraws, animations, progress, the clock, background results, and simple pointer movement do not invalidate snapshots. Input sent by the external CLI itself does not count as real user input. Input is not automatically resent after a timeout; read a fresh snapshot to check its result.

## Running Python scripts

Run a Python file from an external terminal under the same OS user as Shell. Install Python 3.7 or later and make it available on `PATH`. No Python package installation is needed. `tundra_ui` is available inside scripts started with `tundra-shell ui run`.

```sh
tundra-shell ui run flow.py
tundra-shell ui run flow.py --session SESSION_ID -- --dry-run "a value"
```

The runner requires a successful initial snapshot before it starts the script. It uses that snapshot's session for every subsequent call, even if another Shell starts. As with `ui snapshot`, an explicit session is required if more than one is running. Arguments after `--` become `sys.argv[1:]`. The script reads standard input and writes directly to standard output and error. Its exit code and Python traceback are preserved. Runner setup failures exit with code 1 and report the error on standard error.

```python
from tundra_ui import ui

frame = ui.current
print("\n".join(frame.lines))
for node in frame.nodes:
    if node.actionable:
        print(node.id, node.name, node.rect.x, node.rect.y)

# On the English Home screen, open Settings using the ID from this frame.
settings = next((n for n in frame.nodes if "home.entry." in n.id and n.name == "Settings"), None)
if settings and settings.actionable:
    frame = ui.click(id=settings.id)
```

`ui.session` is the selected session ID. `ui.current` holds the initial or most recent successful snapshot. Each method returns a snapshot with the fields described in [JSON output](#json-output). `frame.lines` and its alias `frame.rows` are text rows, not screenshots. Nodes and rectangles use attribute access, for example `frame.nodes[0].rect.x`.

| Method | Arguments |
| --- | --- |
| `ui.snapshot()` | Read a fresh snapshot |
| `ui.wake()` | Close idle weather if shown and return a snapshot |
| `ui.click(...)` | `id=ID` or `x=COL, y=ROW`, with optional `button="left"` and `double=False` |
| `ui.move(...)` | `id=ID` or `x=COL, y=ROW` |
| `ui.drag(...)` | `from_id=ID` or `from_x=COL, from_y=ROW`, plus `to_id=ID` or `to_x=COL, to_y=ROW`. Optional `duration=300` in milliseconds and `button="left"`. |
| `ui.scroll(...)` | `id=ID` or `x=COL, y=ROW`, plus `direction="up"`, `"down"`, `"left"`, or `"right"`. Optional `count=1`. |
| `ui.key(key)` | Character or named key. Optional `modifiers` as a sequence or comma-separated string and `phase="press"`. |
| `ui.text(text)` | Paste a string at the current focus, including newlines and Unicode |
| `ui.wait(id=ID)` | Wait for `state="actionable"`, `"present"`, or `"absent"` |

Every method accepts `timeout=5000` in milliseconds and optional `snapshot=NUMBER`. Input methods use the last successful snapshot's number by default. To recover after real user input, use `ui.snapshot()` or `ui.wait(...)` without a number. If an input closes the control connection, it returns `None` and clears `ui.current`.

Shell failures raise `UIError`, available via `from tundra_ui import UIError`. Use its `code` field to handle conditions such as `stale_snapshot` or `timeout`. Its `message` field is for display. Input is never automatically replayed. After a timeout, inspect a fresh snapshot before deciding what to do next.

### Clicking inside an embedded terminal

Use `ui.click(x=40, y=12)` for a known cell on the **whole Shell screen**. If you know a position within an embedded program, add that terminal node's origin. For example, to click column 7, row 3 of the focused terminal:

```python
terminal = next(n for n in ui.current.nodes if n.role == "terminal" and n.focused)
ui.click(x=terminal.rect.x + 7, y=terminal.rect.y + 3)
```

Programs that report controls expose them under the terminal node. Their IDs are scoped to the window instance, so the same button in two split panes has separate IDs. Use the child's `actionable` flag and `ui.click(id=node.id)` to target it. In the script debugger, focus the Output pane first. Programs without reports still expose terminal text and accept coordinate clicks according to their own mouse mode. Bundled Vim reports the editing windows of the current tab with role `editor`. See the [child-terminal report format](../../terminal-runtime/README.md) for how to publish controls from your own TUI.

## JSON output

Help prints plain text. Executed Python scripts use their own standard output. Other results each occupy one JSON line, including argument errors from `run`. The error message identifies the argument by number, counting `ui` as the first argument, and includes the usage for the action. Pasted text and script arguments stay out of the message.

```json
{"protocol":1,"ok":true,"snapshot":{"session":"SESSION_ID","number":42,"page":"home","width":120,"height":30,"animation_running":false,"background_tasks_running":false,"nodes":[],"lines":[]}}
```

`nodes` contains `id`, `parent`, `role`, `name`, `text`, `rect`, `focused`, `selected`, `enabled`, `actionable`, `sensitive`, and `actions`. `rect` uses `x`, `y`, `width`, and `height`. Prefer node IDs for input targets; sensitive input returns only masked content.

`lines` is the text screen arranged by terminal row, without image pixels. `animation_running` and `background_tasks_running` describe status only; read the node fields to determine whether a target is actionable.

Session list:

```json
{"protocol":1,"ok":true,"sessions":[{"session":"SESSION_ID","pid":1234,"endpoint":"LOCAL_ENDPOINT"}]}
```

When control is disabled or Shell exits, it returns `{"protocol":1,"ok":true,"closed":true}` before disconnecting.

Error result:

```json
{"protocol":1,"ok":false,"error":{"code":"stale_snapshot","message":"Shell content changed after user input. Run tundra-shell ui snapshot again before acting."}}
```

Scripts should check `ok` and `error.code`, without depending on the translatable `message`. Normal completion exits with 0; argument errors with 2; connection, rejection, standard-input, or wait failures with 1.

| Error code | Meaning |
| --- | --- |
| `unknown_command` | Unrecognized UI command |
| `unknown_option` | Option is unsupported by the selected command |
| `unexpected_argument` | Command received an extra argument |
| `missing_argument` | Required argument, option value, or target is missing |
| `duplicate_option` | Option was supplied more than once |
| `invalid_value` | Argument value has an invalid format or is outside its allowed range |
| `conflicting_arguments` | Two arguments specify incompatible input sources or targets |
| `invalid_arguments` | Request or input exceeds supported limits, or a runtime argument is invalid |
| `automation_disabled` | The target Shell could not confirm that UI commands are enabled |
| `no_session` | No Shell available to connect to |
| `session_required` | Multiple sessions require `--session` |
| `session_not_found` | The specified session is unavailable |
| `unavailable` | Local connection or session directory is unavailable |
| `not_ready` | Shell has not published a screen yet |
| `stale_snapshot` | No fresh snapshot after user input, or an invalid snapshot number |
| `busy` | Another external input is still in progress |
| `target_unavailable` | The target does not exist or is not currently actionable |
| `unsupported_protocol` / `protocol_error` | Protocol version or response does not meet requirements |
| `timeout` | Response or target wait timed out |
| `stdin_error` | Standard input failed or is not valid UTF-8 |

Request and response types are defined by `shell-control`; connections are provided by `platform::shell_control`. `wait` only sends `snapshot` requests and does not need an additional server-side wait command.

## Validation

```sh
cargo test --locked -p shell --test ui_commands --test command_info
cargo test --locked -p shell --features native-tests --test ui_commands
cargo test --locked -p shell --lib ui_commands_complete
python3 scripts/tests/shell-control.py target/debug/tundra-shell
python3 scripts/tests/ui-script-smoke.py target/debug/tundra-shell
```

Default tests cover argument validation, help, and JSON errors. Native tests use local IPC, temporary directories, and mock Shells to check session selection, input sent only once, waiting, and timeouts. The Linux native runner tests also require Python and check script I/O, traceback, and session binding. The Linux PTY script test compares the mouse input delivered to a child program by ID and coordinate clicks and uses the bundled Vim to edit two splits.

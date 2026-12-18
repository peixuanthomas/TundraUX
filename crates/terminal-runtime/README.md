# terminal-runtime

`terminal-runtime` manages host-terminal modes and isolated child terminals. Command Line, external programs, Vim, and scripts share this implementation of PTY/ConPTY, input encoding, terminal parsing, and process cleanup.

## Modules

| Module | Responsibility |
| --- | --- |
| [`session`](src/session.rs) | `TerminalGuard`, host modes and restoration, color and graphics capability detection |
| [`pty`](src/pty.rs), [`process_tree_linux`](src/process_tree_linux.rs) | Start the child, resize, read output, and clean up the process tree, including Linux-specific ownership and termination logic. |
| [`emulator`](src/emulator.rs), [`emulator/controls`](src/emulator/controls.rs), [`emulator/images`](src/emulator/images.rs) | In-memory WezTerm state, protocol replies and synchronized updates, with bounded control reports and child image placements. |
| [`input`](src/input.rs), [`input_queue`](src/input_queue.rs) | Encode input for the child's current mode and serialize input and replies through a bounded supervised writer. |
| [`snapshot`](src/snapshot.rs) | Convert parsed cells, cursor, scrollback, and image state into shared renderable snapshots. |
| [`ansi`](src/ansi.rs) | Encode ANSI foreground colors used by terminal hosts. |

Shell decides when to take over or hand back the terminal. This crate applies and restores terminal settings. Its host adapter uses Ratatui for cell coordinates and shares graphics capability reports with [UI](../ui/README.md).

## Host terminal

`TerminalGuard` hides the host cursor when entering the alternate screen and manages raw mode, mouse, focus, bracketed paste, and enhanced key reporting. Normal exit, temporary handoff of the terminal, and catchable failures all restore modes enabled by the program. On Windows, cleanup also releases the display if an inline image was interrupted.

On ANSI terminals the guard buffers a whole frame, including resize clears, image commands and cursor updates, before writing it to the host. Virtual Kitty images can be uploaded while the previous frame is still visible. The synchronized update then places the new image and removes the old one together. On Windows, the command that releases a frame also hides the cursor when the app has no cursor to display. This keeps ConPTY from delaying the hide until after the frame appears. The guardian can release the display after an interrupted write.

When a full-width rich-text canvas scrolls, a synchronized frame can move its existing terminal rows and apply the same move to Ratatui's previous frame. The next draw sends the newly exposed or changed cells, including image rows, and keeps the surrounding header and footer in place.

Startup detection can read the terminal's base colors, default foreground/background, and true-color capability. Queries support fragmented replies and common terminators; rendering only reads cached results. WSL in Windows Terminal prefers win32-input-mode; other terminals use Kitty or xterm key reporting according to their capabilities.

Kitty mode requests alternate key codes so Shift produces the active layout's punctuation, including `:` in addresses and `<` or `>` in video controls. The Shift modifier remains available for shortcuts.

## Child terminals

[terminal-types](../terminal-types/README.md) supplies shared keyboard and pointer events, visible cells, image references and automation masks. The terminal parser and Vim use these types directly.

`PtyConfig`, `PtyProcess`, and `PtyExitStatus` are general process interfaces. The default configuration adds no application arguments or private environment variables; Shell decides how to launch the built-in CLI.

- `send_key`, `send_paste`, and `send_mouse` encode input according to the child-terminal modes active at send time.
- Mouse coordinates are converted from the host content area to child-terminal coordinates and sent using the Default, UTF-8, or SGR protocol.
- Starting a PTY releases finished reader and writer records from its shared watchdog task group.
- The input queue is capped at 4 MiB. Its sole writer thread is managed by watchdog and writes keys, protocol replies, mouse input, and paste in order.
- `resize` returns immediately when the size has not changed, avoiding redundant notifications and screen-revision changes.
- A program may report its minimum viewport with `OSC 1337;SetUserVar=TUNDRA_MIN_SIZE=<base64>` followed by BEL or ST. The decoded value is `<columns>x<rows>`, both positive decimal integers up to 65535. An empty value clears the report. Invalid values leave the last report in place.
- `PtyProcess::reported_minimum_size()` reads the current report. Report updates advance the output revision even when the screen is unchanged. The report stays out of rendered and recorded output and clears when the program exits.
- `into_output` cleans up the process tree and drains output, returning a `TerminalOutput` that supports scrollback, resizing, and snapshots.
- An output receiver can save the complete task history chunk by chunk in the reader thread, without the terminal's scrollback-line limit.
- New parsed output and EOF notify the optional platform host-loop callback after releasing the parser lock, so output can be displayed as soon as it arrives.

Unix uses process groups, and Windows uses Job Objects to clean up the corresponding child-process tree. macOS also terminates background process groups in the same terminal session, without affecting other terminal instances.
In managed sessions the independent guardian registers a separate Unix PTY session before the program starts. On macOS the worker remembers surviving session members before reaping the terminal leader so the fallback can find them if the guardian dies. On Windows the guardian's Job Object contains the child at launch and retains the terminal's nested Job Object for cleanup.

## Terminal parsing and snapshots

Child-program output enters the WezTerm in-memory terminal rather than operating on the host directly. Clipboard operations, titles, unknown OSC sequences, and file downloads are not passed to the host terminal.

`ui_snapshot_with_revision`, `ui_snapshot_if_changed` and `ui_snapshot_after_exit` produce the [shared cell snapshot](../terminal-types/src/snapshot.rs) for Command Line, Vim and script output. The hosts reuse an `Arc` until output, resize or exit changes the frame. Each visible cell carries its style, including italics. Snapshots preserve DECSCUSR cursor shapes and reuse image pixels. The parser also offers `TerminalSnapshot` for clients that need low-level protocol state such as application cursor mode.

Kitty keyboard negotiation supports presses, repeats, releases, and extended keys. Kitty, Sixel, and iTerm2 images are parsed into shared RGBA data and crop rectangles, with an image-decoding budget of 20 million pixels and 80 million bytes; text task history does not store image payloads. Synchronized updates publish the screen after the end sequence or a 200ms timeout. Image tests replay the UI’s inline PNG output through the WezTerm parser and check its full source rectangle, final position, and cursor visibility during partial writes.

### Child UI control reports

An application can optionally describe controls visibly drawn in its PTY. Send `OSC 1337;SetUserVar=TUNDRA_UI_CONTROLS=<base64>` using standard Base64 of UTF-8 JSON, followed by BEL (`\x07`) or ST (`\x1b\\`). For example, the decoded payload can be:

```json
{"version":1,"controls":[{"id":"open","role":"button","name":"Open","rect":{"x":0,"y":0,"width":4,"height":1},"enabled":true,"actionable":true,"sensitive":false,"focused":false}]}
```

- Coordinates are zero-based cells from the current PTY's top left. Rectangles have positive width and height and must fit `u16` coordinates and extents. Completely offscreen entries are omitted. Partially visible entries can be shown as metadata but cannot receive a named automation click.
- Each valid report replaces the preceding report. `{"version":1,"controls":[]}` or an empty value clears it. Invalid reports leave existing reports in place. Limits are 16 KiB of decoded JSON and 64 controls. IDs must be unique and match `[A-Za-z0-9][A-Za-z0-9_.-]*`, at most 64 bytes. Names are UTF-8 strings of at most 256 bytes without control characters. Use an empty name for an unlabeled control. Role names match `[a-z][a-z0-9-]*` with a 32-byte limit. Snapshots preserve the supplied role, such as `button`, `textbox`, or `editor`.
- If omitted, `enabled` and `actionable` are true, while `sensitive` and `focused` are false. Reports cannot grant host capabilities. Enabled, actionable controls are eligible for a named click only when fully visible and the live child has requested mouse input. Clicks use the ordinary mouse input path. A focused report does not move host focus.
- The report travels with screen cells, mouse mode, and the output revision, including during synchronized output. Changes can refresh automation without text changing. Reports are never printed or recorded as task output. Apps that do not report anything keep normal keyboard, mouse, and text capture behavior.
- Resize, terminal reset, alternate-screen switches, command boundaries in the embedded prompt, and child exit invalidate targets. Scrollback never exposes live targets. Send a fresh report after layout changes.
- `sensitive` suppresses the supplied name in automation and masks the declared cells from automation text capture. Marked cells stay masked when they scroll, reflow, or remain in an exited terminal. Announce sensitivity before painting the text or bracket the report and the drawing in a synchronized update. This does not change normal rendering, clipboard behavior, or task recording. Applications should never print secrets in clear text when they need those other paths protected.

Trusted native adapters can use `PtyProcess::set_reported_controls` with the decoded payload and its matching viewport size. It uses the same validation and frame publication as OSC reports.

## Command Line host

Shell launches `tundra-shell repl --embedded` from its own binary directory, using `xterm-256color` and 2,000 lines of scrollback. Each page instance has an independent PTY and continues reading output while covered.

In the built-in Command Line, Launcher terminals and script output, Ctrl+C copies selected text and Ctrl+V pastes. Only the built-in Command Line sends Ctrl+C to the child when no text is selected. Ctrl+\ and the terminal menu's Interrupt action send the original `0x03` byte to the child. Esc and Ctrl+Shift+X go to the child CLI. The top-right Back button cleans up the current instance after confirmation. Vim uses its ordinary PTY input and native editing keys.

The [Command Line App](../../apps/command-line/README.md) decides whether to request confirmation, return to the previous page or offer a restart. The host handles special exit codes from the embedded CLI.

## Validation

```sh
cargo test --locked -p terminal-types -p terminal-runtime -p app-command-line
cargo test --locked -p terminal-runtime --features native-tests
cargo test --locked -p shell --test repl_environment
```

Input encoding and protocol parsing use in-memory tests by default. Enable `native-tests` on a host with a working Unix PTY or Windows ConPTY to exercise real child I/O, process cleanup, and terminal keyboard reporting.

Related documentation: [Shell sessions](../shell/docs/session.md), [Command Line](../shell/docs/commands.md), [Local crossterm patch](../../third_party/crossterm/TUNDRA_PATCH.md), [Local WezTerm patch](../../third_party/wezterm-term/TUNDRA_PATCH.md).

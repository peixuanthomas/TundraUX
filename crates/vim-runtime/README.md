# vim-runtime

`vim-runtime` runs real Vim and synchronizes buffers, terminal frames, and save requests between Vim and the Tundra editor. Vim itself handles modes, editing keys, undo, registers, macros, windows, search, and Ex commands; this crate does not reimplement those features.

## Modules

| Location | Responsibility |
| --- | --- |
| [`lib.rs`](src/lib.rs) | `VimHost` owns the child PTY, bridge connection, buffer commands, polling, and cleanup. |
| [`protocol`](src/protocol.rs) | Defines cursor, buffer metadata, line changes, exported state, and save request/result records. |
| [`bridge.vim`](src/bridge.vim) | Runs inside Vim, applies buffer commands, observes edits, exports state, and forwards writes for host approval. |

The [Editor](../shell/src/components/editor/README.md) and [Script Editor](../shell/src/components/script_editor/README.md) choose document actions. The host switches Vim modes and uses the [shared editing service](../document-engine/README.md#editor-and-previews) for revisions, saves and draft recovery. Vim accepts cell coordinates from the terminal adapter. Only the integration tests import Ratatui directly.

## Processes and communication

`VimHost` launches Vim through `terminal-runtime` using a Unix PTY or Windows ConPTY, with process cleanup supervised by watchdog. The bundled `bridge.vim` exchanges JSON lines over a local loopback connection authenticated with a random token.

A full Vim build with `+eval`, `+channel`, and `+timers` is required. Release packages provide `vim/vim` (`vim/vim.exe` on Windows) and `vim/runtime`; callers use `VimConfig` to specify paths, size, user configuration, and initial buffers.

Vim receives keyboard and pointer input from [terminal-types](../terminal-types/README.md), which also supplies the cells and image references used for rendering. Keys, paste, mouse, and focus use the shared `PtyProcess` interface. `set_cell_size` supplies the actual character-cell dimensions in pixels for image positioning and terminal queries.
The host sends a liveness probe with `request_ping`. Vim's channel callback echoes the probe ID through `VimPoll::ping_ids` without changing editor state or the command sequence.

## Buffer synchronization

- `open_buffer` imports text, encoding, line endings, BOM, trailing newline, cursor, and protection flags; the same `host_id` updates the existing buffer.
- `activate_buffer` switches the current buffer while preserving Vim state; `remove_buffer` removes documents closed by the host.
- `request_export` exports current content; request IDs and state snapshots confirm synchronization completion.
- Vim's `listener_add()` collects line changes for locating script breakpoints; host imports do not create user undo entries.
- `VimHost` is retained while display is suspended, preserving the process, registers, macros, and undo history.

`VimPoll::terminal` passes the same shared cell snapshot to the editor that Command Line and script output use. The Shell displays that `Arc` directly. A new PTY output revision, resize or process exit refreshes the frame. Idle polls reuse the previous frame.

## Vim window controls

The Vim bridge reports regular editing windows in the current Vim tab. A window's `vim-window-<id>` uses Vim's own window ID, so the ID stays the same when the window moves, resizes, or displays another buffer. Controls use the buffer's file name for their label and the zero-based editing area for their bounds, excluding separators, status lines, the tab line, and the command line. The current Vim window is focused. Mouse-disabled modes and overlapping popups make affected controls non-actionable without changing native Vim input.

Vim may still report a pending command when it resumes after running an external program. On the first window report, the bridge can ask Vim to check its input state again with `<Ignore>`. It keeps clicks disabled until Vim reports a safe state. A partially typed count or character search still waits for its next key.

Vim reports changes through `TUNDRA_UI_CONTROLS` on the PTY where raw OSC is supported. Windows console Vim and engines without the raw output or Base64 functions instead send the same report over the authenticated bridge for the matching PTY size. The host requests a fresh declaration after resize. The terminal's normal mouse-reporting mode still determines whether Shell can turn a control click into PTY input.

## Controlled saving

`BufWriteCmd`, `FileWriteCmd`, and `FileAppendCmd` delegate write requests to the host, including the target path, buffer path, write range, append flag, and force flag.

After completing permission, external-change, configuration-diff, and asynchronous-save checks, the host replies with the result through `respond_save`. Only a successful response clears the modified flag; on failure, `:wq` stays in Vim. Read-only buffers reject editing and saving, and protected configuration does not enter ordinary swap, backup, or persistent undo files.

`request_close(false)` lets Vim check for unsaved changes; `:q!` and `:qa!` discard content according to Vim's rules. Before closing the host, export and handle saving or discarding first, then clean up the process.
Vim sends its final buffer state and closes the bridge before exiting.

## Validation

Run the editor and script workflows with `cargo test --locked -p shell --lib -- components::editor components::script_editor`. On Linux, `cargo test --locked -p vim-runtime --features native-tests --test terminal_cache` uses a `/bin/sh` fixture to check frame reuse across output, resize and exit.

For live Vim, set `TUNDRA_TEST_VIM` to the bundled executable next to its `runtime` directory. The tests require a PTY and a local loopback connection.

```sh
cargo test --locked -p vim-runtime --features native-tests --test real_vim -- --ignored --nocapture
```

These tests cover split geometry, mouse focus, tabs, resizing, native editing keys, probe replies, buffer import, cross-buffer undo, saving, forced discard and read-only protection.

See [Bundled Vim](../../docs/packaging/vim.md) for building and packaging, and [Editor and script workspace](../../docs/source-editor.md#real-vim-mode) for user operations.

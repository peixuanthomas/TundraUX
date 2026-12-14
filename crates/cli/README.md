# cli

`cli` provides `tundra-cli`: configuration, diagnostics, logs, Linux operations commands, Shell interface control, managed-process recovery, and an interactive command line. It also hosts update and authorization helper entry points; these internal entry points are not part of the public scripting interface.

When updating to v3, v2.3.0 runs a private copy of its own CLI as the update helper. It retires the installed CLI after the new Shell confirms startup. Use `tundra-shell doctor` and `tundra-shell ui` on v3.

## User and file selection

Use `tundra-cli --user demo --config ./demo.toml config get` to inspect a named user's selected file. Both flags are optional. Repeated `--set field=value` arguments apply to this run only. `config options` lists all public TOML fields. For example, `config set editor.vim_mode_enabled true` enables Vim for new editor sessions. The built-in command line inherits the Shell's user, file and locked settings.

## Common entry points

| Usage | Example |
| --- | --- |
| Commands from an external terminal | `tundra-cli doctor` |
| View help | `tundra-cli help` |
| Linux system user management | `tundra-cli users --help` |
| View version | `tundra-cli --version` |
| Inspect a built-in app icon | `tundra-cli debug asset app_icons --builtin.clock` |
| UX commands in the built-in Command Line | `/doctor`, `/config get` |
| System commands in the built-in Command Line | `ls -la` or `dir` |

`tundra-cli reset` clears saved TundraUX settings and data. In the built-in Command Line and interactive REPL, `/reset` asks you to type `RESET` first.

`config get border-color` and `config get accent-color` read legacy configuration values. Select a full-color scheme in **Settings → Appearance**.

`debug test-frost` previews the frost animation shown at every startup. `debug test-matrix` plays the Matrix animation on request.

Normal REPL input is passed to the system command interpreter. Tundra commands use the `/` prefix. The built-in Command Line shows how to get help (`/help`) and leave (`exit`) in the workspace language. The session retains its working directory and exported environment variables without changing the Tundra main process or system environment configuration.

The built-in Command Line reads the shell selected in Settings when a session opens. A standalone `tundra-cli repl` uses the platform default.

On Linux the embedded REPL registers child process resources through its Command Line window's guardian. The guardian verifies the embedded CLI's process ancestry and tracks registered authorization helpers through cleanup if the window dies.

Tab accepts the gray inline completion on Windows and Unix. Right cycles through the candidates below the input and previews the selection in gray. It moves the cursor normally within existing text. Typo suggestions remain informational.

## Modules and responsibilities

| Location | Responsibility |
| --- | --- |
| [`main`](src/main.rs), [`embedded_children_linux`](src/embedded_children_linux.rs) | Dispatch queries and internal helper entry points, start standalone supervision, and register managed children from the embedded Linux CLI. |
| [`arguments`](src/arguments.rs), [`help_text`](src/help_text.rs) | Parse user arguments into `CliCommand` and configuration fields; render topic help and syntax errors. |
| [`runner`](src/runner.rs) | Loads the appropriate environment and dispatches parsed commands; applies the output and exit-code contract. |
| [`repl`](src/repl.rs), [`repl/completion`](src/repl/completion.rs) | Read interactive lines, distinguish leading-slash commands from native commands, manage history/completion, and notify the embedded host of command completion or special exit actions. Native session state lives in `platform`. |
| [`management_client`](src/management_client.rs), [`management_client/linux`](src/management_client/linux.rs) | Handle management help and dispatch, and run Linux operations through platform's typed management connection. |
| [`commands/`](src/commands/) | Implement the command families below. |
| [`build.rs`](build.rs) | Copies the active checkout's assets beside `tundra-cli` for diagnostics and previews. |

| Modules under `src/commands/` | Responsibility |
| --- | --- |
| `config`, `storage_reset`, `launcher` | Read and update settings, reset application data, and manage pinned entries. |
| `doctor`, `debug`, `path_report`, `asset` | Report runtime capabilities and resolved paths, drive previews and explicit failure exercises, and inspect or render assets. |
| `logs`, `clear_logs` | Query and follow logs, export structured output, and preview or confirm log cleanup. |
| `management` | Parse native operation arguments, run typed queries or commands through the client, and render task IDs and outcomes. |
| `ui`, `watchdog` | Connect to the live Shell for opt-in input, or to the independent guardian for process listing and recovery. |
| `ui/script` | Run an external Python script with the embedded `tundra_ui` module, using the same `ui` commands and transport. |

Help and version queries print built-in text directly without starting watchdog or reading configuration. `doctor` is a top-level command; the former top-level debug entry points are grouped under `debug`.

`doctor` checks optional desktop opening, portal, and notification services. The standalone `debug screen-keyboard` has its own in-memory text clipboard for the lifetime of the preview.

## Shell interface control

`tundra-cli ui` can list the current user's Shell sessions, read interface snapshots, and send clicks, moves, drags, scrolling, keys, and text. This feature is disabled by default; enable it in **Settings → System → Shell UI commands**.

```sh
tundra-cli ui sessions
tundra-cli ui snapshot
tundra-cli ui wake
tundra-cli ui run flow.py --session SESSION_ID -- --dry-run
```

The target checks its own settings for each request. Individual commands print protocol version 1 JSON. `ui run` uses Python 3.7 or newer and preserves the script's standard streams and exit code. Multiple sessions require `--session`. Snapshots must be read again after real user input, and timed-out input is not automatically resent. See [UI control and the Python API](docs/ui-control.md).

## Watchdog recovery

Standalone CLI startup checks exit markers from previous CLI runs. The desktop reads its own marker when it starts, including when a CLI command ran between desktop sessions.

Watchdog commands retain public JSON protocol version 1 independently of private managed-worker IPC versions.

`tundra-cli watchdog list` shows runs and workers owned by the current OS user. Use a run ID and an application session number from that list to force kill one window, or use `--shell` to end the entire run. These commands contact the watchdog directly and work when the Shell interface stops responding. See [watchdog commands](docs/commands.md#watchdog) for arguments and result states.

## Documentation

- [Commands, configuration, and REPL](docs/commands.md)
- [Operations commands, authorization, and exit codes](docs/operations.md)
- [UI control and JSON protocol](docs/ui-control.md)
- [Log queries, following, and export](../runtime-log/docs/logs.md)
- [Debug interface previews](../shell/docs/previews.md)

## Build and validation

```sh
cargo build --locked -p shell -p cli
cargo test --locked -p cli
```

Add `--features native-tests` on a test host with local IPC and PTY support to run the terminal flows, connection tests, and timed log-follow test. The Linux password prompt test in `management_commands` requires a non-root test user.

Shell's built-in Command Line uses `tundra-cli` from the same directory, so rebuild both Shell and CLI after updates. Real Linux PTY validation of UI control uses `python3 scripts/tests/shell-control.py target/debug/tundra-shell`.

The embedded `/debug test-watchdog-panic` command explicitly requests Shell's real fullscreen panic boundary. An ordinary system command or external Launcher program exiting with status 76 remains a command result and does not request a Shell panic.

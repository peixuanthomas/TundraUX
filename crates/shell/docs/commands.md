# CLI commands and interaction

The [user guide](../../../docs/user-guide.md#launch-programs-and-run-commands) shows how to start the built-in Command Line. The commands on this page also work through the standalone executable where supported.

## Program entry points

```sh
tundra-shell
tundra-shell <command> [options]
```

`tundra-shell` with no arguments opens the desktop. The guardian starts Shell, shared services and a separate AppHost for each window. Shell handles terminal input and combines the windows. The services manage shared settings and state.

Use `tundra-shell --help` to review startup options and commands, or `--version` to print the version. Place `--user`, `--config` and any `--set` options before the command. Help and version queries skip the desktop and watchdog. Explicit launch options still apply.

## Finding the next argument

In Command Line or standalone `repl`, press Enter on an empty line, enter `/` or use `/help` to see the command list. System commands such as `help` still go to the system shell.

| Standalone | Interactive | Result |
| --- | --- | --- |
| `tundra-shell config` | `/config` | List configuration commands |
| `tundra-shell config set` | `/config set` | Show the field and value syntax |
| `tundra-shell config set motion` | `/config set motion` | Show the choices `full` and `reduced` |
| `tundra-shell config set motion reduced` | `/config set motion reduced` | Save the setting |

Use `help` before a command path or append `-h` or `--help` to read the same instructions without running the command. For example, `/help logs query` and `/logs query --help` show the available filters.

An input error identifies the problem and marks the argument with `^` under the command. The marker follows terminal cell widths, including wide characters. The relevant usage follows the marker. Setting values and pasted UI text are masked. Standalone [UI control](ui-control.md) keeps its JSON error format.

## Public commands

| Command | Purpose |
| --- | --- |
| `doctor` | Check the system, terminal, permissions, paths, storage, and assets |
| `config get [field]` | View all public configuration or a specified field |
| `config set <field> <value>` | Change public configuration |
| `config reset <field>` | Restore a field's default value |
| `config options [field]` | List the available values for fields |
| `launcher list` | List pinned applications and their status |
| `launcher pin <path>` | Check and pin an executable target |
| `launcher unpin <id>` | Remove a pinned entry while keeping the application files |
| `ui …` | Shell sessions, snapshots, and input control; see [UI control](ui-control.md) |
| `watchdog list/kill` | List managed processes or force kill a specified window or Shell run |
| `logs …` | Query, follow, and export logs |
| `repl` | Start the interactive command line; exit with `exit` or EOF |
| `debug asset …` | Inspect, render, or output embedded assets unchanged |
| `debug paths` | View configured and resolved paths |
| `debug clear-logs …` | Preview matching logs, or clear them with `--yes` |
| `debug ui-test` / `debug screen-keyboard` | Preview shared controls and the on-screen keyboard |
| `debug rolltext [--color COLOR] <string>` | Roll characters in the current theme accent or use a name such as `cyan` or a quoted hex value such as `"#FF8800"` |
| `debug rainbowtext <string>` | Cycle text colors in place until a key is pressed |
| `debug test-frost` | Preview the startup frost animation |
| `debug test-watchdog-error/critical/panic` | Deliberately generate test failures |
| `cls` | Clear terminal history and visible contents |
| `help [command …]` | View command help |
| `reset` | Reset Tundra user configuration and state |

For debug previews, see [Shell debug previews](previews.md).

Manage system services, accounts, packages, network settings, SSH and other device settings in their corresponding applications, or use the operating system's commands directly in Command Line.

## Configuration

`config set file_associations` replaces the whole [file association table](../../storage/README.md). Use **Settings → Default apps** to edit individual extensions or **Settings → System → Open configuration file** to edit the selected TOML directly.

All user settings support `config get/set/reset/options` by TOML field name. Strings can be passed directly; pass arrays and inline tables as a single quoted argument. For example, `tundra-shell --user demo config set launcher.order '["builtin.clock"]'`. Use `--config <file>` before the command to select an existing configuration. The Shell also accepts repeated `--set field=value` options for this run.

Existing short names include:

- `automation.enabled`: `true` / `false`, controls external CLI input.
- `border-shape`, `icon-mode`: appearance.
- `motion`: `full` / `reduced`.
- `animation-speed`: multiples of 25 from 50–200; default 100.
- `language`, `timezone`, `address`, `weather-location`: language, timezone, and weather location.
- `update-mode`: `release` / `beta` on Linux.

Use `config get theme` for its value and color summary. The legacy `border-color` and `accent-color` fields are read-only. Choose a color scheme in **Settings → Appearance**. Restart an existing Shell after changing settings through the CLI; the external-control switch in Settings takes effect immediately. Use `auto` for `weather-location`, or `config reset weather-location`, to restore location selection based on timezone.

Common examples:

```sh
tundra-shell config set timezone Asia/Shanghai
tundra-shell config set file_associations '{ mp3 = { command = "mpv --no-video {file}" }, html = "editor" }'
tundra-shell config set border-shape rounded
tundra-shell config get theme
tundra-shell config set motion reduced
tundra-shell config set animation-speed 125
tundra-shell config set weather-location "Shanghai, China"
tundra-shell launcher pin "/home/user/My App/run.sh"
```

Launcher CLI and UI share target checks, rejecting missing files, symbolic links, and unsupported targets. Relative paths in the REPL follow the current session directory.

## Command recognition and completion

Command Line and standalone `repl` run system commands by default. Tundra UX commands use `/`:

```sh
ls -la
/help
/config set motion reduced
```

Normal input is still executed as a system command even if its name matches a UX command. After failure, a suitable `/` prefix may be suggested, but execution does not automatically switch to another command. Unix absolute paths can be entered directly; a path to an executable directly under the root directory can be quoted.

When a gray completion appears at the end of the input, **(Press Tab to accept)** follows it. Tab inserts only the suggested text. Right cycles through the candidates listed below the input and previews the selected candidate in gray without changing the input. The first press selects the first candidate, and cycling past the last returns to the first. The selected candidate stays visible when there are more than five choices. Editing the input resets the selection. Right still moves the cursor within existing text. Tab does nothing there, and Shift+Tab does not complete commands. Typo correction only shows suggestions, and neither Tab nor Right changes misspelled input. System suggestions come from common commands, Git/Cargo subcommands, and background PATH scans, which read only file names and metadata.

Lookup locations are refreshed after `export PATH`, `set PATH`, `set PATHEXT`, or `cd`; old scan results cannot overwrite the new locations. PATH scans run in the background, and the input thread only reads the cache.

## Session directory and environment

System command sessions retain the working directory and exported environment variables:

```sh
export PROJECT_MODE=dev
cd "/path/with spaces"
echo "$PROJECT_MODE"
```

The Windows equivalents are `set PROJECT_MODE=dev` and `cd /d "C:\path with spaces"`. UX commands do not clear this state, and the Tundra main process and system environment configuration remain unchanged.

Select a shell for new built-in sessions under **Settings → Applications → Command Line**. The default is the user's shell on Linux, `/bin/sh` on macOS, and `cmd.exe` on Windows. In PowerShell, use `$env:PROJECT_MODE = 'dev'` to update the session environment and `Set-Location` to change the directory. Unexported local variables, functions, aliases, and shell options are not preserved across commands.

Each embedded Command Line page has its own child terminal and directory. The prompt shows the current absolute path, and command-completion markers remain in scrollback. A normal `exit` closes the current page; the Back button only cleans up the current instance.

## Opening an app in a new window

In the built-in Command Line, enter `/open <appname>` to open an app and keep your current prompt, directory and environment. Use an app ID or the full name shown in the split window list. Matching ignores case. Tab completes built-in app IDs.

```sh
/open editor
/open "Command Line"
/open 设置
```

The last example uses the Chinese display name for Settings. The ID `settings` works in either language. You can also open a saved Launcher command or a program configured to run in an embedded terminal. If several saved entries have the same name, use the entry ID or rename one in Launcher.

Each request starts a new window, except that Browser and Music switch to their running window when available. Use `/open --help` or `/help open` for help.

## Closing and restarting TundraUX

In the built-in Command Line, use the following commands to close or restart the current TundraUX session.

```sh
/shutdown
/shutdown --delay 10
/reboot
/reboot --delay 5 --user demo --config "next config.toml" --set language=zh-CN
/reboot --
```

`--delay` is a number of whole seconds and defaults to zero. During the delay, other windows remain usable and closing the initiating Command Line cancels the command. When the delay expires, the workspace requests a normal close of its windows, including their usual save or task confirmations.

`/reboot` reuses the current launch options unless new options are supplied. Explicit `--user`, `--config` and repeated `--set` options replace the current launch options for the next run. Relative configuration paths follow the Command Line directory. `/reboot --` launches with default options. The selected file and settings are checked before closing the session.

These commands appear in the built-in `/help`. Use `/shutdown --help` or `/reboot --help` for their syntax.

## Watchdog

Use another terminal under the same OS account when a window or Shell stops responding. The commands connect to its independent watchdog, including with **Shell UI commands** disabled.

```sh
tundra-shell watchdog list
tundra-shell watchdog kill --run RUN_ID --session SESSION_ID
tundra-shell watchdog kill --run RUN_ID --shell
```

Copy the 32-character run ID from `runs[].run`. For an application window, use the number in `workers[].worker.role.app` from that run. Each worker entry includes the application, current process state, generation, and informational PID. A worker still being cleaned up may also include `cleanup_error`. The command binds the request to the selected process generation.

Both `kill` forms force termination without an interactive confirmation. Force killing can lose unsaved work. `--shell` ends the entire run, including its applications and Services.

Standard output contains one JSON result. `list` returns `runs`, which is empty when no watchdog is available. For `kill`, `status: "kill_requested"` means the watchdog accepted the force-kill request. `status: "killed"` confirms the process exited and includes its exit code when available. Both statuses return exit code 0. Errors are written to standard error and return 1, or 2 for invalid arguments. The CLI sends each force-kill request once. If the response is interrupted, use `list` to check the current state.

## Diagnostics and failure tests

`doctor` checks required runtime conditions and reports optional desktop, system-command, and graphics-protocol capabilities. Missing optional features produce WARN; a failed requirement returns 1. View path templates with `debug paths`.

`debug test-watchdog-error` and `critical` deliberately generate test reports. `debug test-watchdog-panic` triggers the real failure workflow. The outermost watchdog handles cleanup for standalone CLI; embedded Command Line uses an internal exit code to ask Shell to display the panic page.

## Data reset

`tundra-shell reset` deletes saved configuration and state immediately. Close the running workspace and use `tundra-shell debug paths` to identify and back up the directories before running it.

In a REPL or the built-in Command Line, `/reset` asks you to enter exactly `RESET` before proceeding. In Command Line, the CLI uses exit code 75 to ask Shell to finish tasks, restore the terminal, reset storage, and restart. The `repl --embedded` entry point is intended for Shell.

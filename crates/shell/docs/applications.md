# Application state and built-in applications

This page describes the state behind the main applications. For installation, shortcuts, and day-to-day tasks, see the [user guide](../../../docs/user-guide.md).

## Host state and App rules

Each [App](../../../apps/) owns its actions and decisions. The [registry](../src/process_host/registry.rs) connects them to an AppHost. The host checks the caller, invokes native operations and returns results to the same instance. Shell places the windows and composes frames. The UI Kit owns control focus, hit testing and gestures. The [common worker loop](../src/session/app_host/lifecycle.rs) handles viewport changes and close requests for all 24 entries. [The migration inventory](../../../docs/template-migration.md) lists the services and native content for each entry.

[`SessionState`](../src/host_state/mod.rs) holds the signed-in user, configuration, clock, exit status and handles to open documents, listings, launch records and diagnostic snapshots. `SessionCommand` changes host state, `SessionSnapshot` borrows the current data and `SessionAction` asks the host to redraw, exit or perform a power action.

[Session core](../../session-core/README.md) tracks per-window data, toasts, keyed alerts, prioritized dialogs and replies. The host supplies the current time, so notification timeouts can be tested without sleeping.

## Explorer

[Explorer](../../../apps/explorer/README.md) chooses the records, sort order, selected paths and permitted destinations. The UI Kit turns keys, taps, modifiers and dragging into focus, selection, ranges and transfer requests for both directory views and file pickers. A native path identifies the target even if the list changes before an operation completes. [File service](../../file-service/README.md) performs the requested operations and tracks conflicts and progress. The platform layer performs directory enumeration, copying, moving, renaming, opening, and system trash operations.

`ExplorerTaskEngine` provides a single worker, cancellation, staging, journals/checkpoints, and crash recovery for copy, move, and trash operations. Some lightweight file and storage operations still run in the command apply path.

The shared clipboard and move/rename undo state belong to the current workspace run; list filters, selection, and navigation belong to a page. Batch commands act on selected entries in the visible list. Right-clicking empty space in a regular directory can open Command Line there by passing the working directory to the child process. See [Explorer use](../../../docs/user-guide.md#browse-and-edit-files) and the [selection rules](../../../docs/list-selection.md).

## Setup, Home and Launcher

Setup declares its [wizard](../../../apps/setup/src/page.rs) with step and field IDs, option values, translated labels and allowed actions. The UI keeps the focused field visible and returns values by ID. Completing Setup releases the full viewport to Home.

Home stays alive while the user switches windows. Launcher opens above the current workspace. The two [grid views](../../ui/src/components/grid.rs) share measured positions and scrolling. Reordering sends the moved ID and its neighbor. The application checks both IDs and the host writes the result against the expected revision.

[Launcher](../../../apps/launcher/README.md) selects and orders items, validates edits and chooses a launch plan. [Launch service](../../launch-service/README.md) stores targets and supplies them to Home and Launcher. Records include an absolute, non-symlink target, type, approver, and approval time. Paths and execution approval are checked again before launch; scripts and installation packages retain a second confirmation.

The [executable registry](../../shell/src/process_host/registry.rs) declares every built-in application, its platform support and the factory for its [SDK](../../sdk/README.md) template. Launcher shows every available application. Home stores shortcut IDs separately from custom launcher records. The package entry uses distribution tools on Linux, WinGet on Windows, and Homebrew on macOS.

For external programs, **Run settings (F4)** saves the choice of system launch or an embedded terminal, arguments, and working directory. Arguments are parsed into an array without variable expansion. Custom commands can return immediately after exit or retain output until Enter is pressed.

For the user flow, see [Launcher and Command Line](../../../docs/user-guide.md#launch-programs-and-run-commands). For native command session state, see [CLI commands](../../shell/docs/commands.md#session-directory-and-environment) and [terminal-runtime](../../terminal-runtime/README.md).

## Plain-text editor

The [document engine](../../document-engine/README.md) uses a text buffer and grapheme cursor. Markdown edits apply to the source, with a separate read-only preview. [Script Editor](../../../apps/script-editor/README.md) manages the interpreter, arguments, breakpoints and debugger state.

- Opening and saving use background tasks. Save snapshots are tied to an exact revision, so older tasks cannot clear newer changes.
- Each document has its own recovery ID, process file lock, and throttled writes; drafts are claimed individually after an abnormal exit.
- Explorer's defaults combine the suffixes in `storage::DEFAULT_EDITOR_EXPLORER_OPEN_EXTENSIONS` with the filenames and paths recognized by LSH. A custom or empty suffix list takes precedence.
- LSH provides syntax highlighting, with selection styling taking precedence. Display choices do not affect file contents.
- Line-change markers compare the current text with the text from the most recent successful save, independently of Git.

For complete controls, see [Editor and script workspace](../../../docs/source-editor.md).

## Settings and management pages

Settings describes the selectable commits by SHA. The graph skips connector lines and scrolls according to the measured row count. The application compares versions and decides whether installation can be offered. The host verifies the request before invoking the update service.

Management and log pages reuse list navigation, detail focus and the painted search field. Backups keep server-side paging, Logs keeps its follow mode and package operations retain their trusted list and approval checks. Dialogs use a shared field layout for the cursor, input, masking and automation.

## Clock, system status, and diagnostics

[Clock](../../../apps/clock/README.md) validates alarm input and chooses snooze actions. [System services](../../system-services/README.md) schedules reminders even after the window closes. User alarms and countdowns are saved in `clock.v2.json` (schema 3); SessionServices checks each update against the shared clock revision. Linux follows system time and timezone. Windows and macOS use the application time configuration. See [storage documents](../../storage/README.md#main-documents) and [time synchronization](../../time/README.md).

System Status displays system metrics, processes, network, and storage. The dashboard supports adding, editing, and arranging widgets; the system overview shows detailed metrics separately.

[System Status](../../../apps/system-status/README.md) chooses repairs and assembles the preview. [Diagnostic service](../../diagnostic-service/README.md) checks the current system and storage state and executes approved work.

`DiagnosticsTaskRuntime` is managed by watchdog, and each page can scan independently. Repairs first show a preview and require user confirmation. After storage repair, the "restart required" state is latched, and the repaired storage is used after restart. Logs and incident reports are both viewed in the Logs application; see the [log guide](../../runtime-log/docs/logs.md).

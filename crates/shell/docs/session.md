# Shell sessions, navigation, and rendering

This document describes startup, input, page lifecycles, and full-frame compositing in `tundra-shell`. See the [user guide](../../../docs/user-guide.md#navigate-and-arrange-windows) for window operations and [UI requirements](../../../docs/UI-requirements.md) for shared interaction rules.

## Startup sequence

1. On Linux, validate real/effective UID and GID, require interactive confirmation when starting as root, then resolve the current user through NSS.
2. Start the independent watchdog. It captures the terminal state, launches SessionServices, and hands the terminal to the Shell worker.
3. Load default assets and calculate the minimum terminal size.
4. `prepare_shell_startup` checks platform permissions, resolves the system username, and opens storage.
5. Show the startup screen and prefetch weather as needed.
6. Open Home if the system username has saved preferences. Otherwise, open setup for language and appearance, plus timezone on Windows and macOS.
7. Start the session for the system user. Setup, Home and Launcher run as [Shell layers](../src/workspace/layers.rs). Launcher temporarily covers the current selection.
8. The [local view runner](../src/app_host/local.rs) and the isolated workers render pane-local frames. Shell routes input and composes these frames with global controls.

```mermaid
flowchart TD
    A[tundra-shell] --> B[Initialize identity, watchdog, assets, and storage]
    B --> C{Saved preferences for this username?}
    C -->|No| E[First-time setup]
    C -->|Yes| H[Home]
    E --> H
    H --> I[Event loop and full-frame rendering]
    I --> J[Save recovery data and restore the terminal]
```

`tundra-shell --help` and `--version` only print query results; they do not enter a full-screen session.

First-time setup collects language and time, theme and frame, then icons and motion. Clicking a completed step reopens it with the current choices. The startup graphics probe controls whether image icons can be selected. Finishing the third step saves the preferences and opens Home immediately. F9 saves the selected language and display time zone with the default appearance.

Watchdog commands, application data, and shared service requests use separate local connections. Workers verify the peer process identity. Window IDs identify an opening within one run, and layout generations bind input and returned frames to the current viewport.

## Input and event loop

`src/input/` normalizes Crossterm events into `ui::InputEvent`. Keyboard input preserves Press, Repeat, Release, and modifiers; mouse input preserves movement, presses, releases, drags, and scrolling. Paste, focus, and window size are also handled.

After focus routing, Shell calls its components directly and sends SDK events to independent applications. Both use the same UI Kit.

```mermaid
flowchart TD
    A[Crossterm Event] --> B[ui::InputEvent]
    B --> C[prepare_input]
    C --> D[Modal, focus, and hit routing]
    D -->|Component action| F[Shell component]
    D -->|SDK event| E[Independent application]
    E <-->|SDK effects and replies| H[AppHost]
    H <-->|Embedded picker| F
    H <-->|Authorized requests| S[Shared services]
    F <-->|Direct requests| S
    F --> G[UI Kit and presentation]
    E -->|SDK page| G
    G --> I[Shell composition and terminal output]
```

For example, [Music](../../../apps/music/src/lib.rs) sends `Effect::Pick`. [AppHost](../src/app_host/controls/picker.rs) keeps the request ID and opens the Explorer picker in Music's window. The matching `Event::Picked` returns the selection to Music. Closing a separate Explorer window has no effect on this request.

- `controller/input/preparation.rs` unifies the preprocessing path for real events and tests.
- `interaction.rs` stores the input method, pointer position, button capture, and shortcut repeat protection.
- `pointer.rs` checks the page instance, overlay, and layout region to ensure that a press and release belong to the same target.
- The hit hierarchy is `AppContent < AppOverlay < ShellChrome < ShellModal`; input consumed by an upper layer does not reach the background.
- The main loop handles at most 4,096 events per batch, coalescing consecutive mouse moves and resize events; background results are processed in Tick through `mpsc`.
- Background threads do not directly modify focus, hit tables, or Ratatui frames.

Unix input messages are assembled by the local Crossterm patch. A standalone Esc waits at most 50ms; ordinary messages use a 250ms idle timeout and a 4,096-byte limit; bracketed paste uses a 5-second timeout and a 1 MiB limit. Error logs record only the type and byte count, not raw input.

## Page instances and background tasks

Each window has its own view and input queue. The [registry](../src/process_host/registry.rs) supplies factories for independent apps. Shell components use their own constructors. The [AppHost lifecycle](../src/app_host/lifecycle.rs) rejects stale layout generations, duplicate input serials and input to hidden or unfocused windows. It delivers service replies even when a window is hidden. It schedules drawing, sends complete frames and waits for the active template to finish its close checks.

List and Player read the SDK page directly. Other templates use window-local `ShellSession` navigation and native services. [Page bindings](../src/session/page_state/bindings.rs) associate controls, shared document or directory models, focus, input, drawing and close checks with the selected page. [Page instances](../../session-core/README.md) allocate state on demand. Selecting a background owner for a result preserves the visible page and its focus. The managed Shell uses a workspace surface and composites frames from local threads and isolated processes. Shared configuration, profile, desktop order, clock and file operations go through SessionServices.

The [registry](../src/process_host/registry.rs) also records which services a window needs. It keeps shortcut IDs and key assignments separate from translated descriptions. When a shortcut arrives, the active controller checks the current selection, form and permissions. For example, Rename requires exactly one file even if the action was available when the menu opened.

[TemplateLayout](../../ui/src/screens/shell/geometry.rs) holds the current frame's measurements. The host passes it to icon preparation, input routing, painting, overlay placement and automation capture. It prepares another layout when the size or bound model changes. A key event can require a fresh dialog layout before the next draw.

`navigation.rs` stores the actual opening path. A covered page keeps its original instance, which is restored on return; reopening after closing creates a new instance. The task list can return to the original page if it still exists; if it has closed, it only opens the corresponding feature.

`page_lifecycle.rs` handles leave checks, task choices, resource cleanup, and return navigation centrally:

- **Continue in the background:** destroy the page and present results through notifications and AA.
- **Cancel the task and close:** wait for the task to stop and cleanup to finish, then destroy the page.
- **Stay on the page:** keep the page, data, and task.

`tasks.rs` registers the page or session a task belongs to, its request ID, generation, and cancellation action. Results from old Shell sessions, closed pages, and superseded requests do not update new pages. watchdog handles execution and failure isolation; Shell handles ownership and presentation.

Open Tasks from the power menu or Launcher. Esc or Back from saved output restores the task list and selection.

Before exit, save editor recovery records, stop tasks for the current session, and revoke authorization. Task summaries and output persist across program restarts; scheduled tasks run independently through system services.

## Dialogs and focus

`session/overlays.rs` brings together page dialogs, menus, notifications, exit confirmations, and AA. Input, hit testing, focus, and animations read the same layer description.

`ShellOverlayManager` saves focus when a dialog opens and restores it when that dialog closes. Dialog changes clear old press and drag records. Background AA requests appear automatically and take over input while preserving the logical state of other pages.

A floating Toast leaves keyboard focus with the current page. The compositor blocks pointer input in the painted Toast rectangle, consumes releases from blocked presses even if the Toast has disappeared, and marks covered automation click points unavailable.

## Frame compositing

presentation assembles ViewModels from the App page, `SessionSnapshot` and the necessary session state. `ScreenCompositor` handles final rendering; it does not decide application state or return targets during rendering.

The global `ShellFrameLayout` defines the header, central `main`, and bottom window bar. The title opens the power menu even while an app has a dialog open. The status, Help, clock, and contextual Back controls follow the title. Each app has a frame around its content. Rendering, hit testing, PTY sizing, and effects use the same content rectangle. Buttons activate on release inside the original target. Leaving the button, resizing, losing focus, or opening an overlay cancels a pending press.

Compositing order:

1. Page content;
2. Page overlays;
3. Shell header and bottom window bar;
4. Shell modal dialogs;
5. Animations and effects for the current frame;
6. Floating Toast and the on-screen keyboard.

Esc and Back perform one step in the focused app. They dismiss a menu or dialog, cancel a drag or edit, or return to a previous location or page. At the start of an app the window stays open. The top-bar Back setting keeps Esc visible there as a disabled button. Vim and terminals receive Esc directly. Idle Home opens the power menu with Esc. Ctrl+Q closes the focused window with the same save and running-task confirmations as the window’s × and Ctrl+W followed by Q. Vim receives Ctrl+Q while it owns the keyboard.

The window's Split button offers left/right, top/bottom, and full screen. A split keeps the source app left/top and opens a searchable app/window selector in the new pane; cancel removes the pending pane. Full screen minimizes the other panes and clears the split. Ctrl+W then v/s splits outside editor canvases and native terminals, which preserve their own Ctrl+W. Clicking a title in the bottom bar minimizes the focused window, focuses another visible window, or restores a minimized one. A restore uses the previous split position when it fits and the focused slot when the split is full.

The binary split tree supports one row of up to three panes and grids of up to two rows and two columns. A second left/right split redistributes the entire row. The default minimum for each pane is 46×16 content cells. Splits add one cell of space between adjacent frames. Windows hidden by a resize return when room permits. Minimized windows wait in the bottom bar until restored. The workspace compares the minimum of every running app before routing application input. If that minimum does not fit, the selected frame and window controls stay available. A close that needs an app confirmation displays a Shell prompt until there is room for the original confirmation.

Clicking the status text opens the notification panel below the header. Each frame uses the same full message for the panel and the top bar, including status changes from the focused window. The panel lists reports from the desktop and all app windows. Each occurrence carries a window-local ID, so clearing a card also clears the matching live alert. Closing an app or resolving its alert leaves the card available. Status updates, toasts, and ordinary confirmation dialogs create no cards. After a desktop crash or unexpected exit, startup adds a silent card linked to its saved report. Opening the report checks diagnostics permissions and uses the read-only editor.

## Exit, suspend, and failures

| Request | Behavior |
| --- | --- |
| Exit | Save recovery data, finish task cleanup, and restore the terminal |
| Restart the program | Close windows, restore the terminal, and let the watchdog start the replacement |
| Reset | Recreate initial storage after cleanup, then restart |
| Reboot/shut down the computer | Save recovery data and restore the terminal before calling platform interfaces |

Before suspend, save editor recovery data and leave full-screen mode. On resume, reestablish the terminal, platform session, and size.

If the Shell fails its [progress probe](../../watchdog/README.md#workspace-guardian), the guardian terminates the run and restores the terminal. Use Ctrl+W, Shift+X, the advanced window list, or the watchdog CLI to force kill an unresponsive isolated worker. A local view can be closed through the workspace, which disconnects its queues and keeps Shell running. An AppHost remains registered until the watchdog reaps its process and cleans up its resources. If the Shell catches a panic and reaches the standalone panic page, R restarts and Q, Esc or Ctrl+C exits.

## Common shortcuts

Page buttons show their shortcuts, and F1 opens help on pages that provide it. For the window shortcut prefix and mouse controls, see [arranging windows](../../../docs/user-guide.md#navigate-and-arrange-windows).

| Page | Common input |
| --- | --- |
| General | Tab/Shift+Tab moves focus, Enter/Space activates, Esc cancels the top action or goes back within the focused app |
| Home | Arrows select entries, Enter/Space opens the selection, and Esc on idle Home opens the power menu |
| Launcher | Type to search, Enter opens the selected match, Down focuses results, and F2 organizes |
| File management | S, Ctrl+F, or `/` searches; F5 refreshes; F6 sorts; Ctrl/Cmd+Z undoes a move or rename |
| Management pages | S searches, R/F5 refreshes, F3 toggles expert actions, F4 shows details, Ctrl+Enter submits |
| Logs | O/Enter opens, L/M/T filters, C clears, G opens the log directory, F3 toggles expert tools, F10 opens More |
| System Status | E edits, A adds, F4 changes size, Ctrl+S saves the layout |
| Clock | N creates, M manages |
| First-time setup | F10 continues or opens Home on the final step, Alt+Left goes back, F9 starts immediately with the default appearance |

Letters typed in text fields are inserted normally and do not trigger page letter shortcuts.

### Page interactions

Home includes Packages by default. Launcher lists all supported system tools. Common file actions and editor tools remain visible. Management expert areas stay expanded when switching objects; scheduled-task expert editing uses the full parameter form. Right-clicking a selected management row preserves the batch selection and uses the existing action model.

Management lists use Ctrl/Cmd+click for individual selection, Shift+click for a range, and Shift+Enter to toggle the current row. Tab/Shift+Tab moves between workspace regions; arrows operate the focused region. Packages retains F7/F8/F6 for Installed/Updates/Search. Management search supports cursor movement, select-all replacement, and paste.

Tab and Shift+Tab move directly between Settings categories and content controls. Arrows switch categories only while the category region is focused; Left/Right moves between the application list and its settings. Advanced animation settings show nine phase durations in one three-column form. Reset changes the draft, Save validates and writes all values, and Cancel or Esc discards it and restores focus.

Launcher focuses search when it opens. It matches localized app names and descriptions, paths, commands, and types. Exact names take priority. Enter opens the selected app and Down focuses results. Esc clears a query before returning to the opener. Filtering pauses reordering, and an empty result cannot activate a hidden item. In organize mode a `#` marks each draggable tile on Home and in Launcher. The insertion line previews the new position.

In Explorer, the path row’s Back and Forward follow visit history, while Parent opens the current directory’s parent. Esc follows history after dismissing any local menu or edit. Tab and Shift+Tab move through enabled controls in screen order. Arrow keys select within the sidebar or file list. Save As adds the filename, Save, and Cancel to this order. F10 submits. Explorer shares copied and cut files within the session. Undo and Ctrl/Cmd+Z can reverse a safe move or rename. Replacements, merges, and cross-volume moves clear undo history. Active tasks, changed objects, or an occupied original path prevent undo.

The standard editor's right-click or Shift+F10 menu preserves the selection and uses the workspace clipboard. Copy remains available for read-only text. On macOS, Command moves to line and document boundaries and Option moves or deletes by word. Vim keeps its native shortcuts.

Command Line, Launcher terminals, and script output offer selection, paste, and interrupt through the same terminal context menu. Ctrl+C copies the selection. With no selection it interrupts the current command in the built-in Command Line only. In all three views Ctrl+V pastes and Ctrl+\ sends `0x03` to the foreground program. Menu actions have the same behavior whether activated with keyboard or mouse.

Logs keep F3 expert controls visible across row and filter changes; Tab traverses the controls and Esc leaves their focus. Delete in Trash never empties the whole Trash; its explicit Empty action, clock management, destructive confirmations, and manual AA approval default to Cancel or Deny.

## On-screen keyboard for AA and Command Line

The on-screen keyboard opens from the bottom right, beside the window bar. It covers text input in AA, Command Line, management forms, custom setup colors, settings, the editor, file paths, and search.

- Virtual keys enter the normal input flow of the current page or child terminal. The Paste key sends the workspace clipboard text to that same target.
- Ctrl, Alt, Shift, and CapsLock can be latched by tapping; key combinations continue to be sent to the current program.
- In app windows, expanding the keyboard clips the page above it and keeps the last key row inside the app content. The frame and window bar stay visible. At 46–59 columns, Ctrl and Alt move above the space bar. In AA, only the topmost dialog moves.
- Keyboard ownership is bound to the page instance and form ID; switching pages, tasks, or dialogs clears old input state.
- When the window lacks space, keep the form and action buttons visible and prompt the user to enlarge it.
- Keyboard text comes from language packs; layout, rendering, and clicks share the positions in the current animation frame.

Use `tundra-shell debug screen-keyboard` for the standalone demo; see [Debug previews](previews.md#on-screen-keyboard).

## External input

When `automation.enabled` is enabled, `session/automation.rs` handles local connections on the Shell thread. Clicks, drags, scrolling, keys, and text are first converted to Crossterm events and then enter the normal input flow, without directly executing page commands.

The compositor collects controls and text from the actual layout and final frame, publishing a snapshot after successful rendering. Real user actions invalidate old snapshots, and timed-out input is not replayed. See [Shell UI commands](../../shell/docs/ui-control.md) for the protocol and commands.

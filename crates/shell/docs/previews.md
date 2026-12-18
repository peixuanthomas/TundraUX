# Debug interface previews

Previews are launched by the CLI, with interfaces provided by Shell and UI. They use demonstration data, do not perform real management tasks, and restore the terminal when closed.

## All shared controls

```sh
tundra-shell debug ui-test
# Or run from source
cargo run --locked -p shell --bin tundra-shell -- debug ui-test
```

The preview uses the built-in dark theme and English, without reading or saving user configuration, language files, or logs. The terminal must be at least 88 columns × 30 rows; 120 × 36 is recommended.

Shared controls demonstrate the Glacier Night blue palette, distinct control surfaces, filled primary actions, danger color, disabled states, and focus independent of selection. The dialog page uses the same padded header, close action, and footer as production. Use the actual Shell at 108 × 20 to validate minimum-size page workflows; this control gallery has its own larger layout.

F1–F6, PageUp/PageDown, or the bottom buttons switch pages. Tab/Shift+Tab moves focus. Esc, Ctrl+C, or the Exit button ends the preview.

| Page | Controls |
| --- | --- |
| Basics | Button states, TextInput, Surface, Panel |
| Selection | List, DataTable, Tabs, Picker, horizontal and vertical Scrollbar |
| Navigation | NavRail, SidebarWorkspaceLayout |
| Feedback | EmptyState, Skeleton, CommandStatus, Toast |
| Dialogs | Dialog, ContextMenu, CommandPalette |
| Progress | ProgressGauge, MetricCard, UpdateActivity |

The entry point is `crates/shell/src/previews/ui_test.rs`, and the control compositions are in `crates/ui/src/ui_test.rs`.

## Inline text effects

In Command Line, run either command with your own text.

```text
/debug rolltext "Welcome, TundraUX!"
/debug rolltext --color cyan "Welcome, TundraUX!"
/debug rolltext --color "#FF8800" "你好，冰原！"
/debug rainbowtext "彩虹文字 · é · 🌈"
```

Rolltext uses the current theme accent by default. Place `--color` before the text to override it for one run. Choose a named color with Tab or quote a hex code such as `"#FF8800"` so the command line reads the leading `#` as part of the value.

From a terminal, use `tundra-shell debug rolltext "Welcome, TundraUX!"` or `tundra-shell debug rainbowtext "Hello"`. Quote the text to preserve repeated spaces. Use `--` before a literal `--color`, `--help` or `-h`.

Both commands draw on the current line. Rolltext advances each printable ASCII character every 20 ms and returns when all positions match. Press Ctrl+C to end the animation early and show the final text. A line containing any non-ASCII character appears immediately. Rainbowtext cycles colors every three seconds. Press any key to stop it. Redirected input or output prints the text once without animation.

## On-screen keyboard

```sh
tundra-shell debug screen-keyboard
```

This demo only edits sample text for the current session. Test AA only displays an input dialog; it does not execute commands or request authorization. See [The on-screen keyboard for AA and Command Line](session.md#on-screen-keyboard-for-aa-and-command-line) for access from actual pages.

| Part | Behavior |
| --- | --- |
| Layout | QWERTY in the lower half of the screen, with function keys and a navigation area in wide windows |
| Modifiers | Click to latch, click again to release; multiple keys can be combined |
| Editing | Backspace deletes; Enter/Tab inserts a newline or tab |
| Clipboard | Copy all text; paste appends content |
| Toolbar | Collapse, expand, clear, and exit |
| Settings | Read the current theme, animation speed, and reduced-motion setting |

Physical-key highlighting and mouse-latched states are stored separately and cleared on focus loss, collapse, or resize. Dialogs and the keyboard use the same layout calculation for rendering and click positions.

# Template and AppHost migration

The working tree was clean at `278eeb7b9e384a5fc99e1532962ca15bf7b90987` on Linux x86-64. Work started from that commit on `refactor/template-driven-app-host`. The table records the original paths, including services reached indirectly through the window controllers. The registration keys omit the common `builtin.` prefix.

## Entry inventory at the start

The [registry](../crates/shell/src/process_host/registry.rs) linked 24 factories for 13 SDK templates. At this revision the worker chose either `SdkHost` (S) or `AppHostSession` with `ShellSession` (A). The two paths independently initialized the session, dispatched input, synchronized changes, negotiated close and captured window frames. The A path selected controls by screen in [page state](../crates/shell/src/session/page_state.rs), input routing and [presentation](../crates/shell/src/session/presentation/template.rs). All entries used the same guardian, SessionServices and frame transport.

| Entry | SDK template | Host | Services and special paths to preserve |
| --- | --- | --- | --- |
| packages | List | S | Native inventory, trusted targets, AutoAdmin, configuration window, Launcher handoff |
| music | Player | S | File and folder picker, audio worker, background playback and remote controls |
| logs | Log | A | Authorized query, follow, linked service and read-only report |
| users | Management | A | Account and group scope, credential prompts |
| services | Management | A | Service scope, task confirmation and log links |
| processes | Management | A | Process identity, tree and service links |
| network | Management | A | Interface identity, masked credentials and diagnostics |
| disks | Management | A | Mount configuration and file scans |
| firewall | Management | A | Port and rule scopes, approval |
| ssh | Management | A | Account selector, check and rollback |
| backups | Management | A | Server paging, cleanup preview and restore review |
| scheduled-tasks | Management | A | Preview worker, draft revision and task editor |
| tasks | Management | A | Authorized history, output ranges and return to live owner |
| command-line | Terminal | A | Native input, shell and external child lifecycle, exit prompt |
| editor | Document | A | File picker, document revisions, recovery, Vim, video, script switch |
| script-editor | Document | A | Document services, interpreter, debugger and PTY |
| explorer | File | A | Directory, picker modes, clipboard, file operations and shared undo |
| settings | Settings | A | Preferences, system services, diagnostics, update review and restart |
| system-status | Dashboard | A | Shared samples, dashboard draft and diagnostic repairs |
| browser | Web | A | Engine, tabs, settings, file picker and downloads |
| clock | Clock | A | Shared clock, reminders and revision-checked profile writes |
| setup | Wizard | A | Full viewport, first profile and completion handoff |
| home | Grid | A | Persistent desktop, pinned entries and icon preparation |
| launcher | Grid | A | Temporary layer, catalog scan, saved commands and focus return |

## Checks

1. Test the SDK and Apps, UI controls, template backend, file service and localization against the starting revision. Exercise changed decisions with focused regression tests.
2. Check each registration through the production lifecycle. Run the Linux terminal catalog and verify process identity, layer transitions and focus return. Use a disposable additional App to test extension of an existing template.
3. Freeze the App tree, vary the template layout and input, and compare target IDs, effects, disabled actions, confirmation and return focus. Keep text-only and terminal observations separate.
4. Run the [workspace and terminal suites](testing.md) and record measured results, scope and exceptions in [AppHost validation](app-host-validation.md).

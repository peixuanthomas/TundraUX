# Template and AppHost migration

This historical record describes the original application split and its measurements. The [current architecture](README-TECHNICAL.md#process-architecture) moves nine core entries into Shell and keeps 15 regular SDK applications plus the opt-in [Example App](../apps/example/README.md). Source links point to their current locations.

The working tree was clean at `278eeb7b9e384a5fc99e1532962ca15bf7b90987` on Linux x86-64. Work started from that commit on `refactor/template-driven-app-host`. The table records the original hosts, bindings at migration time and service responsibilities, including services reached through window controllers. The registration keys omit the common `builtin.` prefix.

## Migration by entry

The [registry](../crates/shell/src/process_host/registry.rs) linked 24 factories for 13 SDK templates. At the starting revision the worker chose either `SdkHost` (S) or `AppHostSession` with `ShellSession` (A). The two paths independently initialized the session, dispatched input, synchronized changes, negotiated close and captured window frames. The A path selected controls by screen in [page state](../crates/shell/src/session/page_state.rs), input routing and [presentation](../crates/shell/src/session/presentation/template.rs). All entries used the same guardian, SessionServices and frame transport.

The migration gave every row the same AppHost lifecycle. The **binding** column gives the factory type at that point. The **Linux check** is the control suffix checked by the [real terminal test](../scripts/tests/app-hosts.py). All 24 factories also passed a [display-independent lifecycle test](../crates/shell/src/process_host/registry.rs) and the [text backend](../crates/shell/tests/template_backend.rs).

| Entry | Original host | Binding | Services and special paths retained | Linux check |
| --- | --- | --- | --- | --- |
| [packages](../apps/packages/) | S | List | Native inventory, trusted targets, AutoAdmin, configuration window, Launcher handoff | `packages.category.installed` |
| [video](../apps/video/) | S | Video | File picker, local playback, background playback and remote controls | `editor.video.open` |
| [music](../apps/music/) | S | Player | File and folder picker, audio worker, background playback and remote controls | `music.open` |
| [logs](../apps/logs/) | A | Logs | Authorized query, follow, linked service and read-only report | `logs.category.Ux` |
| [users](../apps/users/) | A | Table | Account and group scope, credential prompts | `management.control.Some(Users).Refresh` |
| [services](../apps/services/) | A | Table | Service scope, task confirmation and log links | `management.control.Some(Services).Refresh` |
| [processes](../apps/processes/) | A | Table | Process identity, tree and service links | `management.control.Some(Processes).Refresh` |
| [network](../apps/network/) | A | Table | Interface identity, masked credentials and diagnostics | `management.control.Some(Network).Refresh` |
| [disks](../apps/disks/) | A | Table | Mount configuration and file scans | `management.control.Some(Disks).Refresh` |
| [firewall](../apps/firewall/) | A | Table | Port and rule scopes, approval | `management.control.Some(Firewall).Refresh` |
| [ssh](../apps/ssh/) | A | Table | Account selector, check and rollback | `management.control.Some(Ssh).Refresh` |
| [backups](../apps/backups/) | A | Table | Server paging, cleanup preview and restore review | `management.control.Some(Backups).Refresh` |
| [scheduled-tasks](../apps/scheduled-tasks/) | A | Table | Preview worker, draft revision and task editor | `management.control.Some(ScheduledTasks).Refresh` |
| [tasks](../apps/tasks/) | A | Table | Authorized history, output ranges and return to live owner | `management.control.Some(Tasks).Refresh` |
| [command-line](../apps/command-line/) | A | Terminal | Native input, shell and external child lifecycle, exit prompt | `terminal` |
| [editor](../crates/shell/src/components/editor/) | A | Document | File picker, document revisions, recovery, Vim, script switch | `editor.menu.File` |
| [script-editor](../crates/shell/src/components/script_editor/) | A | Document | Document services, interpreter, debugger and PTY | `editor.menu.Script` |
| [explorer](../crates/shell/src/components/explorer/) | A | Files | Directory, picker modes, clipboard, file operations and shared undo | `explorer.address.edit` |
| [settings](../crates/shell/src/components/settings/) | A | Settings | Preferences, system services, diagnostics, update review and restart | `settings.category.appearance` |
| [system-status](../apps/system-status/) | A | Dashboard | Shared samples, dashboard draft and diagnostic repairs | `system-status.widget.Cpu` |
| [browser](../crates/shell/src/components/browser/) | A | Web | Engine, tabs, settings, file picker and downloads | `web.settings` |
| [clock](../crates/shell/src/components/clock/) | A | Clock | Shared clock, reminders and revision-checked profile writes | `clock.new` |
| [setup](../crates/shell/src/components/setup/) | A | Wizard | Full viewport, first profile and completion handoff | `setup.language.0` |
| [home](../crates/shell/src/components/home/) | A | Grid | Persistent desktop, pinned entries and icon preparation | `home.entry.0` |
| [launcher](../crates/shell/src/components/launcher/) | A | Grid | Temporary layer, catalog scan, saved commands and focus return | `launcher.item.builtin.editor` |

## What was verified

- [x] Record the clean starting revision, all 24 entries, their original hosts and the relevant services.
- [x] Move generic navigation, layout and gesture state to UI Kit. Verify SHA and path identity, multi-selection, focus, sorting and cancellation after resize, focus loss or an overlay.
- [x] Drive windows through [one lifecycle](../crates/shell/src/app_host/lifecycle.rs) with typed factories and capability checks. Exercise the Linux catalog and add disposable applications without editing any dispatch or rendering code.
- [x] Reuse grids, wizards, list controls and forms with alternate content. Check masks, disabled choices, localization, F1, clicks, shortcuts and automation.
- [x] Freeze the App tree, vary only the list template and compare both service effects and observable terminal behavior.
- [x] Measure the [release build](performance-linux-2026-12-24.md), including missed budgets.
- [ ] Steady-state drawing P95 ≤ 6.94 ms. The measurements cover the first AppHost draw and terminal response. They do not isolate drawing during sustained updates.
- [x] Launcher text echo P95 ≤ 50 ms at the specified 120 × 36. All eight combinations passed twice. On the second run, one case at 108 × 20 and two at 180 × 50 exceeded 50 ms.
- [ ] Launch P95 ≤ 100 ms. All six measured applications exceeded the limit in both releases. Interaction and restoration P95 met the 50 ms limit in all 16 groups.
- [ ] Direct execution of every native test on this restricted host. See [kernel-dependent checks](#kernel-dependent-checks) for the six cases and the separate Linux kernel results.
- [ ] Physical touch and audio devices, macOS and Windows. The terminal sent pointer sequences with and without hover. Linux audio used a virtual output.

## How the host now runs an entry

Every managed window still has a separate process. [The catalog](../crates/shell/src/process_host/registry.rs) links the concrete factories, application resources, help, preferences and typed service rules. Plain registrations use their stable IDs. A request carrying a native path, an external program, a scoped query or a layer transition retains that payload. A plain serialized ID cannot stand in for a typed request.

1. [Host launch](../crates/shell/src/app_host/lifecycle.rs) checks the supplied identity against the live session and applies the platform, service and command permission checks. It decodes one configuration and profile for the window. SDK instances receive launch information before page reads and updates.
2. The same lifecycle tracks the viewport, focus and pointer cancellation, input serials, service versions, redraw, close and shutdown. The [Controls driver](../crates/shell/src/app_host/controls/) stores list or player state directly. The [Pages driver](../crates/shell/src/app_host/pages.rs) retains a window-local [ShellSession](../crates/shell/src/session/ui_state.rs) for navigation to views such as pickers, reports and diagnostics. Its [page collections](../crates/session-core/src/pages.rs) start empty. Page data is keyed by instance ID, and optional browser, interpreter, Vim and terminal workers attach on demand. The [binding](../crates/shell/src/session/page_state/bindings.rs) groups each page’s state, inputs, reflow, view and close route. F1 and shortcut lookup follow the active registration.
3. Each AppHost returns window frames. [Shell](../crates/shell/src/workspace/) owns visibility, split selection, global input and final composition. It checks the window, viewport and processed input before using a frame for interaction. A retained frame can stay visible while waiting for a fresh one.

### Where the controls live

| Interaction | Owner after migration | Behavior to preserve |
| --- | --- | --- |
| Update history | [Graph layout](../crates/ui/src/screens/settings/update.rs) and [update model](../crates/shell/src/components/settings/update.rs) | Only commit rows are selectable. Navigation uses the measured height. The SHA survives resize and the App checks versions before confirmation. |
| Directories and pickers | [Explorer interaction](../crates/ui/src/screens/explorer/interaction.rs) and [file operations](../crates/shell/src/components/explorer/browser/) | Moving focus leaves selected paths alone. Range, toggle, touch and drag resolve against current rows. The App checks the destination, conflict and transfer rules. |
| Grid | [Grid geometry](../crates/ui/src/components/grid.rs) and [reorder](../crates/ui/src/components/grid_reorder.rs) | Home and Launcher keep their own icon sizes, search and density. Both use the visible cells for placement and follow item IDs. |
| Wizard | [Wizard data](../crates/sdk/src/wizard.rs), [step declarations](../crates/shell/src/components/setup/page.rs) and [wizard controls](../crates/ui/src/screens/auth/setup.rs) | The App supplies step order, fields, choices, availability and actions. The Kit owns focus and movement. [A second wizard](../crates/ui/tests/screens/setup.rs) uses backup destinations and scheduling. |
| Lists and details | [Viewport and row navigation](../crates/ui/src/components/list/viewport.rs), [list and detail](../crates/ui/src/list_detail/) and [management workspace](../crates/ui/src/screens/management_workspace.rs) | Shared navigation, row hit regions, sorting and focus return preserve server paging, log follow mode and file selection. The management search field uses its rendered input region. |
| Forms | [Form dialog](../crates/ui/src/components/form_dialog.rs) and [form tests](../crates/ui/tests/components/form_dialog.rs) | Long forms scroll to the current field. Pointer, keyboard and automation use the same disabled actions and password mask. Moving or covering a control cancels the old press. |
| Actions and language | [Action declarations](../crates/sdk/src/help.rs), [page bindings](../crates/shell/src/session/page_state/bindings.rs) and [boundary check](../scripts/check-sdk-dependency-boundary.sh) | The App supplies its own labels and action IDs. The Kit maps gestures to actions. The host checks the live target and privilege again before acting. |

### Why some paths stay specialized

- Setup owns the full viewport and the first profile write. Home stays resident. Launcher is a temporary layer that returns focus. A second wizard or grid can open as an ordinary window.
- Documents keep native paths, selection, recovery and revision checks. The Script Editor can attach an interpreter. Vim and terminal child processes receive native keys and have their own exit protocols. F1 stays with a live terminal child.
- Web views own tabs, profiles, downloads and the engine connection. Players handle audio callbacks, background playback and remote controls. The Shell routes these requests to the owning window.
- Table registrations can share controls without sharing a query scope. The service owns authorization, paging, jobs and approval. Package configuration has a typed management request. Logs keep their service filters, and diagnostics and the dashboard share monitored data.
- Some native services need rules even when their window is closed. For example, routing a file can use Explorer’s [file rules](../crates/sdk/src/files/browser.rs). The registry binds these shared SDK rules once. Other modules use their SDK types. Changing a service, privilege or native content type may require a new adapter. Changing a template’s geometry or input does not change those contracts.

## Adding an application without changing a driver

Each check started from `08fcff00` in a separate working copy. For each 25th App the only previously tracked files changed were the [Shell dependencies](../crates/shell/Cargo.toml), `Cargo.lock` and one [registration](../crates/shell/src/process_host/registry.rs). The five new files were a manifest, README, Rust source and two localizations under `apps/probe/`. Both copies passed the dependency and localization checks. Neither App ships in the product.

| Temporary registration | Real Linux PTY result |
| --- | --- |
| `"probe", app_probe, List => Probe, ALL;` | The independent factory test exercised all 25 entries. Launcher opened Probe. F1 displayed its local action. Escape returned to the list, clicking once changed 0 to 1 and F5 changed 1 to 2. Closing Probe restored the original Home process. |
| `"probe", app_probe, Wizard => Probe, ALL;` | An ordinary window showed a storage choice and a review step. Continue was unavailable before a valid choice. F1 and F5 used the declared actions. The archive selection survived 108 × 20, 120 × 36 and 180 × 50. Clicking Continue showed the archive review. F5 completed the wizard and returned to the original Home process without starting Setup again. |

An additional host test registered a second factory for **each of the 13 templates** in one process. It ran 13 tests, including a separate Clock shortcut, a Table restricted to its registered scope, and a Terminal whose factory ran once across two views. Some factories reused existing business models. This checks which registration the host drives. The two PTY trials above independently check the build and launch of new crates. The registration changes, test fixtures and disposable worktree were removed after the run.

## Frozen application experiment

The tested migration commit is `08fcff007443571475ab68368c5a2f09585c9f83`. The `apps/` tree is `c990ec23f2ca94ed5c604f7b1e9a396e1ef2f1fb`. Both builds used a clean App tree. The variant was a detached working copy. The only differences were three added lines and four removed lines in [list geometry](../crates/ui/src/list_detail/layout.rs) and [command resolution](../crates/ui/src/list_detail/commands.rs). It raised the side-by-side threshold from 92 to 192 columns, allowed nine summary rows, reversed the six footer actions and mapped the Search shortcut to F9. This patch was removed after the comparison.

### Results at three levels

- **Text rendering** passed on both builds. The [Packages headless test](../apps/packages/tests/headless.rs) rendered both arrangements. The [eight backend tests](../crates/shell/tests/template_backend.rs) exercised the 24 original entries. These checks use no terminal process.
- **Input and service checks** passed 48 combinations per build in the [package controller test](../crates/shell/tests/unit/session/package_template.rs). Content areas were 178 × 46, 118 × 32, 106 × 16 and 63 × 24. The cases used two languages, keyboard, mouse or touch without hover, and cancellation or approval after authority changed. Identically named formula and cask records included Chinese and a combining accent. One details request and one operation targeted `cask:tundra-template-fixture` at the recorded version. The disabled upgrade stayed unavailable. The confirmation blocked the list and focused Cancel. Replaying the request created no second job. The result was either cancellation or denial, and the target remained selected. The fixture performs no system modification.
- **Linux PTY** used separate temporary accounts at 180 × 50 with automation on. Both opened the native package inventory through Launcher, checked the Search key shown by F1 and invoked it after returning from Details. The table records the actual selected row, summary and focus. Rectangles use `[x, y, width, height]` in terminal cells.

| Observation | Original | Variant |
| --- | --- | --- |
| Select, open and return | Down, F4, Escape | Tap the row, Details, Back |
| Record and return target | `packages.list/row.adduser:all/select` | Same ID |
| Selected row | `[31, 6, 85, 1]` | `[31, 6, 146, 1]` |
| Detail heading | `[121, 4, 57, 1]` | `[32, 38, 146, 1]` |
| Footer left to right | Select, details, refresh sources, add to Launcher, remove, upgrade | Upgrade, remove, add to Launcher, refresh sources, details, select |
| Focus on returning | Selected row | Selected row |
| Search shortcut in F1 | F6 | F9 |
| Search for `GNU Bourne Again` | F6, one result `bash` | F9, one result `bash` |

Both runs used the same host PID throughout the actions within each window. Each before and after check returned an empty App diff and no untracked App files. The two sorted manifests of 213 files were byte-identical. Their SHA-256 was `2ebc15ae777c47346b9230ddec7205b51ade97bcec22b6914f24de20203bce67`.

```sh
git diff --exit-code 08fcff00 -- apps/
git status --porcelain --untracked-files=all -- apps/
git rev-parse HEAD:apps
find apps -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum
cargo test --locked -p app-packages --test headless -p shell --test template_backend
cargo test --locked -p shell --lib package_template_keeps_targets_and_confirmation_across_layouts_and_input
```

## Regressions caught during the migration

The clean baseline had 265 passing App and SDK tests, 572 UI tests and 47 tests across the three Shell integration targets. The checks below also ran at intermediate commits to reproduce failures before their fixes.

| Reproduction | Correction and regression coverage |
| --- | --- |
| A replacement browser row or Explorer sidebar entry could receive an earlier press. Narrowing the file pane could leave invisible focus. | Check the same target on release and reflow focus on resize (`b09aa318`, `fced836a`). |
| Debugger paging and clicks, history output and Settings pickers disagreed with the visible rows or text bounds. | Use measured rows and the visible input region. Stop at the actual end of content (`6a0b7f2e`, `dd975c1b`, `d88e3f8c`). |
| An unfocused, visible split pane lost wheel input. | Allow current wheel events while cancelling stale clicks and preserving the focused pane (`1b414288`). |
| A signed-in user could launch a terminal from the menu but the host denied it. A second Terminal registration without the required service was accepted. | Use the same command authorization at both ends. Check required services before creating the window (`bed73b30`, `6d138804`). |
| A wizard field changed focus on return from the screen saver. A disabled Settings option could enable Apply. | Initialize focus from the first available field. Derive all Apply targets from the selected option's availability (`d2e3d3e1`, `e61405f3`). |
| Secret character width affected form geometry. The Logs filter missed on-screen input. A disabled management menu lost the reason shown in the toolbar. | Measure masked cells, route input to the active field and use the same action hint throughout (`e5fb3187`, `7a944e43`, `ab89372d`). |
| Two Explorer windows could disagree about the clipboard immediately after Copy. Both the baseline and the first release comparison reproduced the empty-clipboard error. | Request the shared clipboard before checking paste availability. Recheck permissions, picker mode, destination identity and naming conflicts before transfer (`06947d44`). |
| Home still accepted hits at 107 × 20 or 108 × 19. | Preserve the workspace minimum for all three system layers and restore the same focus when the screen fits (`a905e07b`). |
| Shift+Enter unchecked the current item but the table still highlighted it and reported it as selected. | Use the SDK selection for both row backgrounds and automation. Test the current row with single, partial and empty selections (`9c353e3a`). |
| Resizing the terminal without a resize signal left a pressed Setup button armed while the size warning hid it. | Cancel the press when polling or drawing detects a size change. The [process test](../scripts/tests/app-hosts.py) presses Continue, shrinks below the minimum and releases after restoring the window (`f2f7da8d`). |
| Setup advertised the keyboard launcher three times. At 108 × 20 it obscured the Hide key. | Only the full-screen AppHost supplies the button and its hit target. The process test checks its ID, toggles the keyboard and verifies the same wizard step (`338809ca`). |
| A manual rejection could be reported as an unknown result. A worker could finish between an empty read and the thread status check. | The [reply handler](../crates/shell/src/app_host/controls/services/operation.rs) waits for delivery or a disconnected channel. A controlled test held the denial until after the worker stopped, then verified a single delivery or an actual disconnect (`1bedb99b`). |
| Stopping a package or command could let a waiting shell report success when a child died first. | Linux [process control](../crates/platform/src/management/termination.rs) now force-stops the owned command first and retains the descendants’ handles. Ordinary termination and helper self-exclusion are unchanged (`08fcff00`). |
| A Python script read the right Vim window immediately after saving the left file. Vim still reported both panes as temporarily unavailable. | The [split check](../scripts/tests/fixtures/ui-script-flow.py) waits for the original right-hand ID to become actionable and checks that it still names the same document before clicking its current coordinates (`3f67ccb0`). |
| An unrelated window could finish exiting between the press and release of a button in the foreground window. | [Window removal](../crates/shell/src/workspace/windows.rs) preserves the press in an unchanged pane. The [regression](../crates/shell/tests/unit/session/workspace_presentation.rs) failed before the fix. It checks that removing a hidden Launcher preserves the press and removing the active window cancels it (`c050d089`). |
| Closing Explorer returned to a retained Home frame. A native test could read the Launcher label before the control accepted a click. | The [workspace test](../crates/shell/tests/launch_workspaces.rs) waits for a matching, actionable control and checks the result of one ID click. The named user, restart and reset case passed three more times in isolation (`9beb53c1`). |
| After an external command, Vim could leave a window unclickable even after moving its cursor. | On a fresh report with only the pending safe-state flag, the [Vim bridge](../crates/vim-runtime/src/bridge.vim) requests one input recheck with `<Ignore>`. It waits for Vim to declare a safe state. The [real Vim test](../crates/vim-runtime/tests/real_vim.rs) also verifies that counts and character searches stay pending until their final key (`5244d73e`). |

In two directed PTY runs at `c050d089`, a minimized Clock exited while the pointer was down on the music player’s Open button. Both releases reached the picker. A separate earlier run had timed out on attempt 21 without recording the precise window exit time. The cause of that timeout remains uncertain.

The original real Vim window test failed in 1 of 16 isolated reruns. With the fix, all 64 runs of the expanded test passed using the same bundled Vim. Each run checked a complete `3G` command, then separate keystrokes for `5G` and `fw` before exercising the splits.

The original force-stop test failed in 4 of 24 isolated single-core runs at `1bedb99b` and passed all 24 after the fix. On two cores, the full suite exposed the failure once. The isolated test passed all 24 times before and after the fix.

The manual and automatic confirmation test and the controlled late reply test each passed 24 repeat runs after the fix. The archive’s `checks/test-migration.csv` traces 11 renamed or split tests and 30 that kept their names but moved files. All Linux cases passed. A Homebrew case is macOS-only in both revisions and was not run.

The App and SDK suite has one fewer test target. Of the seven tests in the old Setup wizard target, six now run in the [Setup library](../crates/shell/src/components/setup/tests.rs). The [Enter and Space test](../crates/shell/tests/unit/session/personalization.rs) now runs through the host that handles the keys. The index checks Setup’s language test in its own target because Home and Launcher have tests with the same name.

## Commit guide

| Review area | Selected commits |
| --- | --- |
| Original entry and service inventory | `2827e3f2` |
| Management search bounds, Settings history and shared directory input | `de24833a`, `36595807`, `de32596f` |
| Grid geometry, lists and wizard declarations | `1b823d49`, `875dba05`, `44b0fa0a` |
| Clock, management and log forms | `fb486460`, `6978673e` |
| SDK instance startup, typed factories and capability checks | `de5bcd47`, `2bb08d2c`, `6d138804` |
| Shared window lifecycle, page bindings and session validation | `8705cdea`, `149d2ef3`, `69202af1` |
| Registration-based startup, F1 and shortcuts | `5fe1697f`, `418584ee`, `1e1314d7`, `dd015c48`, `3bb9c9ca`, `f37ec8e3` |
| Launcher and Setup key behavior, then F5 after manual scrolling | `adff569c`, `ae4bd908` |
| Late package replies and forced shutdown | `1bedb99b`, `08fcff00` |
| Vim split readiness and input during window exit | `3f67ccb0`, `c050d089` |
| Restored Home controls and Vim after an external command | `9beb53c1`, `5244d73e` |

List the related commits with `git log --reverse --oneline 278eeb7b..HEAD`. To follow the integration order alone, add `--first-parent`.

## Verification on 2026-12-24

The final workspace, integration and native suites ran at `5244d73e`. The release measurements, catalog, extra Apps and template comparison used `08fcff00`. The terminal suite, including the Vim smoke test, ran again at `3f67ccb0` against the same release binary. Later changes corrected workspace press handling, Vim readiness and the associated tests. The App tree, SDK, UI Kit, registry and AppHost drivers are identical at both revisions. All 213 App files were checked again at delivery.

The machine ran Debian 13 on x86-64 with Linux 6.18.64. Tests used temporary profiles and storage. Interactive drivers enabled automation only in those temporary accounts. Each of the 205 workspace targets contributes its final result once. This excludes three nested result lines from the workspace count. The Shell native count likewise excludes two nested results across its 32 targets. Counts overlap when an integration target runs both by itself and with its workspace.

| Command or test | Result |
| --- | --- |
| `cargo fmt --check`, `git diff --check`, `git diff --check 278eeb7b` | Passed |
| `bash scripts/check-sdk-dependency-boundary.sh` | Passed for the SDK, 24 Apps and six services |
| `python3 -B scripts/check-localization.py` | 4,541 literal calls and 5,711 paired messages validated |
| `python3 -B -m unittest discover -s scripts/tests -p test_workspace_performance.py` | 29 passed |
| `cargo test --locked -p tundra-sdk -p 'app-*'` | 266 passed |
| `cargo test --locked -p ui` | 602 passed |
| `cargo test --locked -p shell --test template_backend --test explorer_service --test domain_localization` | 47 passed |
| [Compile the template backend without Shell](app-host-validation.md#independent-checks) | 8 passed |
| `cargo test --workspace --locked` | 3,574 passed, 128 ignored with the Linux runner below. The direct run stopped at four platform failures. |
| `cargo test --locked -p shell --features native-tests --test launch_workspaces --test workspace_services -- --test-threads=1` | 6 passed on the host |
| `cargo test --locked -p shell --features native-tests --no-fail-fast -- --test-threads=1` | 1,495 passed, 7 ignored with the Linux runner. Direct execution stopped after two child-process timeouts. |
| `cargo test --locked -p terminal-runtime --features native-tests -- --test-threads=1` | 84 passed |
| `cargo test --locked -p watchdog --features native-tests -- --test-threads=1` | 51 passed |
| [Real Vim and script tests](testing.md#real-vim-regression-tests) | 3 real Vim cases, one cross-document Vim case and 6 Bash cases passed |
| [Image worker diagnostic](performance-terminal-images.md) | Repeated and distinct 1, 32 and 128 image cases each ran 40 times in a debug test build |

The release builds emitted the same two pre-existing warnings. The interprocess dependency requests an unknown lint and the platform crate imports an unused macOS writer on Linux.

### Kernel-dependent checks

The native container lacks `/proc/<pid>/task/<tid>/children`. It also denied the test ACL writes and creation of `/run/systemd/` by `systemd-analyze`. These conditions affect the [process tree](../crates/platform/src/management/termination.rs), [file metadata tests](../crates/platform/src/management/system_config.rs), [calendar check](../crates/platform/src/management/scheduled_tasks/) and [embedded CLI cleanup](../crates/shell/src/embedded_children_linux.rs).

- The direct workspace run reached 439 passes and four failures in the platform library. A separate host retry with ACL access passed both metadata tests. The systemd and process tree checks still failed. The direct full Shell native run had two timeouts in [daemon cleanup](../crates/shell/tests/embedded_children_linux.rs). The same two cases timed out against the baseline CLI.
- The Cargo runner ran just the platform library test binary and the embedded CLI test binary in an isolated Linux 6.12.117 guest with a normal `/proc`, writable temporary storage, UID 1000, no external network and no host mounts. The two test executables and the Shell had matching SHA-256 hashes on the host and in the guest. The runner forwarded the exit code. The platform library passed 443 tests with 34 ignored. All four daemon cases passed, including forced close with an unrelated terminal still running. All other binaries executed directly. No assertions, test cases or timeouts were removed.
- This run verifies the existing behavior on a kernel providing those interfaces. On a kernel without the children file, an embedded command that forks into another session can still delay exit. A fallback in the process enumeration code would need to retain pidfd and parent checks. The terminal catalog test uses the parent PID from `stat` to identify workers. The [forced stop change](../crates/platform/src/management/termination.rs) only controls signal order after the platform finds the descendants.

### Terminal and service coverage

- The [catalog run](../scripts/tests/app-hosts.py) checked one Setup worker, persistent Home, temporary Launcher and each of the 21 ordinary windows. It checked the displayed control in the inventory, close and process exit, then the same Home process. It checked F1 on Home, Launcher and the ordinary windows except Command Line, where the child terminal owns the key. A separate run checked transmitted image pixels.
- The [compact UI matrix](../scripts/tests/ui-refresh-smoke.py) used 108 × 20, 120 × 36 and 180 × 50, two languages, truecolor and ANSI, and both motion settings. It exercised the first-run guide, theme changes, a modal over resized content, on-screen keyboard input and wide and combining characters. Each of two runs covered 24 cases with 1,200 echo measurements per run.
- The three system layers were resized through 108 × 20, 107 × 20 and 108 × 19. With both languages, both color modes and full or reduced motion, controls were suspended below the minimum and earlier presses did not fire on return. The full-screen wizard handled an on-screen Tab. Launcher preserved a single typed character across two resizes and handled Backspace before returning to Home.
- Additional PTY checks ran the 12 size, language and color combinations with reduced motion. They used keyboard events, mouse movement followed by a click, and presses, drags and releases without hover. Clock covered draft preservation, cancelled presses and creating one timer. Packages covered row identity, opening and leaving details, pressing F1 during a click, dragging the scrollbar in both directions and paging. Explorer and the player’s picker shared the same modifier, range and touch selection sequence. Only Explorer submitted transfers. The test verified the copied bytes, moved one other file and undid the move. The picker returned to the original player.
- A separate run minimized Clock with a one-hour draft and Packages with an active row. Settings changed the language in each direction and switched the theme on truecolor. After 180 × 50 → 120 × 36 → 108 × 20 the original windows restored the same package ID, focused row, draft and focused field. Both sets of buttons changed language.
- The [split](../scripts/tests/workspace-splits.py), [clipboard](../scripts/tests/workspace-clipboard.py) and [Launcher organization](../scripts/tests/launcher-organize-smoke.py) tests exercised multiple processes and window restoration. The [Linux PTY check](../scripts/linux-shell-smoke.py) included crash reporting. [Vim](../scripts/tests/editor-vim-smoke.py) and [script editing](../scripts/tests/editor-script-smoke.py) used actual child processes.
- The [external control test](../scripts/tests/shell-control.py) waited for live controls on resize and checked the exact package IDs after each selection change and F1. It reviewed pause and resume for two test processes, verified wake and stale snapshots, saved Chinese text, checked a background command and disabled control again.
- The real browser tests used Brave 1.101.68 obtained and verified by the project’s engine installer. All 15 browser integration cases, private profile cleanup after normal exit and forced termination, and hiding the browser while retaining its profile passed. A separate comparison with Debian Chromium 156 reproduced a fullscreen pointer timeout on the baseline and migration. A headless-shell build also differed on region emulation. The results apply to the supported Brave build.
- A Linux adaptation of the [daily App test](../scripts/tests/daily-apps.py) used local test pages. It checked text selection, Chinese input, cookies, tabs, form masking and submission, download name collisions, preview, upload, opening a download in the existing player and restoring split windows. An independent silent playback check used a temporary PulseAudio output, verified elapsed time while minimized and checked pause, resume and close after restore.

### Evidence and scope

`tundra-template-validation.tar.gz` accompanies this change outside the source tree. It contains the complete commit list, per-target test counts, logs, two App manifests, the template comparison patch, temporary registration patches, replay instructions and raw timing data. Use `checks/acceptance.csv` to trace 61 cases from the three work areas to their source and passing log lines. The working branch contains no probe application or measurement code.

No package installation, account change, firewall change or backup restoration was submitted to the machine. Privileged and destructive paths used controlled test responses. Browser tests used a sandboxed engine with temporary profiles. The terminal probes do not cover a physical touchscreen, display scanout, audible speaker quality or another operating system.

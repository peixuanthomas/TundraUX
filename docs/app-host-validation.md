# App and Shell validation

Run from the repository root using temporary configuration, data and cache directories. The [26 December Linux measurements](#linux-shell-components-on-26-december-2026) compare Shell components with the previous process-per-window build. The [template migration record](template-migration.md) and [24 December Linux report](performance-linux-2026-12-24.md) describe the earlier application split. The historical results at the end cover Windows and Linux in WSL on 17 December 2026.

## What changes when the display changes

An application receives an event and returns the data for a [template](../crates/sdk/README.md#choosing-a-template) plus any requests to the host. For example, the player supplies a queue, the current track and a playback position. The [player controls](../crates/ui/src/player/) decide how to show a timeline and when a drag counts as a seek. The host sends the resulting duration to the player. Both the full player and the notification panel use the same seek calculation.

- To change spacing, focus or pointer geometry, update the template in [UI](../crates/ui/README.md). Keep the action, record and session IDs stable.
- To change how text, images and controls are painted, update the renderer, the [page bindings](../crates/shell/src/session/page_state/bindings.rs) and any native content adapters. The [workspace](../crates/shell/src/workspace/) receives frames. A different frame format would also require changes to transport and composition.
- To change the rules for an operation, update the owning App and the service that checks the operation. The host verifies the source, target, revision and authority where applicable.

The [registry](../crates/shell/src/process_host/registry.rs) is the only production module that imports concrete applications. The 16 independent App manifests depend directly on `tundra-sdk` alone. The nine [core components](../crates/shell/src/components/) use direct calls inside Shell. All windows use the [same lifecycle](../crates/shell/src/app_host/lifecycle.rs). The List and Player templates read their SDK pages directly. Other templates attach [window-local page state](../crates/shell/src/session/page_state.rs) for navigation, native content and view conversion. A service request must match the registered capabilities and current authorization.

The [App shortcuts](../crates/sdk/src/help.rs) are resolved by the active template. The file toolbar displays the actions supplied by Explorer. The grid uses the same definitions for Launcher buttons and F1. Document search, management sorting and input clearing have shared key bindings. Tests cover switching search matches, clearing a form without clearing the list filter, wrapping an alarm field at midnight and ignoring a double click while log refresh disables Open.

The [layout for one frame](../crates/ui/src/screens/shell/geometry.rs) is shared by the renderer, input regions and overlays. Its geometry belongs to one window size and one page. Moving a dialog changes the measurement used by all three. The layout test draws a clock, checks the same allocation after painting its overlay and verifies that a resized frame measures it again. Separate tests exercise resized focus, disabled file commands, delayed management results and editor menus.

## Adding an application

For an existing list template, add `apps/<name>` with its Cargo manifest, README, English and Chinese resources, tests and an App implementing the [list contract](../crates/sdk/README.md#first-application). Expose `RESOURCES` and `create() -> tundra_sdk::Instance`. Cargo already includes `apps/*` in the workspace.

Link the crate from the [Shell manifest](../crates/shell/Cargo.toml). Add a single line to the [application catalog](../crates/shell/src/process_host/registry.rs). A minimal example for a new list named Probe is shown here.

```rust
"probe", app_probe, List => Probe, ALL;
```

Cargo updates the lockfile when the new dependency is built. The registry provides the launch ID, factory, language resources and availability. A local command and its shortcut travel with the list page. New native content or a new privilege requires an explicit implementation in the host. Keep any new drawing tests in UI and test business decisions directly in the App.

In the [disposable Linux check](template-migration.md), Probe handled `flip` locally. A click changed its counter from 0 to 1 and F5 advanced it to 2. F1 showed the same binding. Closing Probe returned to the original desktop process. A second Probe used the wizard contract with its own fields and actions. The current catalog has 16 independent applications and nine system components.

The permanent [Example App](../apps/example/README.md) exercises the SDK with sample inputs. Verify that it is absent from Launcher and the split chooser before enabling **Settings → Reset → Debug → Show Example App**. Check both input choices, F1 help, task cancellation and reopening. Disable the switch and confirm that the entry disappears again.

## Independent checks

```sh
bash scripts/check-sdk-dependency-boundary.sh
python3 -B scripts/check-localization.py
cargo test --locked -p tundra-sdk -p 'app-*'
cargo test --locked -p shell --lib -- components:: process_host::registry::
cargo test --locked -p ui
cargo test --locked -p shell --lib package_template_keeps_targets
cargo test --locked -p session-core -p document-engine -p file-service -p launch-service -p diagnostic-service -p update-service
cargo test --locked -p shell --features native-tests --test launch_workspaces --test workspace_services --test template_backend --test explorer_service --test domain_localization -- --test-threads=1
cargo test --locked --workspace --no-fail-fast
```

The dependency check covers production, test, build and platform-specific dependencies. It rejects the retired package, services that import Shell, UI or concrete Apps, and unexpected service dependencies in UI. It rejects direct terminal events, drawing types and other applications in the SDK or App source. UI source must obtain business labels from applications through the SDK. The language check compares message keys and argument names in both locales.

The [SDK text backend](../crates/shell/tests/template_backend.rs) and [Shell component tests](../crates/shell/tests/unit/component_templates.rs) exercise the catalog. It displays choices in a column or a reversed row, then checks the selected record, command or request. It uses duplicate titles for browser tabs and identical times for alarms. Management lists receive a second snapshot in a different order. Run the component tests with `cargo test --locked -p shell --lib components::template_tests`. Run the SDK backend with `cargo test --locked -p shell --test template_backend`, or compile it in Bash with only the SDK and App libraries. The latter assumes Cargo's default target directory.

```bash
cargo build --locked -p 'app-*' -p tundra-sdk
libs=(--extern tundra_sdk=target/debug/libtundra_sdk.rlib)
for dir in apps/*/Cargo.toml; do
    app=$(basename "$(dirname "$dir")")
    name="app_${app//-/_}"
    libs+=(--extern "$name=target/debug/lib$name.rlib")
done
rustc --test --edition 2024 -L dependency=target/debug/deps "${libs[@]}" crates/shell/tests/template_backend.rs -o target/template-test
target/template-test
```

The [package renderer test](../apps/packages/tests/headless.rs) draws the same record and detail data side by side or stacked. It changes the order of actions, checks that a disabled command is ignored, confirms the selected target and delivers simulated success, cancellation, failure and late results. The [Music tests](../apps/music/tests/player.rs) send playback snapshots and native paths without opening a terminal or audio device. [Host tests](../crates/shell/tests/unit/session/music.rs) cover release, cancelled drags, output changes and stale clicks. The [workspace tests](../crates/shell/tests/unit/session/workspace_close.rs) cover playback while minimized, single-instance routing, notification identity and close ordering.

## Application coverage

[The Linux terminal check](../scripts/tests/app-hosts.py) checks that Setup, Home, Launcher, Clock and Settings share Shell and that the remaining windows use isolated workers. It checks a control specific to each entry, closes the window and verifies that the original desktop is still running. It also opens and closes F1 help on Home, Launcher and 20 ordinary windows. Command Line keeps native keys. Setup has its own full-screen steps.

| Entries | Scope of checks across App, host and UI tests |
| --- | --- |
| [Setup](../crates/shell/src/components/setup/), [Home](../crates/shell/src/components/home/), [Launcher](../crates/shell/src/components/launcher/) | Save and retry, full-screen sizing, per-user ordering, shortcut changes, keyboard focus and return from an overlay |
| [Music](../apps/music/), [Packages](../apps/packages/) | Queue, device selection, transport controls, list and detail actions, sources, conflicts, review, cancellation and refresh |
| [Clock](../crates/shell/src/components/clock/), [Logs](../apps/logs/), [System Status](../apps/system-status/) | Reminder state, selection, filtering, report opening, dashboard drafts, alerts and refresh |
| [Settings](../crates/shell/src/components/settings/), [Browser](../crates/shell/src/components/browser/) | Preference registration, pending writes, typed browser requests, tab state, form privacy and engine availability |
| [Explorer](../crates/shell/src/components/explorer/), [Command Line](../apps/command-line/) | Picker outcomes, file tasks, clipboard, focus, native keys and process shutdown |
| [Editor](../crates/shell/src/components/editor/), [Script Editor](../crates/shell/src/components/script_editor/) | Revision-aware save, recovery, real Vim editing, document views, breakpoints and late script results |
| [Tasks](../apps/tasks/), [Services](../apps/services/), [Processes](../apps/processes/) | Source identity, cancellation, log targets, refresh and selected process identity |
| [Network](../apps/network/), [Disks](../apps/disks/), [Users](../apps/users/), [Firewall](../apps/firewall/) | Form fields, target selection, action availability, permissions and confirmation |
| [SSH](../apps/ssh/), [Backups](../apps/backups/), [Scheduled Tasks](../apps/scheduled-tasks/) | Account selection, configuration drafts, restore review, schedule conversion and preview |

```sh
python3 -B scripts/linux-shell-smoke.py target/release/tundra-shell
python3 -B scripts/tests/app-hosts.py target/release/tundra-shell
python3 -B scripts/tests/app-hosts.py target/release/tundra-shell --image-icons
python3 -B scripts/tests/workspace-pickers.py target/release/tundra-shell
python3 -B scripts/tests/workspace-isolation.py target/release/tundra-shell
python3 -B scripts/tests/workspace-splits.py target/release/tundra-shell
python3 -B scripts/tests/launcher-organize-smoke.py target/release/tundra-shell
python3 -B scripts/tests/ui-refresh-smoke.py target/release/tundra-shell --samples 8
python3 -B -m unittest discover -s scripts/tests -p test_workspace_performance.py
```

The earlier Linux terminal smoke test covered file permissions, native Vim, opening a command line in the chosen directory, search, status details, input priority and mouse release. The Launcher organizer check passed ten scenarios, including saved order, shortcut removal and built-in restrictions. The split check passed nine scenarios including a four-pane layout, minimum-size blocking, restoration and native Ctrl+W handling. The UI refresh check passed all 24 combinations of 108×20, 120×36 and 180×50, English and Chinese, true color and ANSI, full and reduced motion. This matrix exercises the workflows in the refresh script. The separate catalog pass uses 180×50 in English. The performance harness passed 29 tests.

The [picker check](../scripts/tests/workspace-pickers.py) verifies that Music and Editor keep the same window and worker when selecting files. The [isolation check](../scripts/tests/workspace-isolation.py) suspends the Editor worker while a large file is open and checks that Explorer, Home and Clock still respond.

## Linux Shell components on 26 December 2026

The [workspace benchmark](testing.md#workspace-performance-acceptance) ran against release builds of `b6638fda` and `7a237450`. Each used Rust 1.95.0, the locked dependencies, bundled Vim 9.2.1225 and its own revision of the script. The x86-64 container running Linux 6.18.64 had a four-CPU quota, 16 GiB of memory and Python 3.12.14. Both runs used a truecolor PTY, full motion and normal logging.

Each run captured 1,670 timings across 11 PTY sessions. The frame numbers, byte offsets and timestamps matched the raw streams. Replaying the raw PTY bytes reproduced the first matching frame for each recorded content signature. No capture failed or queried automation during timing. The endpoint is the first complete output with the expected content. Restores measure when content becomes visible. The script checks the active window, viewport and process after capture. These times exclude physical screen presentation.

The baseline met 20 of 22 P95 targets. The new build met 22 of 22. The targets are 100 ms for opening and 50 ms for restoring and interacting. Each pair below gives baseline → new in milliseconds.

### Opening and restoring windows

At 120 × 36 each row covers 50 new views in its own Shell session. The first opening is one observation. Repeats cover the next 49 openings. Launcher has no taskbar entry to restore. The benchmark verified 150 openings inside Shell and 150 new worker processes, compared with 300 workers on the baseline.

| Entry | New owner | First | Repeat P95 | All 50 P50 | All 50 P95 | 50 restores P95 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Launcher | Shell | 53.204 → 97.663 | 81.861 → 11.017 | 32.055 → 7.692 | 81.861 → 16.030 | — |
| Settings | Shell | 48.173 → 7.070 | 159.352 → 12.872 | 33.409 → 6.210 | 159.352 → 12.872 | 4.915 → 2.687 |
| Explorer | Worker | 50.065 → 47.645 | 132.274 → 87.847 | 33.038 → 34.024 | 132.274 → 87.847 | 4.060 → 3.803 |
| Clock | Shell | 25.770 → 5.579 | 76.905 → 8.239 | 27.642 → 4.765 | 76.905 → 8.239 | 1.912 → 2.926 |
| Editor | Worker | 81.543 → 79.086 | 57.904 → 60.091 | 35.608 → 31.823 | 60.965 → 69.726 | 5.231 → 2.519 |
| SystemStatus | Worker | 118.812 → 38.676 | 55.197 → 64.010 | 32.775 → 32.328 | 66.891 → 64.010 | 4.855 → 2.776 |

Individual samples over budget are included. The counts changed from 11 to 3 for openings, 1 to 0 for restores and 1 to 0 for interactions.

The first Launcher opening in the new build took 97.663 ms, compared with 53.204 ms on the baseline. The next 49 openings had a much lower P95. Each run includes just one first opening per entry, so it cannot establish a change in cold-start performance. Editor P95 rose from 60.965 to 69.726 ms even as the median fell.

### Repeat measurements

The builds ran on the same host with the same CPU and memory limits. The number of process records increased during the native integration tests, mainly because exited children were still listed by the container. To check the effect of the environment, the original binary and its script ran again between the guardian wake change and the final build. All measurements remain separate.

| Run | Processes / defunct | P95 targets met | Launcher | Settings | Explorer | Clock | Editor | System Status |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline | 52 / 28 | 20 / 22 | 81.861 | 159.352 | 132.274 | 76.905 | 60.965 | 66.891 |
| Initial refactor | 233 / 194 | 22 / 22 | 31.181 | 10.419 | 76.261 | 7.526 | 63.134 | 82.599 |
| Guardian wake change | 416 / 381 | 21 / 22 | 16.337 | 13.444 | 189.108 | 6.278 | 78.743 | 68.446 |
| Baseline repeated | 407 / 382 | 22 / 22 | 75.487 | 70.804 | 55.339 | 61.508 | 65.482 | 56.596 |
| Browser picker fix | 494 / 437 | 22 / 22 | 12.365 | 15.929 | 66.811 | 8.388 | 66.839 | 70.415 |
| Final | 497 / 467 | 22 / 22 | 16.030 | 12.872 | 87.847 | 8.239 | 69.726 | 64.010 |

Each startup value is P95 in milliseconds over 50 openings. Process counts come from the preflight snapshot and include the test runner. The last column measures the System Status view, which reads process information.

In the guardian wake build `ad5dd04e`, four Explorer opens exceeded 100 ms. For three, the guardian waited 94–120 ms for worker readiness while the first draw took at most 6 ms. The timings alone cannot establish the cause. The next build used the code at `6fea2a88` for listener recovery and cancellation of a Browser close. Its embedded build ID was `e0162f4a` with additional documentation edits. The next change `f9484404` simplified the calls to the settings and editor functions. The final build `7a237450` also includes the clock fixes described below. These changes did not target Explorer startup.

A separate comparison of `b6638fda` and `6fea2a88` kept both desktops open and alternated which build opened Explorer first in each of 50 pairs. Each opening had a fresh worker. The window closed without a minimize or restore step. These samples stay separate from the full runs.

| Explorer, 50 alternating pairs | P50 | P95 | Maximum | Over 100 ms |
| --- | ---: | ---: | ---: | ---: |
| Baseline | 35.882 | 76.020 | 120.546 | 1 |
| `6fea2a88` | 34.969 | 62.480 | 76.905 | 0 |

The new build opened Explorer faster in 27 of 50 pairs. The two medians were within one millisecond of each other.

### Interactions and child terminals

Each cell is the P95 of 100 actions in the named layout.

| Explorer layout | Text input | Click | Keyboard focus | Pane focus |
| --- | ---: | ---: | ---: | ---: |
| 1 pane, 120 × 36 | 5.113 → 6.669 | 5.727 → 4.865 | 5.071 → 4.373 | — |
| 2 panes, 217 × 39 | 8.212 → 5.276 | 7.207 → 5.788 | 5.947 → 5.516 | 3.577 → 2.754 |
| 4 panes, 217 × 39 | 5.180 → 5.424 | 6.151 → 6.574 | 6.143 → 4.923 | 2.114 → 2.834 |

Child-terminal readiness was measured separately, ten samples per program. Command Line P95 was 288.981 → 96.785 ms and Vim P95 was 51.274 → 42.455 ms.

With only ten samples the P95 is the slowest observation. To check the Command Line result, separate runs on `b6638fda` and `6fea2a88` measured 50 launches per program and build. The original ten observations remain separate.

| Child program | 50 samples P50 | 50 samples P95 |
| --- | ---: | ---: |
| Command Line | 133.853 → 67.004 | 299.686 → 104.062 |
| Vim | 23.419 → 24.648 | 29.896 → 39.738 |

In the 50-sample run Vim took longer at P95. A separate check alternated `b6638fda` and `f9484404` across 50 pairs, each starting from an open Editor. The median time to the first native Vim buffer was 23.062 → 25.174 ms and P95 was 32.531 → 34.592 ms. The newer build was faster in 22 pairs.

### Command Line startup investigation

The intermediate build `a6bd5853` met 22 of 22 targets, but its Command Line prompt took 403.573 ms at P95 in the ten-sample run. In the separate 50-sample run the median was 198.688 ms and P95 was 320.759 ms. The prompt is measured separately from the 22 workspace targets.

To check whether run order explained this delay, three additional comparisons each kept a baseline desktop and a candidate desktop open. Each pair alternated which desktop went first. These measurements use 50 launches per build in each comparison and stay separate from the table above.

| Command Line comparison | Baseline P50 → candidate P50 | Baseline P95 → candidate P95 | Candidate faster in 50 pairs |
| --- | ---: | ---: | ---: |
| `a6bd5853` | 128.305 → 225.161 | 269.538 → 307.245 | 12 |
| `ad5dd04e` | 166.396 → 68.936 | 293.095 → 127.105 | 43 |
| `6fea2a88` | 123.223 → 66.109 | 282.381 → 97.293 | 47 |

The delay occurred after the child process started. The Linux guardian checked for child registrations when another event woke it or a progress timer expired. Moving Launcher into Shell removed one source of such events. The guardian now wakes on the registration socket itself. A test reproduced the missed wake with an idle guardian and passed after the change. The worker ownership and process descriptor checks stay in place. A second regression test temporarily exhausted the guardian’s file descriptors. After restoring its original limit, the test could open Command Line in the same desktop.

### Final build in alternating order

In the final full run two Explorer openings took over 100 ms. In the slowest opening (233 ms), waiting for the worker to become ready took 163 ms and the first draw took 4 ms. In the other opening (116 ms), session initialization took 49 ms. The third opening over budget was System Status (154 ms). These timings describe parts of the startup path and do not explain all of its variation.

Three further comparisons alternated the baseline and `7a237450` for 50 pairs each. For Explorer the test opened a new worker and closed the window after validation. The Vim test started in an open Editor. The Command Line test waited for the prompt. Each column gives baseline → final in milliseconds, except for the last column, which counts pairs.

| Operation | P50 | P95 | Maximum | Final faster in 50 pairs |
| --- | ---: | ---: | ---: | ---: |
| Open Explorer | 34.230 → 31.290 | 63.096 → 57.820 | 71.615 → 59.042 | 26 |
| Start Vim | 23.871 → 23.488 | 29.295 → 28.215 | 35.472 → 33.273 | 29 |
| Show Command Line prompt | 136.185 → 65.024 | 295.560 → 81.990 | 309.815 → 89.236 | 46 |

Explorer opened faster on the final build in 26 pairs. Neither build exceeded 100 ms in this comparison. The longer openings in the full run still matter. The measurements support a clear startup improvement for the three local views, with no consistent speedup established for Explorer or Vim.

### Languages, terminal sizes and motion

The [UI check](../scripts/tests/ui-refresh-smoke.py) on `7a237450` completed 24 cases covering 108 × 20, 120 × 36 and 180 × 50, English and Simplified Chinese, ANSI and truecolor, full and reduced motion. Each case used 50 Launcher search inputs. Across the eight 120 × 36 cases the P95 time to echo the marker was 2.695–20.910 ms.

The highest echo P95 was in Simplified Chinese at 120 × 36 with truecolor and full motion. The slowest of all 1,200 inputs took 25.360 ms. These figures measure terminal output separately from the internal drawing times below.

### Drawing and isolation

A separate instrumented release build of `6fea2a88` measured internal frame times at 120 × 36 with full motion, using 120 insert and Backspace pairs per view after focus settled. Each cell gives frame count and P95 in milliseconds. View paint measures the page renderer. Shell composition measures the compositor call. The Shell draw interval includes composition, frame preparation and terminal output. The stages overlap and should be read separately.

| View | View paint | Shell composition | Shell draw |
| --- | ---: | ---: | ---: |
| Launcher | 240 / 1.467 | 479 / 0.942 | 479 / 1.222 |
| Explorer | 240 / 1.355 | 480 / 1.088 | 480 / 1.502 |
| Music file picker | 240 / 0.924 | 480 / 1.004 | 480 / 1.252 |

The Shell draw P95 target was 6.94 ms. All three scenes met it.

Release checks on `6fea2a88` covered 90 alternating Launcher, Settings and Clock openings without an application worker or a Shell restart. The release terminal returned to the original set of processes after Ctrl+C followed by exit and after two confirmed stops with a command running. Suspending Editor with a roughly 18 MiB text file open left Explorer, Home and Clock usable. Forcing a suspended Editor to close left the original Settings pane interactive. Closing an independent Explorer window kept the pending Music selection in its original worker. Music queued a two-file selection in display order. Adding a directory appended only its two playable files. Changing the language in Settings updated both Music and its open picker. With a temporary PulseAudio virtual output, silent playback advanced during file selection and while Music was minimized.

A host regression test confirmed that cancelling a Browser close during a download leaves the pending upload and selected path intact. All 17 browser checks passed with Brave 1.101.68 installed in a temporary directory using the project’s signature check and sandboxed renderer probe. In a separate release PTY test, cancelling an upload returned to the same tab. After a second selection, a local page read the contents of a file with a Chinese name. Both actions kept the Browser worker and window ID. A second local page kept an approved download open during the upload. Cancelling a window close had dropped the picker on `ad5dd04e`. With the fix, the same tab received the selected file and the download completed byte for byte. The full-screen double-click case passed in Brave and timed out in system Chromium 156 on both the baseline and the intermediate build.

### Shared reminders

Closing Clock immediately after creating a six-second countdown exposed a startup delay. With the forecast request pending, the reminder appeared after 9.911 seconds on `f9484404`. The initial system clock snapshot was marked as waiting for synchronization, and the desktop delayed a new countdown as if it had been restored from a previous login.

System time is now available in the initial snapshot. SessionServices identifies reminders changed in this login, so they can run while network time is still pending. Older reminders still wait for the first time source result. On `7a237450` the modal appeared after 6.027 seconds with system time and 6.027 seconds with an unavailable local time endpoint. Reopening Clock showed no duplicate timer. A separate run repeated the inputs on a fresh desktop with automation disabled. The terminal displayed the reminder after 6.033 seconds without further input.

### Test coverage and limits

On `7a237450`, 14 release PTY checks passed, including the window ownership, picker, split, forced close, large document and Vim workflows. Separate checks repeated the Music queue and the combined Browser upload and download. Eight integration suites passed all 147 tests. A focused native run passed 517 tests and skipped three. Those three passed with a verified browser, bundled Vim and the image timing setup. These runs overlap the workspace tests.

Linux workspace runs on `6fea2a88` and `7a237450` each covered 179 test targets. Each reported 3,623 passes, four failures and 128 ignored tests. Two file permission checks passed with ordinary filesystem permissions, and the calendar check passed with a temporary systemd runtime directory. This kernel lacks the procfs child listing used by the remaining process-tree test. The same test also failed on the baseline. A networkless QEMU guest running Debian Linux 6.12.117 with `CONFIG_PROC_CHILDREN=y` ran the same test executable, verified by SHA-256. The process-tree test and the sibling isolation check both passed there. All four initial failures passed in targeted reruns. The checks did not cover physical touch or audio devices, Windows or macOS.

## Historical workspace results

The service split in `6557af5d` was tested with a locked workspace build. Separate runs checked the Apps alone, the six shared libraries together and the selected native targets above. These overlap the workspace tests.

| Platform | Workspace passed | Failed | Ignored | Apps alone | Six libraries | Selected native targets |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Windows | 2,964 | 0 | 65 | 154 | 322 | 51 |
| Linux on WSL | 3,375 | 0 | 128 | 155 | 344 | 52 |

The additional Linux test uses a Unix socket to check shared state and stale writes. The standalone Linux text backend linked only the Apps and SDK and passed eight checks. All 365 Rust files touched by this round passed the targeted format check. Linux repeated the 24-entry AppHost run, nine split scenarios, ten Launcher scenarios and all 24 size, language, color and motion combinations with a debug build.

### Image icons

The Linux test supplies a Kitty graphics response and uses a temporary profile. On `49c6d909`, selecting image icons left Home without image data. The AppHost now prepares pixels for the current view and Shell sends them to the terminal. The test checks Setup, Home, Launcher icons and Launcher details separately. The AppHost unit test also checks ASCII selection and unsupported graphics. This verifies transmitted data with simulated terminal capabilities. Physical terminal rendering was not inspected.

### Earlier validation before the service split

| Platform | Workspace tests passed | Failed | Ignored | Selected native host tests passed |
| --- | ---: | ---: | ---: | ---: |
| Windows | 2,930 | 0 | 65 | 179 |
| Linux on WSL | 3,341 | 0 | 128 | 182 |

The locked workspace runs include the eight text backend checks and the regression tests for launching a command immediately after saving, preserving a single-file rename and reporting an empty clipboard. The separate Linux run linked only the SDK and App libraries. Native checks overlap the workspace tests and have one additional ignored case per run. They include routing, requests, clock updates, help and window shutdown. With Vim 9.2.1225, three native Vim checks passed on each platform, plus the Linux terminal cache check. Under load, the Windows command completion test intermittently received no spelling suggestion. The search stops after 2 ms. The latest four-thread run had 2,929 passing tests, one failure on this check and 65 ignored tests. A parallel Linux native Vim startup also timed out once. The repeat runs with lower concurrency passed. The final Linux run used four test threads. The Windows rerun used two with the same test executables and no changes to the deadline. An earlier overlapping Windows build replaced several test executables during the run. The table uses the complete rerun.

Two additional Windows audio cases passed using the installed FFmpeg and a native output device. One verified decoding MP3, WAV, FLAC, Ogg Vorbis, M4A and AAC. The other played silent samples, switched output and closed the worker.

All 384 changed Rust source files passed `rustfmt --edition 2024 --config skip_children=true --check`. Repository-wide `cargo fmt --all -- --check` still reports formatting differences under the unchanged `third_party/lsh` tree.

## Historical release measurements

Use the [performance commands and endpoint definitions](testing.md#workspace-performance-acceptance). The baseline was `f3928c78`. The revised executable used the source in `8cdc48a6`, including the AppHost migration, configuration lookup, shared commands, layout, background tasks and idle-frame fixes. The two builds used the same Release profile, pinned Vim 9.2.1225, true color and full motion. Each startup series measures 50 independent processes. The first visible content includes scheduling, process creation, the host, the compositor and writing the complete terminal frame. First draw measures only AppHost drawing. Restoration checks the original process. Launcher used to run inside Shell and now exits when dismissed, so it has no comparable baseline process or restore time.

Times are in milliseconds. P95 is the 95th percentile. Up to five percent of observations may take longer.

Each cell gives the baseline and revised result in that order. The first column records the single first opening. The repeat column uses the remaining 49 new processes. Restore uses 50 observations for each supported application. The reported draw measurements include additional starts from interaction and child-process scenarios. The final draw counts are shown in parentheses. The test used WSL2 on x86-64, kernel 6.18.33.1, Python 3.12.3 and xterm-256color.

| Application | First | Repeat P95 | All 50 P95 | Restore P95 | First draw P95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Launcher | — / 22.86 | — / 24.52 | — / 24.52 | — | — / 1.05 (170) |
| Settings | 24.76 / 27.54 | 37.33 / 23.62 | 37.33 / 23.66 | 1.84 / 1.69 | 0.69 / 0.71 (50) |
| Explorer | 24.89 / 27.94 | 33.62 / 23.93 | 33.62 / 23.98 | 2.22 / 2.18 | 0.92 / 1.13 (57) |
| Clock | 21.45 / 21.97 | 57.22 / 25.34 | 57.22 / 25.34 | 1.51 / 1.66 | 0.67 / 0.61 (50) |
| Editor | 41.71 / 25.78 | 28.34 / 25.59 | 31.60 / 25.71 | 1.39 / 1.84 | 0.64 / 0.86 (60) |
| System Status | 27.54 / 40.57 | 27.66 / 26.85 | 27.66 / 27.00 | 1.98 / 1.67 | 0.93 / 0.99 (50) |

Each interaction series contains 100 valid actions. Typing and keyboard focus use the Explorer search field. The single window measures 120×36, with 217×39 for two and four panes.

| Windows | Typing | Click | Keyboard focus | Pane focus |
| --- | ---: | ---: | ---: | ---: |
| One | 3.55 / 3.65 | 3.26 / 3.26 | 2.91 / 2.91 | — |
| Two | 4.10 / 4.19 | 3.74 / 3.65 | 3.35 / 3.54 | 2.19 / 2.28 |
| Four | 3.72 / 3.69 | 3.94 / 3.45 | 3.65 / 3.59 | 2.19 / 1.96 |

Both runs passed every budget. The baseline had 21 checks and the revised run had 22. The largest increase in the interaction table was 0.19 ms for two-pane keyboard focus. The first System Status opening took 13.03 ms longer. Its P95 across 50 openings improved by 0.66 ms. The revised build stayed below 50 ms for each input series, 100 ms for the first business frame and 6.94 ms for drawing. The child processes have separate readiness endpoints. The first usable Command Line prompt took 282.76 / 259.28 ms and the first native Vim buffer took 49.03 / 64.86 ms, with ten samples each.

One additional isolated run clicked Packages on the desktop and observed the first `dpkg-query` child under Linux /proc. It appeared after 25.86 ms on the baseline and 27.08 ms on the revised build. These are single observations. Over three idle seconds after the query, the baseline emitted 492 bytes in 12 Shell frames. The revised build emitted zero bytes and zero frames. Neither Packages process presented an idle frame.

An intermediate build had a 117.91 ms Launcher startup P95 and a separate debug run showed 433 Shell updates in three idle seconds. The host now finishes the overlay transition when the desktop is delivered by a separate process and skips drawing for unchanged background updates.

## Historical raw records

The archive `app-shell-performance.tar.gz` is stored outside the repository. Compare the [performance script](../scripts/tests/workspace-performance.py) outputs in `bench-before` and `bench-accept`. Each includes a report, sample rows and the recorded terminal streams and frame timing. `bench-after`, `bench-final` and `bench-last` are earlier iterations. The last package observation is in `query-close`. The host, split and refresh checks are in `hosts-close.log`, `splits-close.log` and `ui-close.json`. `probe-host.log` records the temporary application check.

## Limits of the 17 December run

No macOS or physical touchscreen run was performed. The Browser terminal check used the engine installation screen. Tests used simulated service responses for destructive and privileged operations. They did not install packages, change accounts, apply firewall rules or restore a backup. The text tests cover representative controls, with the detailed side-by-side and stacked comparison on the list template. A second complete production renderer has not been implemented.

# App and Shell validation

Run from the repository root using temporary configuration, data and cache directories. The [template migration record](template-migration.md) lists all 24 entries, two additional application experiments and the comparison with unchanged application sources. The [24 December Linux report](performance-linux-2026-12-24.md) records release latency and first-frame measurements. The historical workspace and release measurements below are from 17 December 2026 on Windows and Linux in WSL.

## What changes when the display changes

An application receives an event and returns the data for a [template](../crates/sdk/README.md#choosing-a-template) plus any requests to the host. For example, the player supplies a queue, the current track and a playback position. The [player controls](../crates/ui/src/player/) decide how to show a timeline and when a drag counts as a seek. The host sends the resulting duration to the player. Both the full player and the notification panel use the same seek calculation.

- To change spacing, focus or pointer geometry, update the template in [UI](../crates/ui/README.md). Keep the action, record and session IDs stable.
- To change how text, images and controls are painted, update the renderer, the [page bindings](../crates/shell/src/session/page_state/bindings.rs) and any native content adapters. The [workspace](../crates/shell/src/workspace/) receives frames. A different frame format would also require changes to transport and composition.
- To change the rules for an operation, update the owning App and the service that checks the operation. The host verifies the source, target, revision and authority where applicable.

The [registry](../crates/shell/src/process_host/registry.rs) is the only production module that imports concrete applications. The 15 independent App manifests depend directly on `tundra-sdk` alone. The nine [core components](../crates/shell/src/components/) use direct calls inside Shell. All windows use the [same lifecycle](../crates/shell/src/app_host/lifecycle.rs). The List and Player templates read their SDK pages directly. Other templates attach [window-local page state](../crates/shell/src/session/page_state.rs) for navigation, native content and view conversion. A service request must match the registered capabilities and current authorization.

The [App shortcuts](../crates/sdk/src/help.rs) are resolved by the active template. The file toolbar displays the actions supplied by Explorer. The grid uses the same definitions for Launcher buttons and F1. Document search, management sorting and input clearing have shared key bindings. Tests cover switching search matches, clearing a form without clearing the list filter, wrapping an alarm field at midnight and ignoring a double click while log refresh disables Open.

The [layout for one frame](../crates/ui/src/screens/shell/geometry.rs) is shared by the renderer, input regions and overlays. Its geometry belongs to one window size and one page. Moving a dialog changes the measurement used by all three. The layout test draws a clock, checks the same allocation after painting its overlay and verifies that a resized frame measures it again. Separate tests exercise resized focus, disabled file commands, delayed management results and editor menus.

## Adding an application

For an existing list template, add `apps/<name>` with its Cargo manifest, README, English and Chinese resources, tests and an App implementing the [list contract](../crates/sdk/README.md#first-application). Expose `RESOURCES` and `create() -> tundra_sdk::Instance`. Cargo already includes `apps/*` in the workspace.

Link the crate from the [Shell manifest](../crates/shell/Cargo.toml). Add a single line to the [application catalog](../crates/shell/src/process_host/registry.rs). A minimal example for a new list named Probe is shown here.

```rust
"probe", app_probe, List => Probe, ALL;
```

Cargo updates the lockfile when the new dependency is built. The registry provides the launch ID, factory, language resources and availability. A local command and its shortcut travel with the list page. New native content or a new privilege requires an explicit implementation in the host. Keep any new drawing tests in UI and test business decisions directly in the App.

In the [disposable Linux check](template-migration.md), Probe handled `flip` locally. A click changed its counter from 0 to 1 and F5 advanced it to 2. F1 showed the same binding. Closing Probe returned to the original desktop process. A second Probe used the wizard contract with its own fields and actions. The current catalog has 15 independent applications and nine system components.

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

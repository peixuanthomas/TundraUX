# Testing guide

Run commands from the repository root. Use a feature's test target while editing, then run the default workspace suite before sharing the change.

| When | Command | Coverage |
| --- | --- | --- |
| Editing one workflow | `cargo test --locked -p ui --test components form_dialog::` | The form dialog module in one test executable. Other examples appear below. |
| Routine workspace check | `cargo test --workspace --locked` | Unit and integration tests for workflows, data safety and permission decisions. Uses fixtures for external services and authorization. |
| Testing native integration | `cargo test --locked -p shell --features native-tests` | Adds Shell's real local connections, services worker and child-terminal tests on the current OS. The CLI, platform, terminal-runtime, script-runtime, vim-runtime and watchdog crates also define this feature. |

Choose the native crate that changed. Local sockets or named pipes, PTYs and child-process supervision must be available. The Linux Bash suite needs Bash 5.2 or newer. Tests for root, real package managers, a bundled Vim, or private systemd remain individually selectable with the commands for those fixtures. On macOS, permission tests use fixtures. Workspace launches use a temporary `HOME` with an empty `.Trash` so the suite needs no Full Disk Access. The native system Trash round trip runs on Linux and Windows.

| Change | Checks to start with |
| --- | --- |
| Domain behavior or shared types | [Targeted crate tests](#targeted-tests), then workspace tests when behavior crosses crates |
| Layout, input, or window composition | [Compact UI and motion acceptance](#compact-ui-and-motion-acceptance) and the relevant keyboard, pointer, or touch workflow |
| Process cleanup, native management, or terminal I/O | [Unix command line and watchdog](#unix-command-line-and-watchdog) or [Linux PTY and system operations](#linux-pty-and-system-operations) |
| Vim, embedded Command Line, or script debugging | [Real Vim regression tests](#real-vim-regression-tests) and [child-terminal checks](#child-terminals-scripts-and-launcher) |
| Music, Browser, file pickers or the optional Chromium engine | [Music and Browser](#music-and-browser) |
| Documentation only | Verify links and heading anchors, confirm command examples and paths against source, and run `git diff --check` |

## Routine checks

```sh
cargo fmt --check
cargo check --workspace --locked
cargo test --workspace --locked
cargo build --locked -p shell -p weathr
python3 scripts/check-localization.py
bash scripts/check-weathr-dependency-boundary.sh
```

The fixed test suite makes no HTTP requests and starts no HTTP test servers. Add `--offline` when dependencies are cached; add `-- --test-threads=1` when investigating concurrency issues.

When resources are limited, use:

```sh
CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 cargo test --workspace --locked
```

Set `CARGO_PROFILE_TEST_DEBUG=0` if test artifacts take too much disk space.

## Targeted tests

```sh
cargo test --locked -p 'app-*' -p tundra-sdk
cargo test --locked -p document-engine -p file-service -p launch-service
cargo test --locked -p session-core -p update-service -p diagnostic-service
cargo test --locked -p shell --test explorer_service --test domain_localization
cargo test --locked -p ui
cargo test --locked -p shell
cargo test --locked -p storage
cargo test --locked -p identity
cargo test --locked -p platform
cargo test --locked -p system-services --no-default-features
cargo test --locked -p system-services --features runtime
```

The minimum supported version is Rust 1.95. After changing the toolchain or dependencies, check that minimum version:

```sh
rustup toolchain install 1.95.0 --profile minimal
cargo +1.95.0 check --workspace --all-targets --all-features --locked
cargo +1.95.0 test --workspace --locked
```

CI configuration is in [cross-platform.yml](../.github/workflows/cross-platform.yml) and [linux.yml](../.github/workflows/linux.yml). The [Vim engine workflow](../.github/workflows/vim-engine-release.yml) checks bundled Vim packaging. Run Linux-related checks in WSL or native Linux, and Windows and macOS checks on their own platforms.

## Music and Browser

The default suite exercises the queue, shared picker, upload filters, archive integrity, rollback, file delivery and UI without a live browser or audio output. The UI tests use both languages, true color and ANSI at 108 × 20, 120 × 36 and 180 × 50.

```sh
cargo test --locked -p app-music -p app-packages
cargo test --locked -p audio-runtime -p browser-runtime
cargo test --locked -p update-service --lib browser::
cargo test --locked -p ui --test music --test browser
cargo test --locked -p shell --lib browser
cargo test --locked -p shell --lib music
```

These additional checks are opt-in. Use an ordinary user account with an available output device, FFmpeg on PATH, and permission to run a sandboxed browser and a loopback HTTP listener. The native audio test uses silent samples. The installer test downloads the official stable release to a temporary directory, checks its signature, tests startup and recovery, then uninstalls it. It does not keep an engine for the subsequent tests.

```sh
cargo test --locked -p audio-runtime -- --ignored --test-threads=1
cargo test --locked -p update-service --lib live_stable_install_probe_and_uninstall -- --ignored
TUNDRA_TEST_CHROMIUM="/path/to/verified/executable" cargo test --locked -p browser-runtime -- --ignored --test-threads=1
TUNDRA_TEST_BROWSER_ENGINE="/path/to/browser-engine" cargo test --locked -p shell --lib managed_engine_uses_private_profile_and_pauses_graphics_when_hidden -- --ignored
```

Use an engine installed by UX. The engine directory has a `versions.json` pointer. Inside its active subdirectory the executable is `Brave Browser.app/Contents/MacOS/Brave Browser`, `brave` or `brave.exe`, depending on the platform. The native tests cover JavaScript, cookies, Chinese text, private profiles, tabs, changing fields, dialogs, multiple files, cropping, zoom, background capture and process shutdown.

The [macOS end-to-end test](../scripts/tests/daily-apps.py) creates a random `--user` account inside a temporary home with an empty `.Trash` and enables automation only for that account. It copies the verified engine, generates silent audio and serves a disposable local page. Normal browser update checks may consult Brave release metadata. The script checks bookmarks and history, then leaves a live form in one tab and opens a long article in another. It drags across four Chinese characters, copies them into a web note, scrolls by mouse and keyboard, and finds a phrase below the viewport. Back in the first tab it checks a Chinese search, a filename collision, a read-only DOCX preview, upload cancellation and confirmation, password masking, background music and playback of a downloaded WAV in the original player. It verifies terminal restoration on exit. It removes the test account, profile, logs and files after the run.

```sh
cargo build --locked --release -p shell --bin tundra-shell
TUNDRA_TEST_BROWSER_ENGINE="/absolute/path/to/browser-engine"
python3 scripts/tests/daily-apps.py target/release/tundra-shell "$TUNDRA_TEST_BROWSER_ENGINE" --size 108x20 --language zh-CN --protocol text --ansi --measure
python3 scripts/tests/daily-apps.py target/release/tundra-shell "$TUNDRA_TEST_BROWSER_ENGINE" --size 120x36 --language zh-CN --protocol kitty --measure
python3 scripts/tests/daily-apps.py target/release/tundra-shell "$TUNDRA_TEST_BROWSER_ENGINE" --size 120x36 --protocol iterm2 --ansi --measure
python3 scripts/tests/daily-apps.py target/release/tundra-shell "$TUNDRA_TEST_BROWSER_ENGINE" --size 180x50 --protocol sixel --measure
```

For these four commands set `TUNDRA_TEST_BROWSER_ENGINE` in your shell to the absolute verified engine directory. The PTY checks the emitted color codes, the negotiated image protocol, the page response to a click and the exit of all observed UX processes. The 180 × 50 case also exercises a top/bottom split. Also check physical terminals, speakers, hot-unplug and touch hardware on each release platform.

The script reports diagnostic workspace traces. **frame-presented** measures accepted frame to terminal presentation and reports terminal output time separately. **input-presented** measures dispatched input until the originating pane presents a frame with that serial, which can include time spent with a picker covering the page. The summary counts inputs acknowledged after a newer serial from another window and retains them in the totals. These values include trace overhead and cannot certify the separate drawing and PTY budgets below. **--measure** adds three-second samples of the process tree, including Chromium descendants. CPU is per logical core and excludes exited processes. Summed RSS counts shared mappings in each process. The updating fixture changes its heading four times per second.

See the [macOS measurements](daily-apps.md#macos-验证记录). Before system integration, follow the [Ubuntu QEMU handoff](daily-apps.md#ubuntu-qemu-分支接入清单). On Windows x86-64 verify inherited private pipes, sandbox startup, Unicode save paths, audio device changes and job cleanup. On Linux x86-64 verify operation without a sound server, then repeat with working audio, the renderer sandbox and foot.

## Unix command line and watchdog

Build Shell, then run the real-terminal checks on macOS or Linux.

```sh
cargo build --locked -p shell
python3 scripts/tests/command-line-input.py target/debug/tundra-shell
python3 scripts/tests/shell-watchdog.py target/debug/tundra-shell
python3 scripts/tests/workspace-splits.py target/debug/tundra-shell
```

The workspace split test opens a pair at 108×20, checks three equal columns at 146×48 and 146×20, and builds a T and a 2×2 grid at 108×39. It drags window titles to swap the outer columns and to exchange a short pane with a full-height pane in the T layout. At 180×50 it moves the top divider, checks the bottom row stays fixed, snaps back from one cell away and resizes only the left column. It checks focus, cancellation, disabled actions, resize recovery, full screen, minimized-window reuse and native terminal Ctrl+W.

On Linux, the embedded command test checks `HOME` against the launching account's home directory, which Shell resolves at startup. On macOS, these scripts give their child processes a temporary home with a readable `.Trash`. Shell uses this directory for its startup check.

## Linux PTY and system operations

Build Shell, CLI, and Vim before running real-terminal checks:

```sh
cargo build --locked -p shell
python3 scripts/build-vim.py --output target/debug/vim
python3 scripts/linux-shell-smoke.py target/debug/tundra-shell
TUNDRA_PTY_CHECK_CRASH=1 python3 scripts/linux-shell-smoke.py target/debug/tundra-shell
python3 scripts/tests/shell-control.py target/debug/tundra-shell
python3 scripts/tests/ui-script-smoke.py target/debug/tundra-shell
```

The Python UI script test drives Shell, compares the mouse bytes a child terminal receives from ID and coordinate clicks, and selects and edits two real Vim splits.

These scripts use isolated XDG directories and real PTYs to check initial setup, file workflows, mouse and keyboard input, Command Line, external UI control, crash reports, and terminal restoration. `TUNDRA_PTY_MOUSE_EVENT_COUNT` adjusts the number of events in the mouse-event flood test.

Readiness and global-button targeting use automation snapshots and control IDs. Page assertions use business content and painted screens, so decorative frames or bar coordinates can change without altering the workflow contract.

Home application entries and the OS settings entry use current controls and page identity. The unsupported-systemd check verifies the actual PID 1 process and D-Bus requirement through F4, rejects authorization as a remedy, and returns through Settings to Home. Status details must open on release and close back onto the same page.

Network opens the management template. Packages opens the list and detail template. Logs uses its own query and report bindings. More actions uses the current control rectangle and actual menu state for press, drag-out, and release checks. After malformed input, the test uses Home, Right, and Enter to open Launcher, then searches for System Status and opens it.

The resize workflow first checks the imported document in Vim's native viewport, its Insert indicator, Esc, undo, and return to the standard editor without saving. Permission drafts check Space toggling, Enter advancing to the next field, and cancellation without applying filesystem changes.

On Linux and Windows the native Trash round-trip test creates temporary items:

```sh
cargo test --locked -p platform --features native-tests --test native_trash_smoke -- --ignored --nocapture
```

Isolated service and scheduled-task tests use private systemd, D-Bus, mount, PID, network, and cgroup environments:

```sh
scripts/tests/isolated-systemd.sh /absolute/path/to/platform-test-binary ORIGINAL_USER_UID selection
```

Run root-startup checks only in disposable Linux test environments:

```sh
sudo python3 scripts/tests/linux-root-startup.py target/debug/tundra-shell
sudo python3 scripts/linux-shell-smoke.py target/debug/tundra-shell
```

Package queries use fixed fixtures and read-only smoke tests. Do not run destructive installation, removal, or system-upgrade tests on the development host; verify real writes in an isolated environment.

## Compact UI and motion acceptance

Use [App and Shell validation](app-host-validation.md) to exercise the SDK contracts, and the [template comparison](template-migration.md) to check the production UI. Run `cargo test --locked -p shell --lib package_template_keeps_targets` for both language packs, three input methods and six viewport sizes including 46×16 and 46×44. The test uses two same-name packages and changes authorization before confirmation. No native package operation runs. Use a separate `CARGO_TARGET_DIR` for each source tree so the build cannot reuse embedded asset paths from another checkout.

Run the semantic matrix on Linux after building Shell.

```sh
python3 scripts/tests/ui-refresh-smoke.py target/debug/tundra-shell
python3 scripts/tests/app-hosts.py target/debug/tundra-shell
python3 scripts/tests/app-hosts.py target/debug/tundra-shell --image-icons
python3 -B scripts/tests/workspace-pickers.py target/debug/tundra-shell
python3 -B scripts/tests/workspace-isolation.py target/debug/tundra-shell
```

The picker check sends a Unicode filename to Music and Editor, checks cancellation and keeps the same window and process. It closes a separate Explorer window while Music has a pending selection and verifies the resulting queue without requiring an audio device. Changing the language in Settings must update both the open file picker and Music when the picker closes.

The isolation check starts a six-second countdown, enables the modal reminder and closes Clock. It checks that Shell delivers the reminder on time and reopening Clock shows no duplicate timer. It then briefly lowers the file descriptor limit of its own Linux guardian, restores the original limit and opens Command Line. It saves preferences with Browser closed and forces a suspended Editor to close beside a working Settings pane. It then suspends another Editor with a large file open, exercises Explorer, Home and Clock, and resumes the same document.

The image check negotiates Kitty graphics and checks the terminal output separately for Setup, Home and both Launcher views.

The refresh script checks 108 × 20, 120 × 36, and 180 × 50 in English and Chinese, with truecolor and ANSI terminal capabilities, and with full and reduced motion. It checks header control order, status visibility with the keyboard open, tap activation without hover, modal interception, resize during a dialog, wide and combining characters, and return navigation using current control rectangles. For a focused run, select `--language en-US --color truecolor --motion full`.

Also complete the keyboard-only, mouse-only, and touchscreen workflows in [UI requirements](UI-requirements.md), including rapid page changes, reversal, continuous resize, details and keyboard expansion, sorting, multi-selection, and expert areas. Ordinary pages and groups use whitespace instead of full frames. At 108 × 20, the header and window bar leave 18 rows for the window, including its frame; app content has 16 rows. Check that text stays readable on the first transition frame and that Vim/child-terminal sizing and pointer targets follow the same geometry.

For performance measurements, use a Release build at 120 × 36:

```sh
cargo build --release --locked -p shell
python3 scripts/tests/ui-refresh-smoke.py target/release/tundra-shell --samples 50 --output /tmp/tundra-ui-timings.json
```

The report includes the executable path, size and modification time, platform, Python version, sample count, and P95/max timing for a raw PTY search keystroke to its matching UTF-8 output. Snapshot verification happens after timing. The acceptance budgets at 120 × 36 are input-to-output P95 ≤ 50ms and draw P95 ≤ 6.94ms. The PTY echo series includes host and terminal scheduling; it does not isolate application input-to-render time or internal draw duration, and the JSON leaves draw P95 unset. Certify the draw budget only with actual draw instrumentation, recording the method and build. Report the observed echo metric under its own name and state any unmeasured budgets.

Scheduler unit tests cover completed transitions, reduced motion, idle deadlines, and skipped frames after slow output. PTY silence alone does not prove that the runtime has no idle animation timer. Weather retains 30 FPS, active UI and rainbow frames target 144 FPS, and one-character busy indicators advance every 80ms.

### Workspace performance acceptance

Use the same Linux Release build environment, bundled Vim, full-motion setting, and terminal capabilities for baseline and final measurements. Stop unrelated compilation while sampling:

```sh
python3 -B -m unittest discover -s scripts/tests -p test_workspace_performance.py
flock /tmp/tundra-validation.lock python3 scripts/tests/workspace-performance.py /absolute/baseline/tundra-shell --output /tmp/tundra-perf-before
flock /tmp/tundra-validation.lock python3 scripts/tests/workspace-performance.py target/release/tundra-shell --output /tmp/tundra-perf-after --compare /tmp/tundra-perf-before/report.json
```

Run older builds with their matching test script. The current `--compare` option pairs process creation and restoration from the earlier script with the equivalent view measurements. See the [Linux component and window measurements](app-host-validation.md#linux-shell-components-on-26-december-2026).

Use the same lock around compilation and heavy tests so they cannot overlap a benchmark. The script creates isolated HOME/XDG directories and uses raw PTY actions. For Launcher, Settings, Explorer, Clock, empty Editor, and System Status it records 50 new views per entry. It checks that Launcher, Settings and Clock stay in Shell and each full Explorer, Editor and System Status window gets a new worker. It reports first launch, subsequent openings and same-window restoration separately. Launcher is a temporary layer with no taskbar entry, so it is measured on new openings only. The Explorer search field provides 100 valid samples per interaction type (typing, click, keyboard focus, and, where available, pane focus) in one-window, two-window, and 217×39 four-window layouts. Command Line's visible REPL prompt and Vim's first native buffer are separate child-ready series. `--phase` and the sample-count options support a short harness check; reduced-count runs do not certify acceptance.

Both endpoints use Python's monotonic clock. The end is the first matching complete PTY frame, marked by the end of a synchronized terminal update. Older builds use their final cursor state and position commands as the marker. Targets, layout, process IDs, and desired focus styles are prepared before physical input. From that input until capture is sealed, the script only reads the PTY, decodes VT cells, and compares local signatures. It sends no automation/snapshot RPCs and performs no process/resource probes in that interval. A guard rejects accidental RPCs. A single snapshot afterward verifies the result; frames arriving during verification cannot supply or move the sealed endpoint.

Before each measured new window, the previous measured window IDs must be absent from the taskbar, the active page must be the different Home/picker page, and a known target business signature must no longer be visible in the PTY. Each sample records that activation context and checks the process ownership of the new view. This prevents a retained or buffered picture from an earlier instance from standing in for the new view’s first frame.

For each new entry the script observes its first opening for 20 seconds without RPCs. This opening counts as a sample. The first matching business frame in the capture determines its latency. The verified signature is then reused within that isolated Shell. Subsequent captures finish at the first matching frame, with a 20-second hard timeout. The script ignores changing clocks and nonessential status values outside the measured controls, so continued terminal output does not delay the measurement. A missing target or failed verification is retained in `failed-attempts.jsonl`, leaves the run incomplete, and stops sampling without replacing the slow attempt. Discovery adds at most 160 seconds per complete run.

A new-window signature jointly contains the nonempty interactive application controls. Blank regions and unchanged feedback fail validation. Input uses a unique marker in the prepared search field; click and keyboard focus use that field's verified focused/unfocused style, with the final logical focus checked afterward. The mouse-focused template is prepared only after an observed unfocus and real mouse refocus, with snapshot and PTY text aligned; clearing keys cannot substitute a keyboard-modality padding style. Footer changes cannot complete focus capture. Pane focus uses the prepared title's selected style. The measurement covers terminal output completion, not terminal-emulator pixel presentation. It includes PTY and host scheduling, and may include more time than the Shell's internal input-to-output interval.

Restore measures complete business content becoming visible again. A retained frame can provide that content while a fresh viewport or input fence is still pending, so this metric does not prove exact interactive readiness or AppHost processing speed. After sealing, the script separately verifies the same window, process ownership and current actionable viewport. Any extra readiness checks and their elapsed time are auxiliary observations and do not alter visible latency.

Vim readiness is the first changed complete empty terminal buffer with all expected left-column EOB `~` rows and the stable `[Scratch]` / `0,0-1` / `All` status line. Donation/sponsor intro text may be present or absent; its later disappearance cannot delay the endpoint. A partial EOB display or a blocking command prompt fails the cue. The target terminal area is prepared from the Editor page geometry, and one post-capture snapshot verifies native terminal mode.

Each output directory preserves the pre-run process/cgroup environment snapshot, `samples.jsonl`, raw `*.pty` streams and their monotonic `*.frames.jsonl` boundary indexes, per-session observation audits, failed attempts, application startup logs, optional Shell timing traces, build identity, P50/P95/P99 summaries, process-tree CPU/RSS point samples, and a readable `report.md`. Observation audits record zero capture RPCs and total verification/preparation response bytes. Metric-card titles prove dashboard readiness while their changing CPU/memory/network values stay outside the startup matcher. Existing `app-startup.total_us` ends at frame acceptance; `app-startup-presented` ends after output. The benchmark clears `TUNDRA_PERF_TRACE` by default, including inherited values, while keeping normal product logs. Use `--detailed-trace` only in a separate diagnostic run to enable per-frame/input timing logs; their serialization and writes add observation overhead. JSON and Markdown reports record `trace_enabled`, observation and native/focus endpoint versions, and build/trace acceptance eligibility. Comparisons reject incompatible observation, trace, endpoint, or diagnostic-build conditions. CPU/RSS points are collected outside capture after validation; CPU excludes exited workers, summed RSS includes shared mappings per process, and neither field is an endpoint or whole-run peak measurement.

The P95 targets are 100 ms from activation to the first business frame and 50 ms for ordinary interaction feedback. Report each measured series and any missed targets. Keep the first opening in each isolated Shell separate from repeated openings. For each opening, check whether it should use Shell or start a worker.

The [2026-12-24 Linux measurements](performance-linux-2026-12-24.md) compare the template migration with `278eeb7b`. Each build has 300 new AppHosts, 250 restores, 1,100 interactions and 20 child readiness samples. The report separates the six missed launch budgets from interaction, echo and first-frame measurements. The [migration checks](template-migration.md) include the frozen App tree and the limits of the host kernel.

The [2026-11-17 Linux acceptance report](performance-linux-2026-11-17.md) records complete, matching 50/100/10 matrices for original source `919db6b5` and measured optimization version `cd59be5d`, using unchanged runner SHA256 `26bbaced…` (actual `8350f92e`, master-equivalent `d7e5cdbb`). Each version has 1,723 rows, zero capture failures, full motion, trace off, and no RPCs or resource probes inside capture. Candidate built-in startup P95 is 35.508–74.369ms; all eleven interaction P95 values are 3.470–10.643ms. One individual startup exceeds 100ms and remains included; no ordinary interaction exceeds 50ms. CommandLine child readiness P95 is separately 225.249ms and Vim 59.887ms. The report includes every group's sample count, target, quantiles and slow count, restore visibility limits, identities, resource points, reproduction commands, and the known original debug-route exception. It measures PTY completion on this Linux machine. A subsequent explicit-debug routing fix `94966994` is included in final delivery with separate identity and focused validation; the complete performance matrix is not repeated for that later binary. The [2026-11-16 e2c12ef6 report](performance-linux-2026-11-16.md) remains a historical candidate record.

## Real Vim regression tests

Ordinary workspace tests skip ignored cases that need a complete Vim. After building the engine, run them explicitly:

```sh
cargo build --locked -p shell
python3 scripts/build-vim.py --output target/debug/vim
TUNDRA_TEST_VIM="$PWD/target/debug/vim/vim" cargo test --locked -p vim-runtime --features native-tests --test real_vim -- --ignored --nocapture
```

On Linux, run the desktop PTY check with the same Vim binary.

```sh
python3 scripts/tests/editor-vim-smoke.py target/debug/tundra-shell target/debug/vim/vim
```

Runtime tests check buffer synchronization, undo, encoding, save failures, `:wq`, forced discard, and read-only protection. Shell smoke tests check the native display, Visual mode, registers, macros, multiple buffers, F8 synchronization, and terminal restoration. They compare Vim's dimensions with its terminal control at 108 × 20 and 140 × 45, including the bottom command row and SGR mouse rows and columns.

On Windows, use `python scripts/build-vim.py --output target/debug/vim` and set the following in PowerShell:

```powershell
$env:TUNDRA_TEST_VIM = (Resolve-Path target/debug/vim/vim.exe).Path
```

Windows ConPTY checks run through the native Rust tests. `TUNDRA_TEST_VIM` selects Vim for the Rust tests, `TUNDRA_VIM` selects Vim for Shell, and `TUNDRA_VIM_CLEAN=1` isolates user configuration.

## Child terminals, scripts, and Launcher

Run the external TUI checks on a Linux PTY.

```sh
python3 scripts/tests/embedded-tui-smoke.py target/debug/tundra-shell --nvim /absolute/path/to/nvim --yazi /absolute/path/to/yazi
```

This script covers startup through Command Line and Launcher, input, paste, mouse, resizing, exit, and terminal restoration. Image protocols use protocol fixtures; native images and physical touchscreens need acceptance checks on the matching devices.

Linux script workspace:

```sh
cargo test --locked -p shell --lib components::script_editor
cargo test --locked -p script-runtime --features native-tests --test real_bash
cargo test --locked -p ui --test script
cargo test --locked -p shell --lib controller::script::tests
python3 scripts/tests/editor-script-smoke.py target/debug/tundra-shell
```

Add `--skip-vim` to the smoke script when only script execution and debugging need checking. For multi-document switching between Vim and scripts, also run:

```sh
TUNDRA_TEST_VIM="$PWD/target/debug/vim/vim" cargo test --locked -p shell --lib vim_host::script_tests -- --ignored
```

Run the Launcher workflow on Linux.

```sh
cargo test --locked -p shell --lib controller::launcher::settings::tests
cargo test --locked -p launch-service --test launcher
python3 scripts/tests/launcher-organize-smoke.py target/debug/tundra-shell
```

## Test organization

```text
crates/<crate>/src/                 Implementation, test module declarations, and necessary test hooks
crates/<crate>/tests/unit/          Unit tests, fixtures, and helpers for private implementation
crates/<crate>/tests/*.rs           Integration tests through public APIs
crates/<crate>/tests/<suite>/main.rs Related integration modules compiled as one test executable
crates/<crate>/tests/support/       Shared integration-test helpers
scripts/tests/                     Packaging, authorization, PTY, and system-service tests
```

Implementation modules include unit tests with `#[cfg(test)]` and `#[path = ".../tests/unit/..."] mod tests;`, preserving private-module scope. Do not give `tests/unit/` a separate `main.rs`, to avoid duplicate discovery by Cargo.

Keep a test with the feature whose behavior it protects. When a fix exercises an existing workflow, extend that workflow with the input that exposed it. A separate case is appropriate when it protects a different boundary, such as failed saves, denied permissions or recovery after interruption. Remove obsolete reproduction steps and fixtures when their replacement covers the behavior users rely on.

See [large-file editor support](editor-scalability.md) for reproduction steps and measurement definitions. The [recorded Linux validation](#recorded-linux-validation-2026-11-1617) below and its linked performance report describe past runs separately from current checks.

## Recorded Linux validation, 2026-11-16–17

The full workspace run at `eda29044` completed 150 targets in 1,479 seconds: **2,888 passed, 11 failed, 34 ignored**. This historical run was not all green. Later checks covered the affected code separately: the final persisted-control/authentication, shutdown recovery, input-fence and wire batch passed **66/66** at `6456fe44`, whose complete `crates/` tree matches measured package `cd59be5d`. The benchmark harness passed 25 lightweight tests; affected-crate formatting and localization checks passed (4,077 literal call sites and 4,278 paired en-US/zh-CN messages).

The measured cd59 package passed eight critical terminal groups, including real cross-process clipboard, exact Vim recovery bytes and the full 24-case/720-input UI matrix. Final source `4a8c77a6` subsequently added explicit debug-panic routing, with seven focused checks and a real PANIC/report/Q/terminal-restoration probe passing. The [performance report](performance-linux-2026-11-17.md) records both binary identities and their separate validation scope; the full workspace and performance matrix were not repeated after that isolated follow-up.

Remaining full-suite limitations are preserved as failures, not passes:

- Three ACL fixtures are blocked here: default ACL returns `EOPNOTSUPP` (95); the access ACL with an unmapped UID returns `EINVAL` (22).
- Two CLI child-cleanup cases and one termination case depend on `/proc/<pid>/task/<tid>/children`, which returns `ENOENT` (2) even for an observed parent/child pair. The two CLI cases also reproduce with the original `919db6b5` binary.
- The isolated APT/dpkg negative control fails identically on original `919db6b5`: its legacy logger succeeds where the fixture expects failure. The real removal/status-FD positive control passes, and the host package database hash is unchanged. This does not establish a cause in APT/dpkg versions.

The original run's artifact bundle (`tundra-perf-artifacts/validation/index.json`, outside this repository) retained failed logs, later focused results, and baseline evidence separately. Repository-wide formatting also reported unchanged `third_party/lsh` differences in that baseline. Windows runtime behavior and physical terminal-emulator graphics presentation were outside the scope of that Linux PTY run.

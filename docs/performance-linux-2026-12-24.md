# Linux performance of the template migration, 24 December 2026

Both builds met the [50 ms P95 target](UI-requirements.md) in all 11 interaction groups and all five window restores. For the [migration](template-migration.md), interaction P95 ranged from 7.516 to 29.856 ms. Restore P95 ranged from 5.987 to 18.232 ms.

**All six applications exceeded the 100 ms launch P95 target in both builds.** After the migration the fastest group was Launcher at 113.217 ms and the slowest was Editor at 216.856 ms. In this pair of runs Editor had a higher P95 than the baseline, and the other five applications had lower P95. The total number of launches over 100 ms rose from 64 to 66 out of 300. The slowest launch took 829.660 ms on the baseline and 301.747 ms after migration.

Of 1,100 interactions per build, 12 exceeded 50 ms on the baseline and seven after migration. The slowest migration interaction took 129.201 ms. All 250 window restores per build completed within 50 ms. The results include outliers. These two runs cannot separate the impact of code changes from variation in machine load.

## Release performance

The same [PTY benchmark](../scripts/tests/workspace-performance.py) ran on Linux x86-64 at `278eeb7b` and `08fcff00` with Rust 1.95.0, full motion, xterm-256color and truecolor. The machine ran Debian 13, Linux 6.18.64, Python 3.12.14 and Vim 9.2.1225. The instance had a four-CPU quota and 16 GiB of memory. The benchmark and other builds used the same exclusive lock. Detailed tracing was off. Both runs completed without failed captures. Neither polled automation during a timed interval. The migration run recorded no CPU throttling in the instance’s control group.

Each run preserved 11 PTY streams. All 1,670 timed samples per run matched the frame index, file offsets, timestamps and zero-RPC observation records. The index identifies a read by its ending byte offset and a frame within that read by its sequence number. The clock stops when the first matching complete frame is observed. The figures include host scheduling and exclude display scanout. Recomputing the 36 series from the samples gave the same P50, P95 and P99 to 0.001 ms.

Each run measured 300 launches, 250 restores, 1,100 interactions and 20 child readiness events. Each launch group contains one first open and 49 later openings of new processes. The first-open row has only one sample. It does not provide a reliable tail estimate. Restore measures when business content returns. Readiness for new input was checked separately. Launches and one-window interactions used 120 × 36. Two- and four-window interactions used 217 × 39.

Times below are in milliseconds. The budget is P95 ≤ 100 ms for launch and ≤ 50 ms for ordinary feedback. The “Over budget” column shows the number of samples above the threshold for the baseline followed by the migration. The last column uses the migration P95. Dashes mark rows without a separate budget. All 22 budget groups had enough samples. The baseline passed 16/22 and the migration passed 16/22.

| Measurement | N per build | Baseline P95 | Migration P50 | Migration P95 | Migration P99 | Over budget | Result |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `child-ready/CommandLine` | 10 | 327.230 | 309.034 | 420.563 | 420.563 | – | – |
| `child-ready/Vim` | 10 | 52.163 | 51.551 | 84.163 | 84.163 | – | – |
| `interaction/1-window/click` | 100 | 14.991 | 9.748 | 18.602 | 28.957 | 0 / 0 | Pass |
| `interaction/1-window/focus` | 100 | 10.913 | 8.349 | 14.507 | 18.423 | 0 / 0 | Pass |
| `interaction/1-window/input` | 100 | 12.984 | 7.790 | 17.169 | 33.633 | 1 / 0 | Pass |
| `interaction/2-window/click` | 100 | 39.125 | 10.327 | 22.169 | 40.749 | 5 / 1 | Pass |
| `interaction/2-window/focus` | 100 | 20.586 | 8.918 | 19.905 | 55.715 | 0 / 2 | Pass |
| `interaction/2-window/input` | 100 | 22.618 | 8.968 | 20.709 | 31.226 | 2 / 0 | Pass |
| `interaction/2-window/pane-focus` | 100 | 7.904 | 5.085 | 10.204 | 15.131 | 0 / 0 | Pass |
| `interaction/4-window/click` | 100 | 13.155 | 8.385 | 22.461 | 67.773 | 1 / 2 | Pass |
| `interaction/4-window/focus` | 100 | 12.303 | 7.534 | 29.856 | 102.548 | 2 / 2 | Pass |
| `interaction/4-window/input` | 100 | 17.410 | 8.509 | 17.199 | 44.037 | 1 / 0 | Pass |
| `interaction/4-window/pane-focus` | 100 | 5.579 | 3.353 | 7.516 | 11.305 | 0 / 0 | Pass |
| `launch/Clock/all_new_processes` | 50 | 192.916 | 55.154 | 142.494 | 201.388 | 8 / 6 | **Miss** |
| `launch/Clock/first_open_in_shell` | 1 | 71.884 | 61.171 | 61.171 | 61.171 | – | – |
| `launch/Clock/repeat_new_process` | 49 | 192.916 | 55.154 | 142.494 | 201.388 | – | – |
| `launch/Clock/restore_existing_process` | 50 | 6.466 | 3.145 | 5.987 | 13.812 | 0 / 0 | Pass |
| `launch/Editor/all_new_processes` | 50 | 124.869 | 81.488 | 216.856 | 296.998 | 3 / 17 | **Miss** |
| `launch/Editor/first_open_in_shell` | 1 | 78.769 | 107.556 | 107.556 | 107.556 | – | – |
| `launch/Editor/repeat_new_process` | 49 | 124.869 | 81.488 | 216.856 | 296.998 | – | – |
| `launch/Editor/restore_existing_process` | 50 | 9.817 | 4.363 | 10.188 | 31.777 | 0 / 0 | Pass |
| `launch/Explorer/all_new_processes` | 50 | 148.463 | 58.242 | 118.484 | 160.674 | 7 / 7 | **Miss** |
| `launch/Explorer/first_open_in_shell` | 1 | 87.134 | 47.273 | 47.273 | 47.273 | – | – |
| `launch/Explorer/repeat_new_process` | 49 | 148.463 | 60.602 | 118.484 | 160.674 | – | – |
| `launch/Explorer/restore_existing_process` | 50 | 10.203 | 4.437 | 9.330 | 10.847 | 0 / 0 | Pass |
| `launch/Launcher/all_new_processes` | 50 | 443.222 | 50.559 | 113.217 | 133.856 | 23 / 4 | **Miss** |
| `launch/Launcher/first_open_in_shell` | 1 | 102.295 | 120.803 | 120.803 | 120.803 | – | – |
| `launch/Launcher/repeat_new_process` | 49 | 443.222 | 50.559 | 109.330 | 133.856 | – | – |
| `launch/Settings/all_new_processes` | 50 | 336.695 | 50.849 | 134.459 | 204.761 | 15 / 8 | **Miss** |
| `launch/Settings/first_open_in_shell` | 1 | 103.437 | 86.025 | 86.025 | 86.025 | – | – |
| `launch/Settings/repeat_new_process` | 49 | 336.695 | 50.849 | 134.459 | 204.761 | – | – |
| `launch/Settings/restore_existing_process` | 50 | 21.724 | 3.402 | 8.942 | 18.249 | 0 / 0 | Pass |
| `launch/SystemStatus/all_new_processes` | 50 | 253.346 | 90.818 | 211.078 | 301.747 | 8 / 24 | **Miss** |
| `launch/SystemStatus/first_open_in_shell` | 1 | 71.187 | 138.346 | 138.346 | 138.346 | – | – |
| `launch/SystemStatus/repeat_new_process` | 49 | 253.346 | 90.818 | 211.078 | 301.747 | – | – |
| `launch/SystemStatus/restore_existing_process` | 50 | 6.893 | 3.986 | 18.232 | 29.592 | 0 / 0 | Pass |

## Startup components

The [window startup log](../crates/shell/src/session/workspace/windows.rs) gives a second view of those launches. The following rows use the 50 launches of the named App from its own launch session, excluding supporting Launchers or Explorer windows opened in other scenarios. Request to process start includes waiting for the guardian. Session initialization is measured in the worker. First draw covers only the first render in that worker. Each entry gives baseline / migration P95 in milliseconds. These percentiles can come from different samples and should not be added.

| App | Request to process start | Guardian wait | Session initialization | First draw | Largest sampled tree RSS, MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| Clock | 125.137 / 70.957 | 116.932 / 62.188 | 41.510 / 27.775 | 4.515 / 4.843 | 166.5 / 152.1 |
| Editor | 43.476 / 84.765 | 41.756 / 72.840 | 25.425 / 36.874 | 3.755 / 6.470 | 170.6 / 156.6 |
| Explorer | 72.127 / 59.566 | 67.727 / 52.801 | 34.256 / 32.059 | 7.628 / 5.494 | 169.1 / 155.0 |
| Launcher | 270.537 / 57.026 | 188.894 / 56.274 | 58.739 / 24.525 | 11.897 / 5.719 | 167.5 / 157.8 |
| Settings | 146.217 / 57.745 | 143.506 / 50.207 | 39.766 / 31.393 | 8.764 / 5.027 | 168.1 / 156.2 |
| SystemStatus | 106.806 / 75.868 | 81.521 / 61.080 | 39.090 / 35.924 | 6.299 / 8.919 | 211.1 / 161.3 |

RSS is a sum across the live process tree at validation points outside timing intervals. Shared pages can appear more than once. Transient memory peaks and per-instance allocation cannot be inferred from these samples.

Matching the startup timings to the session IDs of slow launches showed that waiting for the guardian took more than half the observed time in 20 of the 64 slow baseline launches and 8 of the 66 slow migration launches. That wait alone exceeded 100 ms on 17 baseline launches and none after migration. Neither worker session initialization nor the first draw alone accounted for half the time of any slow launch. The recorded intervals overlap and do not explain all of the time the user waited.

In the Editor group, 3 of 50 baseline launches and 17 of 50 migration launches exceeded 100 ms. Only one of those 17 had a guardian wait longer than half of the observed time. The main comparison and the extra [Editor runs](#editor-launch-recheck) use the same end-to-end measurement.

## Editor launch recheck

Editor had a higher launch P95 in the migration run. Four consecutive Editor-only sessions reversed the order between pairs to check whether that difference repeated. Each used the same executable as the corresponding primary run, with 50 new processes and 50 restores. The figures below are in milliseconds. The original 22 budget results stay separate.

| Order | Build | First open | Next 49 P95 | All 50 P50 | All 50 P95 | Above 100 ms | Restore P95 |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | Migration | 88.614 | 131.133 | 63.759 | 131.133 | 6 | 11.883 |
| 2 | Baseline | 85.523 | 131.505 | 59.750 | 131.505 | 4 | 9.297 |
| 3 | Baseline | 65.792 | 159.163 | 81.847 | 159.163 | 14 | 18.474 |
| 4 | Migration | 57.117 | 195.951 | 82.467 | 195.951 | 17 | 11.543 |

Within the first pair, migration P95 was 0.372 ms lower. Within the second it was 36.788 ms higher. The 91.987 ms increase in the primary run did not recur at that size. Across the rechecks, 23 of 100 migration launches and 18 of 100 baseline launches exceeded 100 ms. Both versions missed the target in every session. This sample leaves uncertainty about the size of the change.

## When the Starting indicator appeared

The terminal emitted `Starting…` on 45 of the 300 baseline launches and 27 of the 300 migration launches. Every occurrence was on a launch over 100 ms. Each row covers 50 independent launches per build. The second number for each build counts launches that exceeded 100 ms without showing the indicator.

| Application | Baseline shown | Baseline slow without label | Migration shown | Migration slow without label |
| --- | ---: | ---: | ---: | ---: |
| Clock | 8 | 0 | 4 | 2 |
| Editor | 1 | 2 | 5 | 12 |
| Explorer | 4 | 3 | 2 | 5 |
| Launcher | 14 | 9 | 1 | 3 |
| Settings | 11 | 4 | 4 | 4 |
| SystemStatus | 7 | 1 | 11 | 13 |

We replayed each raw PTY stream using the [benchmark decoder](../scripts/tests/workspace-performance.py), from the activation event up to the first business frame. All 600 results agreed with the [Shell presentation flag](../crates/shell/src/session/workspace/mod.rs) for the corresponding session ID. The end-to-end clock starts at input. The indicator uses the [window request time](../crates/shell/src/session/workspace/render.rs) and only appears on an intervening draw. A launch can exceed the budget even if the label never appears.

## Launcher text echo

We ran the [compact UI test](../scripts/tests/ui-refresh-smoke.py) twice with the same uninstrumented release. Both runs included 24 combinations of size, language, color and motion with 50 inputs each. Each cell gives the first and second P95 values in milliseconds. The 2,400 samples cover the interval from sending a key to the PTY to seeing the corresponding text. This includes more than drawing. Bold values exceed 50 ms.

| Language / color / motion | 108 × 20 | 120 × 36 | 180 × 50 |
| --- | ---: | ---: | ---: |
| en-US / truecolor / full | 9.665 / 9.426 | 14.764 / 27.881 | 9.885 / 39.739 |
| en-US / truecolor / reduced | 27.184 / 25.144 | 15.685 / 41.350 | 35.520 / 28.249 |
| en-US / ansi / full | 13.042 / **60.815** | 14.299 / 10.442 | 16.990 / 43.659 |
| en-US / ansi / reduced | 22.572 / 11.414 | 14.374 / 22.600 | 11.663 / 18.413 |
| zh-CN / truecolor / full | 11.739 / 23.290 | 13.417 / 17.176 | 14.955 / 25.757 |
| zh-CN / truecolor / reduced | 20.371 / 10.109 | 9.796 / 16.318 | 17.578 / **69.212** |
| zh-CN / ansi / full | 21.684 / 11.009 | 12.930 / 15.775 | 18.317 / **56.751** |
| zh-CN / ansi / reduced | 9.661 / 12.033 | 33.015 / 24.382 | 32.622 / 36.274 |

At the specified 120 × 36 size all eight combinations met the 50 ms target on both runs. P95 ranged from 9.796 to 41.350 ms. At the other sizes, the first run stayed below 50 ms and the second run exceeded it in three combinations.

## Build identity

| Input | SHA-256 |
| --- | --- |
| Baseline shell at `278eeb7b` | `9864e2ddd6ac6e0e6a490ed35d1f6c6343db219234bac63d77a2ee537316b9fb` |
| Migrated shell at `08fcff00` | `2b80b22256b6b4420dcb0701048087cbf6d50a37d306c270e57ad4124272e89c` |
| Bundled Vim on both builds | `568dfa8cc5e918aa566d12f81499e8edecf67da37669ff3e0dd8dcb7c86c34a6` |
| Benchmark at both commits | `cfc9623e5ac6d3d232d85b7b8099f12ee7d056e51078cdeafbfe6673c7c0c5ce` |

## Reproduce the comparison

Use separate clean checkouts of `278eeb7b` and `08fcff00`, isolated profiles and the same [build prerequisites](testing.md). Keep the same Vim payload, release profile and host limits. The benchmark, builds and other CPU-intensive checks ran sequentially. Run these commands from the migration checkout after setting `BASELINE` and `MIGRATION` to absolute executable paths and `OUT` to a new directory.

```sh
cargo build --release --locked -p shell
python3 -B -m unittest discover -s scripts/tests -p test_workspace_performance.py
flock /tmp/tundra-validation.lock python3 -B scripts/tests/workspace-performance.py "$BASELINE" --output "$OUT/perf-before"
flock /tmp/tundra-validation.lock python3 -B scripts/tests/workspace-performance.py "$MIGRATION" --output "$OUT/perf-after" --compare "$OUT/perf-before/report.json"
python3 -B scripts/tests/ui-refresh-smoke.py "$MIGRATION" --samples 50 --output "$OUT/ui-timings.json"
python3 -B scripts/tests/ui-refresh-smoke.py "$MIGRATION" --samples 50 --output "$OUT/ui-timings-recheck.json"
```

The accompanying `tundra-template-validation.tar.gz` includes the raw PTY streams, frame indexes, timing samples, launch logs and reports under `performance/`. The `drivers/` directory contains scripts to check the saved captures and match launch timings to the correct sessions. The standalone draw-time run was not completed. PTY latency and the first AppHost draw do not establish a steady-state frame time.

For the Editor recheck, use the same lock and benchmark, adding `--phase launch --application Editor` and a fresh output directory each time. Run the migration build, the baseline twice and the migration build again. The four directories in the evidence are named `editor-1-after`, `editor-2-before`, `editor-3-before` and `editor-4-after`.

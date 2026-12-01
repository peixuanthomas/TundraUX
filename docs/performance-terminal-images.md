# Terminal image rendering measurements

On a one-row scroll with 128 images, Kitty uploads dropped from 128 to zero. The test generated about 2.86 MB of terminal output before and 40–41 KB afterward. Cold rendering of 128 repeated placements dropped from 128 encodes and uploads to one. Cold unique images still need one encode and upload each.

## Renderer output and timing

Forty samples per case on Linux x86-64, AMD EPYC 9V74, Rust 1.95.0, and the default unoptimized `dev` profile. Neither run overlapped a project build. Keep the tail results in context. Adjacent-text and cold unique cases show mixed P95 changes, and their upload counts did not change.

| Fixture | Placements | Frame | Baseline P50 / P95 (ms) | Updated P50 / P95 (ms) | Mean terminal bytes, baseline → updated | Encodes and uploads each, baseline → updated |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| Repeated | 1 | Cold | 0.970 / 1.253 | 0.954 / 2.805 | 22,273 → 22,273 | 1 → 1 |
| Repeated | 1 | Warm | 0.407 / 0.526 | 0.400 / 0.447 | 19 → 19 | 0 → 0 |
| Repeated | 1 | Adjacent | 0.457 / 0.752 | 0.401 / 0.479 | 26 → 26 | 0 → 0 |
| Repeated | 1 | Scroll | 0.990 / 1.167 | 0.406 / 0.557 | 22,304 → 321 | 1 → 0 |
| Repeated | 32 | Cold | 18.325 / 20.501 | 1.357 / 3.189 | 712,454 → 31,394 | 32 → 1 |
| Repeated | 32 | Warm | 0.792 / 0.961 | 0.668 / 0.911 | 19 → 19 | 0 → 0 |
| Repeated | 32 | Adjacent | 0.797 / 0.982 | 0.636 / 1.544 | 26 → 26 | 0 → 0 |
| Repeated | 32 | Scroll | 19.616 / 32.685 | 0.708 / 0.734 | 713,583 → 9,915 | 32 → 0 |
| Repeated | 128 | Cold | 73.705 / 164.133 | 1.996 / 2.498 | 2,850,648 → 60,201 | 128 → 1 |
| Repeated | 128 | Warm | 1.872 / 2.944 | 1.376 / 1.667 | 19 → 19 | 0 → 0 |
| Repeated | 128 | Adjacent | 1.849 / 2.972 | 1.293 / 1.365 | 26 → 26 | 0 → 0 |
| Repeated | 128 | Scroll | 82.047 / 135.220 | 1.663 / 1.796 | 2,855,276 → 40,499 | 128 → 0 |
| Unique | 1 | Cold | 0.909 / 1.010 | 0.918 / 1.014 | 22,281 → 22,279 | 1 → 1 |
| Unique | 1 | Warm | 0.400 / 0.449 | 0.398 / 0.418 | 19 → 19 | 0 → 0 |
| Unique | 1 | Adjacent | 0.391 / 0.426 | 0.425 / 0.665 | 26 → 26 | 0 → 0 |
| Unique | 1 | Scroll | 0.971 / 1.104 | 0.453 / 0.612 | 22,314 → 325 | 1 → 0 |
| Unique | 32 | Cold | 18.147 / 21.408 | 18.641 / 38.602 | 712,637 → 712,456 | 32 → 32 |
| Unique | 32 | Warm | 0.753 / 0.859 | 0.764 / 0.933 | 19 → 19 | 0 → 0 |
| Unique | 32 | Adjacent | 0.809 / 1.503 | 0.771 / 1.663 | 26 → 26 | 0 → 0 |
| Unique | 32 | Scroll | 19.622 / 25.041 | 0.824 / 1.312 | 713,764 → 10,043 | 32 → 0 |
| Unique | 128 | Cold | 79.145 / 95.563 | 78.702 / 112.426 | 2,850,776 → 2,850,540 | 128 → 128 |
| Unique | 128 | Warm | 1.841 / 2.072 | 1.805 / 2.042 | 19 → 19 | 0 → 0 |
| Unique | 128 | Adjacent | 1.852 / 2.071 | 1.812 / 2.104 | 26 → 26 | 0 → 0 |
| Unique | 128 | Scroll | 84.475 / 90.014 | 2.222 / 2.457 | 2,855,431 → 40,695 | 128 → 0 |

## Managed image worker timing

Forty cold samples per case using the same toolchain and profile. The 128-placement cases completed in fewer draws and with lower all-image P95. For 128 unique images, first-image P95 rose from 2.33 to 4.34 ms even as all-image P95 fell from 507 to 173 ms.

| Fixture | Placements | First image P50 / P95 (ms), baseline → updated | All images P50 / P95 (ms), baseline → updated | Mean draws, baseline → updated |
| --- | ---: | ---: | ---: | ---: |
| Repeated | 1 | 1.578 / 2.610 → 1.332 / 1.956 | 1.578 / 2.610 → 1.332 / 1.956 | 2 → 2 |
| Repeated | 32 | 2.222 / 2.724 → 1.530 / 2.064 | 49.680 / 75.140 → 1.530 / 2.064 | 33 → 2 |
| Repeated | 128 | 1.784 / 2.670 → 2.417 / 2.630 | 342.238 / 591.761 → 2.417 / 2.630 | 129 → 2 |
| Unique | 1 | 1.183 / 1.394 → 1.219 / 1.418 | 1.183 / 1.394 → 1.219 / 1.418 | 2 → 2 |
| Unique | 32 | 1.428 / 1.749 → 1.597 / 2.079 | 37.232 / 42.709 → 22.528 / 25.916 | 33 → 3 |
| Unique | 128 | 1.816 / 2.332 → 2.140 / 4.340 | 463.833 / 506.960 → 96.466 / 172.761 | 129 → 6 |

## Host terminal checks

Desktop checks on Debian 13 exercised the renderer with cropped, moved, covered and restored images and text directly beside a one-column image.

| Host | Observed behavior |
| --- | --- |
| Kitty 0.41.1 | The initial duplicate pair used one upload. Removing the left placement cleared its pixels while preserving the right placement, with zero uploads or resource deletions. |
| XTerm 398 in VT340 mode | The capability probe selected Sixel. Screenshots showed the cropped image, clearing on cover and text alongside the narrow image. |
| WezTerm 20240203 in Xvfb | The probe selected iTerm2. The emulator displayed the OSC 1337 image, moves, crop, reveal and adjacent text. The X server used a virtual display with MIT-SHM disabled. |
| Xfce Terminal 1.1.4 | The probe selected the character fallback. The half-block version handled moves, clipping, covering and adjacent text. |
| Kitty through tmux 3.5a | One capability probe timed out and fell back to half-blocks. A separate native passthrough run displayed the moved image without a new upload. |

These checks used the Linux hosts above. Native iTerm2 on macOS and Windows Terminal were outside this run. The screenshots verify settled window contents. They do not measure monitor presentation latency.

## Reproduce the measurements

Run the example on Linux with the same Rust toolchain and Cargo profile for each revision. The baseline is `39bc78f1f6ed1722eefde396858502593d6b96f2`. The updated run used the terminal-image-rendering branch at commit `cc6b2cd7`, before its merge with the rich-text scrolling changes on master.

```sh
cargo run --locked -p ui --example terminal_images -- 40 > updated.csv
cargo test --locked -p shell --lib managed_workspace_image_latency -- --ignored --nocapture

benchmark_tmp=$(mktemp -d)
git worktree add --detach "$benchmark_tmp/baseline" 39bc78f1f6ed1722eefde396858502593d6b96f2
mkdir -p "$benchmark_tmp/baseline/crates/ui/examples" "$benchmark_tmp/baseline/scripts/tests/fixtures"
cp crates/ui/examples/terminal_images.rs "$benchmark_tmp/baseline/crates/ui/examples/"
git show cc6b2cd7:scripts/tests/fixtures/terminal_images.rs > "$benchmark_tmp/baseline/scripts/tests/fixtures/terminal_images.rs"
cp crates/shell/tests/unit/session/workspace_image_latency.rs "$benchmark_tmp/baseline/crates/shell/tests/unit/session/"
cat >> "$benchmark_tmp/baseline/crates/shell/src/session/workspace/images.rs" <<'EOF'

#[cfg(test)]
#[path = "../../../tests/unit/session/workspace_image_latency.rs"]
mod latency_tests;
EOF
(cd "$benchmark_tmp/baseline" && cargo run --locked -p ui --example terminal_images -- 40) > baseline.csv
(cd "$benchmark_tmp/baseline" && cargo test --locked -p shell --lib managed_workspace_image_latency -- --ignored --nocapture)
git worktree remove --force "$benchmark_tmp/baseline"
rmdir "$benchmark_tmp"
```

Both benchmarks use 64×64 generated RGBA pixels and 8×16-pixel terminal cells in a 146×46-cell pane. A repeated case places one shared image at every location. A unique case has a different image ID and pixel buffer for each location. P50 and P95 use nearest rank.

The renderer example draws into Ratatui's Crossterm backend with a memory writer.

- **Cold** starts each sample with an empty renderer cache and terminal buffer.
- **Warm** redraws identical images and text after the cache and terminal buffer are stable.
- **Adjacent** alternates one character immediately next to an image without moving the images.
- **Scroll** moves all placements back and forth by one row without changing their crops.

The renderer timer includes image preparation, frame rendering, terminal diffing, and writing draw and cleanup commands into memory. Terminal bytes include text, control sequences, Kitty commands, and placeholder cells. The CSV also breaks out Kitty command bytes, upload bytes, encoder calls, and uploads.

The managed-worker test uses the real pane task group and Shell's wakeup mechanism with Ratatui's in-memory test backend. Each sample starts with an empty pane cache. It measures from the first draw attempt to the first completed frame with any Kitty placement marker and the first completed frame with all markers. Draw counts include the initial fallback-only draw.

Neither benchmark measures AppHost transport, PTY I/O, or when a terminal emulator or desktop compositor presents pixels. The renderer example encodes inline and does not measure asynchronous scheduling.

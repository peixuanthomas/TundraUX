# workspace-protocol

Private IPC messages and framing for the workspace guardian, Shell, app hosts, and shared services. The crate depends on neither terminal rendering nor application state. The external CLI `ui` commands continue to use [shell-control](../shell-control/README.md).

Private protocol version 15 carries typed launch parameters, open requests and notification reports. Terminal launches preserve the native argument strings of associated files, including non-Unicode paths. The window envelopes are generic so the executable supplies the concrete types at the transport boundary. The receiving workspace identifies the sender by its connection. Setup, Home and Launcher use the same viewport, input, frame and close messages as ordinary windows.

Command Line can request a session shutdown or reboot through the SDK’s [SessionLifecycle](../sdk/src/terminal.rs), re-exported with the same wire format. The workspace uses normal window closing and carries explicit replacement arguments to the guardian in `RestartWithArguments` when the request completes.

`WriteConfigDocument` submits the exact TOML text from Editor, the current configuration revision and the document fingerprint. SessionServices chooses the active path, checks permissions, validates the draft and writes it only if the file is unchanged. A successful reply carries the new fingerprint and revision. The regular configuration snapshot publishes the parsed settings to all windows.

ReadHome and WriteHome refer to the authenticated profile. A write includes the expected revision. SessionServices checks authorization and conflicts, saves the settings and only then publishes an updated revision.

File selection stays inside the requesting window. The Shell component or SDK host returns native paths locally and cancels the request when the picker closes without a selection.

Shell opts into inline JPEG at window startup. A window can then include one self-contained JPEG with its cell rectangle in each frame. The receiver checks the rectangle, length and JPEG markers. Shell sends `MediaHeight` to adjust the capture limit when writing frames takes too long or recovers. Missing opt-in and media fields preserve the regular image path.

`OpenMusic` forwards native audio paths to the current player without starting a second output stream. `OpenVideo` sends a selection to the separate Video Player window. `OpenUrl` forwards a web address to a new tab in the existing Browser window.

Music and Video Player both send `MusicPlayback` with the current track index, title, pause state, position and optional duration even while minimized. A stopped player sends `None`. Shell sends `ControlMusic` to that window to skip, pause, resume or seek. Each queue and its output stay in the owning player process.

`ShowBrowserSettings` reselects the browser page in Settings. Both directions use the SDK's typed web settings. `BrowserStatus` carries only search and tab preferences, install information, progress, and errors. `BrowserAction` requests an explicit preference value or an engine or privacy operation. Neither message contains UI controls, profile paths, bookmarks, browsing history, or page contents. The browser and settings windows retain their roles when one is minimized.

## Modules

| Location | Responsibility |
| --- | --- |
| [`lib.rs`](src/lib.rs) | Common protocol and frame-limit constants, worker identity, roles, layout generations, and handshake envelope. |
| [`supervision`](src/supervision.rs) | Guardian messages for progress, launch, resource registration and shutdown, plus the separately versioned watchdog CLI request and response. |
| [`window`](src/window.rs), [`window/cell_encoding`](src/window/cell_encoding.rs) | Shell/AppHost viewport, input, lifecycle, and draw messages; bounded cell compression and structured cursor, image, heading, and control positions. |
| [`service`](src/service.rs) | SessionServices request/reply types, per-domain revisions and errors, and lossless native path encoding. |
| [`transport`](src/transport.rs) | Length-prefixed JSON, bounded pending bytes, and async payload read or synchronous polling helpers. Transport authentication is provided by platform. |

## Connections and identities

| Connection | Messages |
| --- | --- |
| Guardian and workers | Identity handshake, event-loop progress, probes, process state, shutdown, and Windows desktop opens |
| Shell and app host | Window initialization, viewport, input, requests to open apps or show Launcher, close, and rendered frames |
| Worker and shared services | Request IDs, configuration, profile, authorization policy, file operations, text clipboard, and system status |
| Embedded Linux CLI and guardian | Ancestry-checked resource registration and retirement |

`RunId` identifies one guardian invocation. `SessionId` identifies one app opening and is never reused within that run. `WorkerId` includes the process generation so that delayed close and kill requests cannot affect another worker. Window coordinates count terminal cells from the content area's top left. `LayoutGeneration` binds viewport-dependent input and frames to one layout. App minimums are content dimensions, with a baseline of 46 × 16 cells. Shell reserves the outer window frame and global bars separately, preserving the 108 × 20 terminal minimum. Custom-program minimum reports are not reduced by this baseline.

## Encoding and backpressure

Each message has a four-byte big-endian length and a JSON body. Frame limits are 1 MiB for guardian worker traffic, 128 MiB for windows, and 8 MiB for shared services. Window cells carry displayable text and style in a gzip-compressed, base64-encoded JSON array, with limits of 256 Ki cells and 16 MiB of decompressed data. Image placements identify visible regions and can reference pixels already sent. The image limit is 80 MB of unique pixel data per window frame. Cursors, controls, and masks use structured data. `Framed` expects an authenticated nonblocking stream from the platform layer and bounds queued bytes and work per poll. Queue backpressure is reported as `WouldBlock`.

After the first complete frame, a window can reuse matching spans from the previous frame at their original or scrolled positions. The writer chooses spans after queued frames have been merged. The reader reconstructs each frame before merging the display queue. A new layout or a large change sends complete cells again.

Image pixels use SIMD base64 conversion where available and decode directly into shared storage. An image ID identifies the exact pixels, and a preview ID identifies the same picture, PDF page or web document across crops and changing frames. All images can reuse pixels from the same or previous frame. Fitted rich-text images also carry their first visible row and full row count. Both peers retain the 128 most recently used fitted images within a 32 MiB budget so an image can return after intervening frames. A window can report the canvas bounds and first document line for terminal scrolling.

Window frames report when an editor canvas or native terminal owns Ctrl+W. A separate `ctrl_q_passthrough` flag keeps Ctrl+Q available to Vim while it owns keyboard input. The sender always writes the Ctrl+W flag and can omit the Ctrl+Q flag when false.

Window frames also carry styled Markdown headings as text and geometry. The receiving Shell can use native text sizing after checking the pane's bounds.

## Window initialization and input receipts

The public watchdog CLI protocol remains at version **1**. App hosts send each localizable warning, error, or critical report as a control message, including while hidden. Frames send ordinary status text and an optional window-local report ID. Shell looks up the message and severity by window and report ID for the header and notification panel. Dismissing a report restores the ordinary status immediately and tells the originating window which report to dismiss.

Window actions and Shell completion messages carry the reset scope. A settings reset identifies the signed-in account whose preferences should return to defaults. A full user data reset covers all application-owned storage.

Window frames explicitly report the page, animation state, keyboard availability and status. Window initialization includes text sizing and color capabilities. Operation flags, task IDs and reported startup timing fields are required even when empty or zero. Window frames carry monotonic sequences and processed input serials for tracing. A separate `confirmed_input_fence` completes only after the relevant operation receipt and acceptance of a frame for the current viewport. Background I/O resolves image references in wire order before retaining the newest frame and preserves first-frame startup timing data.

AppHost sends a reliable persisted external-control configuration receipt before confirming the related fence. The receipt carries configuration and authorization revisions and a Shell session identity, so Shell can honor it while waiting for the shared cache. `DebugPanicRequested` is also a distinct reliable Shell action; ordinary AppHost exit or panic does not imply this explicit test request.

`AppStarted` carries guardian-side spawn and readiness durations. AppHost attaches optional local startup durations to its first frame for Shell's startup log.

Window initialization can carry Shell's validated language snapshot and catalog. AppHost can use them when the snapshot matches its configuration. The language JSON is reference-counted within each process so queueing and cloning initialization do not copy its strings; its wire representation remains a JSON object.

Shell initializes each window with the latest viewport size, layout generation, focus, and terminal color mode. AppHost folds pending viewport updates into initialization before constructing its session, then applies retained input and control messages in order. Each app frame tells Shell which Back action is available. Shell displays the focused window’s reported action beside Esc and checks it again before forwarding a click. An empty action leaves Esc disabled. Idle Home handles the power-menu action locally.

## Shared state

Configuration, profile, and authorization writes include the revision the caller read. File paths carried by `NativePath` use Unix bytes or Windows UTF-16 code units so they round trip even when they cannot be represented as UTF-8.

`ReadSessionSnapshot` returns one coherent view of configuration, authorization, profile, clock, file operations, and system status. Each domain retains its own revision and authorization or read error. An `Authorized` operation also checks the authorization revision before executing a queued write, including writes submitted by Shell.

Shell shares one service connection among local components. Their `Authorized` requests carry a component ID and use the same permission checks as independent windows. Only Shell may supply that ID. The next `ReadSessionSnapshot` retires closed component IDs after their outstanding requests finish. Repeating the release after a connection failure is safe. File activity and system status subscriptions owned by other components stay active.

The file domain uses `ReadFileStatus` to report a revision and three flags for clipboard presence, busy state and undo availability. Explorer requests the full native paths with `ReadFileOperations` when needed and checks both the login revision and the file revision before reusing cached paths.

Workers use `ReadTextClipboard` and `WriteTextClipboard` on demand. SessionServices confirms each write, stores the exact UTF-8 text in memory, and clears it when the login changes.

`transport::read_payload` separates asynchronous I/O from JSON decoding, and `encode_message` produces bounded complete messages for background writers. The synchronous `Framed` path attempts writes immediately after enqueueing.

## Validation

```sh
cargo test --locked -p workspace-protocol
```

For process roles and protocol consumers, see the [workspace architecture](../../docs/README-TECHNICAL.md#process-architecture).

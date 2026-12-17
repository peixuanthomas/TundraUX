# app

`app` owns application state and domain commands. Shell turns keys, clicks, and focus changes into domain actions, then reads an application snapshot to prepare the UI. This crate has no dependency on UI, Ratatui, or Crossterm. Native I/O uses `platform`; structured application documents use `storage`.

For a saved Launcher entry, the host supplies the configuration returned by the storage service. The launcher controller checks the current account permissions and the saved target before returning a launch request.

Each warning, error, or critical alert gets a report ID and keeps its original localizable message. A dialog produces a report when its caller marks it as a problem. Hosts drain these reports independently of the currently visible page. Dismissing an ID clears its matching live alert. A later occurrence under the same key has its own ID.

Explorer and browser uploads use the same file type filter from `platform`. The Open button and the file controller share the same audio routing check. They honor explicit editor associations and only queue a multiple selection when every item routes to Music. Read access is checked before playback. The host resolves audio requests through the registered player.

A request to reveal a hidden download includes that entry in one Explorer listing without changing the hidden-file preference. Explorer file pickers apply an optional folder, extension or MIME filter to regular and recursive results. Folders remain available for navigation.

## Modules

| Module | Responsibilities |
| --- | --- |
| [`application/`](src/application/) | `state` defines `AppState`, commands, actions, and snapshots. `catalog` lists platform-specific built-ins and setup choices. `notification` manages alerts, modals, and toasts. `pages` defines page kinds and instance IDs. |
| [`editor/`](src/editor/) | Owns documents, revision-specific saves, text editing, recovery and the mirror used by Vim. Resolves HTTP and HTTPS links at rich text grapheme positions. See the editor breakdown below. |
| [`script/`](src/script/) | Stores run settings and breakpoints per document, resolves interpreter and arguments, and keeps track of the current run and pause. Actual execution is in [script-runtime](../script-runtime/README.md). |
| [`explorer/`](src/explorer/) | `state` models directories, filtering and selection; `controller` dispatches effects; `files` handles file types and path operations. `tasks`, `operations`, and `shared_operations` handle long writes, undo, and the shared clipboard interface. |
| [`launcher/`](src/launcher/) | Merges the built-in catalog with saved entries, checks executable targets, and plans the launch, including terminal settings and custom commands. |
| [`diagnostics/`](src/diagnostics/) | Builds system and storage health reports, runs supervised scans and repair tasks, and checks language resources through `localization`. |
| [`runtime_logs`](src/runtime_logs.rs) | Coordinates log queries and source visibility; `documents` prepares log content for display and `incidents` merges accessible watchdog reports. |
| [`system_settings`](src/system_settings.rs) | Defines the OS-settings backend, availability, snapshots and requests so hosts can schedule work without leaking UI state into the backend. |
| [`browser`](src/browser.rs) | Shares the SDK web address check with Editor and Explorer. The [Browser App](../../apps/browser/README.md) resolves searches and maintains the account library. |
| [`browser_download`](src/browser_download.rs) | Publishes a private download to the directory the user chose. A collision adds a numbered suffix and keeps both files. |
| [`clock`](src/clock.rs) | Advances scheduled alarms and countdowns from clock snapshots and returns due events. Profile persistence is in storage; Shell presents the reminders. |
| [`update/`](src/update/) | Orchestrates update checks, stages the Shell executable and Vim runtime, and handles replacement and rollback for protocol 5 updates. `git` reads remote history; `http` fetches update data; `release` handles Linux artifacts; `toolchain` checks source-build prerequisites; `vim` validates or installs the engine; `cancellation` cleans up or preserves transactions safely. |
| [`update/browser/`](src/update/browser/) | Checks Brave stable releases, verifies signed package checksums, stages an optional per-user Chromium engine and checks the new engine and any rollback target with a temporary profile before switching versions. Both discovery and installation reject a downgrade. Browser and Settings use the same installation path, version and download progress. Recovery checks distinguish a broken version record from a missing executable without launching the engine. See [browser engine installation](docs/update.md#browser-engine). |
| [`build.rs`](build.rs), [`build_support`](build_support.rs) | Compile the active checkout's `third_party/lsh/definitions` and supply version, commit, and dirty-state metadata for update checks. |

Both source updates and builds use [git-runtime](../git-runtime/README.md). They prefer Git on PATH and unpack a private copy when it is missing. The embedded command line keeps the user’s own tools.

Build identity follows the Git checkout and its index, including linked worktrees and packed refs. A nonempty `TUNDRAUX_BUILD_COMMIT` is the sole input for the release identity. Source archives default to `unknown`.

Callers modify state through `AppCommand` and read a consistent view through `AppSnapshot`. `clock_snapshot()` samples only time when no page snapshot is needed; `storage_config_revision()` lets hosts observe effective configuration changes without copying the configuration. `AppAction` only expresses requests to redraw, exit, reboot, or power off; Shell performs terminal restoration and process operations.

## Main state and workflows

### Explorer and Launcher

Explorer manages directories, filtering, sorting, multiple selection, the clipboard, and operation progress. Optional subfolder searches match names under the current directory and retain each result’s native path. The cancellable scan respects directory read permissions and visibility settings and skips directory links. `ExplorerTaskEngine` provides cancellation, checkpoints, and recovery for lengthy file tasks; the platform layer performs the actual copy, move, trash, and directory operations.

Copy planning rejects special files such as named pipes and sockets, including inside selected folders. Unix copy sources are opened without following final symlinks or waiting for a pipe writer. Explorer checks the opened handle is a regular file before it writes a staged copy.

Explorer's live display options are projected separately from the startup folder preference, which Shell applies when opening a new browser window.

Filtering a listing removes selections that are no longer visible. The selected count comes from the current selection, and a single selected file can remain selected while keyboard focus moves to another row.

`ExplorerFileService` shares copied and cut files across pages and app processes in the current Shell session. Workers use a bounded shared-operations backend; the services process owns the clipboard, busy state, and undo history and scopes them to that session. It records completed moves and renames within one filesystem for cross-page undo. Undo restores the location while preserving later content edits, checks the object and both parent-directory identities, and rejects replaced objects or an occupied original path without recursively scanning directories. Cross-volume moves, replacements, and directory merges cannot be undone and clear older undo records. Native paths retain their original bytes or UTF-16 units over IPC. The system file clipboard is not connected; the text clipboard does not carry file transfers.

Shell queues clipboard mutations directly to the shared service and reads its authoritative clipboard before planning Paste. File tasks wait for the shared busy reservation and publish their completed move records, consumed cut paths, and busy release together. Cached snapshots provide display state; operation requests and successful replies determine file-operation behavior.

Explorer creates and extracts ZIP, 7z, RAR, TAR, and TAR.GZ archives. ZIP, 7z, and RAR support passwords. The managed Explorer worker runs the archive codecs and reports byte progress. The file task writes into a private sibling staging directory and publishes the result after checking cancellation and the identity of any confirmed replacement. Archive passwords stay in memory and are omitted from the recovery journal.

Each Launcher command clears the previous result so the host only announces feedback from the current operation.

Home, Launcher and the text icon editor read the same drawing from a saved executable or custom command. The two rows allow five terminal cells each, including any spaces used to position characters.

Launcher validates an ICO path by reading up to 8 MiB from a regular file and decoding its icon at up to 256 × 256 pixels. An invalid file leaves the previous choice intact. The image and the text drawing are independent.

The [program registry](../shell/src/process_host/registry.rs) supplies built-in descriptors, Fluent keys and factories. This crate keeps shared document, directory, configuration and launch services. Each [application](../../apps) owns its SDK actions. Page instances allocate their fallback state only when accessed. LauncherController::resolve_launch checks the current saved entry and authorization by ID even if no Launcher page is open.

Launcher lists the built-in applications available on the current platform, plus custom Shell commands and approved external programs. Home shows user-selected shortcuts into the same catalog. Built-in application IDs identify their shared theme icons. Custom entries support a name, a 5×2 terminal-cell text icon, arguments, a working directory, and retained output after exit. Each new custom command uses the current Command Line interpreter unless the user selects a separate shell for Launcher. Approved executables still launch directly.

### Editor and scripts

| Modules under [`src/editor/`](src/editor/) | Responsibility |
| --- | --- |
| `document`, `state`, `controller` | Own the document and its metadata, open-document state, and editor commands and effects |
| `pdf_preview` | Parse PDFs with hayro and render pages at the requested size and rotation directly into shared RGBA buffers. Page batches reuse fonts and image resources. |
| `source_buffer`, `source_changes`, `line_changes` | Store source text and history; represent changed line ranges for incremental work and compare against saved text for line markers |
| `syntax`, `c_syntax`, `search`, `soft_wrap`, `json_format` | Compute highlighting, C lexical tokens, matches, visual row mapping, and JSON formatting |
| `background`, `recovery` | Run revision-tagged computations and I/O away from the UI loop; persist and claim recoverable drafts separately |
| `rich_document`, `rich_edit`, `markdown_codec`, `markdown_reading` | Parse, edit and serialize structured Markdown and prepare read-only views of source drafts. |
| `reading_media` | Prepare local images, heading glyphs, LaTeX formulas and Mermaid diagrams for the Markdown reader. |
| `office_preview`, `preview_image` | Read binary and Open XML Word, Excel and PowerPoint files, including templates and Excel binary workbooks. Decode embedded and standalone pictures into bounded previews and shared thumbnails. |

The editor handles user-visible characters as graphemes, using save snapshots tied to an exact revision and separate recovery records. Bytes written externally by Vim enter the same atomic save workflow through `SaveSnapshot::external_bytes`, without re-encoding or changing line endings.

Ordinary Markdown opens as editable source. A worker prepares a snapshot of the current draft and the positions used to navigate and select rendered text. Saving and recovery still use the source buffer, and switching back restores its cursor, selection, scroll position, and edit history.

Opening a text file counts its line endings once and measures terminal widths directly from the text chunks. When the editor imports rich text, it indexes source lines once for all paragraphs, tables, and code blocks. Office previews use a single rich-text projection for the first frame and its word count.

The tall PNG decoder writes each sampled scanline into RGBA strips of up to 512 display pixels in height. The preview applies image orientation, supports interlacing and the first animation frame, and scales very large inputs to keep up to 32 megapixels of preview data. Enlarged color-block previews sample the prepared RGBA pixels directly.

Office tables use the rich editor's table model. Word cell paragraphs and explicit line breaks display on separate lines, and nested table text stays inside its containing cell. Superscript and subscript digits and common operators use Unicode glyphs. Other text in superscript or subscript runs is displayed on the baseline.

Explorer's default editor associations use the built-in suffixes and LSH's filename and path patterns, including `Cargo.lock`, `Gemfile`, and `.git/config`. A custom or empty suffix list takes precedence. Local video files open as read-only previews. The editor and Explorer icons share the video suffixes from Storage, keeping `.ts` for TypeScript and `.m4a` for Music.

Standalone raster previews retain up to 4096 pixels on the longest side. Tall PNGs use their separate strip decoder and keep up to 4096 pixels across the reading width. Embedded document pictures retain their smaller shared budget.

HEIC still photos support nominal 48 MP originals up to 8064 × 6048 pixels by area. Large HEICs use a suitable embedded thumbnail when present, otherwise the bundled Rust decoder applies the primary image's crop, rotation, and mirroring before downsampling to a 1536-pixel preview.

Editor Copy and Cut produce a text clipboard request. The host applies the selection deletion after a successful Cut write, so a failed request leaves the document and selection intact.

Editor calculations, Explorer tasks, and diagnostic results notify an optional host event loop after publishing their results. Domain code uses the platform notifier and does not depend on Shell.

Script state stores the interpreter, arguments, breakpoints, run ID, and pause ID for each document. Editing, undo, and redo move breakpoints; results from an old run or pause location do not overwrite current data.

Update and rollback restarts carry the active Shell username, configuration file and temporary settings into the replacement process.

### Updates and logs

Updates prepare Shell and the complete `vim/` together, validate the Vim bundle, and roll back on failure or startup timeout. On Windows and portable Linux, [v2.3.0 can install v3 in place](docs/update.md#installing-v3-after-v2). Both versions use the same user data directories. Linux Release updates unpack the verified archive directly into the installation transaction and flush the complete payload before recording it as ready. Vim installation packages are checked for SHA-256, directory contents, and the pinned version; Windows also checks the iconv DLL, license, and source code.

The restarted desktop receives the update result and acknowledges startup. On Linux, a successful portable update also installs the target build's `README-LINUX.txt`. A rollback retains the guide for the restored build. New app windows and later desktop restarts start with a fresh environment.

Source updates can build a commit from any branch in the public remote history. Git reads the history and draws its branches and merges without checking out files. After confirmation, the updater downloads and builds the selected commit. It reuses a complete installed Vim when its upstream metadata matches the selected source's pin. Cargo and Vim output goes to an `update-*.log` file that remains after build failure or cancellation.

Runtime logs merge failure reports that the user is authorized to access at the highest severity, `Critical`, sort them by time, and respect report access restrictions. A read-only Editor window can use the original selection and filters to refresh a log snapshot.

## Documentation

- [Application state and built-in applications](docs/applications.md)
- [Application self-updates](docs/update.md)
- [Update tests](docs/update-tests.md)
- [Editor and script workspace](../../docs/source-editor.md)
- [Saving system configuration](../platform/docs/system-config.md)
- [Workspace architecture and crate boundaries](../../docs/README-TECHNICAL.md)

## Validation

```sh
cargo test --locked -p app
```

Use the named integration tests `editor`, `explorer`, `launcher`, and `script` for those workflows. Update tests reject legacy journals and check that a current journal records the Vim transaction. Update and Vim installation tests run offline with fixtures for validation, cancellation, file safety, and rollback. Run workspace tests when changing cross-crate commands or shared types.

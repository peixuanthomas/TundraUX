# TundraUX technical documentation

TundraUX is a Rust terminal workspace. Shell owns the desktop, core tools and final display. Lightweight views share its process. File, document and browser sessions run in supervised workers, as do independent SDK applications. See the [documentation index](README.md) for installation and day-to-day use.

- [Building and running](#building-and-running)
- [Process architecture](#process-architecture)
- [Crate responsibilities](#crate-responsibilities)
- [How operations flow through the workspace](#how-operations-flow-through-the-workspace)
- [Where to make changes](#where-to-make-changes)
- [Validation](#validation) · [Linux packaging](#linux-packaging) · [Troubleshooting](#troubleshooting)

## Building and running

The [workspace manifest](../Cargo.toml) uses Rust edition 2024 and needs **Rust 1.95** or newer. To build and launch the current checkout, run this command from the repository root.

```sh
cargo run --locked -p shell --bin tundra-shell
```

Use `cargo build --locked -p shell` to build without launching. The desktop and command line share `target/debug/tundra-shell` (`tundra-shell.exe` on Windows). Append `-- doctor` to the run command to check the environment. For a release build, add `--release` to the Cargo commands and use `target/release` instead of `target/debug`.

### Terminal and optional features

Use an interactive terminal of at least **108 columns × 20 rows**. The bars and frame leave 106 × 16 cells for one app. Two windows fit side by side at this size. [Three columns](user-guide.md#navigate-and-arrange-windows) need 146 × 20 cells and a four-window grid needs 108 × 39. A child terminal can require more space. Mouse and touch input depend on the host terminal forwarding those events.

| Feature | What you need |
| --- | --- |
| Graphics | The Linux screenshots use Kitty with image icons enabled. A terminal that supports Kitty graphics, Sixel or iTerm2 images can display graphics directly. See [first-run setup](user-guide.md#install-and-start) for icon selection and fallback. |
| Browser | Open Browser in Launcher, choose **Download and install**, and let TundraUX verify and start the Chromium engine. See [browser setup and views](user-guide.md#visit-a-site). |
| Music | Choose an available audio output. See [playback and queue controls](user-guide.md#play-a-local-queue). |
| Local video | Windows x64, Linux x86_64 and macOS Apple Silicon builds include [FFmpeg and FFprobe](../third_party/ffmpeg/README.md). The first video open needs about 16 MB of writable cache space. See [video playback](source-editor.md#video-playback). |
| Vim mode | For a debug build, run `python3 scripts/build-vim.py --output target/debug/vim`. On Windows, use `python` and the MSVC toolchain. Cargo builds the standard editor without this step. See the [Vim build guide](packaging/vim.md). |
| Linux system tools | Available actions depend on the host's services, installed tools and account permissions. See [Linux management](../crates/platform/docs/linux-management.md) and the [Linux runtime guide](packaging/linux/README-LINUX.txt). |

## Process architecture

```mermaid
flowchart LR
    Terminal[Host terminal] <-->|Input and final frame| Shell[Shell worker]
    Guardian[Guardian: tundra-shell entry process] -->|Starts and supervises| Shell
    Shell <-->|Bounded in-memory queues| Views[Setup, Home, Launcher, Clock and Settings threads]
    Guardian -->|Starts and supervises| AppHost[Isolated core sessions and SDK apps]
    Guardian -->|Starts and supervises| Services[SessionServices worker]
    Shell <-->|Viewport, input, frames, close| AppHost
    Shell <-->|Shared state and metrics| Services
    AppHost <-->|Shared state and operation requests| Services
    AppHost -->|PTY or ConPTY| Child[CLI, Vim, script, or external terminal program]
    AppHost -->|PCM| Output[Audio output device]
    AppHost <-->|Private pipes| Browser[Sandboxed headless Chromium]
    CLI[tundra-shell command] -->|Opt-in UI control| Shell
    CLI -->|Watchdog list or kill| Guardian
```

| Process | Owns | Source entry |
| --- | --- | --- |
| Guardian | Worker identities, liveness checks, process-tree cleanup, and terminal recovery if Shell exits unexpectedly | [shell main](../crates/shell/src/main.rs), [process host](../crates/shell/src/process_host/) and [watchdog supervisor](../crates/watchdog/src/supervisor.rs) |
| Shell worker | Terminal input and output, workspace and global controls, lightweight views and system snapshots | [Shell runtime](../crates/shell/src/session/runtime.rs) and [workspace](../crates/shell/src/workspace/) |
| Isolated worker | Explorer, Editor including scripts, Browser or an independent SDK app. Owns page state, rendering, tasks and child processes | [AppHost](../crates/shell/src/app_host/mod.rs) and [controllers](../crates/shell/src/session/controller/) |
| SessionServices worker | Session-wide configuration, profile, clock, file-operation state, and distribution of system snapshots | [session services](../crates/shell/src/session_services/) |
| CLI | Standalone commands, the embedded REPL, and internal helper entry points dispatched to the owning crates | [CLI main](../crates/shell/src/command_entry.rs) and [runner](../crates/shell/src/cli/runner.rs) |

Each local view shares Shell’s immutable language and asset snapshots. It receives its own authorization scope, pending writes and input acknowledgements through the existing session connection. The guardian only assigns worker identities to separate processes. Force-closing a local view disconnects its queue and leaves the desktop running.

The OS account that launches the app owns the run. Startup resolves its identity, checks for interrupted updates, starts the workers, then loads assets and saved preferences. A user who has not finished setup sees the appearance setup before Home. Closing an app runs its save and task checks; the guardian can stop an unresponsive worker on its own. See [Shell session lifecycle](../crates/shell/docs/session.md) and [watchdog runtime](../crates/watchdog/docs/runtime.md).

`RunId` identifies a guardian run, `SessionId` one window opening within it, and `PageInstanceId` a page inside that window. Opening a file picker creates a page in the caller. The caller keeps its window ID, taskbar position and process. `WorkerId` carries a process generation, and `LayoutGeneration` identifies the viewport. The host uses these to discard stale work after a page closes, a process exits, or a pane resizes.

## Application templates

Shell contains nine [core components](../crates/shell/src/components/). Home, Launcher and Setup are layers outside the split tree. Clock and Settings are lightweight views. Explorer, Editor, Script Editor and Browser run their full sessions in isolated processes to contain document processing, filesystem work and browser failures. These components call their shared rules directly. They supply metadata for shortcuts, help, translations and supported platforms.

The [application registry](../crates/shell/src/process_host/registry.rs) registers the [16 independent SDK apps](../apps/), including the opt-in [Example App](../apps/example/README.md). Both sets of entries share a launch catalog, the UI Kit, focus rules and Fluent resources. Hiding a view stops drawing and keeps delivery of background results tied to the originating instance.

An App receives a launch and typed events. It returns page data, operations and service requests through [the SDK](../crates/sdk/README.md). The host validates requests and gives the template the available space, language and theme. The renderer chooses control placement and computes hit areas, focus, masks and accessibility controls. An App has no terminal handle or drawing callback. See the [entry inventory and migration checks](template-migration.md).

The [shared lifecycle](../crates/shell/src/app_host/lifecycle.rs) checks the session, tracks visibility and viewport generation, orders input and service replies, negotiates close and emits window frames. The [list and player adapter](../crates/shell/src/app_host/controls/) holds only its SDK instance, controls and services. The [page adapter](../crates/shell/src/app_host/pages.rs) attaches window-local navigation and the runtimes required by the selected content. Both adapters use the same event loop. Local windows exchange owned frames in memory. Isolated workers use the bounded window transport. The [registry](../crates/shell/src/process_host/registry.rs) links concrete factories, service requirements, resources and SDK rules. A [local list action](app-host-validation.md#adding-an-application) needs one catalog entry and no new protocol message.

## Crate responsibilities

The workspace members are declared in [Cargo.toml](../Cargo.toml). Each crate README maps its modules, entry points, and targeted checks.

| Area | Crate | Responsibility |
| --- | --- | --- |
| Workspace | [shell](../crates/shell/README.md) | Binary entry, guardian integration, worker event loops, pages, input routing, and final terminal composition |
| Workspace | [apps](../apps/) | Application rules, template data, localized commands and tests for each independent entry |
| Workspace | [tundra-sdk](../crates/sdk/README.md) | Public lifecycle, templates, requests, service results and retained messages |
| Workspace | [session-core](../crates/session-core/README.md) | Per-instance storage and notifications |
| Shared services | [document-engine](../crates/document-engine/README.md) | Text changes, revisions, saves, recovery and previews |
| Shared services | [file-service](../crates/file-service/README.md) | File listings, transfers, archives, shared clipboard and undo |
| Shared services | [launch-service](../crates/launch-service/README.md) | Installed targets, authorized launch records and icon validation |
| Shared services | [diagnostic-service](../crates/diagnostic-service/README.md) | System and storage checks, repairs, filtered log and incident data |
| Shared services | [update-service](../crates/update-service/README.md) | Download, verification, installation and rollback |
| Workspace | [terminal-types](../crates/terminal-types/README.md) | Shared terminal input, snapshots and styles for the emulator, Vim, script output and UI |
| Workspace | [ui](../crates/ui/README.md) | View models, components, layout, hit geometry, rendering, and frame capture |
| OS and data | [platform](../crates/platform/README.md) | Native paths, files, processes, terminals, system capabilities, and typed management backends |
| OS and data | [storage](../crates/storage/README.md) | Versioned application documents, atomic writes, normalization, recovery, and session configuration adapter |
| OS and data | [identity](../crates/identity/README.md) | Current OS user, session identity, and workspace permission decisions |
| OS and data | [auto-admin](../crates/auto-admin/README.md) | Approval state, interactive task input, authorization handoff, cancellation, and results |
| Native runtimes | [terminal-runtime](../crates/terminal-runtime/README.md) | Host terminal guards, child PTY/ConPTY, input encoding, emulation, and snapshots |
| Native runtimes | [audio-runtime](../crates/audio-runtime/README.md) | Music queue, Symphonia decoding, track metadata and miniaudio playback devices |
| Native runtimes | [video-runtime](../crates/video-runtime/README.md) | Local video metadata, FFmpeg decoding, seeking and playback timing in Video Player |
| Native runtimes | [browser-runtime](../crates/browser-runtime/README.md) | Chromium lifecycle, tabs, accessible page content, screencast, input and transfer events |
| Native runtimes | [vim-runtime](../crates/vim-runtime/README.md) | Real Vim process, buffer bridge, and requests for application-managed saves |
| Native runtimes | [script-runtime](../crates/script-runtime/README.md) | Linux interpreter execution and bashdb integration, with debugger events and separate terminal I/O |
| Services and resources | [system-services](../crates/system-services/README.md) | Shared system, time, and weather models; optional collection, polling, and caching runtime |
| Services and resources | [time](../crates/time/README.md) | System or HTTP-derived time, monotonic advancement, and timezone conversion |
| Services and resources | [weathr](../crates/weathr/README.md) | Weather scenes, embedded idle display, and a standalone display API |
| Services and resources | [ascii-assets](../crates/ascii-assets/README.md) | Asset discovery, distribution, validation, and repair for themes, artwork, icons, and fonts |
| Services and resources | [i18n](../crates/i18n/README.md) | Fluent catalogs, message contracts, language snapshots, fallback, and resource repair |
| Supervision and IPC | [watchdog](../crates/watchdog/README.md) | Worker supervision, owned tasks, panic boundaries, resource cleanup, and operation recovery |
| Supervision and IPC | [runtime-log](../crates/runtime-log/README.md) | Shared runtime events, redaction, retention, queries, and export |
| Supervision and IPC | [workspace-protocol](../crates/workspace-protocol/README.md) | Private worker IPC, bounded framing, and the separately versioned watchdog CLI messages |
| Supervision and IPC | [shell-control](../crates/shell-control/README.md) | Public local UI-control request, response, and snapshot types |

Each independent App depends on the SDK alone. For example, Music requests a file or folder through a typed SDK effect. The host presents the Shell Explorer picker inside Music while continuing playback. Editor and Browser use the same picker for document selection, save destinations, uploads and downloads. An open Explorer window is never required. Directory enumeration, clipboard and transfers use the file service.

While Browser is running, it applies Settings requests to its live profile. When Browser is closed, Shell runs profile changes and engine maintenance in supervised background jobs. Clock reminders also continue independently of a visible Clock window.

Shell enables the `system-services/runtime` feature to collect and distribute system and weather data. Weathr uses the model-only interface. `workspace-protocol` and `shell-control` define wire types. `platform` owns the local transport and peer checks. `watchdog` has no dependency on `platform`.

## How operations flow through the workspace

### Input and rendering

Shell handles window controls and global overlays first. It sends page input to the focused view. The host resolves control actions, forwards native keys when required and calls the active application. [Page bindings](../crates/shell/src/session/page_state/bindings.rs) associate focus, key and pointer routes, reflow, content and close checks with the active page. [Presentation](../crates/shell/src/session/presentation/template.rs) reads the selected binding. The list and player templates use the SDK page directly. [UI](../crates/ui/src/screens/shell/content.rs) draws and captures controls together. Shell checks the layout version before composing the returned frame. See [input routing and composition](../crates/shell/docs/session.md#input-and-event-loop).

Opt-in `tundra-shell ui` uses this same input path. It reads snapshots of actual frames and never calls page operations directly. The guardian endpoint used by `tundra-shell watchdog` is separate and stays available when Shell is unresponsive. See [UI control](../crates/shell/docs/ui-control.md) and [watchdog commands](../crates/shell/docs/commands.md#watchdog).

### Persistent and shared state

The `storage` crate versions application documents and `platform` supplies native paths and file primitives. Managed windows get configuration and profile data through SessionServices, which checks revisions before committing writes and publishes the persisted result. Other processes can use local storage. Search text, a cursor, or an unsaved editor draft is window-local state owned by its page. SessionServices shares the text clipboard across local and isolated views for the active login. Explorer windows also share a separate file clipboard and safe move and rename history. See [storage](../crates/storage/README.md) and [Explorer's shared operations](../crates/file-service/README.md).

Editor saves use a snapshot of one revision. Both the standard editor and Vim go through the application save path, so a successful older save cannot clear newer edits. Recovery drafts stay separate from saved files. Protected OS configuration follows its own validation, authorization, backup, and recovery path. See [editor internals](editor-scalability.md), [Vim runtime](../crates/vim-runtime/README.md), and [system configuration](../crates/platform/docs/system-config.md).

### System operations and failures

A management backend declares its available queries, actions, and target identities. UI or CLI picks a typed operation. AutoAdmin handles approval and task interaction when needed; the platform backend enforces OS permissions and runs the fixed action. Long work runs under watchdog ownership. The host accepts a result only for the original request and owner, then refreshes what is on screen. See [Linux management](../crates/platform/docs/linux-management.md) and [AutoAdmin workflow](../crates/auto-admin/docs/workflow.md).

Task history, runtime logs, and incidents serve different needs. Task history stores operation summaries and captured output; runtime logs record structured application events; watchdog records incidents and operation checkpoints. A process failure does not imply a write was rolled back. Inspect the actual state or the operation journal before retrying a write. See [task history](../crates/platform/docs/task-history.md), [logs](../crates/runtime-log/docs/logs.md), and [recovery](../crates/watchdog/docs/runtime.md).

## Where to make changes

| Change | Start here | Verify |
| --- | --- | --- |
| New key binding, page transition, or dialog action | Shell's input/router and page controller; shared components in `ui` | Focus, modal priority, key and pointer paths, and ownership of late results |
| Domain behavior such as an edit, alarm, or file workflow | The owning [Shell component](../crates/shell/src/components/) or independent App under `apps/`. Shared I/O belongs in the matching service or `platform` | Domain tests for the command and an app-host test for the user flow |
| Layout, view model, or new visible text | `ui`, Shell presentation, and paired Fluent resources under `ascii-assets/assets/locales/` | [UI requirements](UI-requirements.md), action geometry, narrow/wide characters, and [localization checks](../crates/i18n/docs/localization.md#validation) |
| OS query, write, or privileged command | Native `platform` backend and `management` types; use AutoAdmin for task interaction | Target platform tests and isolated acceptance checks for system writes |
| Configuration or shared-state field | `storage` document; SessionServices and protocol when the field crosses workers | Existing and invalid documents, stale revision handling, and persistence before publication |
| Child-terminal or worker protocol | Owning runtime, `workspace-protocol` for managed IPC, `shell-control` for public UI control | Bounds, lifecycle and cleanup, stale generations, and the relevant real-terminal tests |

UI renders user-visible text through i18n. Keep command syntax, file paths, and protocol values literal across languages. Text stays Unicode: the editor moves by grapheme cluster, layout uses terminal-cell widths, and images need a text fallback. Background tasks should state whether they are safe to replay and publish a result before waking the UI.

## Validation

Use the [testing guide](testing.md) to pick checks for the crates or workflows you touched. For workspace code changes, the baseline is:

```sh
cargo fmt --check
cargo check --workspace --locked
cargo test --workspace --locked
cargo build --locked -p shell
python3 scripts/check-localization.py
bash scripts/check-weathr-dependency-boundary.sh
```

Run platform-specific checks in their own environment. A Linux PTY test covers terminal I/O, not physical terminal graphics, Windows ConPTY, or authorization on another platform. Add `--offline` to Cargo when dependencies are already cached.

## Linux packaging

On Linux x86_64, build Vim and create the portable archive:

```sh
python3 scripts/build-vim.py --output target/release/vim
bash scripts/package-linux.sh
```

The [packaging script](../scripts/package-linux.sh) writes two archives and `SHA256SUMS` to `dist/` by default. Set `TUNDRAUX_DIST_DIR` to change the output directory or `TUNDRAUX_VERSION` to override the version in the archive names.

For new installations, extract the archive ending in `-linux-x86_64-portable.tar.gz`. It holds `tundra-shell`, `assets/`, `vim/`, the installation marker, `install-tux.sh`, licenses, and the runtime guide. Portable v2.3.0 installations can update to v3 in place. See [application self-updates](../crates/update-service/docs/update.md) for replacement and rollback.

## Third-party components

| Component | Integration |
| --- | --- |
| [Crossterm](../third_party/crossterm/TUNDRA_PATCH.md) | Host input message boundaries, timeouts, limits, and diagnostics |
| [interprocess](../third_party/interprocess/TUNDRA-PATCHES.md) | Local IPC dependency for platform transport and cleanup |
| [vt100](../third_party/vt100/TUNDRA_PATCH.md) | Terminal parser with local scrollback fixes, used by AutoAdmin |
| [WezTerm terminal core](../third_party/wezterm-term/TUNDRA_PATCH.md) | In-memory child-terminal emulation and embedded I/O changes |
| [LSH](../third_party/lsh/TUNDRA-NOTICE.md) | Syntax highlighting for source files |
| [bashdb](../third_party/bashdb/TUNDRA-PATCHES.md) | Bundled Linux Bash debugger and local bridge fixes |
| [Bundled Vim](packaging/vim.md) | Pinned upstream engine built outside Cargo and shipped with its runtime and license |

The workspace `[patch.crates-io]` entries list the patched Cargo dependencies. Project code uses [GPL-3.0-only](../LICENSE); Weathr uses [GPL-3.0-or-later](../crates/weathr/LICENSE.weathr). Check the component notices and licenses before changing bundled code or assets.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| Terminal reports insufficient size | Enlarge it or minimize extra panes. Check window minimums and child applications if it already exceeds 108 × 20. |
| Paths, permissions, or capabilities differ from expectations | Run `tundra-shell doctor` and `tundra-shell debug paths`. See [platform integration](../crates/platform/docs/integration.md). |
| Shell or an app stops responding | Use [watchdog commands](../crates/shell/docs/commands.md#watchdog) from a second terminal under the same account. If terminal modes are left incorrect, reset the terminal and inspect the incident report. |
| Configuration or state is damaged | Review the reported paths and backups. Use [storage recovery](../crates/storage/README.md#safe-saving-and-recovery) before considering [resetting all application data](../crates/shell/docs/commands.md#data-reset). |
| Graphical opening fails on Linux | Check the terminal session and desktop helpers in the [Linux runtime guide](packaging/linux/README-LINUX.txt). |

# shell

`shell` provides `tundra-shell` and owns the [desktop and core tools](src/components/). A window ID identifies a view. The [execution policy](src/app_host/local.rs) chooses a managed thread in Shell for Setup, Home, Launcher, Settings and Clock. Full Explorer, Editor, Script Editor and Browser sessions run in supervised processes to isolate expensive operations. Independent SDK apps also use isolated workers. Shell reads terminal input and composes the final display. See the [process diagram](../../docs/README-TECHNICAL.md#process-architecture).

The [host state](src/host_state/) stores session data and the service handles for each window. It uses [session-core](../session-core/README.md) for instance storage and notifications. The [App and service guide](docs/applications.md) identifies where edits, file operations, launches and diagnostics are decided and performed.

Run `tundra-shell` to open the desktop, or pass a [command](docs/commands.md) such as `tundra-shell doctor`. Use `tundra-shell help` for the command list and an overview of desktop startup. In Command Line, press Enter on an empty line or enter `/` to see the available commands. Enter `/config`, `/config set` and `/config set motion` in turn to see the subcommands, required arguments and accepted values. Input errors name the problem and mark the argument under the command.

[Shell UI commands](docs/ui-control.md) return distinct argument errors for unknown commands, unsupported options, missing values, duplicate options, invalid values and conflicting targets. Messages name the required option or syntax in the active language.

The wizard takes its initial focus from the enabled fields and actions of the current step before the first frame, so suspending and resuming the screen preserves focus.

The built-in management apps provide device administration and task interaction. The toolbar and the More menu share disabled reasons. The menu exposes the reason in the label read by UI automation. Launcher and AppHost both check the current session’s `ExecuteCommandLine` permission before opening Command Line. The terminal runs as the signed-in system user. Press Tab to accept the gray completion at the cursor. The hint in parentheses disappears when the text is inserted.

In Command Line, [`/open <appname>`](docs/commands.md#opening-an-app-in-a-new-window) requests a new window by app ID or display name. The host accepts requests from its own embedded prompt, checks the same catalog as the split chooser and uses the normal Launcher checks for saved commands. Browser, Music and Video Player each reuse their own window.

The built-in `/shutdown` and `/reboot` commands request a normal workspace close, optionally after a delay. Reboot accepts new launch options for the replacement Shell, with validation before the current session closes.

## Opening files and media

[Settings → Default apps](../../docs/user-guide.md#choose-default-apps) lists extensions with their current handlers. In the app picker, Esc or Cancel returns to the extension list without changing the selection or search. Choosing an app saves it immediately. **Custom command** opens a field for the command before saving.

Explorer resolves the longest custom suffix first and uses its built-in rules for unconfigured files. A user command runs directly in a separate terminal. The host inserts native paths in list order after parsing arguments and checks access to every target. A shared command runs once for a selection.

**Settings → System → Open configuration file** sends the active TOML directly to Editor. The editor validates the draft and submits a conditional write to SessionServices. Successful edits retain the original TOML formatting and propagate through the shared configuration snapshot. Rejected edits leave the document dirty with an explanation.

By default, opening an `.html` or `.htm` file in Explorer launches a separate window with the filename as its title. The page fills the window without a tab strip, address bar or browser footer. It uses the installed browser engine and offers installation if needed. Terminals with image support show Chromium's rendered page. Other terminals show interactive text. Each window uses a temporary profile and leaves Browser history and saved tabs unchanged.

An Explorer picker can return one file, several files in display order, a folder or a save destination. Confirm with F10 or the toolbar. The picker uses the selected paths when keyboard focus moves independently. It never sends a file to an application while choosing a name or destination.

The picker stays inside the caller’s window. Editor and Browser check the page, document or transfer identity before applying a result. Cancelling a Browser close during a download keeps the picker and its current selection. Music and Video Player use the same picker through the SDK and keep playing while it is open. Closing the caller also releases the picker.

[Music](../../apps/music/README.md) runs in a single AppHost. Explorer sends native audio paths to the registered player. The first and subsequent file selections use the same message, including when the window is minimized. Its audio worker stops when the host exits. Old Music (New) pins restore Music.

Click the top bar status during playback to see the current song and control Music from the notification panel. Click or drag the timeline to seek, or focus it with Tab and use Left or Right for five-second steps. Previous, Play/Pause and Next keep the panel open. **Open player** returns to the window that owns the displayed track. Stopping playback or closing the window removes the mini player.

The [player template](../ui/src/player/mod.rs) handles Music button presses on release, keyboard focus and slider previews. The player keeps track selection during reordering and follows the active output when devices change order. A modal or a loss of pointer capture cancels slider previews and releases a browser drag outside the page.

## Browser

[Settings maintenance](src/session/browser_host/offline.rs) shares the engine operations with Browser. When the browser is closed, configuration changes and engine checks run in the background without a hidden window. An explicit browser launch waits for pending profile writes or engine changes.

[BrowserHost](src/session/browser_host.rs) starts one managed Chromium process on demand, using a private profile for the current UX account. Browser supplies bookmark drafts and navigation targets, tracks downloads and decides when to request a destination or show a published file. The host owns the file picker and delivery workers. Closing a background tab preserves the active page. Use the wheel over the tab strip to reveal more tabs. On new tabs, arrows navigate bookmarks and Enter opens the selected site. Address bar searches default to Google and respect saved provider choices. When no engine is installed, **Download and install** starts an installation from Browser itself. If the automatic version check is still running, the installer waits for its result. Cancelling the check also cancels the pending installation. Engine settings expose only valid keyboard actions. Invalid install or rollback requests preserve the session and downloads. Explicit data deletion can clear a corrupt account record. Closing a window during an engine installation or an approved download requires confirmation. Automatic version checks never block closing. The [native integration test](src/session/browser_host/tests.rs) serves a local page and checks profile isolation and capture suspension.

Normal Browser close waits for preference changes already accepted from Settings. If a change arrives during close, the workspace keeps it for the same login and applies it to the browser profile after exit. Cancelling close routes it back to the live browser.

Browser uses the TundraUX display language for web requests and regional formats. It uses the configured TundraUX time zone, with UTC as the default if the setting is empty or invalid. Changes apply to all tabs. Refresh an open page to request it in the new language. Sites may use their own language settings.

An open Browser window suspends the Shell's idle weather screen, even when minimized. Closing the last Browser window starts a fresh timeout using the existing setting.

When a window starts, Shell waits for its welcome message and sends initialization and the latest viewport before queued requests such as browser status.

**More → Browser settings** opens **Settings → Application settings → Browser** below the source window. If the split will not fit, closing Settings restores the prior window layout. [Browser settings](src/session/browser_settings.rs) sends changes to the running browser, including when covered. Requests made while Browser is closing wait for its decision. Cancelling the close returns them to Browser. After exit, Shell applies them to the same account in the background.

**Restore previous tabs** defaults to off. When enabled, Browser remembers open HTTP and HTTPS addresses at close and reopens them in order. The first page uses the startup tab. Blank tabs are skipped, so closing with only blank tabs leaves one new tab on the next launch. A link that opens Browser follows the restored pages.

Browser starts in original view with image icons and text view with ASCII icons. Its view switch applies only to the current window. Closing and reopening Browser restores the global default. Reading mode requests a filtered text snapshot and, on supported terminals, the pictures already loaded by Chromium. Browser requests reading mode and records visits. The UI template chooses the runtime view and enables pictures according to current terminal support. Shell keeps selection and search in the window. Reading ends on document changes. On terminals that report alternate key codes, shifted punctuation follows the active keyboard layout when typing an address or editing a file. The status bar distinguishes HTTP 403 and 429 from DNS failures. **More → Open in system browser** checks external-open permission and passes only the displayed HTTP(S) URL. The system browser has its own cookies.

The [browser controller](src/session/controller/browser/) routes keyboard, pointer and clipboard input to the focused control. A change of document, field or dialog cancels pending screen keyboard presses. When a web snapshot rebuilds the text layout, a pending row press is cancelled before release can activate the new row. Select fields support filtering and submit the chosen DOM value. Find steps between text matches or uses Chromium in the original view. Hidden pages pause capture and an unchanged capture size preserves the last frame.

In Browser's original view, Esc reaches the focused web page and exits fullscreen even if the page is still loading. A pending drag, the address bar or an open panel handles Esc first. Unassigned function keys and Insert also reach the page.

Browser forwards the first click immediately. A second press within 500 ms of release and one cell on the same web page counts as a double click, including during video playback. When Browser has focus, Shell keeps both ends of a mouse movement so hidden playback controls can appear again.

Explorer returns file selections to the original request. It resolves requested downloads in the initial directory listing, including an explicitly selected hidden file. Only built-in viewers can open a download and a missing file cannot launch on a later refresh.

Explorer's address field and web links in rich text open in Browser. Shell queues incoming links during startup or a confirmation, then runs the tab commands Browser returns in order. The host passes each snapshot to the web template for address and focus updates and sends completed visits to the registered library. Changing tabs preserves cleared history.

## Launch options

`tundra-shell --user demo --config ./demo.toml --set language=zh-CN --set top_bar.show_time=false` selects independent TundraUX data and an existing configuration file. Omit any option you do not need. The default user uses the existing system-account data. New names open first-run setup. The actual OS account supplies the home directory and permissions. All windows, the built-in CLI, and Shell restarts share the selection.

Explicit appearance fields in the file override personal preferences. Values passed with `--set` stay fixed until the run ends. List field names and types with `tundra-shell config options`.

## Module structure

| Location | Responsibility |
| --- | --- |
| [`src/main.rs`](src/main.rs) | Binary entry: arguments, Linux identity checks, interrupted update recovery, worker dispatch, restart, reset, and updater handoff |
| [`startup/`](src/startup/) | `launch_args` parses public flags; `linux_startup` checks identity and root confirmation; `terminal_size` measures the minimum. `startup_banner` draws the frost animation and startup logo. |
| [`process_host/`](src/process_host/) | `guardian` creates workers and recovers the terminal; `client` connects each worker; `transport` handles managed IPC and bounded window codecs; `event_loop` wakes hosts. `delegated` registers Linux CLI children; `desktop` delegates Windows desktop opens to the guardian. |
| [`input/`](src/input/) | `terminal_events` maps Crossterm into UI events; `terminal_batch` drains and coalesces them. `input_events`, `shell_commands`, `shell_components`, and `shortcuts` define Shell routing vocabulary. |
| [`components/`](src/components/) | Core desktop behavior, translated resources, commands and tests |
| [`workspace/`](src/workspace/) | Window selection, layout, layer placement, input and worker lifetime |
| [`app_host/`](src/app_host/) | Shared view lifecycle, local view runner, application adapters and isolated worker entry point |
| [`session/`](src/session/) | Interactive Shell loop, page controllers, navigation, services and frame composition |
| [`session_services/`](src/session_services/) | `server` and `state` own shared revisions, persist writes, and handle file-operation requests. `clock` manages shared clock state. `client`, `client_worker`, and `client_jobs` exchange requests and publish cached snapshots or completion receipts. |
| [`notification_center`](src/notification_center.rs) | Shell-facing notification types |
| [`previews/`](src/previews/) | Local debug programs for common controls, the on-screen keyboard and [inline text effects](docs/previews.md#inline-text-effects). Rolltext uses the theme accent unless you pass `--color`. |
| [`build.rs`](build.rs) | Copies the active checkout's UI resources beside `tundra-shell`. |

### Session modules

| Area | Modules under [`src/session/`](src/session/) | Responsibility |
| --- | --- | --- |
| Host loops | `runtime`, `construction`, `ui_state` | Drive Shell and AppHost, construct their initial state, and store host-specific UI state |
| Window management | `window_state`, `window_launch` | Track live windows, split topology, focus, Ctrl+W, taskbar and chooser state, viewport generations, and managed launches |
| Pages | `navigation`, `page_state`, `page_lifecycle`, `tasks` | Keep the opening path and per-instance state, run close checks, and associate each job and reply with its owner |
| Page actions | `controller/`, `queries`, `services_client`, `clock_workspace`, `localization` | Dispatch page commands, consume background work, and bridge session snapshots, clock state, and language to a window |
| Native child hosts | `command_line_runtime`, `vim_host` (including `install`), `script_host` | Start and poll the runtime for each window; handle terminal input, editor synchronization or script results, and cleanup |
| Frame and output | `presentation/`, `compositor/`, `automation`, `redraw` | Build view models, combine app frames and global UI, capture automation state, and choose when a new frame is needed |
| Dialog and motion state | `overlays`, `overlay_focus`, `overlay_input`, `motion_effects`, `panel_motion`, `spring_progress` | Order dialogs, intercept input, restore focus, and track visual transitions |
| Special surfaces | `screen_keyboard`, `screen_saver` | Own the visible keyboard target and track idle weather and wake state |

Packages offers Add to Launcher after a successful install and for selected packages in Installed. A batch lets the user pick a package. Multiple commands open a searchable list. A single command fills the existing custom Launcher form, and an empty result leaves the command editable. The Shell saves the entry when the user confirms.
The native package adapter uses the SDK package rules registered by the app for scope, availability and operation labels before it checks native records and permissions.

### Page controllers

| Modules under [`session/controller/`](src/session/controller/) | Responsibility |
| --- | --- |
| `input/`, `background` | Shared hit testing, focus traversal, pointer capture, Home viewport and navigation input, command dispatch, and polling of accepted results |
| `editor/`, `script` | Bind document commands and search fields, run file and recovery workers, and host Vim and script sessions |
| `explorer/`, `launcher/`, `command_line/` | Browser and save picker, file tasks, launch/edit/reorder actions, and embedded CLI navigation |
| `management/`, `auto_admin/`, `privilege_session` | System pages, selected targets, action forms, package and scheduled-task flows, configuration editing/backups, task output, AA prompts, and authorization lifetime |
| `account/`, `settings/`, `clock/` | First-run setup and account actions, configuration and update dialogs, and clock-item editing and synchronization |
| `logs/`, `diagnostics/`, `system_status/`, `notifications/`, `help/` | Screen-specific selection, filtering, detail or repair actions, notifications, and contextual F1 help |

Management search places the cursor using the editable rectangle measured by UI, accounting for the localized prefix and available space.
Management and Logs page keys move by the number of visible records. The Logs Home key still resumes following. Sort and row activation use the records in the current UI viewport, including after a resize.
Settings keeps a picker choice visible on resize and uses its original option ID to verify a release. A drag or loss of focus cancels the press before any preference is saved.

Management and Logs edit and scroll forms through the same `FormDialog` events. Shell checks current pointer capture and the visible dialog, and Management checks the service field IDs, authorization and target when the form submits.
The Logs source filter offers the shared on-screen keyboard for editable fields and searchable choices. Paste reaches the focused form control as one edit.
The task history service passes source names to the active management page's refresh rules, then applies the returned plan to the authorized data and local history store. Page Up and Page Down move through saved task output by the number of visible wrapped lines. Previous and Next output actions request another saved text block.
Log services submit field values and service links to the Logs application, use its registered rules for live batches and labels, order the existing records by its timestamp comparison, and restore the viewport using UI's selected and visible event IDs.
Scheduled-task forms send field values and path and preview results to the application-owned SDK draft. The host retains the worker, permission checks and original native task target.
The embedded prompt reads its translations from the registry and uses the Command Line application's SDK rules for shutdown and restart. Shell validates native options and handles the workspace request.
The reminder scheduler starts a Clock instance on the first reminder or storage failure. It supplies notices across retries even when the Clock window is closed.
The browser runtime adapter uses the Browser component to apply navigation updates, schedule engine work and track transfers. It owns the browser process, file delivery and worker cancellation.

On first **Save and run**, the Script Editor waits for the selected file to finish saving, then runs it once. Cancelling the save picker leaves the script idle.

The [script debugger tests](tests/unit/session/controller/script.rs) cover list navigation after a resize, reversing the wheel at the end of a list, and clicking wide text in an expression when editing is enabled.

Shell forwards the file types and selection mode requested by Music. Shell supplies user directories, volume scans and saved paths to Explorer, which chooses startup and picker directories and builds the shortcut list.

Opening an archive in Explorer prompts for an extraction folder. **More → Compress to…** creates an archive from selected files and folders. Explorer chooses the archive name, format and conflict action. Shell masks passwords, reopens the form after password errors and verifies permissions and the identity of a file selected for replacement. The Tasks view tracks progress and cancellation.

Explorer resolves file conflicts for both direct and queued transfers. Shell presents each requested prompt and submits the completed transfer plan to the worker.

Explorer's asynchronous Rename and Undo completions merge refreshed listings into the live page, preserving search, sort, selection, and navigation changes made while the operation runs.

Explorer sends tasks the original selection and receives those same input paths on completion. Only successful moves consume cut entries. Large lists are published in bounded batches with the busy flag released at the end. If a move cannot fit its complete undo history in a service message, Explorer reports that undo is unavailable.

**Settings → Applications → File Explorer → Reopen last folder** starts a new Explorer window in the last folder closed for the current account. The setting defaults to off. A missing or unreadable folder falls back to the usual starting folder. Editor file pickers and the diagnostics browser leave the saved folder alone.

Explorer opens HEIC photos in the built-in editor by default. The editor displays the primary image through its read-only picture preview.

Built-in apps send operation results through the notification center. AppHost forwards status text in the window frame and warnings or errors as reports, including for hidden windows. Shell uses the focused window’s report ID to display the same message and severity in the header and panel. Form validation, selection counts and progress stay in the app. Editor tracks loading and saving in the document so clearing a failure cannot bring back an outdated progress message. Video playback and PDF rendering failures use the same reports. A failed PDF prefetch is reported only when its page becomes visible.

Explorer uses the file count to locate rows and the scrollbar. After manual scrolling, F5 refreshes the current directory without moving the viewport back to the focused file. It formats names, sizes and dates only for the rows visible at the current window size. The context menu and Properties read the focused file directly when it is the only selection, and Properties uses the selection count for multiple files. Quick locations are checked when the sidebar is loaded or refreshed and again when opened.

## Core components and SDK application windows

[The catalog](src/process_host/registry.rs) combines nine Shell components with 17 independent SDK applications. Components expose their own operations directly and supply metadata for launchers, help, platform support and translations. Only the independent apps have application factories. Stable IDs preserve shortcuts, including old music-next and packages-next pins.

Independent apps supply typed factories for list, player, terminal, dashboard, logs and management templates. Terminal authorization applies to each terminal factory. PTY restart keeps the selected factory. Additional tables declare a single service scope such as `[Management(Services)]`. The host checks the platform and the current session’s permissions for the requested service.

The [application registry](src/process_host/registry.rs) lists the services needed by each entry. Only the Setup layer owns the full display and may save the first profile. Only entries declaring clock access receive the shared alarm profile. The Shell keeps scheduling reminders after those windows close. Both editors use the document service. AppHost connects the script runtime when a document first requests a script workspace, including when a regular Editor window switches to that workspace. Ordinary launches pass a stable catalog ID to the template driver. Layer, interpreter, terminal, URL and management requests use dedicated launch data. The ID decoder rejects those routes, so it cannot bypass their payload checks. The [catalog tests](tests/unit/application_catalog.rs) check IDs, service requirements, keyboard bindings and both languages.

Every window uses the same [AppHost lifecycle](src/app_host/lifecycle.rs). It validates the login, then passes the decoded configuration, authorization revision and permitted profile directly to the selected template adapter. Managed windows never fall back to account files for a missing profile. The host accepts each input serial once for a visible, current layout. Keyboard and activation events require focus. The wheel can scroll another pane under the pointer without changing keyboard focus. If a hidden window exits during a click, the [workspace](src/workspace/windows.rs) keeps the press in the unchanged pane. Removing a visible pane, changing focus or resizing still cancels it.

The host delivers session updates, negotiates close, schedules redraws and captures complete window frames. A hidden window continues to receive results and skips drawing. A close can wait for a save or for work already sent to a shared service, without submitting a second write.

[List and player controls](src/app_host/controls/mod.rs) keep just their SDK instance, controls and requested services. [Page services](src/app_host/pages.rs) attach the native runtimes needed by the selected content. [Page bindings](src/session/page_state/bindings.rs) declare the control state, initial focus, keyboard and pointer routes, view and close probe together. Covered pages keep their bindings for service replies. Dialogs and global shortcuts take precedence, while terminal programs keep their native key events. Only terminal and document windows need terminal processes. Browser, Vim and script runtimes attach to the respective content.

[Player services](src/app_host/controls/player.rs) start the audio worker on demand. Opening more audio forwards native paths to the current instance. The notification panel controls the same playback session. [Player tests](tests/unit/session/music.rs) check controls under two page IDs at five window sizes, including 46×16 and 46×44 content areas.

Local lists do not initialize package storage, workers or approval dialogs. A list can register a host-side [ListService](src/process_host/list.rs) with `List(create_service) => EntryName`. The constructor runs once per window. Submit work without blocking, return final replies from `poll`, and cancel by request ID. The host drops duplicate and late replies. Each service is responsible for checking permission to use its native resources.

[Package services](src/app_host/controls/services.rs) keep native targets in the originating window. They check the snapshot, current policy and actual target before execution. Package source editing uses a separate configuration window. A successful install can prefill a Launcher entry for the user to review.

Run the [application and workspace checks](../../docs/app-host-validation.md) after changing the registry or the window lifecycle.

### What an App requests and what Shell draws

An App accepts a typed event and returns a page or a request through the [SDK](../sdk/README.md). Record IDs and actions stay stable when the window changes size. [AppHost](src/app_host/mod.rs) maps keyboard and pointer input to those actions and checks permissions before calling a service. [UI templates](../ui/src/screens/) measure, wrap, style and draw each page. The [workspace](src/workspace/) places the resulting frames, clips them to their windows and composes shared controls and overlays.

| Application | App responsibilities | Host responsibilities |
| --- | --- | --- |
| Home and Launcher | Keep selection by ID, choose launch plans, check pasted rows and report batch additions | Fit text and image icons, manage focus and pass saved targets to the launch service for verification |
| Explorer | Choose locations and file properties, validate destination names and resolve archive or transfer conflicts | Supply native metadata, present pickers for Save As and downloads, and verify paths and permissions |
| Editor and Script Editor | Choose file access and syntax, check search revisions, supply replacement samples, guard private configuration drafts and decide when to review or save | Run the document engine, draw previews, translate table drags into widths, retain recovery leases and check fingerprints on write |
| Browser | Choose navigation, reading mode, history and download actions | Manage Chromium, select supported image output and lay out the current tab |
| Setup and Settings | Choose fields and actions, validate drafts and interpret update results | Show locks, recheck provider and configuration versions, run workers and persist authorized changes |
| Clock and System Status | Edit times, group reminders, manage dashboard drafts, rank samples and summarize diagnostic results | Advance the scheduler, draw the requested size choices, send back the selected size, map samples into widgets and authorize repairs |
| Logs | Interpret process and service links, build filters, rank levels, name phases and decide when to refresh | Read authorized events, pass selected fields to the detail template, bind sort keys and keep selection on the same record |
| Processes and other management apps | Describe column meanings, available actions, forms and target labels | Size and sort columns, bind controls, forward service links with their original scope and check native identities and approvals |
| Tasks and Scheduled Tasks | Select cached history and validate preview results against the draft | Keep native records and run or cancel background work at the requested time |
| Command Line | Parse and complete session commands | Validate launch arguments and restart requests, protect sensitive values and host the terminal |

### Setup and desktop layers

[Workspace layers](src/workspace/layers.rs) run Setup, Home and Launcher on managed Shell threads. Setup gets the full viewport. Home stays alive behind ordinary windows. Launcher covers the current workspace temporarily without replacing its split tree. Closing Launcher reveals the current live selection. A saved command can be checked and opened by ID without loading the Launcher grid.

The Setup component uses the shared wizard page for display, focus and help. The host supplies installed languages, terminal capabilities and settings locks, then passes stable action and choice IDs back to Setup. SessionServices verifies and saves the accepted first-run preferences. Window sizing and the return to Home keep the full-screen setup path. A button press belongs to its current wizard step, so changing steps cancels the pending release.

Only the desktop owner builds a Home page. One page supplies the visible shortcuts, labels, selection and edit mode for a frame. Launcher can use Home’s shortcut defaults without creating a desktop instance.

Home and Launcher use UI grid measurements for scrollbar and drag input. The host sends stable entry IDs back to the owning component before saving a change to the order.

The Launcher component supplies the localized prompt for a saved executable. Its background task checks the executable, working directory and interpreter, keeping slow paths off the desktop input loop. Shell ignores results if the account, shortcut or requesting page changed.

Opening a saved Launcher entry reads the current configuration asynchronously from SessionServices. A managed worker checks the executable and working directory. Shell discards stale results when the user signs out, closes the page, or changes the saved target. A newly saved command can launch immediately before the next periodic update.

Home and Launcher share `app_icons.toml`. Use `tundra-shell debug asset app_icons --launcher` to inspect the Launcher entry.

AppHost prepares the visible icon pixels for Home and Launcher. Setup previews use the same path. Shell encodes the returned pixels for the terminal. Without image support, or with text icons selected, the controls keep their text drawings.

### Selection, display and input

AppHost prepares one [template layout](../ui/src/screens/shell/geometry.rs) for icon loading, hit regions, automation and rendering. A change of size, language or page invalidates that layout. A release must still point at the original content, even when a different tile occupies the same position with the same automation ID. Shell completes overlay transitions over frames from the desktop layer.

F1 and shortcut lookup use the same catalog entry for the current page. Video Player, PDF and diagnostics keep their own help. The registry caches action IDs and key bindings separately from translated labels. Documents and diagnostic views can supply their own bindings. Log and management detail keys use the visible height. Closing management details restores the original focus and releases the target of a paged lookup. The log viewer checks that a double-clicked record can still be opened.

Management tables use the UI list's range anchor to resolve Shift-clicks. Sorting and refresh preserve the anchor while its ID is present. A new view or filter resets it. The App receives the selected IDs and the host verifies native targets before executing actions.

Explorer and file pickers use the same input, focus and scrolling adapter. Selection changes use the current in-memory listing, so a directory background menu can clear the selection without opening storage. The Select control returns focus to the current file when the list has entries. Narrowing a window while Quick Access has focus returns focus to the file list. A Quick Access tap opens its directory on release, including immediately after a resize. Completed transfer requests go through Explorer's rules before Shell calls the file service.

Shell calls Explorer’s location, property and archive rules directly. Shell adapters send native facts and use the returned paths, property rows and archive decisions. Archive forms, Save As errors, the search engine picker and the dashboard discard prompt render localized text supplied by their applications.

Both document workspaces get search options, dialog labels, file decisions and table messages from the Editor component. Shell supplies the current cursor preferences and access to the cursor settings form. The host saves those preferences after checking permission. The editor integration test measures the translated buttons in the session’s language before clicking them. UI restores the reader’s log position using the current viewport. AppHost checks the revision before replacing text.

The document host calls the Editor component for PDF page planning, table feedback and draft recovery. The host holds raster caches and file leases.

Script launch rechecks the current document snapshot before using its readiness flag and validating the saved path. The same readiness flag drives the Run label. Variables, the call stack and breakpoints page by the visible rows, and the wheel stops at the end of each list. Clicking the expression field uses the displayed text columns when editing is available.

The visible management page passes a pending configuration draft directly to the Editor component. Editor reads the current text only when the requested action needs it. The host checks the requested path, permission and version before invoking the system configuration service.

### Settings, diagnostics and reminders

The Settings component owns forms, system time and update rules. The adapters provide current settings and service capabilities and handle permissions, persistence and worker replies.

The Settings update adapter passes the UI Kit's selected SHA to Settings. Settings validates the revision before Shell opens confirmation or submits work to the update service.

System Status supplies registered SDK rules for dashboard availability, derived metrics, repair ordering and copied reports. Shell supplies current measurements and authorized diagnostic data. Diagnostics retains the original service actions through confirmation.

The dashboard adapter passes gestures to the UI Kit and submits a single placement to System Status on release. Cancelling a drag leaves the draft untouched. Detail navigation and scrolling share the rendered row count.

Clock declares time limits and validates each submission. Keyboard, mouse and touch share the measured form. List keys and scrolling use one navigation request. The scheduler can report an alarm error without creating a Clock window. The registry supplies localized window and status names. Browser failures and download errors use the same SDK formatter as the web page.

## Worker lifecycle and shared state

On Unix, each guardian holds a lock inside its private socket directory. The next guardian using that temporary location removes directories whose owner and run ID match and whose lock is no longer held. Concurrent sessions keep their own sockets and registrations.

Shell initializes assets and storage and attaches to the current system user. The launch options and build policy determine the Home display mode. Each launch starts with fresh focus and popup state. Every launch shows the white frost animation with a glacial ridge above the TundraUX wordmark, then opens first-time setup or Home. The terminal cursor stays hidden from the startup banner into the workspace until a page requests it. Shell owns global input, pane focus, the display, and idle weather. AppHosts own their page state and child processes. Keeping idle weather in the Shell prevents an AppHost from interpreting a wake action in its active dialog.

AppHost runs recovery and task cleanup once on normal close, supervisor shutdown, or an IPC error. Explicitly discarded drafts remain discarded. The guardian can terminate an unresponsive isolated worker and clean up its children independently. For a local window, force-close disconnects its queues. The managed thread exits cooperatively without sending a kill request for Shell. A failed local view or one of its tasks produces a diagnostic report without terminating the desktop. The guardian assigns worker generations from one counter per run, so the watchdog can reject stale identities without keeping a generation record for each closed window. If the Windows Shell stops during an inline image, the guardian releases the terminal display before restoring the original cursor. The embedded Command Line's explicit `/debug test-watchdog-panic` request reaches Shell's fullscreen panic boundary; ordinary command exit codes and AppHost failures stay within their window.

SessionServices shares configuration, profile, clock, system status, and file operation state. It checks the profile revision and saves appearance and dashboard changes before publication. A background connection checks for changes every 250 ms and allows up to 2 seconds for ordinary replies. Local components share the Shell connection and immutable snapshots. Each has independent update tracking, write results and input acknowledgements. The service validates the original login and limits each component to ordinary window permissions. Isolated workers connect directly.

Routine updates carry three file flags and a revision. Only a full file manager fetches missing clipboard paths. File pickers can navigate without loading them. Undo uses a dedicated authenticated request and releases the session lock during filesystem work, so the desktop can still read settings and advance reminders.

Explorer waits for the service to confirm file reservations and completion batches, including Rename. Its queue keeps a slot for releasing a reservation. Repeated Paste during an active transfer does not enqueue clipboard reads. Blocking calls count time spent in the queue, so an expired text clipboard write cannot overwrite a later selection while waiting to be sent.

Packages and Music keep their windows open when a shared service request times out. The status bar shows the interruption until the connection recovers. In Packages, AutoAdmin continues to show output. An empty result channel keeps the operation pending. If the channel disconnects without a reply, AppHost reports an unknown outcome. New requests and approvals require a current session. When the same authorization returns, Packages receives pending results and can refresh its list without repeating the installation. Signing out still closes the window.

Interactive saves deliver completion to the original session, page, and draft. Pending saves participate in the close check. A failure cancels an ordinary close and keeps its error visible. An explicit **Stop and close** applies to the current request. Dropping a shared operation's task owner cancels and wakes the worker without blocking the UI thread; the process waits for managed work after its event loop ends.

Command Line shows its window while a background worker records the task, looks up the working directory, and starts the child terminal. You can switch or close the window during startup. Keys and pasted text sent to the window are delivered in order when its terminal is ready.

When you choose **Exit TundraUX** with Command Line open, its close prompt takes keyboard and mouse focus. Press Esc to keep the session running or choose **Stop and close** to continue exiting.

## Redraw and background work

Background controllers report whether they consumed content, layout, notification, or task changes. The Shell and AppHost merge those results into redraw requests without cloning the whole session or comparing hit maps. Input requests an immediate frame; unchanged polls keep the existing frame and controls. Shell checks the header clock once per second while it is visible and requests a frame when the displayed date or minute changes. Visible Clock pages redraw each second. Alarms, notifications, keyboard feedback, recovery, and live queries run on their own schedule. Hidden or undersized AppHosts continue tasks and child-terminal polling but skip rendering. Active background work and native child adapters retain a 16ms fallback alongside result notifications for completion and process-state checks; idle hosts do not use that timer. System metric snapshots redraw System Status and actual alert changes; unrelated static pages retain their existing frames.

Button hover clears when the pointer moves out of the focused window content or onto a toast. This leaves keyboard focus with the current window.

Scheduled Tasks requests a preview deadline only on the time step while no preview is running. Going back preserves the draft and removes the deadline.

Editor schedules recovery for each document. A failed write retains the dirty draft and sets a ten-second retry delay. Shell wakes at the requested deadline and can flush immediately on close. If a save finishes after a new edit, Editor requests a fresh recovery copy.

External input fences confirm file Copy/Cut after the shared clipboard service completes the corresponding change. A native Explorer window reads the shared clipboard before checking Paste so another window can paste immediately after Copy or Cut completes. When the reply arrives, the original directory must still be current and the App must still allow Paste. Later file writes have their own receipts. Physical input feedback and other windows continue while a fence waits.

SessionServices holds one text clipboard in memory for the active login and clears it when the login changes. Editor, forms, search fields, diagnostics, the on-screen keyboard, and child terminal selection share it across AppHosts. Clipboard requests read the current value and acknowledge a write directly. Cut deletes the selected text after that acknowledgment. Terminal bracketed paste types text and leaves the clipboard untouched.

## Session flow

```mermaid
flowchart LR
    Input[Terminal or external input] --> Shell[Shell window manager]
    Shell --> Controller[Focused AppHost controller]
    Controller --> App[app state and commands]
    Controller --> Vim[Vim / child terminal]
    App --> Present[presentation]
    Vim --> Present
    Present --> UI[ui layout and rendering]
    UI --> Compose[Shell compositor]
    Shell --> Compose
    Jobs[Background task results] --> Controller
```

Settings time queries, management tasks, log refreshes and command-line startup release finished task records when submitting new work in the same group.

Opening an entry restores its running window when possible. **New session** allocates a separate view and its own window ID. Opening a subpage within an application creates a new `PageInstanceId`. Covered pages retain their state, and task results are checked against their owner.

Shell validates the configured language and its English fallback during the startup animation. Both editors use component resources and the common catalog for F1 help. Local views share the current snapshot and asset store directly. Shell sends validated resources and language choices to new isolated workers. AppHosts rebuild their translation bundles in memory and load from disk if the shared resources are unavailable or the configured language has changed. Choosing the current language again in Settings refreshes the resources for new windows.

Shell caches the exported language data for each language generation. An isolated worker connects to the guardian before loading language bundles. After its welcome, Shell queues the current viewport and initialization in the same event-loop turn. A local view receives the viewport, resource handles and service context directly.

When closing a page with running work, users can continue in the background, cancel and close, or stay on the page. watchdog handles task execution and process supervision; Shell handles the page a task belongs to, cancellation choices, and result presentation.

Click the workspace title to open the power menu, which includes Tasks. Click the status beside the title to open the notification panel. The full message updates with the top bar while the panel stays open. Warnings, errors, and critical reports appear below it. Each card names its source and can be dismissed individually. Closed and hidden windows keep their history on the desktop. After an abnormal exit, the panel offers that session’s report to users with diagnostics access. **Settings → System → Top bar contents** controls status alignment and the visibility of Help, clock, and Back.

First-time setup uses a full-screen, three-step guide for language and time, theme and frame, then icons and motion. Completed steps can be reopened from the left rail. The full-screen AppHost owns the on-screen keyboard and its single launcher, including the automation target. Space activates the focused field or action. Enter advances from a field and invokes a focused navigation action. Shell enables image icons when the startup probe verifies graphics support. Saving the last step opens Home immediately with the selected preferences. F9 opens Home with the default appearance.

After either save succeeds, Home shows a one-time guide to the power menu, notifications and clock. Clicking a highlighted control dismisses the guide and opens that feature. Click **Close** or press Esc, Enter or Space to return focus to Home. Opening an existing profile skips the guide.

The on-screen keyboard opens from the bottom right of first-time setup. The wizard and its actions stay above the keys so touch input can use the same navigation keys and shortcuts as a physical keyboard.

## Windows

Every application window has **Minimize**, **Split**, and **Close** controls. Split offers **Left/right**, **Top/bottom**, and **Full screen**. A split keeps the current app on the left or top and opens a searchable app selector in the new region. Choose a minimized window or start a new session from the catalog. The mouse wheel scrolls the list while the up and down arrows move the selection. Cancel rolls back only that split. Unavailable directions remain visible and disabled.

Repeat **Left/right** from either pane to make three equal columns. The new pane appears immediately to the right of the selected one. Split in the other direction to make a T layout from a pair, then split the remaining full-length pane to form a 2×2 grid. Full screen keeps only the chosen window, minimizes the other panes, and clears the previous split. Closing or minimizing merges the empty region; restoring a window uses its previous place when possible, otherwise it replaces the focused pane.

Drag a window by its title and release inside another pane to swap their positions. Each pane keeps its size and focus follows the dragged window. A short window can trade places with a full-height window in a T layout. Pressing Esc, resizing the terminal, losing focus or releasing outside another pane cancels the drag.

Drag the gap between split windows to resize them. Shell draws outlines during the drag and sends the new viewport sizes only on release. It keeps keyboard focus in the original window. Esc, terminal resize and loss of focus cancel the drag. A 2×2 grid resizes one row or column at a time. Align the two divider segments to switch directions.

A new window opened from another app uses the first unfocused pane in layout order when the workspace is split. In a single pane, Shell tries left/right, then top/bottom, then temporarily replaces the current window. Closing or minimizing the new window restores the covered pane and returns focus to the app that opened it.

Editor uses the shared Explorer page for Open, first save and Save As. Esc cancels the picker and returns to the requesting document. Its draft stays attached to the original page. The picker has no separate taskbar item and leaves neighboring panes in place. In **Go to File**, Shell draws each document’s name and unsaved marker and selects it by page ID.

Explorer and the Editor picker open Word, Excel, PowerPoint and supported image files in a read-only Editor window. A centered loading indicator stays visible while Editor reads and converts an Office file and prepares the layout. It disappears as soon as the text is ready, even if graphics are still loading. Scrolling uses the in-memory image data. The [editor guide](../../docs/source-editor.md#documents-and-images) lists the supported extensions.

For ordinary Markdown, the standard editor opens the source and offers **Read** in its top bar. Shell prepares the readable text first, then adds graphics in the background. Repeated graphics share the same pixels, and scrolling or returning to the same revision reuses the prepared view. **Edit source** restores the cursor, selection and scroll position. Saving and recovery still use the source draft. Office previews open in the same read-only layout after conversion.

For large read-only documents and Office documents with multiple embedded pictures, an Editor worker measures paragraphs, tables and pictures once for the current viewport. Scrolling reuses those measurements. Resizing the window starts a new measurement and preserves the scroll position.

If a file fails to load in a newly launched Editor window, the window shows the path and the reason so you can try another file. A failed replacement returns you to the previously open document.

For a tall standalone image, Up and Down scroll one row, Page Up and Page Down move one screen with a row of overlap, and Home and End jump to either end. The scrollbar and mouse wheel use the same viewport.

Standalone images have per-window zoom. At higher zoom levels the arrow keys, mouse wheel and scrollbars move within the enlarged image. Zooming back to 100% restores the original scroll position.

The file reader checks size and reports byte progress from the same open operation. Rich documents prepare their first display blocks and word count together in the load worker.

In the source editor, Page Up and Page Down reuse the current window geometry for every cursor step in the page. Wrapped lines and keyboard selections follow the same path as the arrow keys.

When opening or reloading a file fails, the editor shows the reason before the path so a long filename cannot hide the fix.

[Video Player](../../apps/video/README.md) runs in a separate window. Its [host](src/app_host/controls/video.rs) probes local files and decodes them through [video-runtime](../video-runtime/README.md). It keeps only the latest frame and cancels stale work on a seek, speed change or resize. A minimized player continues decoding and sends progress to the same notification panel as Music. The panel controls the last player to start or resume. Closing Video Player cancels loading and stops both decoders. See [video controls](../../docs/source-editor.md#video-playback).

PDFs open in the read-only preview. The first batch renders the visible page first and reuses its resources for nearby pages. Jumping to a page or using Page Up and Page Down gives the visible page priority. When those pages are ready and the cache has space, the worker prepares the next zoom level for the current page. A zoom change keeps the current page on screen while its new size renders. Returning to a cached zoom or rotation reuses the prepared pixels. Each window keeps up to 12 page rasters across sizes and rotations within 32 MiB. Moving around an enlarged page reuses its raster.

The window bar shares the bottom row with **Show keyboard** when the focused page or dialog supports input. When the button disappears, the window bar uses the full row. Click the focused window’s title to minimize it. Click again to restore it. In a split, clicking another visible window’s title first gives it focus. Click the separate × button to close the window normally. Right-click for **Open**, **New session**, and **Move**. New embedded sessions use the current Launcher settings. Taskbar moves change the taskbar order for the current run. **Delete** is limited to user-added Launcher entries and removes the entry after its selected window closes successfully.

Minimizing shrinks the window toward its title in the bottom bar. Restoring it from the bar reverses that movement. Click again while it moves to reverse direction immediately. Both use the page timing and animation speed settings. Reduced motion switches windows instantly.

The screen keyboard fits inside the app content. Its bottom row, including Paste, Space, and Hide, sits above the window frame and the window bar. Once the keyboard stops moving, the unobstructed page above it can display native images and video.

| After Ctrl+W | Action |
| --- | --- |
| v / s | Split left/right / top/bottom |
| h/j/k/l or arrows | Focus a neighboring pane |
| o | Full screen: keep only the focused pane |
| b / w | Minimize / searchable window list |
| q / Shift+X | Normal close / force kill |
| Ctrl+W again | Send one literal Ctrl+W outside native editing areas |
| Esc | Cancel the prefix |

Ctrl+Q requests a normal close for the focused window, including Command Line. Vim receives Ctrl+Q while it owns keyboard input. The ordinary editor canvas, native Vim, and embedded terminals retain their original Ctrl+W handling; use their window Split button. Shell-owned dialogs receive input before workspace shortcuts. Press/release and repeat handling prevent a held key from creating multiple splits.

Selection dialogs share a top search field, case-insensitive filtering, stable option identities, and an empty-result state. This includes window/app selection, all Settings pickers, dashboard component and size pickers, and form choices. Right-click and More action menus retain their compact layout.

**Settings → Applications → Command Line** selects the system command interpreter for newly opened Command Line sessions. Each session reads the choice at launch and continues to offer Tundra commands such as `/help`. **Third-party app shell** defaults to **Follow Command Line**. Choose a separate interpreter here to run custom Launcher commands independently on Windows, Linux, or macOS. Existing windows keep their interpreter.

**Settings → Reset → Debug → Show Example App** enables [Example App](../../apps/example/README.md) in Launcher, pinned Home shortcuts and the split chooser. The default is off. New launches recheck the saved setting. The example uses a per-window sample service without native privileges.

**Settings → Reset** also offers two reset actions. **Reset all settings** restores the workspace and current user's preferences while preserving saved content. **Reset user data** clears all TundraUX data and settings, just like `tundra-shell reset`. After confirmation, Shell requests a normal close for each window. Cancelling a window's close cancels the reset. Once the windows and workers have closed, the guardian applies the chosen reset and restarts TundraUX.

Drag over Command Line, script output, or a Launcher terminal to select text. Ctrl+C copies the selection and Ctrl+V pastes. With no selection in the built-in Command Line, Ctrl+C interrupts the current command. Ctrl+\ still interrupts the foreground program in all three views. Right-click or Shift+F10 opens the same actions in a menu. Hold Shift to select text or open the menu in a child application with mouse reporting enabled. Vim retains its native shortcuts and registers.

Esc and the header Back button cancel one dialog, menu, drag or edit, then go back one step within the focused tool. With **Show Back button** on, the upper-right Esc control stays visible and dims when the focused tool has no step to go back. Vim and embedded terminals handle their own Esc. Press Esc on idle Home or click the top-left title to open the power menu.

The workspace tracks terminal focus while idle weather is visible. The first key returns you to the previous screen. On idle Home, the next Esc opens the power menu even if you switched away from the terminal and back.

Closing a window prompts for unsaved changes or running tasks. If cleanup still runs after two seconds, the Shell offers **Keep waiting** and **Force kill**. A force kill goes directly to the watchdog.

New windows show their frame and background for the first 100ms, then a localized starting indicator while awaiting usable content. The first frame replaces it immediately. Split, cancel, full screen, restore, and resize retain the last successfully displayed app frame until a frame matches the new layout and size. The retained frame stays aligned at the top left, clips text and images together, and fills added space with the canvas background. Its old pointer targets, automation actions, and cursor are suspended; window controls and keyboard input remain available.

The terminal minimum is 108 × 20 cells. The global title and bottom bars each occupy one row, and a window frame reserves one cell on each edge. At this size a single window has 106 × 16 content cells. Resizing temporarily hides windows that no longer fit. Setup, Home and the Launcher also suspend their content below this minimum and regain focus when the terminal fits again. A resize detected during polling or drawing cancels pending presses just like a terminal resize event. A minimized window stays in the bottom bar until restored. When a running app's minimum exceeds the terminal size, window controls remain available and app content is paused. Enlarge the terminal if a normal close needs to display a save or task confirmation.

Each pane needs at least 46×16 content cells by default. Left/right is available at 108×20, three columns at 146×20, and top/bottom or a 2×2 grid at 108×39.

Embedded terminals can raise their window minimum while running. The workspace uses the largest reported dimensions across all live windows, including the background. A window leaves this calculation when the watchdog confirms it has exited.

When Shell stops responding to progress probes, the guardian ends the run and restores the terminal. On OS shutdown or terminal hangup, the guardian bounds the wait for Shell and ignores pending restart, reset, or update relaunch requests. On macOS a separate watcher cleans up registered command groups and PTY sessions if the guardian dies and ordinary worker cleanup stalls. AppHost failures leave other windows usable. The guardian can list or stop a session even when external UI control is disabled. See [health checks](../watchdog/README.md#workspace-guardian) and [watchdog commands](../shell/docs/commands.md#watchdog).

On Linux, a separate parent-exit watcher gives workers up to two seconds to clean up when the guardian dies, then exits workers that are still running even if their IPC is stuck.

The compositor dims the covered interface beneath modal layers. Dialogs share the header, body, close control, and action-band layout from `ui`. Existing notification cancel actions keep their original IDs and routing. The default Tundra surfaces are deep blue with a cyan accent.

Floating toasts preserve keyboard focus and block pointer input in the area they cover until they disappear. External control reports targets with covered click points as unavailable during that time.

## Interface hosting

- **Home:** The minimum terminal size is 108×20, shared by startup, runtime resizing and Command Line. Supported Home entries fit on one page, using name-only tiles when icons would force scrolling; smaller terminals show an error. Larger windows center the title, account, and grid while keeping the action footer at the bottom. F2 or the Edit icons button enters edit mode. Pointer drops and Shift+Left/Right save icon order in each user’s `home.order.<username>` state entry. Esc cancels a drag first, then finishes editing; focus loss, resizing, overlays, and navigation cancel pending drops.
- **Home and Launcher:** Home defaults to Explorer, Launcher, Browser, Settings, and Packages, in that order. Launcher lists all available apps, including those without a Home shortcut. Removing a shortcut from Home leaves the app in Launcher. Launcher opens with search focused and matches names and descriptions from the active language pack alongside paths, commands, and types. An exact app name is selected first. Enter launches it and Down focuses the results. Esc clears a query, then returns to the opener. Work already running continues in the session. In organize mode both grids put a `#` beside each draggable name and mark the drop position with a vertical line.
- **Files:** The path row has Back, Parent, and Forward. Esc follows visit history. Tab and Shift+Tab move between enabled controls while keeping the directory and selected files. The sidebar and file list each take one stop. Save As adds filename, Save, and Cancel. At 108×20 the ten common actions fit on one row. More holds sorting, properties, and advanced options. F1 lists shortcuts. Explorer windows share copied and cut files and undo history. Each window can enable Include subfolders beside Search. Changing the query or directory supersedes the background scan. Selecting a nested Save As result moves the picker to its actual parent.
- **Editor and scripts:** keep common editing tools visible, preserve the text selection when opening the standard editor's context menu, manage multi-document pages and Vim, and host script execution and debugging. F8 switches Vim mode for the current editor window. Both document windows and Settings share SDK cursor preferences. UI translates held keys into cursor movement. The session timer and recovery writer ask Editor for the same deadline. Editor builds its document dialogs and returns typed changes. The host resolves live pages and positions and sends changes to the document engine. New editor windows start with the configured default. macOS text editing follows Command and Option conventions.
- **System management and logs:** present platform operations with AA authorization, shared focus and selection controls, and persistent expert areas opened with F3. Logs reports a changed source error once during automatic refresh. A successful refresh clears the live error and keeps its history. UX logs keep expert filters and related actions visible while changing rows or filters; F10 still opens the menu.
- **Settings and status:** Settings sends the initial selection hint, changes of selection and save results through the notification center. Automatic time sync shows its checked state once the system reports it. While the query runs or the service is unavailable, the control shows that status. Settings displays errors already reported by Browser without creating a second report. Settings reports its own offline failures. The Settings App supplies field validation, timeout choices and reset prompts. The host rechecks the account before writing or restarting. Browser decides when to check the engine and how to handle pending installation and cancellation requests. The host manages Chromium, workers and profile writes. Settings tracks update selection, progress, cancellation and errors. The host runs the installer and waits for pending authorization before restarting. Failed operations also leave a report in the notification panel. Tab moves between the category list and page controls. Arrows navigate within the focused region. Advanced animation timings use one three-column form with a draft and a single save/cancel operation. New Linux profiles use ASCII icons. On a terminal with image support, users can switch to image icons in Settings → Appearance → Theme.
- **Updates:** Linux defaults to Release and shows the target build, update notes, and download progress when an update is available. After SHA-256 verification, the updater stages the release on the installation filesystem for restart. On Beta and Windows, select a commit in the Git tree and confirm to download and build it. The page shows live compilation output. F5 checks again. The desktop shows the update result once when it restarts.
- **Child terminals:** each page has an independent PTY, continues reading output while covered, and cleans up its process tree when closed. Shell renders Kitty, Sixel, and iTerm2 placements from app hosts. A cold pane prepares one visible image first. It then batches up to 32 distinct images at a time within its image cache budget. A changing preview lets the current encoding finish and then requests only the newest crop or frame. The compositor can show the most recent complete image while the same preview is updating. Kitty receives the new pixels before the synchronized swap so the previous image can stay visible during transfer. A single preview outside tmux uses one placement command and retires the previous image in the same update. Menus and other shell overlays can switch a pane to its character fallback.
- **Clock:** clock windows share the signed-in user's alarms and countdowns and use the same time as the status bar. Shell advances reminders even after the last Clock window closes. SessionServices tracks which login saved the profile. Timers created in the current login run immediately, including during network time synchronization. Restoring saved reminders from a previous login waits for the first time source result. Clock keeps the reminder summary for storage retries. SessionServices sends the underlying error once. Concurrent edits check the persisted revision before saving so a stale window cannot replace newer entries. Entry layout measures action labels with the session language, including during initial shared-service synchronization.

Keyboard, mouse, and touch use the same interruptible transitions. Pages, dialogs, and menus fade at their final coordinates from the first frame, regardless of which control opened them. Hit testing and focus use the current layout immediately. Only a committed modal close defers the action until its fade finishes. Details, the on-screen keyboard and its debug preview share the same panel animation. Keyboard hit testing reads the last displayed expansion directly. The event loop prioritizes immediate input, targets 144 FPS for active UI motion and rainbow effects, retains the 30 FPS weather and 80ms busy cadences, and stops animation deadlines at rest. Slow terminal writes advance from elapsed time without replaying missed frames. Reduced motion renders the final state directly.

Terminal, Vim, and script adapters report changes from output, process errors, saves, document closure, and deferred script launches explicitly, so these events redraw even when their terminal pixels stay the same. Unchanged adapters keep their shared snapshots and request no redraw.

Shell and AppHost install the shared platform event notifier. Background task results, progress, and PTY output wake their event loops after publication; the notifier does not advance watchdog business progress.

When the pointer moves within the focused pane, Shell presents the AppHost frame that processed the movement as soon as it arrives. Moving between window controls still updates Shell immediately.

Standalone previews draw the latest queued hover position. Presses, drags, releases, wheel events, keys and resizes are processed in order.

Right-click a user-added Launcher entry and choose **Draw text icon** to edit a 5 × 2 area. Clear both rows to restore the default. Home uses the same drawing as Launcher.

In image mode, choose **Set ICO icon** in the same menu. Paste the full path to an `.ico` file, or clear the path to remove it. Keep the file in place. Home and Launcher share the decoded icon, sized for the current tile or details row. If the file cannot be loaded, the tile uses the saved text drawing or default icon.

When Launcher search has focus, V types a character. In the list, V switches and saves the user’s view unless icons are being organized.

Launcher confirmations use the current shared layout to capture button presses and releases before a redraw. Their search field and list remain covered. Explorer popup wheels move the popup selection, and right clicks retain the active popup without changing the covered file list.

See [UI requirements](../../docs/UI-requirements.md) for shared buttons, forms, animations, and layouts. See [Editor and script workspace](../../docs/source-editor.md) for editor operations and [List selection](../../docs/list-selection.md) for page multi-selection.

### From a redraw to the screen

A built-in workspace icon paints character cells and records its pixels during the AppHost draw. For a child program, PTY or ConPTY output first goes through the embedded WezTerm parser to produce a snapshot of cells, cursor and image placements. AppHost sends a workspace frame containing cells and visible image regions. The transport can reference pixels by ID within a frame and from the preceding frame.

The Shell compositor selects the pane frame for the current layout, draws its cells, and applies the prepared images in pane coordinates. Ratatui compares the finished grid with the previous grid. The Crossterm backend writes changed cells, including image commands. Shell appends resource cleanup and cursor state before `SynchronizedFrame::present` publishes buffered ANSI output. The host terminal interprets those bytes and paints its window surface. The desktop compositor then presents the surface. Shell's output timing ends at the terminal write and flush. Measuring visible presentation requires observing the host window.

## Shell UI commands

After Shell UI commands is enabled in Settings → System, the same operating-system user can use `tundra-shell ui` to read controls and screen content, or send clicks, drags, scrolling, keys, and text.

`tundra-shell ui run flow.py` binds a Python script to a running Shell. It can read the rendered screen, wait for controls and click either a control ID or a terminal cell. Real user actions invalidate old snapshots, requiring another `snapshot` or `wait`. See [CLI control](docs/ui-control.md) for the script interface and examples.

`session/automation.rs` sends requests through the normal input flow. The compositor translates each embedded terminal's reported controls into the same screen coordinates used for physical mouse input. These control IDs retain the window's `session/<id>/` prefix across focus changes. Native controls keep the focused window’s `page/` IDs and other visible windows’ `session/<id>/` prefixes. AppHosts send sensitive regions alongside their cells so the final exported frame masks those regions after clipping and composition.

Disabling external control waits for the setting's persistence receipt before completing the initiating request with `closed`. The receipt survives its Settings page closing, remains scoped to the Shell session and authorization revision, and prevents an older configuration cache from reopening control. A failed save leaves control available and exposes its error; unrelated background saves do not delay input confirmation.

Already-due wheel steps from one external scroll request share a frame without dropping steps or advancing future events. Clicks and drags retain separate press and release frames.

## App startup timings

Managed IPC shares an event wake with the UI loop. A small Tokio I/O runtime receives local-socket readiness, and a process-wide bounded worker pool handles frame encoding and decoding outside Ratatui's main thread.

Guardian listeners and connection readers and writers retain watchdog-owned cancellation handles, including on early startup errors. The shared service listener owns its peer task set; closing it cancels every accepted peer without joining on a UI thread.

The Linux guardian uses the same readiness notifications for worker connections and the embedded Command Line's child registrations. A connection or registration message wakes the guardian even when the launcher and all other views are idle. If the guardian temporarily runs out of file descriptors, it pauses acceptance briefly and retries on the same sockets. Existing windows can stay open.

Shell moves queued messages into background writers without cloning their payloads; rejected enqueue attempts return the original message for an ordered retry.

AppHost captures the complete rendered pane, including cells that became blank, so wide characters do not leave visible remnants. It can reference unchanged cell spans and recently sent rich-text images as the document scrolls. Shell reconstructs the pane before drawing it. In a full-width editor pane it moves existing terminal rows together, then writes the newly exposed rows and any other changes. Side-by-side editors also reuse encoded graphics.

For a verified iTerm2 image protocol outside tmux, Shell passes Browser and playing Editor frames through as JPEG. On Windows the terminal can accept large images much faster than it paints them, so moving pictures start at up to 540 pixels high. Other systems start at up to 1200. Sustained writes above 25 ms lower the capture height. After 120 consecutive writes below 10 ms Shell tries the next larger size. Pausing restores a full-size still. Other terminal protocols retain their existing rendering paths.

Per-window input queues stop admitting new application input when their bounded capacity is full. Shell reports that condition while keeping window management and other windows available; external CLI input receives a retryable `busy` response. Pointer cancellation, input fences, and close messages retain reserved queue capacity.

`tundra-shell logs query --module ux.workspace --format jsonl` shows one `app-startup` event per new view whose first usable frame the Shell accepts. The application ID, workspace run ID, and window session ID identify the sample. Durations in `message_args` are monotonic microseconds.

| Field | Measurement |
| --- | --- |
| `total_us` | From requesting the view to accepting the first frame for the current viewport |
| `spawn_app_us` | From sending `SpawnApp` to receiving `AppStarted`. Includes the OS process launch (`process_spawn_us`) and the guardian's subsequent wait for worker readiness and shared-service registration (`guardian_ready_wait_us`) |
| `handshake_us` | From receiving `AppStarted` through connecting to AppHost, exchanging Hello/Welcome, and queuing Init |
| `services_setup_us` | From AppHost receiving Init through connecting to SessionServices, reading configuration, and registering its local watchdog |
| `resources_us` | Loading the default ASCII artwork, icon catalogs, and clock font |
| `session_init_us` | Building and activating the AppHost session, excluding `resources_us`. Includes session construction (`session_build_us`), initial profile/config synchronization (`session_sync_us`), and opening the requested page (`launch_activate_us`). `language_load_us` measures rebuilding shared translation bundles or the disk fallback; shared restoration can overlap static asset loading. |
| `first_frame_ready_us` | From session initialization to preparation of AppHost's first frame. Includes its first event-loop poll (`first_poll_us`), any wait to render, and the actual draw and capture (`first_draw_us`) |
| `window_ipc_us` | Remaining time after the Init enqueue. Includes Init delivery, frame serialization and delivery, Shell polling and validation, and any wait for a subsequent frame if the first viewport is stale |

Local entries have zero process launch and handshake times. The remaining delivery time includes thread scheduling and queue delivery. Restoring an existing window creates no startup sample. Page-specific background work can continue after the first frame.

AppHosts without terminal image support skip PNG file reads while loading all catalogs, clock glyphs, and text artwork before their first frame. Hosts with image support keep all image bytes available for appearance changes.

In settings and dashboard selection dialogs, the mouse wheel scrolls the visible rows. Arrow keys move the selection and clicking a row chooses it.

**Settings → Appearance → Color mode** switches the desktop and open app windows between full and classic colors. Classic uses a black background, white window borders and text, green highlights, red danger buttons, and text icons on Home and Launcher. In full color, **Color scheme** lists Tundra, Night, and the 20 reference palettes by name. Read-only rows below the picker show the current border, accent, and background colors as hex codes. Existing users retain their previous border and accent colors until they select a scheme. Switching back to full color restores the user's colors and icon choice. When startup detects only classic colors, Shell shows a warning and disables the switch for that session.

`app-startup-presented` is a separate event recorded after successful terminal output. Its `total_us` runs from sending `SpawnApp` through that output; `accepted_us` retains the earlier acceptance measurement, `accepted_to_present_us` measures the remaining Shell wait, and `terminal_output_us` includes composition, terminal diffing, image retirement, cursor updates, and output for that draw. `starting_shown` records whether a Starting placeholder was actually output before the first application frame. These fields measure output completion, not a terminal emulator's pixel presentation.

Set `TUNDRA_PERF_TRACE=/absolute/path/trace.jsonl` for optional per-frame and per-input diagnostics. `input-presented` records Shell input enqueue to successful output using only the Shell's monotonic clock. Frame sequence and processed input serial identify the correspondence; `input_to_accepted_us` and `accepted_to_present_us` split that duration when the accepted frame is still available. The trace excludes input contents and is disabled by default.

## Build and validation

The [standalone template test](tests/template_backend.rs) uses only the Apps and SDK. It sends the same actions from two text layouts and checks the resulting selection, request or state. The [Shell component tests](tests/unit/component_templates.rs) exercise both layouts, including requesting Browser reading mode without a graphics backend. See the [commands and results](../../docs/app-host-validation.md#independent-checks).

The [package interaction test](tests/unit/session/package_template.rs) exercises English and Chinese on six viewport sizes including 46×16 and 46×44 with keyboard, mouse and touch. Two rows have the same name. The test checks the selected ID, details, disabled reasons and focus, then cancels or denies the pending request without running a package manager.

Session workflow tests are grouped by feature under [`tests/unit/session/workflows/`](tests/unit/session/workflows/). To run only the clock workflows, use `cargo test --locked -p shell --lib session::tests::clock::`.

The Launcher cache test checks text and PNG icons with the theme directory unavailable, then verifies that a disk edit takes effect after an explicit refresh. Package keyboard tests check the focus order for the available actions on each platform. The [package template test](tests/unit/session/package_template.rs) drives wide and compact frames with keys, a mouse and touch-style presses. It uses automation coordinates to verify the selected package and exercise the service confirmation and policy check with a fixture package list.

```sh
cargo build --locked -p shell
cargo test --locked -p shell
cargo test --locked -p shell --features native-tests
```

Enable `native-tests` on a host that permits real PTYs or ConPTYs and local sockets. This includes managed-service IPC, external UI control, and embedded terminal checks. On Unix the Command Line test checks the child terminal's reported size and keyboard input in both 106×16 and 46×16 content areas.

The terminal startup cancellation test checks that the child has exited when its task changes from running to cancelled. The tests resolve the temporary directory first because task history rejects symbolic links in the path, including `/var` on macOS.

The desktop, standalone commands, and embedded Command Line all use `tundra-shell`. Shell also handles update checks and recovery and records command crashes under its own executable name.

```sh
python3 scripts/tests/shell-control.py target/debug/tundra-shell
python3 scripts/tests/workspace-clipboard.py target/debug/tundra-shell --output /tmp/tundra-shellpboard
python3 scripts/linux-shell-smoke.py target/debug/tundra-shell
```

The guardian smoke test uses a temporary home and runtime directory on Unix.

```sh
python3 scripts/tests/shell-watchdog.py target/debug/tundra-shell
```

Automation tests use short Unix socket paths. The [workspace launch tests](tests/launch_workspaces.rs) wait for an actionable control and check that its click succeeded. On macOS each launch test gives its Shell processes a temporary home and an empty `.Trash` for the startup check. A restored window may display the previous frame before accepting input. File-operation fixtures resolve the system temporary directory before exercising save, undo, and recovery. Explorer and update cancellation fixtures reserve directories atomically so parallel tests cannot delete one another’s files.
Editor and Explorer tests seed temporary user profiles and exercise their workflows through `ShellSession`. First-run setup is covered by the account workflow tests.

## Related documentation

- [Sessions, navigation, and rendering](docs/session.md)
- [Debug interface previews](docs/previews.md)
- [UI requirements](../../docs/UI-requirements.md)
- [Built-in applications](docs/applications.md)
- [CLI and Command Line](../shell/docs/commands.md)
- [terminal-runtime](../terminal-runtime/README.md) · [vim-runtime](../vim-runtime/README.md)

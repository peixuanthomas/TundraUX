# Tundra SDK

An application owns its state and operation rules. It supplies data, actions and service requests through the SDK. UI renders the selected template and translates input into events. AppHost checks requests and delivers results. Shell composes the final screen.

All 17 independent application crates depend only on the SDK. The SDK uses localization, URL parsing and optional Serde support. [Packages](../../apps/packages/README.md) uses the default list template and [Music](../../apps/music/README.md) uses the player template.

The [Shell components](../shell/src/components/) share these page and interaction contracts. Shell constructs the components directly and supplies their metadata alongside independent applications in the launcher, settings and help. A window can use a Shell capability while the corresponding component is closed.

Code that used the old component registration callbacks needs updating. The SDK no longer exports those rule tables, including `document::pdf::Policy` and `web::BrowserRules`. Shell calls the owning component directly. Independent applications request operations through their template. For example, [Music](../../apps/music/src/lib.rs) sends `media::Effect::Pick` and matches `media::Event::Picked` by request ID, even when Explorer has no open window.

[Instance::launch](src/instance.rs) creates a model, calls `start` once and returns the instance and its initial effects. Use the same instance for updates, page snapshots and close requests.

Use [Instance](src/instance.rs) to keep the selected App and its state with one window. The host sends typed events to the App. It executes the effects and feeds the results back to that instance. A resize changes the space given to the renderer. There is no resize or drawing callback in the App interface.

## Interactive examples

Enable **Settings → Reset → Debug → Show Example App** and open [Example App](../../apps/example/README.md) in Launcher. Try two inputs per demo or run several defaults together. The list uses real SDK events and typed replies. System operations use in-memory samples.

When adding or changing an SDK capability, update the corresponding interactive example, both translations, tests and README in the same change. Run `cargo test --locked -p app-example` to exercise each input in both languages.

## First application

Implement [App](src/lib.rs). Return effects from `start` and `update`. Allocate request IDs starting at one, increasing across all requests in one instance. Match each result to its outstanding request. A progress event is not a final result. Cancel by the original ID. Never replay a write whose outcome is unknown.

`page` borrows the current data source, and the template owns the display order, focus, scroll, and input gestures. Keep record IDs independent of position and increment the revision on data replacement. A command ID is local to the page. The same definition drives activation, help, and availability.

```rust
use tundra_sdk::{Command, ListDetail, Record, Shortcut, msg};

fn page(records: &[Record], revision: u64) -> ListDetail<'_> {
    let mut refresh = Command::new("reload", msg!("shell-refresh"));
    refresh.shortcut = Some(Shortcut::Function(5));
    ListDetail {
        id: "history",
        revision,
        rows: records,
        refresh: Some(refresh),
        ..Default::default()
    }
}
```

The host delivers `Event::Command("reload".into())` to the application. The application can then request fresh records. A test may call the same interface, inspect the returned view, and supply events without a Shell process. On a close request, allow immediate exit, cancel it, or wait for work to settle.

For a list that needs a different service, implement `App<list::Template<Request, Reply>>`. Choose the two types in the application contract. Submit `list::Effect::Request(id, request)` and handle `list::Event::Result(id, reply)`. Cancellation uses the original ID. UI input uses `list::Event` with no possible service result. The existing top-level `ListTemplate`, `Event` and `Effect` names preserve the Packages interface.

### Commands and help

Use `help::bind(id, &[Key], description)` to declare an action and its shortcuts together. Give destructive actions a role. Use a plain help row for instructions such as entering digits. The registry caches just the bindings. Hosts check the current target and permissions before applying the action.

For F1, return [Help](src/help.rs) with localized groups and rows or shared sections such as list selection. List and player templates derive help from the active actions. Hosts resolve language and platform key names at display time.

The package service reports risk using the operation message declared by the application.

## Player template

Implement `App<media::PlayerTemplate>` to return a [media page](src/media.rs) with a borrowed player state and localized labels. Each template declares its own page, events and effects. Existing `App` implementations keep the list interface.

An application handles selection, control activation, file and folder results and playback updates. Use `Player::replace` for incoming snapshots so progress ticks preserve gestures and queue or output changes invalidate them. The host handles `media::Effect::Pick` within the requesting window. It replies with `media::Event::Picked` using the original request ID and an empty path list on cancellation. The host keeps playback and remote controls active and owns the window lifetime. Tests can inject `media::Event::Playback` without a device.

## Choosing a template

| Data | Contract | Example |
| --- | --- | --- |
| Ordered icons and search | [Grid](src/grid.rs) | [Home](../shell/src/components/home/README.md), [Launcher](../shell/src/components/launcher/README.md) |
| Steps or groups of preferences | [Wizard](src/wizard.rs), [Settings](src/settings.rs) | [Setup](../shell/src/components/setup/README.md), [Settings](../shell/src/components/settings/README.md) |
| Records, selection and actions | [List and details](src/list_detail.rs), [Management](src/management.rs), [Files](src/files.rs), [Logs](src/logs.rs) | Packages, system tools, Explorer and Logs |
| Editing and native sessions | [Document](src/document.rs), [Terminal](src/terminal.rs), [Web](src/web.rs) | Editor, Script Editor, Command Line and Browser |
| Samples, process sorting, scheduling and media | [Dashboard](src/dashboard.rs), [Clock](src/clock.rs), [Player](src/media.rs) | System Status, Clock and Music |

### Grids and wizards

A [grid](src/grid.rs) can declare `ShortcutDefaults`. Restoring saved IDs keeps their order, removes duplicates and preserves the required shortcut. Home checks removals against its current actions.

Grid order requests identify a moved entry and its neighbor by ID. The grid rechecks that both entries are visible and the current order can be changed before it asks the host to save.

Home and Launcher supply display text and action labels through the grid page. Shell calls the Launcher policy directly to decide how to start a saved entry. Grid events carry confirmations and addition results.

Setup declares its ordered steps, current choices by value, and navigation actions in its page. Preview data describes text, a clock, a window or icon samples. The UI sends a field and selected value or a navigation action ID. The first-run preference service still accepts the existing preferences and returns a request-scoped save result.

### Files and documents

The file browser accepts native paths for replacing, toggling and extending a selection. A transfer carries the selected paths, the destination and the requested copy or move. The UI Kit owns the range anchor, viewport and pending gesture.

The SDK defines the file browser's location, property and archive contracts. The host supplies live directory, volume and file facts. The Explorer component supplies the policy, localized archive labels and save picker messages.

[File associations](src/associations.rs) map normalized suffixes to a `FileHandler`. Use `normalize_extension` to validate each key and `FileHandler::supports_extension` to check reader compatibility. `match_extension` checks only the file name and returns the longest matching suffix’s handler, ignoring ASCII case. A rule for `live.mp3` therefore wins over `mp3` for `Demo.LIVE.MP3`. Music and Video Player use separate lists of supported extensions. The [Default apps example](../../apps/example/src/samples/documents.rs) previews audio and video choices in memory.

Explorer combines these overrides with host file recognizers and the existing editor preferences. `FileTypes::html` identifies local web documents. The `ExplorerOpenTarget::Html` decision sends the selected native path to a standalone page window. `ExplorerOpenTarget::Command` carries the command template to the host, which validates the request and supplies native file paths as separate arguments.

Document rules carry file decisions, dialog schemas and search policy. Replacement previews keep both the document generation and revision. Document rules accept search results and table changes and return localized feedback. Each document page provides the localization keys for search options. The host can reuse the same bar with another document application or a new language.

Both document editors and Settings use the same [cursor preferences](src/document/cursor.rs) and numeric ranges. Document rules supply the cursor settings form with stable field and action IDs, display values and shortcuts. UI handles key timing and acceleration.

Document policies carry PDF cache estimates, table-edit feedback and recovery data. Shell uses the Editor component’s rules directly.

The configuration review contract carries private configuration drafts, typed review results, labels and form requests between the editor and the host. Editor supplies the review rules.

Script tools expose whether the current document is ready to run. The host obtains the script path from the current document and checks its revision before launch.

### Settings, Clock and Dashboard

Use `Field::OpenConfigFile` with `Kind::Action` for the active configuration. The [example](../../apps/example/src/samples/services.rs) models how global settings permission controls this action. Shell supplies the actual path and validates edits before saving.

The Settings form, system time and update contracts carry typed values and service facts. Settings supplies validation, picker labels and update decisions. Hosts keep the window state and connect accepted actions to storage or system services.

The Settings template's update history declares revision rows, the selected SHA and whether selection is available. Settings rechecks the SHA when it receives a selection and again before installation.

Clock service errors can be reported without a page. Clock pages declare the three limits for a time draft. Clock validates submitted times independently of the control.

The [dashboard layout](src/dashboard/layout.rs) is shared by System Status and profile storage. Its wide and narrow placements use the same metric IDs, sizes and collision rules. The app translates edit requests into moves and resizes of logical slots. The host maps them to the current viewport. Storage enables the SDK's optional serialization support. The app supplies the draft, ordered size options and discard state. Each size describes logical rows and columns. The template measures the cards and formats labels. A save request carries the complete submitted layout and its profile revision.

The dashboard accepts logical placements against an expected draft in the chosen profile. Dashboard rules receive metrics, available controls and diagnostic facts. The application supplies metric labels, dashboard discard prompts, diagnostic summaries and the ordered repair plan. The host keeps the service actions and invokes them after authorization and confirmation.

### Web and service links

The Web template returns `ShowGraphics` for a temporary view change. The `ShowReading` request enters or leaves reading mode. The host controls picture support. The `Reading` and `ExitReading` labels belong to a separate control for the current page. The saved browser library holds bookmarks, history, downloads, search and tab preferences.
The [Browser component](../shell/src/components/browser/) handles engine decisions, download tracking and visit history directly. Native engine handles, transfers and file checks stay with the host.

A `ServiceLink` carries a unit, scope and optional journal identifiers between windows. The [Logs template](src/logs.rs) sends saved field values or a service link to the app for validation. The log service uses the app's timestamp comparison, refresh interval and display rules. It reports source state and writer health after each query. The app can return a notification or keep the current status.

### Shared application data

- The [document contract](src/document.rs) carries revisions and requests. [Text](src/document/text.rs) defines encodings, line endings and table edits. [Commands](src/document/commands.rs) provide toolbar, menu and form actions with labels that both editors can resolve independently. [Search](src/document/search.rs) uses UTF-8 ranges and borrows complete replacements for preview. The UI template formats the sample.
- [Configuration documents](src/document/config.rs) carry the source version, candidate text, file properties and validation result over a private connection. [Management forms](src/management.rs) preserve service field IDs and choices. Apps describe columns by field ID and meaning. The host chooses widths and wrapping.
- [List selection](src/list_detail.rs) shares single-record, toggle and range updates by stable ID. When a management range is selected, the template resolves the visible IDs using its range anchor. The application keeps the current record and batch, validates actions and reconciles the selected IDs after refresh.
- [Package service rules](src/system.rs) provide scope IDs, available operations and messages to the native adapter. The adapter verifies the current native identity and service permissions.
- [History rules](src/management.rs) let a management page plan refreshes from source names. Native records, cached data and permission checks stay in the host.
- A management page can create a [wizard draft](src/management/wizard_draft.rs). It owns pending values, validation and preview timing. The host delivers native path and preview results through typed events.
- The [Clock template](src/clock.rs) receives due reminders and storage results. Clock owns the accumulated reminder message and returns the localized storage alert.
- [Scripts](src/document/script.rs) declare starter text, language and extension together. [Video playback](src/document/video.rs) shares position, speed and audio settings between [Video Player](../../apps/video/README.md) and its host controls. [Terminal rules](src/terminal.rs) provide embedded prompt help, completion and typed shutdown and restart requests.
- [File actions](src/files.rs) share filename checks, selection modes and binary size units. The [browser contract](src/files/browser.rs) lets Explorer handle listing order, activation and conflicts while the file service supplies [locations](src/files/locations.rs) and performs [archive operations](src/files/archive.rs).
- Home and Launcher share [grid](src/grid.rs) entry IDs, ID-based selection, icon limits and launch plans. [Settings](src/settings.rs) declares storage limits, file suffix rules, screen timeouts and policy types. [Installation data](src/install.rs) describes checked releases, source history and progress without linking the updater.

## Required localization boundary

Shell components keep their translations in `crates/shell/src/components/<module>/locales/{en-US,zh-CN}/*.ftl` and retain their existing `app-<name>-` keys. Each independent application also owns its translations. Keep the App name, description, categories, actions, field names, help, validation messages, prompts, results and other business text in `apps/<name>/locales/{en-US,zh-CN}/*.ftl`. Use `app-<name>-` keys with identical arguments in both languages. Shared SDK resources are reserved for reusable controls and service messages. Keep application keys out of SDK language packs and keep the SDK independent of application files.

Expose the two Fluent sources as [ApplicationResources](src/lib.rs) in the App crate using `include_str!`. Supply them in the host registration. Keep keys and typed arguments with `msg!` until display. Rebuild preformatted data on `Event::LanguageChanged`. Test `RESOURCES.validate()` in the App crate and run the localization checker. See [the package App](../../apps/packages/src/lib.rs) and [its resources](../../apps/packages/locales).

## Kit boundaries

The names below group responsibilities. The SDK exposes the data the App can use. Terminal snapshots, platform credentials, file handles and decoder implementations stay on the host side.

| Kit | Application contract and implementation owner |
| --- | --- |
| App | Lifecycle and launch capabilities. Shell registers factories for independent applications. AppHost owns their active instances. |
| UI | List and detail data, selection, search and choices. The UI crate owns layout, input, forms, automation and rendering. |
| Command | Action labels, shortcuts, roles, disabled reasons and completion actions. The active UI validates availability again before dispatch. |
| Resource | Retained Fluent messages and arguments. Hosts resolve language snapshots and theme icons. |
| Workspace | Pre-fill a Launcher command. Shell validates the requesting window and user before opening the existing editor. |
| Notification | Status, success and error feedback. The host forwards alerts to the workspace history. |
| System | Package scopes, capabilities, records and operations. The platform adapter retains native identities and executable commands. |
| Media | Player state, commands and playback snapshots. The host connects the audio runtime and publishes the playback summary. |
| Task | Requests, progress, cancellation and final results. The host owns workers, IDs and task history. |
| Authorization | Approval outcomes and operation risks. AutoAdmin and platform clients handle authorization and sensitive input. |

The host also connects these contracts to the shared services and specialized content renderers.

| Kit | Host integration |
| --- | --- |
| Settings | Preference declarations and validation backed by storage fields and the Settings UI. |
| Storage | Versioned per-account application state through SessionServices. |
| File | Typed picker requests handled by Shell and file operations backed by the file service. |
| Transfer | Clipboard and drag operations scoped to a login. |
| Document | Revision-aware open, save, recovery and close through document services. |
| Log | Structured events and authorized queries through runtime-log. |
| Text | Grapheme-safe editing and visible ranges through the text engine. |
| Preview | Read-only content and paging through image, PDF and Office decoders. |
| Web | Browser sessions, link and refresh events, bookmark drafts, saved navigation and shared download records for browser-runtime, Browser and the web view. |
| Terminal | Process sessions and snapshots through terminal-runtime. |

## Validation

Run `cargo test --locked -p tundra-sdk -p 'app-*'` and `bash scripts/check-sdk-dependency-boundary.sh`. Run `cargo test --locked -p shell --lib components::` for the Shell components. Use `python3 scripts/check-localization.py` to check all message catalogs.

[The package test renderer](../../apps/packages/tests/headless.rs) reads the same records and actions in two arrangements and drives operation results without a terminal or UI dependency.

# Tundra SDK

An application describes its data, actions and requests. The host supplies services and a renderer. The application does not own a terminal, platform client or window. All 24 built-in application crates depend only on this SDK. It uses the localization library, URL parsing and optional Serde support for wire types. [Packages](../../apps/packages/README.md) uses the default list template. [Music](../../apps/music/README.md) uses the player template.

The [search contract](src/document/search.rs) shares options, controls and UTF-8 byte ranges between Editor, the renderer and the document engine. Replacement previews borrow edits and carry the app’s summary and optional notice.

[Configuration documents](src/document/config.rs) carry the source version, candidate text, file properties and validation result over a private connection. [Management fields](src/management.rs) preserve the service’s field IDs, controls and choices when an app asks for a review form.

The configuration menu and forms use the same [document action](src/document/commands.rs) labels from Editor.

The [terminal contract](src/terminal.rs) includes the shutdown and reboot requests shared by Command Line and the workspace. A restart can reuse, replace or clear launch options.

For F1, return [Help](src/help.rs) with localized groups and rows or shared sections such as list selection. List and player templates derive help from the active actions. Hosts resolve language and platform key names at display time.

Use `help::bind(id, &[Key], description)` to declare an action and its shortcuts together. Give destructive actions a role. Use a plain help row for instructions such as entering digits. The registry caches just the bindings. Hosts check the current target and permissions before applying the action.

The [video playback state](src/document/video.rs) keeps the position, rate and audio settings shared by Editor and the video controls. The [document commands](src/document/commands.rs) supply toolbar, menu and editor actions. [File actions](src/files.rs) can share a key when they apply in different folders. Pickers and file operations share the single filename check in that module. The [management list](src/management.rs) supplies keys for search, sorting, active tasks and input fields. Apps can describe a column’s meaning by service field ID. The host chooses its width. The [grid](src/grid.rs) provides Launcher actions for both the keyboard and the toolbar.

Explorer, Tasks and System Status share [binary size units](src/files.rs). Explorer uses compact labels for the directory list. Music and Explorer share file selection modes. Pickers share [locations](src/files/locations.rs) with the file service. The [archive types](src/files/archive.rs) describe input paths, filename suffixes and password support. The [file browser contract](src/files/browser.rs) lets a directory service ask an App to filter, select, sort or open entries and resolve transfer conflicts without linking that App. [Document](src/document.rs) and [script](src/document/script.rs) types carry typed requests and revision data. Script tools declare the starter text, language and file extension together. Home and Launcher share [grid](src/grid.rs) entry IDs, ID-based selection, icon limits and launch plans. The [installation data](src/install.rs) carries progress, browser recovery choices and source history without a dependency on the updater.

The [settings contract](src/settings.rs) shares the accepted format of one file suffix, the storage limits, the default screen timeout, and the alignment and administration policy types. [Installation data](src/install.rs) describes a checked release or source history and the events reported by the updater. Settings parses the editable list and reports input errors before requesting a write.

The [document text contract](src/document/text.rs) also defines text encodings and line endings so a document App can request the exact format used by the engine. Editor, the document engine and the renderer share column edges and edit actions for Rich tables.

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

## Player template

Implement `App<media::PlayerTemplate>` to return a [media page](src/media.rs) with a borrowed player state and localized labels. Each template declares its own page, events and effects. Existing `App` implementations keep the list interface.

An application handles selection, control activation, file and folder results and playback updates. Use `Player::replace` for incoming snapshots so progress ticks preserve gestures and queue or output changes invalidate them. The host owns the picker, playback worker, remote controls and window lifetime. Tests can inject `media::Event::Playback` without a device.

## Choosing a template

Use [Instance](src/instance.rs) to keep the selected App and its state with one window. The host sends typed events to the App. It executes the effects and feeds the results back to that instance. A resize changes the space given to the renderer. There is no resize or drawing callback in the App interface.

| Data | Contract | Example |
| --- | --- | --- |
| Ordered icons and search | [Grid](src/grid.rs) | [Home](../../apps/home/README.md), [Launcher](../../apps/launcher/README.md) |
| Steps or groups of preferences | [Wizard](src/wizard.rs), [Settings](src/settings.rs) | [Setup](../../apps/setup/README.md), [Settings](../../apps/settings/README.md) |
| Records, selection and actions | [List and details](src/list_detail.rs), [Management](src/management.rs), [Files](src/files.rs), [Logs](src/logs.rs) | Packages, system tools, Explorer and Logs |
| Editing and native sessions | [Document](src/document.rs), [Terminal](src/terminal.rs), [Web](src/web.rs) | Editor, Script Editor, Command Line and Browser |
| Samples, process sorting, scheduling and media | [Dashboard](src/dashboard.rs), [Clock](src/clock.rs), [Player](src/media.rs) | System Status, Clock and Music |

The [dashboard layout](src/dashboard/layout.rs) is shared by System Status and profile storage. Its wide and narrow placements use the same metric IDs, sizes and collision rules. Moves and resizes update logical slots. The host maps them to the current viewport. Storage enables the SDK's optional serialization support. The app supplies the draft, size options and discard state. A save request carries the complete submitted layout and its profile revision.

The Web template returns `ShowGraphics` for a temporary view change. The `ShowReading` request enters or leaves reading mode. The host controls picture support. The `Reading` and `ExitReading` labels belong to a separate control for the current page. The saved browser library holds bookmarks, history, downloads, search and tab preferences.

A `ServiceLink` carries a unit, scope and optional journal identifiers between windows. The [Logs template](src/logs.rs) reports the source state and writer health to the app after each query. The app can return a notification or keep the current status.

## Required localization boundary

Every App owns its translations. Keep the App name, description, categories, actions, field names, help, validation messages, prompts, results and other business text in `apps/<name>/locales/{en-US,zh-CN}/*.ftl`. Use `app-<name>-` keys with identical arguments in both languages. Shared SDK resources are reserved for reusable controls and service messages. Keep application keys out of SDK language packs and keep the SDK independent of application files.

Expose the two Fluent sources as [ApplicationResources](src/lib.rs) in the App crate using `include_str!`. Supply them in the host registration. Keep keys and typed arguments with `msg!` until display. Rebuild preformatted data on `Event::LanguageChanged`. Test `RESOURCES.validate()` in the App crate and run the localization checker. See [the package App](../../apps/packages/src/lib.rs) and [its resources](../../apps/packages/locales).

## Kit boundaries

The names below group responsibilities. The SDK exposes the data the App can use. Terminal snapshots, platform credentials, file handles and decoder implementations stay on the host side.

| Kit | Application contract and implementation owner |
| --- | --- |
| App | Lifecycle and launch capabilities. The program registers factories and AppHost creates one instance per window. |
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
| File | Typed picker requests and file operations through Explorer and platform services. |
| Transfer | Clipboard and drag operations scoped to a login. |
| Document | Revision-aware open, save, recovery and close through document services. |
| Log | Structured events and authorized queries through runtime-log. |
| Text | Grapheme-safe editing and visible ranges through the text engine. |
| Preview | Read-only content and paging through image, PDF and Office decoders. |
| Web | Browser sessions, link and refresh events, bookmark drafts, saved navigation and shared download records for browser-runtime, Browser and the web view. |
| Terminal | Process sessions and snapshots through terminal-runtime. |

## Validation

Run `cargo test --locked -p tundra-sdk -p 'app-*'` and `bash scripts/check-sdk-dependency-boundary.sh`. Use `python3 scripts/check-localization.py` to check both application and library messages.

[The package test renderer](../../apps/packages/tests/headless.rs) reads the same records and actions in two arrangements and drives operation results without a terminal or UI dependency.

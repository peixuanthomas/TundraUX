# Tundra SDK

An application describes its data, actions and requests. The host supplies services and a renderer. The application does not own a terminal, platform client or window. The SDK depends only on the existing localization library. Its first consumer is [Packages](../../apps/packages/README.md).

## First application

Implement [App](src/lib.rs). Return effects from `start` and `update`. Allocate request IDs starting at one, increasing across all requests in one instance. Match each result to its outstanding request. A progress event is not a final result. Cancel by the original ID. Never replay a write whose outcome is unknown.

`page` borrows the current data source, and the template owns the display order, focus, scroll, and input gestures. Keep record IDs independent of position and increment the revision on data replacement. A command ID is local to the page. The same definition drives activation, help, and availability.

```rust
use tundra_sdk::{Command, ListDetail, Record, Shortcut, msg};

fn page(records: &[Record], revision: u64) -> ListDetail<'_> {
    let mut refresh = Command::new("reload", msg!("management-control-refresh"));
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

## Required localization boundary

Every App owns its translations. Keep the App name, description, categories, actions, field names, help, validation messages, prompts, results and other business text in `apps/<name>/locales/{en-US,zh-CN}/*.ftl`. Use `app-<name>-` keys with identical arguments in both languages. Shared SDK resources are reserved for reusable controls and service messages. Keep application keys out of SDK language packs and keep the SDK independent of application files.

Expose the two Fluent sources as [ApplicationResources](src/lib.rs) in the App crate using `include_str!`. Supply them in the host registration. Keep keys and typed arguments with `msg!` until display. Rebuild preformatted data on `Event::LanguageChanged`. Test `RESOURCES.validate()` in the App crate and run the localization checker. See [the package App](../../apps/packages/src/lib.rs) and [its resources](../../apps/packages/locales).

## Kit boundaries

The names below group responsibilities. Only contracts needed by the pilot live in this crate. Implementations stay on the host side.

| Kit | Application contract and implementation owner |
| --- | --- |
| App | Lifecycle and launch capabilities. The program registers factories and AppHost creates one instance per window. |
| UI | List and detail data, selection, search and choices. The UI crate owns layout, input, forms, automation and rendering. |
| Command | Action labels, shortcuts, roles, disabled reasons and completion actions. The active UI validates availability again before dispatch. |
| Resource | Retained Fluent messages and arguments. Hosts resolve language snapshots and theme icons. |
| Workspace | Pre-fill a Launcher command. Shell validates the requesting window and user before opening the existing editor. |
| Notification | Status, success and error feedback. The host forwards alerts to the workspace history. |
| System | Package scopes, capabilities, records and operations. The platform adapter retains native identities and executable commands. |
| Task | Requests, progress, cancellation and final results. The host owns workers, IDs and task history. |
| Authorization | Approval outcomes and operation risks. AutoAdmin and platform clients handle authorization and sensitive input. |

The remaining groups will acquire public interfaces when their first applications migrate.

| Kit | Future boundary |
| --- | --- |
| Settings | Preference declarations and validation backed by storage fields and the Settings UI. |
| Storage | Versioned per-account application state through SessionServices. |
| File | Typed picker requests and file operations through Explorer and platform services. |
| Transfer | Clipboard and drag operations scoped to a login. |
| Document | Revision-aware open, save, recovery and close through document services. |
| Log | Structured events and authorized queries through runtime-log. |
| Text | Grapheme-safe editing and visible ranges through the text engine. |
| Preview | Read-only content and paging through image, PDF and Office decoders. |
| Media | Playback sessions, controls and summaries through the media runtimes. |
| Web | Browser sessions and navigation through browser-runtime. |
| Terminal | Process sessions and snapshots through terminal-runtime. |

## Validation

Run `cargo test --locked -p tundra-sdk -p app-packages` and `bash scripts/check-sdk-dependency-boundary.sh`. Use `python3 scripts/check-localization.py` to check both application and library messages.

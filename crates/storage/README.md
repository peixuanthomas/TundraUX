# storage

`storage` reads and saves application documents, validates format versions, and provides atomic writes, corruption recovery, and data reset. `platform` provides platform paths and low-level file operations.

Shell checks its selected configuration on disk before accepting UI commands, including settings locked at launch. Storage re-exports the default screen timeout, administrator policy, Linux update mode and status alignment from the [SDK](../sdk/src/settings.rs).

`read_selected_config` reads and validates a proposed launch configuration without changing the active selection or saved fields. Command Line uses it before requesting a reboot with a new configuration file.

## Modules

| Location | Responsibility |
| --- | --- |
| [`layout`](src/layout.rs), [`manager`](src/manager.rs) | Map native app directories to document paths and give callers a single load, update, and reporting API. |
| [`descriptors`](src/descriptors.rs), [`schema`](src/schema.rs) | Define filenames, formats, and schema versions and check that documents use a supported schema. |
| [`document_io`](src/document_io.rs), [`atomic_write`](src/atomic_write.rs) | Parse and validate JSON/TOML; create private directories and save through the platform's atomic writing path. |
| [`config_document`](src/config_document.rs), [`animation`](src/animation.rs) | Define settings, defaults, validation and normalization, including appearance and transition timings. |
| [`profile_document`](src/profile_document.rs), [dashboard layout](../sdk/src/dashboard/layout.rs), [`clock_document`](src/clock_document.rs) | Store per-user appearance, dashboard widgets and placements, and alarms/timers. |
| [`browser_document`](src/browser_document.rs) | Saves each user's bookmarks, browsing history, saved download paths, preferred search engine and optional list of tabs to reopen. |
| [`state_documents`](src/state_documents.rs), [`trash_document`](src/trash_document.rs) | Represent general state, recent files, recoverable sessions, and trash metadata. |
| [`initialization`](src/initialization.rs), [`document_health`](src/document_health.rs), [`recovery`](src/recovery.rs), [`reset`](src/reset.rs), [`error`](src/error.rs) | Initialize storage and check document health; repair or reset saved files and report structured errors. |
| [`session_store`](src/session_store.rs) | Allows a managed host to substitute the SessionServices configuration adapter for local configuration I/O. |

## Main documents

| File | Format | Content |
| --- | --- | --- |
| `config.toml` | TOML, schema 3 | Language, timezone, weather, appearance, AA, automation, and application settings |
| `profiles.v1.json` | JSON, schema 3 | Appearance and dashboard preferences keyed by system username |
| `state.v1.json` | JSON, schema 3 | General application state |
| `recent-files.v1.json` | JSON, schema 3 | Recent files |
| `sessions.v1.json` | JSON, schema 3 | Recoverable session data |
| `clock.v2.json` | JSON, schema 3 | Alarms and timer items keyed by system username |
| `browser-<user hash>.v1.json` | JSON, schema 3 | On-demand browser preferences, bookmarks and up to 500 visits and 100 saved download paths in newest-first order |
| `trash/trash.v1.json` | JSON, schema 3 | Application trash manifest |

`StorageManager` and `StorageLayout` manage document locations and loading, `StorageDescriptor` describes formats, and `StorageLoadReport` returns normalization and recovery results. Shell and app workers install a `SessionConfigStore` for their run's configuration path; its shared services process serializes configuration writes and rejects stale revisions. Other paths and standalone tools retain ordinary local storage.

Session configuration reads reuse the worker's latest successful shared snapshot. Its configuration and authorization revisions are in-memory metadata and are never persisted. Interactive callers submit writes in the background and apply their results after persistence; the synchronous storage adapter remains available to background operations.

## Selected configuration files

An explicit configuration must exist and have a supported schema. Saving updates changed settings and preserves omitted appearance fields and directory permissions. Explicit appearance fields override profile preferences. Temporary launch settings apply to reads; saving other changes preserves the original values on disk. The CLI and Shell use the same public field names, types and defaults.

## Safe saving and recovery

Documents are read up to a default limit of 1 GiB. Length, modification time, and path identity are checked before and after reading. Each path component rejects symbolic links, junctions, and reparse points; conditional writes use document fingerprints to check for external modifications.

Writing proceeds through a temporary file in the same directory, file synchronization, atomic replacement, and parent-directory synchronization. Linux uses `openat` and `O_NOFOLLOW` to prevent ancestor-directory redirection. Application directories use `0700`, and private documents use `0600`.

Unsupported schemas are rejected without rewriting their contents. If a current document cannot be parsed, the original is renamed to `<filename>.corrupt.<timestamp>`, then a default document is created and Shell shows a notice.

The browser document uses the SDK web library. Browser supplies recent downloads in newest-first order. Storage preserves that order and enforces document size limits on load and save. Explorer preferences, border shape, color mode and motion preferences use the same typed values as the Settings App. Existing JSON field names and defaults stay unchanged, including lowercase search provider names.

Browser tab restoration defaults to off, including for older records. When enabled, `last_tabs` stores web addresses in tab order for the current user. Turning it off clears the list.

Browser preferences are created only on the first save. Searches default to Google. The browser ignores legacy `graphics` and `view_selected` fields and omits them on the next save. Each window takes its initial view from the global icon setting. The provider selected in Browser settings is saved independently for each account. The browser rejects invalid files on both load and save, leaving the original bytes in place. Explicit personal data deletion checks both account paths for links and removes the private profile and record even if the JSON is damaged. It never deletes files from the saved path list. A conditional write checks that the file has not changed since validation. Each filename uses the SHA-256 digest of the account ID so names cannot introduce path components. `StorageManager::browser_profile` uses the same account key for a separate `browser-<user hash>/` directory holding Chromium's site data and temporary downloads.

## Configuration notes

- `[launcher].show_example` controls Example App visibility. It defaults to `false` for new and existing configurations and returns to `false` when settings are reset.
- `[automation].enabled` stores Shell UI commands, defaulting to `false`.
- `[top_bar]` stores `status_alignment` (`left`, `center`, or `right`) and the `show_help`, `show_time`, and `show_esc` preferences. The defaults center the status and show Help, time, and Back when available. Older configurations with `show_tasks` still load. Tasks is available from the title's power menu.
- `[appearance].icon_display_mode` defaults to `ascii` on Linux and `image` on other platforms. User profiles use the same default when the field is missing.
- `appearance.color_mode` in a user profile accepts `full` (default) or `classic`. Starting in a terminal with limited colors preserves this preference.
- `screen_timeout_seconds` stores the idle-weather timeout; `0` means never, and the default is 300 seconds.
- `[explorer].reopen_last_directory` defaults to `false`. Explorer records the last closed folder in a separate atomic file per account, preserving native path names.
- `[editor].vim_mode_enabled` stores the default for newly opened editor sessions, disabled by default. F8 changes only the current editor session.
- HTML files open in a separate web view by default. Older default lists migrate automatically. A custom list containing `html` or `htm` still opens those files in Editor.
- `[editor].explorer_open_extensions` controls the suffixes handed to the built-in editor. The default includes Office files, raster images such as HEIC and common videos such as MP4, WebM, MOV and MKV for read-only previews. On upgrade, a list matching the previous version's defaults switches to the current defaults. Storage saves only customized lists, including an empty list, so default associations follow future updates. The SDK supplies the suffix limits and single-suffix normalization used by storage, file operations and the Settings form.
- `[command_line].shell` selects the interpreter for new Command Line sessions. Its default is `default`. Windows accepts `cmd`, `powershell`, and `pwsh`. macOS and Linux accept `sh`, `bash`, `zsh`, and `fish`.
- `[command_line].launcher_shell` accepts the same choices. Missing or `default` follows `shell` each time a custom Launcher command starts.
- `animation_timings` stores separate acceleration, constant-speed, and deceleration durations for page/dialog/menu animations, each from 1 to 2000ms.
- Default page/dialog/menu phases are `[40, 80, 40]`, `[45, 90, 45]`, and `[30, 60, 30]` milliseconds. Existing explicit values and animation speed remain effective; reduced motion bypasses transitions.
- `appearance.color_scheme` stores the selected built-in scheme ID. Profiles without it keep their saved border and accent colors until a scheme is selected. Tundra defaults to a `#29434E` border and a `#63D3E5` accent.
- Launcher's `order` stores a unified ID order, `custom` stores names, text icons, commands, and exit options, and `terminal` stores argument arrays and working directories. An entry's optional `ico_path` is the absolute path to an image icon, shared by Home and Launcher.

`StorageManager::reset_settings` restores the default configuration and the signed-in user's appearance, dashboard, Home order, and Launcher view. It preserves custom Launcher entries, pinned Home shortcuts, other profiles, alarms, recovery drafts, and history.

`reset_saved_content` removes the application configuration, state, cache, logs, and temporary files, then recreates the default storage documents. A selected `--config` file survives a user-data reset, including when it is inside the user's data directory. Shell closes the windows before applying either reset and restarts afterward.

## Validation

```sh
cargo test --locked -p storage
```

Tests cover current document formats, invalid schemas, atomic writes, path safety, and corruption recovery. Concurrent browser tests use separate storage roots for records, malformed data, linked paths and deletion.

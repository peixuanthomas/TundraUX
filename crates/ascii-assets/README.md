# ascii-assets

`ascii-assets` loads, validates, and repairs themes, ASCII artwork, icons, fonts, and language resource files, and calculates the dimensions needed for rendering. [i18n](../i18n/README.md) handles language loading and translation.

Shared catalogs contain host and component messages, common key names and interaction hints. Each [Shell component](../shell/src/components/) and [independent application](../../apps) supplies its own commands, F1 text, validation, and status messages. The host combines these resources when loading a language. For example, [Clock](../shell/src/components/clock/locales/) describes reminders and save failures. Shared services only supply the storage error detail. The UI catalog localizes the fields in a log detail panel and the line numbers and text pairs in a replacement preview. [Editor](../shell/src/components/editor/locales/) supplies separate messages for reading, saving and clearing a recovery file.

The Settings catalog in [Settings](../shell/src/components/settings/locales/) supplies the update history error. The shared UI catalog supplies the graph's title.

Home and Launcher share ASCII artwork and 256 × 256 PNG icons. The picker catalog contains file and folder selection controls. Explorer supplies document hints, filename errors and file properties. Shortcuts for shared management hints and document search come from the active commands.

## Modules

| Module | Responsibility |
| --- | --- |
| [`artwork`](src/artwork.rs), [`clock_font`](src/clock_font.rs) | Decode text art, themed icon sets, and the clock bitmap font; retain the geometry used by renderers. |
| [`asset_manifest`](src/asset_manifest.rs) | Declares the default theme, required paths, and expected formats. |
| [`asset_resolver`](src/asset_resolver.rs), [`asset_distribution`](src/asset_distribution.rs) | Select the runtime resource root. Cargo build scripts copy assets from the active checkout into the target profile's `assets/` directory and remove retired style preview translations on incremental builds. |
| [`asset_store`](src/asset_store.rs) | Loads and indexes an asset set for consumers, including its maximum dimensions and optional image payloads. |
| [`asset_validation`](src/asset_validation.rs), [`asset_error`](src/asset_error.rs) | Check required files and supported formats and describe path, read, and validation failures. |
| [`asset_restore`](src/asset_restore.rs), [`embedded_defaults`](src/embedded_defaults.rs) | Repair default files or provide in-memory fallbacks using the same embedded bytes. |

The distributed licenses include [Git and its source locations](assets/licenses/git.txt) for the private updater tools.

## Asset formats

The default manifest contains 24 items: 20 text assets, 3 TOML art sets, and 1 clock font.

- `themes/default/color_schemes.toml` holds Tundra, Night, and the 20 reference schemes. Automatic recovery restores missing or damaged colors from the executable and uses its embedded copy when the directory is read-only.
- Text assets use printable ASCII. Banners also accept `▀`, `▄`, and `█` for the glacial ridge above the TundraUX wordmark. TOML art sets use schema v1.
- Images support GIF, JPEG, PNG, and WebP; paths must be relative paths within the asset root.
- Language resources live in `locales/<code>/`, containing `manifest.toml` and recursively read `.ftl` files.
- Default image bytes are shared through a static asset table; validation, repair, and in-memory fallback reuse the same data.
- Hosts without image support can load every catalog, font, and text asset without reading PNG payloads. Reload preserves this choice; normal and recovery loaders still require declared images.
- `app_icons.toml` defines ASCII artwork and optional images by built-in application ID. Example App has its own SDK text tile and shares the Command Line image. Home and Launcher use the same application catalog.
- The bundled images in `app_icons/` are 256 × 256 px PNGs with transparent padding. Follow the [built-in icon requirements](../../docs/UI-requirements.md#built-in-application-images) when replacing or adding one.
- Older themes can still supply their former icon files. The loader combines them in memory by app ID, using explicit Launcher entries when both files define the same app. Older default themes receive missing icons from the bundled theme. An older application catalog can use the embedded Music, Video Player, Browser and Example App icons without rewriting the catalog or prompting for a repair. A missing image for an existing entry still triggers the normal repair.
- All assets contribute to dimension calculations; updating assets may change the minimum terminal size.

The distributed `licenses/` directory contains the notices for the Markdown diagram and formula renderers, the embedded STIX Two Math font, and the [bundled FFmpeg tools](assets/licenses/ffmpeg.txt).

Asset roots are resolved in this order:

1. `TUNDRA_ASCII_ASSETS_DIR`;
2. `assets/` alongside the program;
3. `/usr/share/tundraux/assets` on Linux.

English and Chinese startup messages describe user selection, configuration files, temporary settings and locked controls. The editor reuses these messages to identify invalid TOML fields and commands. Settings explains when an edit was ignored. File operations report a selection that changed before an associated command could start.

Both language packs provide specific UI command argument messages with the required option, target syntax or accepted value range.

SSH change messages direct users to the SSH service app in a new connection for transaction confirmation.

Search form labels and preview instructions ship with Editor. The document engine retains the common messages for stale or invalid replacement ranges.

Editor and Script Editor share configuration command labels in `management-common.ftl`. Editor supplies the messages for validation, permission previews and recovery.

The [Editor component](../shell/src/components/editor/locales) supplies document access, reload and save-conflict messages. File errors shared with other windows stay in the common packs.

The [Command Line app](../../apps/command-line/locales) supplies shutdown and reboot help, delay notifications and argument errors in both languages. The shared packs supply host connection and handoff errors.

## Interface language resources

The English and Chinese packs mirror each other. Look in [`assets/locales/en-US/modules/`](assets/locales/en-US/modules/) and [`assets/locales/zh-CN/modules/`](assets/locales/zh-CN/modules/) for UI text. For example:

| File | Interface text |
| --- | --- |
| `ui-editor.ftl` | Editor controls, including the Markdown reading and editing actions. |
| `sdk-ui.ftl`, `sdk-operation.ftl` | Shared list summaries, selection counts, shortcuts, service progress and confirmation dialogs. |
| `ui-launcher.ftl` | Launcher search hints, empty results, instructions for drawing text icons, ICO file prompts and errors, and actions for adding or rearranging shortcuts. Search uses the active language pack’s app names and descriptions. |
| `regression-startup.ftl` | Desktop startup, launch flags, command groups, inline text effects, data reset help and confirmation |
| `cli.ftl` | Interactive command list, help for individual actions and setting values, Rolltext color examples, and input errors. Help examples use the active command prefix. |
| [Home messages](../shell/src/components/home/locales/) | Home shortcut actions and icon editing |
| `common/notifications.ftl` | Notification history, clear and open-log actions, and previous desktop exit messages |
| `help.ftl` | Ctrl/Cmd selection, Shift ranges, Shift+Enter, Tab focus navigation, and shortcuts for PDF and image previews and Video Player |
| `management-common.ftl` | Persistent expert areas on management pages |
| `management.ftl` | Management prompts, package and command choices for adding an installed program to Launcher, and the AutoAdmin dialog title |
| `management-winget.ftl` | Windows package queries and actions, including why rows with repeated IDs or shortened versions are read-only |
| `file-operation.ftl` | Shared file conflict messages, archive worker progress, password retries and entry errors. Explorer supplies its own archive dialog and personal folder labels |
| `file-task.ftl` | File task progress and errors, including unsupported copy sources |
| `ui-explorer.ftl` | Short toolbar labels, path controls, and the Open and Save pickers. The theme supplies the toolbar’s ASCII icons. |
| `shell-messages.ftl` | Editor file-picker prompt for text, PDF, Office documents and images, open and reload errors with the reason before the path, workspace clipboard feedback and terminal menu actions |
| `ui-editor.ftl` | Editor controls, preview zoom labels, PDF navigation and rotation, video playback, decoder startup, progress, and errors |
| `ui-shell.ftl`, `ui-auth.ftl`, `account.ftl` | Global Tasks button, the terminal-size prompt, the three-step setup wizard with time and appearance previews, terminal image messages, the default-appearance shortcut, the setup completion message and the first-run guide to the top bar |
| `ui-explorer.ftl` subfolder search controls | English and Chinese labels for the search scope, search progress and skipped entries |
| `ui-command-line.ftl`, `terminal-launcher.ftl` | Retry and return shortcuts after a terminal failure. The workspace header shows the cause. |
| `shell-command-line.ftl` | Command Line startup hint, missing interpreter message, close confirmation, inline Tab hint, completion candidates, typo suggestions, and Right-key cycling guidance |
| `management-network-disks.ftl` | Connection states and reasons configuration is unavailable or read-only |
| `settings.ftl` | Top bar contents and alignment, Command Line and third-party app shell choices, animation phase fields, validation, reset, save, and cancel actions |
| `settings.ftl` | External control settings, CLI help, and Python runner diagnostics |
| `settings.ftl`, `ui-settings.ftl` | Language selection, disk space alerts, default app search and selection, configuration errors, time server hints and update settings |
| `settings.ftl` | File Explorer's startup card and last-folder checkbox |
| `help.ftl` | Keyboard navigation between settings categories and page controls |
| `settings.ftl` | Color scheme names, labels for the current border, accent, and background colors, text icon descriptions, and reset confirmations |
| `shell-messages.ftl` | Startup notice when the terminal only offers classic colors |
| `ui-test.ftl` | One-character task feedback and labels for sample actions |
| `music.ftl` | Shared playback labels for the notification panel and video controls |
| `workspace.ftl` | Window controls, width and height divider labels, incremental split menus, app/window search and grouping, minimum dimensions, close prompts, and watchdog CLI messages |
| `update-progress.ftl` | Update stages and confirmation that an unchanged Vim engine is reused without rebuilding |
| `browser.ftl` | Browser navigation, page controls, search, bookmarks, history, transfers and browser settings |
| `browser-engine.ftl` | Browser installation, package verification, missing file repair and removal of a broken version record |

## Default asset repair

The header’s Esc labels include the key name and the current action in both bundled languages.

Startup checks default graphics and the Chinese and English language resources. Missing or corrupt default files are restored from embedded content, while healthy custom content remains unchanged.

If the asset directory cannot be written, the program uses in-memory copies and reports the repair result. See [Language resources and recovery](../i18n/docs/localization.md) for language message IDs, argument contracts, and fallback rules.

## Validation

```sh
cargo test --locked -p ascii-assets
python scripts/check-embedded-assets.py target/release/tundra-shell.exe
```

On Linux/macOS, use program paths without `.exe`. The check script verifies that each default image is embedded exactly once; if a platform does not use images at all, add `--allow-missing` to check only for duplicates.

Asset files are in `assets/`; see [Debug interface previews](../shell/docs/previews.md) for interface preview commands.

# ascii-assets

`ascii-assets` loads, validates, and repairs themes, ASCII artwork, icons, fonts, and language resource files, and calculates the dimensions needed for rendering. [i18n](../i18n/README.md) handles language loading and translation.

Shared catalogs contain common key names and interaction hints. The Tasks catalog owns the notice about cached system records. Each application supplies its own F1 text from its catalog under `apps/`. The host combines those resources when it loads a language. Editor search hints take the current next and previous shortcuts as translation arguments. The directory toolbar gets its translated labels from Explorer. Clock reminders, repair choices, script launch options, log source notices and live refresh messages follow their owning App. Shared management hints take their shortcuts from the active command.

Launcher supplies its own categories, launch confirmation and batch addition messages. The shared Home and Launcher artwork includes ASCII and 256 × 256 PNG icons for Music and Browser. Both languages include the new tab hint, the More menu, and settings for search, reopening previous tabs, engine management and privacy. Browser supplies both labels for its reading button. The shared catalog retains feedback for clipboard shortcuts. Browser messages cover DNS errors, HTTP 403 refusals, HTTP 429 rate limits, manual verification and opening a page in the system browser. The picker language module contains the actions and validation messages shared by file and folder selection windows. Explorer supplies the document picker hints, filename errors, file attributes and property labels.

Music and Packages keep their existing icon identities. The [application crates](../../apps) supply their own catalog labels, commands and business messages. Shared components and host messages live in the base packs. Settings keeps the input limits, invalid-value messages and confirmation prompts for its forms in [its own catalog](../../apps/settings/locales/). That catalog also supplies version comparisons and progress messages for the update page. The [Editor catalog](../../apps/editor/locales/) contains PDF page validation, table edit feedback, dialog help and labels for language and indentation choices. The [Browser catalog](../../apps/browser/locales/) explains network and renderer failures. The [System Status catalog](../../apps/system-status/locales/) formats durations and sample ages. It supplies dashboard picker and discard messages, public diagnostic summaries, the report title and repair messages.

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
- `app_icons.toml` defines ASCII artwork and optional images by built-in application ID. Home and Launcher use the same application catalog.
- The bundled images in `app_icons/` are 256 × 256 px PNGs with transparent padding. Follow the [built-in icon requirements](../../docs/UI-requirements.md#built-in-application-images) when replacing or adding one.
- Older themes can still supply their former icon files. The loader combines them in memory by app ID, using explicit Launcher entries when both files define the same app. Older default themes receive missing icons from the bundled theme. A v2.2 application catalog can use the embedded Music and Browser icons without rewriting the catalog or prompting for a repair. A missing image for an existing entry still triggers the normal repair.
- All assets contribute to dimension calculations; updating assets may change the minimum terminal size.

The distributed `licenses/` directory contains the notices for the Markdown diagram and formula renderers, the embedded STIX Two Math font, and the [bundled FFmpeg tools](assets/licenses/ffmpeg.txt).

Asset roots are resolved in this order:

1. `TUNDRA_ASCII_ASSETS_DIR`;
2. `assets/` alongside the program;
3. `/usr/share/tundraux/assets` on Linux.

English and Chinese startup messages describe user selection, configuration files, temporary settings and locked controls.

Both language packs provide specific UI command argument messages with the required option, target syntax or accepted value range.

SSH change messages direct users to the SSH service app in a new connection for transaction confirmation.

Search form labels and preview instructions ship with Editor. The document engine retains the common messages for stale or invalid replacement ranges.

Editor owns system configuration menus, validation, permission previews and recovery messages. General management fields remain available to other applications.

The [Editor app](../../apps/editor/locales) supplies document access, reload and save-conflict messages. File errors shared with other windows stay in the common packs.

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
| [Home messages](../../apps/home/locales/) | Home shortcut actions and icon editing |
| `common/notifications.ftl` | Notification history, clear and open-log actions, and previous desktop exit messages |
| `help.ftl` | Ctrl/Cmd selection, Shift ranges, Shift+Enter, Tab focus navigation, and shortcuts for PDF, image and video previews |
| `management-common.ftl` | Persistent expert areas on management pages |
| `management.ftl` | Management prompts, package and command choices for adding an installed program to Launcher, and the AutoAdmin dialog title |
| `management-winget.ftl` | Windows package queries and actions, including why rows with repeated IDs or shortened versions are read-only |
| `file-operation.ftl` | Shared file conflict messages, archive worker progress, password retries and entry errors. Explorer supplies its own archive dialog and personal folder labels |
| `file-task.ftl` | File task progress and errors, including unsupported copy sources |
| `ui-explorer.ftl` | Short toolbar labels, path controls, and the Open and Save pickers. The theme supplies the toolbar’s ASCII icons. |
| `shell-messages.ftl` | Editor file-picker prompt for text, PDF, Office documents, images and videos, open and reload errors with the reason before the path, workspace clipboard feedback and terminal menu actions |
| `ui-editor.ftl` | Editor controls, preview zoom labels, PDF navigation and rotation, video playback, decoder startup, progress, and errors |
| `ui-shell.ftl`, `ui-auth.ftl`, `account.ftl` | Global Tasks button, the terminal-size prompt, the three-step setup wizard with time and appearance previews, terminal image messages, the default-appearance shortcut, the setup completion message and the first-run guide to the top bar |
| `ui-explorer.ftl` subfolder search controls | English and Chinese labels for the search scope, search progress and skipped entries |
| `ui-command-line.ftl`, `terminal-launcher.ftl` | Retry and return shortcuts after a terminal failure. The workspace header shows the cause. |
| `shell-command-line.ftl` | Command Line startup hint, missing interpreter message, close confirmation, inline Tab hint, completion candidates, typo suggestions, and Right-key cycling guidance |
| `management-network-disks.ftl` | Connection states and reasons configuration is unavailable or read-only |
| `settings.ftl` | Top bar contents and alignment, Command Line and third-party app shell choices, animation phase fields, validation, reset, save, and cancel actions |
| `settings.ftl` | External control settings, CLI help, and Python runner diagnostics |
| `settings.ftl`, `ui-settings.ftl` | Language selection, disk space alerts, file extension examples, time server hints, and update settings |
| `settings.ftl` | File Explorer's startup card and last-folder checkbox |
| `help.ftl` | Keyboard navigation between settings categories and page controls |
| `settings.ftl` | Color scheme names, labels for the current border, accent, and background colors, text icon descriptions, and reset confirmations |
| `shell-messages.ftl` | Startup notice when the terminal only offers classic colors |
| `ui-test.ftl` | One-character task feedback and labels for sample actions |
| `music.ftl` | Shared playback labels for the notification panel and video controls |
| `workspace.ftl` | Three-button window controls, incremental split menus, app/window search and grouping, minimum dimensions, close prompts, and watchdog CLI messages |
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

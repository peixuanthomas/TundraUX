# Shell Settings

Settings uses the SDK [grouped settings template](../../../../sdk/src/settings.rs). The host supplies current values, platform details, update information and the preference declarations from Shell components and independent applications. Settings chooses the fields, labels, available actions and next values. The host handles focus, layout, system operations and storage.

Settings explains why unavailable sound, display, Wi-Fi and Bluetooth controls are disabled. These categories stay hidden until the system provides device data. The component validates numeric input, keeps critical free-space limits at or below the low-space limits, and checks all nine animation times before the host saves a profile. A failed edit identifies the first field to correct and leaves the saved profile unchanged. The [form rules](forms.rs) also validate color, time server and weather drafts and supply the timeout choices and confirmations. Settings also keeps a selected Browser action when it is still visible and chooses its replacement when the engine status changes.

**Default apps** shows one searchable row per extension. [Association rules](associations.rs) normalize the extension, label each handler and offer only apps supported by every selected extension. Music and Video Player each accept their own set of media extensions. The host resolves the current opener with Explorer, validates custom command syntax and stores each choice independently. **System → Open configuration file** edits the active TOML in Editor and reports the location of invalid edits before saving.

[System time](system_time.rs) selects inspection or editing based on the system’s available actions. The summary shows configured sources. Only the server form adds the service restart hint. Changing a server or automatic synchronization preserves the service identity and configuration version supplied by the host.

Shell uses the Settings form, time and update rules directly. Settings decides which settings can be edited and which values and revisions are accepted.

Browser actions use a settings snapshot. The search engine picker and its settings row share one localized label. Changes carry explicit values. Each confirmation can be accepted only once, and Settings rechecks engine availability before sending a request. A closed browser can still change ordinary preferences without launching Chromium.

The Debug group on Reset exposes the **Show Example App** switch. It uses the global settings permission and saves `launcher.show_example` independently of the two reset confirmations. The default is off.

Switches supply a checked state for the shared `[x]` and `[ ]` controls. A pending or unavailable system setting retains its status text until the system reports a value.

The [update page](update.rs) supplies the history and tracks the selected SHA. The UI Kit handles navigation and scrolling. Settings validates the SHA against the latest check, compares versions and handles confirmation, progress, failures and cancellation. It keeps the latest 200 lines of output and waits for an explicit completion event before displaying 100%.

Run `cargo test --locked -p shell --lib components::settings::` without a Shell process.

[Keyboard help](help.rs) covers navigating settings, selecting multiple extensions, editing numbers and reviewing updates. The bindings cover field activation, value changes and checking for updates. Text entry remains local to the active field.

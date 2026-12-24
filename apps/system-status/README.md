# app-system-status

System Status uses the [Tundra SDK](../../crates/sdk/README.md) to choose dashboard and detail pages, track metric history and control refresh and save requests. The [draft](src/layout.rs) stores one baseline and both editable layouts. The app applies logical changes to this draft. Its size menu and keyboard shortcut use one ordered list of choices. During a drag the UI previews the resulting layout without touching the draft. On release the app checks that the draft still matches the layout on which the placement was based. If a save finishes after another edit, the submitted layout becomes the new baseline and the newer edits stay open. The same picker rules mark duplicates and unavailable sensors for both keyboard and pointer input. The SDK [dashboard layout](../../crates/sdk/src/dashboard/layout.rs) tracks wide and narrow placements using the same metric IDs as profile storage. The host saves the layout against the profile revision captured at the start of editing.

[Metrics](src/metrics.rs) computes memory and storage usage, selects the hottest valid sensor, and formats durations, sample ages, network rates and storage totals. Process rankings take the first 20 entries per sample, prefer CPU readings for duplicate PIDs and use the PID to break ties. The dashboard and the [copied report](src/report.rs) count the same checks. Without permission to see details, the report uses a summary based on check category and status.

The background monitor retains the last minute of samples, suppresses duplicate warnings and withdraws notifications when storage or connectivity recovers. It can run while the dashboard window is closed. Window drafts are separate from this monitor.

[Diagnostics](src/diagnostics.rs) ranks health checks for the copied report and chooses which offered repairs to preview. It schedules directories before theme files and leaves storage repairs until last. Repeated scan requests queue one follow-up scan. Cancelling a repair or requiring a restart clears that request. The App counts repair outcomes and backups, and gives restart warnings priority over failures and cancellations. The host rechecks permissions and passes the original actions to the service only after confirmation.

The host registers System Status layout, metric, diagnostics and report rules through the SDK. The host supplies current readings and authorized repair options. System Status supplies the labels, rankings and repair decisions, including the confirmation text when discarding dashboard edits.

Run `cargo test --locked -p app-system-status` to exercise sampling, alerts, diagnostics navigation, draft cancellation, concurrent writes and both languages without a renderer.

[Keyboard help](src/help.rs) covers using the dashboard, arranging cards and inspecting details. The host uses the dashboard bindings for refresh, editing, resizing, saving and cancelling.

The UI Kit calculates card focus, logical drag coordinates and the visible page of detail rows. Layout edits still target a metric and a saved profile.

# app-system-status

System Status uses the [Tundra SDK](../../crates/sdk/README.md) to choose dashboard and detail pages, track metric history and control refresh and save requests. Selecting metrics belongs to the application. The dashboard template places and sizes them for the current window. The host saves the layout against the profile revision captured at the start of editing.

[Metrics](src/metrics.rs) computes memory and storage usage, selects the hottest valid sensor, and formats durations and sample ages. Process rankings take the first 20 entries per sample, prefer CPU readings for duplicate PIDs and use the PID to break ties. Diagnostics uses the same check counts for the dashboard and the copied report.

The background monitor retains the last minute of samples, suppresses duplicate warnings and withdraws notifications when storage or connectivity recovers. It can run while the dashboard window is closed. Window drafts are separate from this monitor.

[Diagnostics](src/diagnostics.rs) ranks health checks for the copied report and chooses which offered repairs to preview. It schedules directories before theme files and leaves storage repairs until last. The host rechecks permissions and passes the original actions to the service only after confirmation.

Run `cargo test --locked -p app-system-status` to exercise sampling, alerts, diagnostics navigation, draft cancellation, concurrent writes and both languages without a renderer.

[Keyboard help](src/help.rs) covers using the dashboard, arranging cards and inspecting details. The host uses the dashboard bindings for refresh, editing, resizing, saving and cancelling.

# diagnostic-service

Supervised tasks collect system and storage checks, validate language resources and execute authorized repairs. [System Status](../../apps/system-status/README.md) chooses which repairs to propose. [Logs](../../apps/logs/README.md) owns the view filters and live updates.

The [log reader](src/runtime_logs.rs) checks source visibility before querying or exporting a report. Runtime logs merge failure reports that the user is authorized to access at the highest severity, `Critical`, sort them by time, and respect report access restrictions. A read-only Editor window can use the original selection and filters to refresh a log snapshot.

Run `cargo test --locked -p diagnostic-service`.

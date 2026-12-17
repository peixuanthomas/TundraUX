# app-tasks

Task output uses byte offsets reported by the history service. The app selects the next or previous range and disables movement at either end. Returning to a task routes to its live owner when available.

Run `cargo test --locked -p app-tasks` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) uses the shared management list and window shortcuts.

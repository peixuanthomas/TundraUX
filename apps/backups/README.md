# app-backups

The history and cleanup preview have distinct actions. Filters and sorting return to the service for a fresh page. The service checks the preview before deleting anything.

The App supplies the default 50-record page size, the source choices and the date range. The host resolves local day boundaries. Reversed or invalid dates keep the current form open. A valid filter drops old paging tokens and returns to history. A single detail result replaces the matching row in the existing list.

Run `cargo test --locked -p app-backups` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) uses the shared management list and window shortcuts.

# app-tasks

Task output uses byte offsets reported by the history service. The app selects the next or previous range and disables movement at either end. Returning to a task routes to its live owner when available.

State filters use stable values in both languages. Applying a filter requests the latest records and clears the previous page token. The App declares the output window size, the cleanup confirmation and how to reopen a source after its original window closes. The host checks live window ownership and reads the appropriate history store.

Run `cargo test --locked -p app-tasks` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) uses the shared management list and window shortcuts.

# app-users

Account and group lists expose different detail commands. Editing a display name leaves the account ID unchanged. Destructive account changes stay in the full action menu. Credential input stays with the host.

Only the chosen account or group scope can change the view. Other native action values stay out of the new query.

Run `cargo test --locked -p app-users` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) uses the shared management list and window shortcuts.

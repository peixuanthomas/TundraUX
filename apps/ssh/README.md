# app-ssh

Choose a system account, inspect SSH, edit a reviewed configuration and request key changes. Connection checks, confirmation and rollback use the service that owns the pending change.

The account selector passes only the selected username to the next SSH query. The service supplies eligible accounts and rechecks access.

Run `cargo test --locked -p app-ssh` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) uses the shared management list and window shortcuts.

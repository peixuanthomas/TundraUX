# app-ssh

Choose a system account, inspect SSH, edit a reviewed configuration and request key changes. Connection checks, confirmation and rollback use the service that owns the pending change.

The account selector passes only the selected username to the next SSH query. The service supplies eligible accounts and rechecks access.

To keep an SSH configuration change, open this app from the new SSH connection and select **Confirm new SSH connection**. Enter the transaction ID shown in the original operation's output. The same ID enables checking the transaction or requesting restoration of the prior settings.

Run `cargo test --locked -p app-ssh` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) uses the shared management list and window shortcuts.

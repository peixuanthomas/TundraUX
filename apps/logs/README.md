# app-logs

Logs uses the [Tundra SDK](../../crates/sdk/README.md) to keep the query, records, source form, module choices and unread count local to each window. It validates exact service names, boot and invocation IDs and absolute file paths. A record ID selects the related incident even when the list has been sorted.

The host queries the log service using the current identity, binds records to the list, and opens the requested report in the read-only editor. Scrolling pauses following. Resuming clears the unread counter and asks the list to show the latest events.

Run `cargo test --locked -p app-logs` to exercise filters, following, report requests and both languages without a renderer.

[Keyboard help](src/help.rs) covers browsing and filtering records. The host reads the same declarations to open reports, follow events, change filters and refresh the list.

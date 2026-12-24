# app-logs

Logs uses the [Tundra SDK](../../crates/sdk/README.md) to keep the query, records, source form, module choices and unread count local to each window. [Filter values](src/query.rs) come from a source form or a service link. Logs resolves both process and service links to a unit and scope, preserving the boot, invocation and start time. Links default to the current boot. Logs validates exact service names, boot and invocation IDs and absolute file paths. A record ID selects the related incident even when the list has been sorted.

[Live refresh](src/live.rs) chooses the polling interval, compares file identities and lengths, replaces a changed last line, counts new events and keeps up to 1,000 recent entries. The application receives IDs and timestamps through the SDK and returns the order to show. The service retains the authorized log payloads. UI restores the selected and first visible records by ID when paused.

The level filter and rows share labels. Logs names each event phase. The UI receives the translated phase and formats the details using authorized fields from the host. Logs supplies a severity rank from Trace to Critical in every language. The host binds this rank to the level column. Following uses the app's timestamp comparison to restore newest-first order and keeps the order of events with equal timestamps.

[Refresh feedback](src/feedback.rs) translates source notices, reports writer failures and suppresses repeated background alerts.

The host queries the log service using the current identity, binds records to the list, and opens the requested report in the read-only editor. Scrolling pauses following. Resuming clears the unread counter and asks the list to show the latest events.

Run `cargo test --locked -p app-logs` to exercise filters, following, report requests and both languages without a renderer.

[Keyboard help](src/help.rs) covers browsing and filtering records. The host reads the same declarations to open reports, follow events, change filters and refresh the list.

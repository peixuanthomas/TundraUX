# session-core

Hosts use [page instance IDs](src/pages.rs) to keep separate state for each open window. [Notifications](src/notification.rs) track timed toasts, keyed alerts, modal priority and replies. Time is supplied by the caller so expiry can be tested without sleeping.

The [Shell](../shell/src/host_state/mod.rs) owns the authenticated session, configuration, process actions and service handles. This crate has no knowledge of application types, operating system services or rendering.

Run `cargo test --locked -p session-core`.

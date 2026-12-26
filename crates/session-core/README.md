# session-core

Hosts use [page instance IDs](src/pages.rs) to keep separate state for each open window. [Notifications](src/notification.rs) track timed toasts, keyed alerts, modal priority and replies. Time is supplied by the caller so expiry can be tested without sleeping.

An unused template holds only the page index and a lazy fallback pointer. Each real page has a single owner, and selecting a page for a background reply leaves the other pages in place.

Embedded pages can reserve report IDs from their host's notification center. Each report in the window then has a unique dismissal target, including reports that arrive while a picker covers the original page.

The [Shell](../shell/src/host_state/mod.rs) owns the authenticated session, configuration, process actions and service handles. This crate has no knowledge of application types, operating system services or rendering.

Run `cargo test --locked -p session-core`.

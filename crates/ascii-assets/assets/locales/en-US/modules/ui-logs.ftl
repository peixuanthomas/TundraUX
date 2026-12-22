# UI logs messages.

ui-logs-ux-log = UX log
ui-logs-linux-log = Linux log
ui-logs-refresh = R/F5 Refresh
ui-logs-open = Enter/O Open
ui-logs-pause-scroll = P Pause scrolling
ui-logs-back-latest = P Latest ({ $count } new)
ui-logs-more = F10 More actions
ui-logs-source-filters = F Service, boot or file
ui-logs-r-refresh = R/F5 Refresh
ui-logs-o-open = Enter/O Open
ui-logs-l-level = L Level
ui-logs-m-module = M Module
ui-logs-t-time = T Time
ui-logs-linux-log-is-unavailable-on-windows-and-macos-ux-log-remains-available = On Windows and macOS, only UX logs are available.
ui-logs-linux-log-requires-administrator-access-and-operating-system-log-permissions = Linux log requires administrator access and operating system log permissions.
ui-logs-sign-in-to-view-your-ux-log-guest-access-is-disabled = Sign in to view your UX log. Guest access is disabled.
ui-logs-logs = Logs
ui-logs-loading-logs = Loading logs...
ui-logs-linux-events = Linux events
ui-logs-loading-events = Loading events...
ui-logs-no-events-match-the-current-query = No events match these filters

ui-logs-event-detail = Time: { $time }
    Level: { $level }
    Event: { $event }
    Operation: { $operation }
    { $detail }{ $incident }

ui-logs-incident-link = { "\u000A" }Incident: { $id }
ui-logs-operation-id = Operation ID: { $id }
ui-logs-event-fields = Run: { $run }
    { $operation_id }
    Task: { $task }
    Phase: { $phase }
    Code: { $code } / OS { $os_code }
    Reason chain: { $reasons }
    Source: { $source }
    Target: { $target }
    Count: { $count } / retries { $retries }{ $note }
ui-logs-time-note = { "\u000A" }Time note: { $note }

ui-logs-clear-filters = C Clear filters
ui-logs-show-incident = I Open incident report
ui-logs-show-events = E Related events
ui-logs-open-folder = G Open folder
ui-logs-level-filter = L Level: { $level }
ui-logs-level-or-higher = { $level } and above
ui-logs-level-trace = Trace
ui-logs-level-debug = Debug
ui-logs-level-info = Info
ui-logs-level-warning = Warning
ui-logs-level-error = Error
ui-logs-level-critical = Critical

ui-logs-expert = F3 Expert tools

ui-logs-unit = Service (.service; blank for all)
ui-logs-scope = Service scope
ui-logs-boot = Boot (0, -1 or boot ID; blank for all)
ui-logs-invocation = Service invocation ID (optional)
ui-logs-file = Absolute log file path (optional)
ui-logs-file-absolute = Relative file path. Enter an absolute path.
ui-logs-invalid-service = Invalid service. Enter an exact .service name.
ui-logs-invalid-boot = Invalid boot. Enter 0, -1 or a 32-character boot ID.
ui-logs-invalid-invocation = Invalid invocation. Enter the 32-character service invocation ID.
ui-logs-filter-summary = Module: { $module } | Time: { $time } | { $context }

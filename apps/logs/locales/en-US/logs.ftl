app-logs-name = Logs
app-logs-description = Inspect application and system logs
app-logs-file-absolute = Relative file path. Enter an absolute path.
app-logs-invalid-service = Invalid service. Enter an exact .service name.
app-logs-invalid-boot = Invalid boot. Enter 0, -1 or a 32-character boot ID.
app-logs-invalid-invocation = Invalid invocation. Enter the 32-character service invocation ID.
app-logs-level-or-higher = { $level } and above
app-logs-filter-summary = Module: { $module } | Time: { $time } | { $context }
app-logs-level-trace = Trace
app-logs-level-debug = Debug
app-logs-level-info = Info
app-logs-level-warning = Warning
app-logs-level-error = Error
app-logs-level-critical = Critical
app-logs-phase-started = Started
app-logs-phase-succeeded = Succeeded
app-logs-phase-failed = Failed
app-logs-phase-retry = Retry
app-logs-phase-degraded = Degraded
app-logs-phase-recovered = Recovered
app-logs-phase-cancelled = Cancelled
app-logs-phase-repeated = Repeated
app-logs-phase-incident = Incident
app-logs-phase-observed = Observed
app-logs-all = All
app-logs-1-hour = 1 hour
app-logs-24-hours = 24 hours
app-logs-7-days = 7 days
app-logs-incident-id = Incident: { $id }
app-logs-clear-filters = C clear filters
app-logs-source-filters = F Service, boot or file
app-logs-unit = Service (.service; blank for all)
app-logs-boot = Boot (0, -1 or boot ID; blank for all)
app-logs-invocation = Service invocation ID (optional)
app-logs-scope = Service scope
app-logs-file = Absolute log file path (optional)
app-logs-boot-id = boot={ $id }
app-logs-service = { $scope }: { $unit } · boot={ $boot }{ $run }
app-logs-run = { " " }· run={ $id }

app-logs-help-title = { app-logs-name }
app-logs-help-list = Browse logs
app-logs-help-select = Select a log entry
app-logs-help-open = Open the filtered logs in the editor
app-logs-help-follow = Pause or resume following new entries
app-logs-help-source = Switch between TundraUX and Linux logs and reset the filters
app-logs-help-refresh = Refresh logs
app-logs-help-folder = Open the TundraUX log folder in File Explorer
app-logs-help-more = Open the actions menu
app-logs-help-filters = Filter logs
app-logs-help-filter = Open the filters
app-logs-help-level = Change the minimum log level
app-logs-help-module = Cycle through modules
app-logs-help-time = Change the time range
app-logs-help-clear = Clear the filters
app-logs-help-expert = Show or hide expert options
app-logs-help-incident = Open the related incident
app-logs-help-events = Show related events

app-logs-file-replaced = File rotated or truncated. Following the current file.
app-logs-buffer-limited = Earlier entries no longer fit in the log view. Narrow your search to see them.

app-logs-state-ready = Ready
app-logs-state-partial = Some logs are unavailable. Check the details.
app-logs-state-permission = Log access denied. Check the system permissions.
app-logs-state-unavailable = Logs unavailable. Check the source and refresh.
app-logs-state-unsupported = Source unsupported. Choose another log source.
app-logs-state-cancelled = Query canceled. Refresh to run it again.
app-logs-file-missing = File missing. Check the path or wait for rotation.
app-logs-file-denied = File access denied. Check the file permissions.
app-logs-file-unreadable = File could not be read. Check it and refresh.
app-logs-file-tail = Showing the end of the file.
app-logs-file-unparsed = File event time and level are unknown. Clear event filters.
app-logs-journal-denied = Journal access denied. Check system log permissions.

app-logs-writer-health = { $notice } | Writer: { $dropped } dropped, { $failures } failures{ $error }

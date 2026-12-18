
shell-command-line-close-title = Close Command Line?
shell-command-line-close-message = Closing stops this terminal and every process it started, then takes you back.
shell-command-line-close-continue = Continue using
shell-command-line-close-confirm = Terminate and return
shell-command-line-close-failed = Could not terminate Command Line: { $reason }
shell-command-line-suggestions = Suggestions
shell-command-line-accept = { $suffix } (Press Tab to accept)
shell-command-line-did-you-mean = Did you mean
shell-command-line-cycle-more = { " | ... (Right to cycle)" }
shell-command-line-startup-hint = /help: UX help · exit: leave
shell-command-line-shell-missing = Could not find { $program }. Make it available on PATH and restart TundraUX, or select another shell in Settings.
shell-lifecycle-help = Current TundraUX session:
    /shutdown [--delay SECONDS]  Close TundraUX
    /reboot [--delay SECONDS] [launch options]  Restart TundraUX
    Use /shutdown --help or /reboot --help for details.
shell-lifecycle-shutdown-help = Usage: /shutdown [--delay SECONDS]
    Close the current TundraUX session. The delay is in whole seconds and defaults to 0. Close Command Line during the wait to cancel.
shell-lifecycle-reboot-help = Usage: /reboot [--delay SECONDS] [--user NAME] [--config FILE] [--set FIELD=VALUE]...
    Restart the current TundraUX session. The delay is in whole seconds and defaults to 0. Close Command Line during the wait to cancel.
    Without launch options, reuse the current options. Supplying launch options replaces them for the next run. Use /reboot -- to start with default options.
shell-lifecycle-invalid-delay = --delay requires a whole number of seconds from 0 to 4294967295.
shell-lifecycle-duplicate-delay = Specify --delay only once.
shell-lifecycle-unexpected-argument = Unexpected argument for /{ $command }. Use /{ $command } --help for its options.
shell-lifecycle-unavailable = The current Command Line is not connected to a TundraUX session.
shell-lifecycle-request-failed = Could not request the TundraUX session change. { $reason }
shell-lifecycle-shutdown-delayed = Closing TundraUX in { $seconds } seconds. Close Command Line to cancel.
shell-lifecycle-reboot-delayed = Restarting TundraUX in { $seconds } seconds. Close Command Line to cancel.

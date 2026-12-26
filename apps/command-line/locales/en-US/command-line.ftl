app-command-line-name = Command Line
app-command-line-description = TundraUX CLI and operating-system commands
app-command-line-wait-for-enter = Process exited with code { $code }. Press Enter to return.
app-command-line-close-title = Close Command Line?
app-command-line-close-message = Closing stops this terminal and every process it started, then takes you back.
app-command-line-close-program-title = Close terminal application?
app-command-line-close-program-message = Terminate { $program } and its child processes, then return?
app-command-line-cancel = Continue using
app-command-line-terminate = Terminate and return

app-command-line-help-title = { app-command-line-name }
app-command-line-help-actions = Page actions
app-command-line-help-close = Close the command line window
app-command-line-help-interrupt = Interrupt the built-in command line's current command when no text is selected
app-command-line-help-terminal-native = F1 and Esc go to the program in the terminal

app-command-line-lifecycle-help = Current TundraUX session:
    /open <appname>  Open an app in a new window
    /shutdown [--delay SECONDS]  Close TundraUX
    /reboot [--delay SECONDS] [launch options]  Restart TundraUX
    Add --help to a command for details.
app-command-line-open-help = Usage: /open <appname>
    Enter an app ID or the full name shown in the split window list. Examples include /open editor and /open "Command Line".
    If Browser or Music is already open, switch to its window.
app-command-line-open-unknown = No available app matches this name. Check the split window list.
app-command-line-open-ambiguous = Several apps have this name. Enter an app ID or rename a shortcut in Launcher.
app-command-line-shutdown-help = Usage: /shutdown [--delay SECONDS]
    Close the current TundraUX session. The delay is in whole seconds and defaults to 0. Close Command Line during the wait to cancel.
app-command-line-reboot-help = Usage: /reboot [--delay SECONDS] [--user NAME] [--config FILE] [--set FIELD=VALUE]...
    Restart the current TundraUX session. The delay is in whole seconds and defaults to 0. Close Command Line during the wait to cancel.
    Without launch options, reuse the current options. Supplying launch options replaces them for the next run. Use /reboot -- to start with default options.
app-command-line-invalid-delay = --delay requires a whole number of seconds from 0 to 4294967295.
app-command-line-duplicate-delay = Specify --delay only once.
app-command-line-unexpected-argument = Unexpected argument for /{ $command }. Use /{ $command } --help for its options.
app-command-line-shutdown-delayed = Closing TundraUX in { $seconds } seconds. Close Command Line to cancel.
app-command-line-reboot-delayed = Restarting TundraUX in { $seconds } seconds. Close Command Line to cancel.
app-command-line-missing-value = Missing value for { $flag }.

startup-time-sync-fallback = { $reason }. Using the last synchronized time, or the system clock if none is available. Retry in Settings → Date & Time.
startup-update-error-explanation = { $details }
startup-account-source = Account source
startup-check-pass = PASS
startup-check-warning = WARN
startup-check-fail = FAIL
startup-diagnostics-status-explanation = PASS: passed; WARN: limited or optional feature; FAIL: a required check failed. Unavailable means this feature or data source cannot be used in the current environment.
startup-temperature-unavailable = Temperature unavailable: no sensors detected
startup-battery-unavailable = Battery unavailable: no battery detected
launch-missing-value = Missing value for { $flag }.
launch-invalid-flag = Repeated launch option { $flag }.
launch-invalid-user = The user name cannot contain control characters.
launch-setting-syntax = Use --set field=value.
launch-unknown-setting = Unknown configuration field { $field }.
launch-invalid-setting = Invalid value for configuration field { $field }.
launch-invalid-file-command = Check the program name and quotes in { $field }. You can use { $slot } once as a separate argument. Avoid control characters.
launch-config-too-large = The configuration file exceeds the limit of { $limit } bytes.
launch-config-parse-error = TOML error at line { $line }, column { $column }. { $reason }
launch-config-schema-error = The file specifies schema_version { $found }. The supported version is { $supported }.
launch-linux-only = { $field } is available on Linux only.
launch-locked = Set by launch options
launch-locked-setting = The launch option --set locks { $field }. Leave its saved value unchanged.
cli-startup-summary = Without a command the guardian starts the desktop, shared services and one AppHost per window.
    Shell handles terminal input and combines the windows. Services manage shared settings and state.
launch-shell-help = Usage: tundra-shell [OPTIONS]
    { cli-startup-summary }
    --user <name>        Select independent user data (default: current system account)
    --config <file>      Read an existing TOML configuration
    --set <field>=<value>  Lock a setting for this run. Repeat for more settings.
    -h, --help  Show help    -V, --version  Show version
startup-cli-help = TundraUX CLI
    Usage: tundra-shell <command> [options]    Place launch options before the command.
    config      View or change settings
    launcher    Manage application shortcuts
    logs        Read or export logs
    doctor      Check the runtime environment
    ui          Control a running desktop
    watchdog    Inspect or force-stop managed processes
    debug       Diagnostics and previews
    cls         Clear the terminal
    reset       Immediately erase saved TundraUX data
    repl        Open the interactive command line
    help [command ...]  Show help for a group or subcommand
    Use <command> --help for subcommands and options.
startup-cli-debug-help = Usage: { $command } <command>
    { cli-startup-summary }
    { "  " }ui-test  { ui-test-summary }
    { "  " }rolltext [--color COLOR] <string>  Roll text in the theme accent or a chosen color
    { "  " }rainbowtext <string>  Cycle text colors until you press a key
    { "  " }screen-keyboard  Try an English QWERTY keyboard with temporary text
    { "  " }clear-logs <all|TYPE|--type TYPE|--file PATH> [--yes]  Preview or clear runtime, incidents, snapshots, or legacy logs
    { "  " }asset   Print test assets or their original source files
    { "  " }paths   Print configured and resolved app paths
    { "  " }test-frost  Play only the startup frost banner animation
    { "  " }test-watchdog-error    Write an intentional error report
    { "  " }test-watchdog-critical Write an intentional critical error report
    { "  " }test-watchdog-panic    Trigger a real panic; the current session is discarded
startup-cli-config-help = Usage: { $command } <get|set|reset|options> [field] [value]
    { $command } get [field]         Read one field or all settings
    { $command } set <field> <value> Save a setting. Omit the value to see choices.
    { $command } reset <field>       Restore one default
    { $command } options [field]     List field names and values
    Example: { $command } set animation-speed 125
    address sets the time zone. weather-location changes only the weather location.
startup-cli-doctor-help = Usage: { $command }
    Check terminal, permissions, paths, storage and assets.
    Storage checks may create or recover application files. Exit: 0 passed, 1 failed.
startup-cli-repl-help = Usage: { $command }
    Enter a blank line, / or /help to see the TundraUX commands.
    Try /config set motion to see choices. Press Tab to accept the gray suggestion.
    exit   Exit (or EOF)
startup-cli-launcher-help = Usage: { $command } <list|pin|unpin>
    { $command } list          List saved shortcuts
    { $command } pin <path>    Save an executable shortcut
    { $command } unpin <id>    Remove a shortcut and keep the file
startup-cli-screen-keyboard-help = Usage: { $command }
    Keyboard and AA input preview in an external interactive terminal.
    Tab/arrow keys select; Enter/Space activate; Esc exits.
startup-brand-doctor = TundraUX doctor
startup-brand-storage-reset = TundraUX storage reset
startup-brand-config-saved = Saved. Restart TundraUX to apply settings to an already running UI.
startup-brand-launcher-restart = Restart TundraUX to refresh an already running Launcher.
startup-brand-reset-requested = TundraUX reset requested; returning control to Launcher.
startup-brand-reset-help = Usage: { $command }
    Erase saved TundraUX configuration and state, then create defaults. The external command runs immediately. In the interactive command line, type RESET to confirm.
    First use debug paths and back up the displayed config/state directories. To reset one setting, use config reset <field>.
startup-brand-reset-cancelled = Reset cancelled.
startup-brand-reset-prompt = Type RESET to erase TundraUX data, or press Enter to cancel:{ " " }
startup-brand-smoke = TundraUX shell - Phase 0 smoke
startup-brand-shell = TundraUX Shell
startup-brand-macos-trash = TundraUX Explorer needs access to the system Trash. Enable TundraUX in System Settings > Privacy & Security > Full Disk Access, then quit and reopen the application.
startup-brand-macos-access-title = TundraUX needs Full Disk Access
startup-brand-macos-access-message = Explorer needs Full Disk Access to list, restore, and empty the macOS Trash. Add and enable TundraUX in System Settings, then quit and reopen the application.

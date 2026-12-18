cli-interactive-help = TundraUX commands
    Enter a system command directly. Start a TundraUX command with / and use exit to leave.
    /config      View or change settings         /launcher    Manage shortcuts
    /logs        Read or export logs             /doctor      Check the environment
    /ui          Control a running desktop       /watchdog    Inspect or stop processes
    /debug       Diagnostics and previews        /cls         Clear the terminal
    /reset       Erase saved data after confirmation
    /help [command ...]   Try /config, /config set, then /config set motion.
    Use Right to cycle through suggestions and Tab to accept the gray text.
cli-help = Usage: { $command } [command ...]
    Add a group or subcommand to see its arguments. You can also append --help or -h.
cli-config-get = Usage: { $command } [field]
    Omit the field to print all settings. Use { $prefix }config options to list field names.
cli-config-set = Usage: { $command } <field> <value>
    Supply just a field to see its accepted values. Use { $prefix }config options for a complete list.
    { $command } motion reduced
    { $command } animation-speed 125
    Quote TOML arrays and tables as one argument. Restart a running desktop to apply changes.
cli-config-value = Usage: { $command } <value>
    Accepted values: { $values }
cli-config-reset = Usage: { $command } <field>
    Restore one field to its default. Use { $prefix }config options to list field names.
cli-config-options = Usage: { $command } [field]
    List field types and choices, or specify a field such as language or timezone.
cli-value-language = installed language code, e.g. en-US or zh-CN. See { $prefix }config options language.
cli-value-timezone = time zone ID or city name, e.g. Asia/Shanghai. See { $prefix }config options timezone.
cli-value-weather = English address (up to 120 characters) or auto to follow the time zone
cli-value-speed = { $choices } (percent, default 100)
cli-value-update = { $choices } (Linux only)
cli-value-read-only = Read-only. Choose a color scheme in Appearance settings.
cli-launcher-list = Usage: { $command }
    Show saved shortcut IDs, paths and availability.
cli-launcher-pin = Usage: { $command } <path>
    Save an executable shortcut. Quote paths that contain spaces. Symbolic links are unsupported.
cli-launcher-unpin = Usage: { $command } <id>
    Use the ID from { $prefix }launcher list. Removing the shortcut keeps the application file.
cli-logs = Usage: { $command } <query|follow|incidents|export> [options]
    { $command } query                     Read recent events
    { $command } follow                    Stream events until Ctrl+C
    { $command } incidents                 Show incident reports
    { $command } export --output DIR       Create a private diagnostic package in a new directory
    Append --help to a subcommand to see its filters.
    Exit codes: 0 complete, 1 failed or incomplete, 2 invalid argument, 3 access denied, 4 unsupported, 130 cancelled.
cli-logs-query = Usage: { $command } [filters] [--format text|jsonl] [--json]
    Show recent events. Use --json for JSON Lines.
cli-logs-follow = Usage: { $command } [filters] [--format text|jsonl] [--json]
    Stream new records, including file rotations. Press Ctrl+C to stop.
cli-logs-incidents = Usage: { $command } [--incident-id ID] [--limit N] [--format text|jsonl] [--json]
    Read TundraUX incident reports. Only the ux source is available.
cli-logs-export = Usage: { $command } --output NEW_DIRECTORY [filters]
    Create a private diagnostic package. The destination must not already exist.
cli-log-filters = --source ux|linux    Default ux. The system journal requires Linux.
    --since RFC3339  --until RFC3339  --limit 1..10000 (default 200)
    --level trace|debug|info|warning|error|critical  --module NAME
    --run-id ID  --operation-id ID  --task-id ID  --incident-id ID
    --unit NAME.service  --scope system|user
    --boot -10000..0|BOOT_ID  --invocation ID  Both IDs use 32 hexadecimal digits.
    --file ABSOLUTE_PATH  Read a file without journal or correlation filters.
    --yes --non-interactive  Confirm startup for a Linux script.
cli-watchdog-list = Usage: { $command }
    List managed runs and workers as JSON. Copy the run ID and application session number for kill.
cli-watchdog-kill = Usage: { $command } --run RUN_ID (--session NUMBER | --shell)
    Use the 32-digit hexadecimal run ID from { $prefix }watchdog list. Choose exactly one target.
    Force termination can lose unsaved work. --shell stops all applications and services in the run.
cli-ui-common = Options: --session ID  --snapshot NUMBER  --timeout MS (default 5000)
    Choose a session if several are running. Refresh the snapshot after manual input.
cli-ui-sessions = Usage: { $command }
    List sessions with Shell UI commands enabled. No options are accepted.
cli-ui-snapshot = Usage: { $command } [options]
    Read the screen, control IDs and snapshot number as JSON.
cli-ui-wake = Usage: { $command } [options]
    Close idle weather and return a new snapshot.
cli-ui-click = Usage: { $command } (--id ID | --x COL --y ROW) [options]
    --button left|right|middle (default left)  --double  Coordinates start at (0,0).
cli-ui-move = Usage: { $command } (--id ID | --x COL --y ROW) [options]
    Move the pointer to a control or a cell. Coordinates start at (0,0).
cli-ui-drag = Usage: { $command } (--from-id ID | --from-x COL --from-y ROW)
    (--to-id ID | --to-x COL --to-y ROW) [options]
    --duration 16..10000 (default 300 ms)  --button left|right|middle
cli-ui-scroll = Usage: { $command } (--id ID | --x COL --y ROW) --direction up|down|left|right [options]
    --count 1..1000 (default 1)
cli-ui-key = Usage: { $command } KEY [--modifiers LIST] [--phase press|repeat|release] [options]
    Use a character, F1..F24 or a key name such as enter. Separate modifiers with commas.
    Modifiers: ctrl, alt, shift, super, hyper, meta
cli-ui-text = Usage: { $command } [options] (TEXT | --stdin)
    Send text to the focused control. Place -- before text that starts with a dash.
cli-ui-wait = Usage: { $command } --id ID [--state present|absent|actionable] [options]
    Wait for the control to reach the requested state. The default is actionable.
cli-ui-run = Usage: { $command } SCRIPT.py [--session ID] [-- ARGS...]
    Run a Python 3.7+ script with tundra_ui. Arguments after -- go to the script.
cli-asset = Usage: { $command } <name> [-a | --<item>]
    Show all items, use -a for the original file or select an item such as explorer_icons --folder.
    Available assets:
cli-clear-logs = Usage: { $command } <all|TYPE|--type TYPE|--file PATH> [--yes]
    Types: runtime, incidents, snapshots, legacy. PATH must be inside the configured logs directory.
    Preview matching files first. --yes permanently clears the selection, including active log contents.
    The system journal, exported bundles, configuration and watchdog state are preserved.
cli-ui-style = Usage: { $command } <1|2|3>
    F1–F3 switch styles. F4 toggles motion, F5 replays, Tab moves focus and Esc exits.
    These previews use sample data and keep your settings unchanged.
cli-paths = Usage: { $command }
    Show the configured paths for settings, data, state, logs, cache and temporary files.
cli-animation = Usage: { $command }
    Play the banner animation in the terminal without changing settings.
cli-aa-style = Usage: { $command }
    Preview an AutoAdmin warning without running an operation. Use C, R and F to switch stages.
    B toggles dimming. Tab or arrows select a button, Enter activates it and Esc exits.
cli-watchdog-test = Usage: { $command }
    Write an intentional diagnostic report and print its JSON and text paths.
cli-watchdog-panic = Usage: { $command }
    Trigger a real panic. In Command Line this discards the entire desktop session.
cli-cls = Usage: { $command }
    Clear the visible terminal and scrollback. Saved logs are kept.
cli-error = ERROR: { $reason }
cli-unknown-command = unknown command: { $name }
cli-unknown-debug = unknown debug command: { $name }
cli-unknown-config = unknown config command: { $name }
cli-unknown-subcommand = unknown subcommand: { $name }
cli-unknown-field = unsupported config field: { $name }
cli-unknown-option = unknown option
cli-extra-argument = unexpected argument
cli-missing-argument = missing argument: { $argument }
cli-missing-value = missing option value
cli-duplicate-option = duplicate option
cli-invalid-value = invalid value
cli-invalid-syntax = unfinished quote or escape
cli-conflict = conflicting arguments. { $reason }
cli-journal-source = Journal filters require --source linux.
cli-incident-source = Incident reports require --source ux.
cli-file-filters = --file cannot be combined with journal or correlation filters.
cli-date-order = --since must be earlier than or equal to --until.
cli-log-target = Choose just one log target.
cli-watchdog-target = Choose either --session or --shell.
cli-argument-number = Argument { $number }: { $reason }
cli-nested-repl = repl cannot be started from inside repl
cli-external-keyboard = screen keyboard requires an external terminal. Run tundra-shell debug screen-keyboard.
cli-system-command = This looks like a system command. Remove the '/' prefix: { $command }
cli-ux-command = This looks like a UX command. Prefix it with '/': /{ $command }
cli-root-usage = Usage: tundra-shell <command> [options]. Run tundra-shell help for a list.
cli-interactive-usage = Use /help for a list of commands.
cli-unknown-shortcut = Unknown shortcut ID. Choose an ID from { $prefix }launcher list.
cli-start-linux = System commands use your default shell. /help: UX help · help: shell help (if supported) · exit: leave.
cli-start-windows = System commands use cmd.exe. /help: UX help · help: cmd help · exit: leave.
cli-start-unix = System commands use /bin/sh. /help: UX help · exit to leave.
cli-unknown-asset = unknown asset { $name }
cli-ambiguous-asset = ambiguous asset name { $name }. Choose from { $matches }.
cli-unknown-item = asset { $asset } has no item { $item }. Available items: { $available }
cli-text-asset = asset { $asset } is a text file and does not support item selector --{ $item }

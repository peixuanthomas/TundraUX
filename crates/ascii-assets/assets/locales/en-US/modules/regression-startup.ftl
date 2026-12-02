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
launch-invalid-flag = Invalid or repeated launch option { $flag }.
launch-setting-syntax = Use --set field=value.
launch-unknown-setting = Unknown configuration field { $field }.
launch-invalid-setting = Invalid value for configuration field { $field }.
launch-linux-only = { $field } is available on Linux only.
launch-config-reset-overlap = Move the selected configuration outside the directories being reset first.
launch-locked = Set by launch options
launch-shell-help = Usage: tundra-shell [OPTIONS]
    Start the fullscreen UI. Omit --user to use the system account's existing data.
    -h, --help  Show help
    -V, --version  Show version
    --user <name>  Select independent user data
    --config <file>  Use an existing TOML configuration
    --set <field>=<value>  Fix a setting for this run; repeat for more settings
launch-cli-help = Use --user <name> and --config <file> before the command. List all fields with config options. Arrays and tables use TOML syntax.

startup-shell-ui-automation-help = UI automation (for agents):
    Agents can use tundra-cli ui to inspect and operate controls in a running Shell.
    Enable Settings > System > External CLI control (off by default).
    Or run tundra-cli config set automation.enabled true before starting Shell.
    From another terminal under the same OS user:
    { "  " }tundra-cli ui snapshot
    { "  " }tundra-cli ui click --id TARGET_ID
    { "  " }tundra-cli ui text "TEXT"
    Replace TARGET_ID with an ID from snapshot; text goes to the focused control.
    After user operations, run snapshot or wait again. Automatic updates do not invalidate the snapshot.
    Run tundra-cli ui wake to close idle weather.
    See tundra-cli ui --help for click, drag, scroll, key, text, and wait commands.
startup-cli-help = TundraUX CLI
    { cli-administration-root-usage }
    { "  " }config [get|set|reset|options]  Settings
    { "  " }doctor                        Check the runtime environment
    { "  " }launcher [list|pin|unpin]       Application shortcuts
    { "  " }services                      System services
    { "  " }processes                     Running processes
    { "  " }packages                      Installed packages, updates and sources
    { "  " }network                       Network connections
    { "  " }disks                         Disks and mount points
    { "  " }users                         Accounts and groups
    { "  " }firewall                      Ports and firewall rules
    { "  " }ssh                           SSH settings and keys
    { "  " }backups                       Configuration backups and restore
    { "  " }scheduled-tasks               Scheduled tasks
    { "  " }system-config                 System configuration files
    { "  " }operations                    Operation status and authorization
    { "  " }logs [query|incidents|export|follow]  Logs and diagnostics
    { "  " }ui [sessions|snapshot|wake|click|move|drag|scroll|key|text|wait|run]  Shell control
    { "  " }watchdog [list|kill]          List or force kill managed processes
    { "  " }debug <command>               Debug tools; see debug --help
    { "  " }cls                           Clear the terminal
    { "  " }reset                         Reset saved TundraUX data
    { "  " }repl                          Interactive command line
    { "  " }help [command ...]            Command help
    { "  " }-h, --help                    Help
    { "  " }-V, --version                 Version
    Use <command> --help for subcommands and options.
startup-cli-debug-help = Usage: tundra-cli debug <command>
    { "  " }ui-test  { ui-test-summary }
    { "  " }test-rainbow-text  { rainbow-text-summary }
    { "  " }screen-keyboard  Try an English QWERTY keyboard with temporary text
    { "  " }test-aa-style1  AA preview: dimmed page + centered caution frame
    { "  " }test-aa-style2  AA preview: dimmed page + wide hazard banner
    { "  " }test-aa-style3  AA preview: dimmed page + split AA authorization panel
    { "  " }clear-logs <all|TYPE|--file PATH> [--yes]  Preview or clear runtime, incidents, snapshots, or legacy logs
    { "  " }view-ui-style [1|2|3]  Compare interactive UI styles and animations
    { "  " }asset   Print test assets or their original source files
    { "  " }paths   Print configured and resolved app paths
    { "  " }explain Show CLI startup flow and kernel/UI boundaries
    { "  " }test-frost  Play only the startup frost banner animation
    { "  " }test-matrix Play only the first-run Matrix banner animation
    { "  " }test-watchdog-error    Write an intentional error report
    { "  " }test-watchdog-critical Write an intentional critical error report
    { "  " }test-watchdog-panic    Trigger a real panic; the current session is discarded
startup-cli-config-help = Usage: tundra-cli config [get [field] | set <field> <value> | reset <field> | options [field]]
    No arguments prints settings. reset restores only the named field. config options lists every configurable field.
    Fields and values:
    { "  " }automation.enabled true | false (default false; local Shell control)
    { "  " }border-shape       rounded | square
    { "  " }border-color       read-only legacy value
    { "  " }accent-color       read-only legacy value
    { "  " }icon-mode          ascii | image (image needs terminal graphics support)
    { "  " }motion             full | reduced
    { "  " }animation-speed    50..200 percent, in steps of 25; default 100
    { "  " }language           installed locale code; config options language lists choices
    { "  " }timezone / address timezone ID or city label; config options timezone lists choices
    { "  " }weather-location   English address in quotes (max 120 chars) | auto (follow timezone location)
    { "  " }update-mode        release | beta (Linux only; saves choice, does not start an update)
    address changes the timezone. weather-location changes only the weather location.
    Examples:
    { "  " }tundra-cli config set motion reduced
    { "  " }tundra-cli config set animation-speed 125
    { "  " }tundra-cli config set weather-location "Shanghai, China"
    { "  " }tundra-cli config reset weather-location
    { "  " }tundra-cli config get theme
    Changes use the current OS user's config. Restart a running TundraUX UI to apply them.
startup-cli-packages-help = list [--scope installed|search|updates]; search TEXT; source-add --name NAME --url URL [APT: --suite SUITE --components main --signed-by /key; DNF: --gpgkey URL]. sources add/enable/disable/remove are aliases. Source changes output drafts; --apply --expected-version saves. Script changes retain current config; --config-policy replace is APT-only. Arch install/upgrade always upgrades the full system.

startup-cli-doctor-help = Usage: tundra-cli doctor
    Check terminal, permissions, paths, storage and assets.
    Storage checks may create or recover application files. Exit: 0 passed, 1 failed.
startup-cli-explain-commands = { "  " }2. tundra-cli provides configuration, applications and logs; doctor checks the environment; debug contains test tools.
startup-cli-repl-help = Usage: tundra-cli repl
    /help  Commands
    exit   Exit (or EOF)
startup-cli-launcher-help = Usage: tundra-cli launcher [list | pin <path> | unpin <id>]
    list          List saved applications
    pin <path>    Save an executable shortcut
    unpin <id>    Remove a shortcut; keep the file
startup-cli-screen-keyboard-help = Usage: tundra-cli debug screen-keyboard
    Keyboard and AA input preview in an external interactive terminal.
    Tab/arrow keys select; Enter/Space activate; Esc exits.
startup-brand-doctor = TundraUX doctor
startup-brand-storage-reset = TundraUX storage reset
startup-brand-config-saved = Saved. Restart TundraUX to apply settings to an already running UI.
startup-brand-launcher-restart = Restart TundraUX to refresh an already running Launcher.
startup-brand-explain = TundraUX startup and boundary model
startup-brand-asset-help = TundraUX asset test command
startup-brand-reset-requested = TundraUX reset requested; returning control to Launcher.
startup-brand-reset-help = Erase saved TundraUX configuration and state, then create defaults. The external command runs immediately. In the interactive command line, type RESET to confirm.
    First use debug paths and back up the displayed config/state directories. To reset one setting, use config reset <field>.
startup-brand-reset-cancelled = Reset cancelled.
startup-brand-reset-prompt = Type RESET to erase TundraUX data, or press Enter to cancel:{ " " }
startup-brand-smoke = TundraUX shell - Phase 0 smoke
startup-brand-shell = TundraUX Shell
startup-brand-diagnostics = TundraUX Diagnostics
startup-brand-macos-trash = TundraUX Explorer needs access to the system Trash. Enable TundraUX in System Settings > Privacy & Security > Full Disk Access, then quit and reopen the application.
startup-brand-macos-access-title = TundraUX needs Full Disk Access
startup-brand-macos-access-message = Explorer needs Full Disk Access to list, restore, and empty the macOS Trash. Add and enable TundraUX in System Settings, then quit and reopen the application.

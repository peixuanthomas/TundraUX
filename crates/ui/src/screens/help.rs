use crate::{
    NotificationActionViewModel, NotificationLevel, NotificationTone, NotificationViewModel,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageHelpScreen {
    Home,
    Setup,
    Explorer,
    Launcher,
    CommandLine,
    Editor,
    Pdf,
    Video,
    Script,
    Settings,
    Logs,
    Management,
    Packages,
    Services,
    Processes,
    ScheduledTasks,
    Diagnostics,
    SystemStatus,
    Music,
    Browser,
    Clock,
}

impl PageHelpScreen {
    pub const ALL: [Self; 21] = [
        Self::Home,
        Self::Setup,
        Self::Explorer,
        Self::Launcher,
        Self::CommandLine,
        Self::Editor,
        Self::Pdf,
        Self::Video,
        Self::Script,
        Self::Settings,
        Self::Logs,
        Self::Management,
        Self::Packages,
        Self::Services,
        Self::Processes,
        Self::ScheduledTasks,
        Self::Diagnostics,
        Self::SystemStatus,
        Self::Music,
        Self::Browser,
        Self::Clock,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageHelpRow {
    pub keys: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageHelpSection {
    pub title: String,
    pub rows: Vec<PageHelpRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageHelpViewModel {
    pub title: String,
    pub sections: Vec<PageHelpSection>,
    pub close_label: String,
}

fn row(keys: &str, description: String) -> PageHelpRow {
    PageHelpRow {
        keys: keys.replace(
            "Ctrl/Cmd",
            if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Ctrl"
            },
        ),
        description,
    }
}

fn section(title: String, rows: Vec<PageHelpRow>) -> PageHelpSection {
    PageHelpSection { title, rows }
}

fn list_selection() -> PageHelpSection {
    section(
        i18n::tr!("ui-help-list-selection"),
        vec![
            row("Shift+Enter", i18n::tr!("ui-help-selection-toggle")),
            row(
                &i18n::tr!(if cfg!(target_os = "macos") {
                    "ui-help-key-cmd-click"
                } else {
                    "ui-help-key-ctrl-click"
                }),
                i18n::tr!("ui-help-selection-click"),
            ),
            row(
                &i18n::tr!("ui-help-key-shift-click"),
                i18n::tr!("ui-help-selection-range"),
            ),
            row("↑ / ↓", i18n::tr!("ui-help-selection-move")),
            row("Enter / Space", i18n::tr!("ui-help-select-mode-button")),
        ],
    )
}

fn management_list() -> PageHelpSection {
    section(
        i18n::tr!("ui-help-management-list"),
        vec![
            row("Tab / Shift+Tab", i18n::tr!("ui-help-management-focus")),
            row("Enter", i18n::tr!("ui-help-selection-actions")),
            row("F4", i18n::tr!("ui-help-management-details")),
            row("/", i18n::tr!("ui-help-management-search")),
            row("R / F5", i18n::tr!("ui-help-explorer-refresh")),
            row("Alt+← / Alt+→", i18n::tr!("ui-help-management-pages")),
        ],
    )
}

fn terminal_output() -> PageHelpSection {
    section(
        i18n::tr!("ui-help-terminal-output"),
        vec![
            row("Ctrl+C", i18n::tr!("ui-help-terminal-copy")),
            row("Ctrl+V", i18n::tr!("ui-help-terminal-paste")),
            row("Ctrl+\\", i18n::tr!("ui-help-terminal-interrupt")),
            row("Shift+F10", i18n::tr!("ui-help-terminal-menu")),
            row("", i18n::tr!("ui-help-terminal-drag")),
        ],
    )
}

fn editor_window() -> PageHelpSection {
    section(
        i18n::tr!("ui-workspace-title"),
        vec![
            row("", i18n::tr!("ui-help-workspace-native")),
            row("Ctrl+Q", i18n::tr!("ui-help-editor-close-window")),
        ],
    )
}

fn workspace_navigation() -> PageHelpSection {
    section(
        i18n::tr!("ui-help-window-prefix"),
        vec![
            row("w", i18n::tr!("ui-help-nav-windows")),
            row("n", i18n::tr!("ui-help-window-notifications")),
            row("b", i18n::tr!("ui-help-window-minimize")),
            row("v", i18n::tr!("ui-help-window-side")),
            row("s", i18n::tr!("ui-help-window-stack")),
            row("← ↓ ↑ →  /  h j k l", i18n::tr!("ui-help-workspace-focus")),
            row("o", i18n::tr!("ui-help-workspace-maximize")),
            row("q", i18n::tr!("ui-help-workspace-close")),
            row("Shift+X", i18n::tr!("ui-help-workspace-kill")),
            row("Ctrl+W", i18n::tr!("ui-help-workspace-send")),
        ],
    )
}

fn reading_help() -> PageHelpSection {
    section(
        i18n::tr!("ui-help-navigation"),
        vec![
            row("↑ / ↓", i18n::tr!("ui-help-dialog-scroll")),
            row("PgUp / PgDn", i18n::tr!("ui-help-dialog-page")),
            row("Esc / Enter", i18n::tr!("ui-help-dialog-close")),
        ],
    )
}

pub fn page_help(screen: PageHelpScreen) -> PageHelpViewModel {
    let (title, mut sections) = match screen {
        PageHelpScreen::Home => (
            i18n::tr!("ui-help-home-title"),
            vec![
                section(
                    i18n::tr!("ui-help-home-shortcuts"),
                    vec![
                        row("← → ↑ ↓", i18n::tr!("ui-help-home-move")),
                        row("Home / End", i18n::tr!("ui-help-home-ends")),
                        row("Enter / Space", i18n::tr!("ui-help-home-entries")),
                        row("Tab / Shift+Tab", i18n::tr!("ui-help-home-focus")),
                        row("F2", i18n::tr!("ui-help-home-edit")),
                        row("Esc / q", i18n::tr!("ui-help-home-power")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-home-editing"),
                    vec![
                        row("Shift+← / Shift+→", i18n::tr!("ui-help-home-reorder")),
                        row("F2", i18n::tr!("ui-help-home-finish")),
                        row("Esc", i18n::tr!("ui-help-home-edit-cancel")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-window-prefix"),
                    vec![
                        row("w", i18n::tr!("ui-help-nav-windows")),
                        row("n", i18n::tr!("ui-help-window-notifications")),
                    ],
                ),
            ],
        ),
        PageHelpScreen::Explorer => (
            i18n::tr!("ui-help-explorer-title"),
            vec![
                section(
                    i18n::tr!("ui-help-explorer-files"),
                    vec![
                        row("↑ / ↓", i18n::tr!("ui-help-explorer-rows")),
                        row("Enter", i18n::tr!("ui-help-explorer-open")),
                        row("← / →", i18n::tr!("ui-help-explorer-history")),
                        row("Backspace / Alt+↑", i18n::tr!("ui-help-explorer-parent")),
                        row("Ctrl/Cmd+L", i18n::tr!("ui-help-explorer-address")),
                        row("S / Ctrl/Cmd+F", i18n::tr!("ui-help-explorer-search")),
                        row("Tab / Shift+Tab", i18n::tr!("ui-help-explorer-focus")),
                        row("Esc", i18n::tr!("ui-help-explorer-escape")),
                        row("F5", i18n::tr!("ui-help-explorer-refresh")),
                        row("F6", i18n::tr!("ui-help-explorer-sort")),
                        row("O", i18n::tr!("ui-help-explorer-options")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-explorer-change"),
                    vec![
                        row("N / F", i18n::tr!("ui-help-explorer-new")),
                        row("T", i18n::tr!("ui-help-explorer-new-file")),
                        row("F2 / R", i18n::tr!("ui-help-explorer-rename")),
                        row("Del / D", i18n::tr!("ui-help-explorer-delete")),
                        row("C / Ctrl/Cmd+C", i18n::tr!("ui-help-explorer-copy")),
                        row("X / Ctrl/Cmd+X", i18n::tr!("ui-help-explorer-cut")),
                        row("V / Ctrl/Cmd+V", i18n::tr!("ui-help-explorer-paste")),
                        row(
                            crate::ExplorerToolbarAction::Undo.shortcut_label(),
                            i18n::tr!("ui-help-explorer-undo"),
                        ),
                        row("Shift+F10", i18n::tr!("ui-help-explorer-menu")),
                        row("R", i18n::tr!("ui-help-explorer-trash-restore")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-explorer-selection"),
                    vec![
                        row("Space / Shift+Enter", i18n::tr!("ui-help-selection-toggle")),
                        row("Enter", i18n::tr!("ui-help-explorer-select-mode")),
                        row("Shift+↑ / Shift+↓", i18n::tr!("ui-help-explorer-extend")),
                        row("Ctrl/Cmd+A", i18n::tr!("ui-help-explorer-select-all")),
                        row("Ctrl/Cmd+I", i18n::tr!("ui-help-explorer-invert")),
                        row("Ctrl/Cmd+Shift+A", i18n::tr!("ui-help-explorer-clear")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-explorer-picker"),
                    vec![
                        row("F10", i18n::tr!("ui-help-explorer-save")),
                        row("Esc", i18n::tr!("ui-help-explorer-picker-back")),
                    ],
                ),
            ],
        ),
        PageHelpScreen::Launcher => (
            i18n::tr!("ui-help-launcher-title"),
            vec![
                section(
                    i18n::tr!("ui-help-launcher-search"),
                    vec![
                        row("Ctrl/Cmd+F", i18n::tr!("ui-help-launcher-focus")),
                        row(
                            "Tab / Shift+Tab",
                            i18n::tr!("ui-help-launcher-search-results"),
                        ),
                        row("↓", i18n::tr!("ui-help-launcher-down")),
                        row("Enter", i18n::tr!("ui-help-launcher-open")),
                        row("Esc", i18n::tr!("ui-help-launcher-back")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-launcher-results"),
                    vec![
                        row("← → ↑ ↓", i18n::tr!("ui-help-launcher-move")),
                        row("PgUp / PgDn", i18n::tr!("ui-help-launcher-page")),
                        row("V", i18n::tr!("ui-help-launcher-view")),
                        row("F4", i18n::tr!("ui-help-launcher-settings")),
                        row("Ins", i18n::tr!("ui-help-launcher-add")),
                        row("Del", i18n::tr!("ui-help-launcher-remove")),
                        row("R / F5", i18n::tr!("ui-help-launcher-refresh")),
                        row("F2", i18n::tr!("ui-help-launcher-organize")),
                        row("Shift+← / Shift+→", i18n::tr!("ui-help-launcher-reorder")),
                    ],
                ),
            ],
        ),
        PageHelpScreen::Logs => (
            i18n::tr!("ui-help-logs-title"),
            vec![
                section(
                    i18n::tr!("ui-help-logs-list"),
                    vec![
                        row("↑ / ↓", i18n::tr!("ui-help-logs-select")),
                        row("Enter / O", i18n::tr!("ui-help-logs-open")),
                        row("P", i18n::tr!("ui-help-logs-follow")),
                        row("← / →", i18n::tr!("ui-help-logs-source")),
                        row("R / F5", i18n::tr!("ui-help-logs-refresh")),
                        row("G", i18n::tr!("ui-help-logs-folder")),
                        row("F10", i18n::tr!("ui-help-logs-more")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-logs-filters"),
                    vec![
                        row("F", i18n::tr!("ui-help-logs-filter")),
                        row("L", i18n::tr!("ui-help-logs-level")),
                        row("M", i18n::tr!("ui-help-logs-module")),
                        row("T", i18n::tr!("ui-help-logs-time")),
                        row("C", i18n::tr!("ui-help-logs-clear")),
                        row("F3", i18n::tr!("ui-help-logs-expert")),
                    ],
                ),
            ],
        ),
        PageHelpScreen::Settings => (
            i18n::tr!("ui-help-settings-title"),
            vec![
                section(
                    i18n::tr!("ui-help-settings-browse"),
                    vec![
                        row("↑ / ↓", i18n::tr!("ui-help-settings-adjust")),
                        row("→ / Enter", i18n::tr!("ui-help-settings-enter")),
                        row("Tab / Shift+Tab", i18n::tr!("ui-help-explorer-focus")),
                        row("Enter", i18n::tr!("ui-help-settings-open")),
                        row("← / →", i18n::tr!("ui-help-settings-apps")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-settings-number-title"),
                    vec![
                        row("0–9", i18n::tr!("ui-help-settings-number")),
                        row("← / →", i18n::tr!("ui-help-clock-cursor")),
                        row("+ / = / -", i18n::tr!("ui-help-settings-step")),
                        row("Enter", i18n::tr!("ui-help-settings-number-save")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-settings-update"),
                    vec![
                        row("F5", i18n::tr!("ui-help-settings-update-refresh")),
                        row("↑ / ↓", i18n::tr!("ui-help-settings-update-tree")),
                        row("Enter", i18n::tr!("ui-help-settings-update-confirm")),
                    ],
                ),
            ],
        ),
        PageHelpScreen::Packages => (
            i18n::tr!("ui-help-packages-title"),
            vec![
                section(
                    i18n::tr!("ui-help-actions"),
                    vec![
                        row("F7 / F8 / F6", i18n::tr!("ui-help-packages-pages")),
                        row("I / X / U", i18n::tr!("ui-help-packages-apply")),
                        row("Enter / F4", i18n::tr!("ui-help-packages-details")),
                        row("Tab / Shift+Tab", i18n::tr!("ui-help-management-focus")),
                        row("/", i18n::tr!("ui-help-management-search")),
                        row("F5", i18n::tr!("ui-help-explorer-refresh")),
                    ],
                ),
                list_selection(),
            ],
        ),
        PageHelpScreen::Services => (
            i18n::tr!("management-services"),
            vec![
                section(
                    i18n::tr!("ui-help-services-actions"),
                    vec![
                        row("A / X / T", i18n::tr!("ui-help-services-batch-state")),
                        row("E / D", i18n::tr!("ui-help-services-batch-startup")),
                        row("L", i18n::tr!("ui-help-services-logs")),
                        row("", i18n::tr!("ui-help-services-batch-more")),
                    ],
                ),
                list_selection(),
                management_list(),
            ],
        ),
        PageHelpScreen::Processes => (
            i18n::tr!("management-processes"),
            vec![
                section(
                    i18n::tr!("ui-help-processes-actions"),
                    vec![
                        row("P / C", i18n::tr!("ui-help-processes-batch-state")),
                        row("T / K", i18n::tr!("ui-help-processes-batch-stop")),
                        row("N", i18n::tr!("ui-help-processes-batch-priority")),
                    ],
                ),
                list_selection(),
                management_list(),
            ],
        ),
        PageHelpScreen::ScheduledTasks => (
            i18n::tr!("management-scheduled-tasks"),
            vec![
                section(
                    i18n::tr!("ui-help-scheduled-actions"),
                    vec![
                        row("", i18n::tr!("ui-help-scheduled-batch-actions")),
                        row("", i18n::tr!("scheduled-task-pause-notice")),
                        row("", i18n::tr!("scheduled-task-cron-results-notice")),
                    ],
                ),
                list_selection(),
                management_list(),
            ],
        ),
        PageHelpScreen::Management => (
            i18n::tr!("ui-help-management-title"),
            vec![management_list()],
        ),
        PageHelpScreen::SystemStatus => (
            i18n::tr!("ui-help-system-status-title"),
            vec![
                section(
                    i18n::tr!("ui-help-system-status-dashboard"),
                    vec![
                        row("← → ↑ ↓", i18n::tr!("ui-help-system-status-select")),
                        row("Enter / Space", i18n::tr!("ui-help-system-status-open")),
                        row("E", i18n::tr!("ui-help-system-status-edit")),
                        row("R / F5", i18n::tr!("ui-help-system-status-refresh")),
                        row("H", i18n::tr!("ui-help-system-status-diagnostics")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-system-status-editing"),
                    vec![
                        row(
                            &i18n::tr!("ui-help-key-shift-arrows"),
                            i18n::tr!("ui-help-system-status-move"),
                        ),
                        row("A", i18n::tr!("ui-help-system-status-add")),
                        row("S", i18n::tr!("ui-help-system-status-cycle")),
                        row("F4", i18n::tr!("ui-help-system-status-size")),
                        row("Del / Backspace", i18n::tr!("ui-help-system-status-remove")),
                        row("Ctrl+S", i18n::tr!("ui-help-system-status-save")),
                        row("Esc", i18n::tr!("ui-help-system-status-cancel")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-system-status-detail"),
                    vec![
                        row("↑ / ↓", i18n::tr!("ui-help-status-rows")),
                        row("C / M", i18n::tr!("ui-help-status-processes")),
                        row("Esc", i18n::tr!("ui-help-status-return")),
                        row("F / A", i18n::tr!("ui-help-status-diagnostic-repair")),
                    ],
                ),
            ],
        ),
        PageHelpScreen::Diagnostics => (
            i18n::tr!("ui-help-diagnostics-title"),
            vec![
                section(
                    i18n::tr!("ui-help-actions"),
                    vec![
                        row("↑ / ↓", i18n::tr!("ui-help-status-rows")),
                        row("R / F5", i18n::tr!("ui-help-diagnostics-rescan")),
                        row("C", i18n::tr!("ui-help-diagnostics-copy")),
                        row("X", i18n::tr!("ui-help-diagnostics-restart")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-diagnostics-health"),
                    vec![
                        row("F", i18n::tr!("ui-help-diagnostics-repair")),
                        row("A", i18n::tr!("ui-help-diagnostics-repair-all")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-diagnostics-reports"),
                    vec![
                        row("Enter / O", i18n::tr!("ui-help-diagnostics-open")),
                        row("E", i18n::tr!("ui-help-diagnostics-folder")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-diagnostics-after"),
                    vec![
                        row("Enter / R", i18n::tr!("ui-help-diagnostics-do-restart")),
                        row("E", i18n::tr!("ui-help-diagnostics-exit")),
                    ],
                ),
            ],
        ),
        PageHelpScreen::Music => (
            i18n::tr!("music-title"),
            vec![section(
                i18n::tr!("ui-help-actions"),
                vec![row("", i18n::tr!("music-help"))],
            )],
        ),
        PageHelpScreen::Browser => (
            i18n::tr!("browser-title"),
            vec![section(
                i18n::tr!("ui-help-actions"),
                vec![row("", i18n::tr!("browser-help"))],
            )],
        ),
        PageHelpScreen::Clock => (
            i18n::tr!("ui-help-clock-title"),
            vec![
                section(
                    i18n::tr!("ui-help-actions"),
                    vec![
                        row("N", i18n::tr!("ui-help-clock-new")),
                        row("↑ / ↓", i18n::tr!("ui-help-clock-select")),
                        row("M", i18n::tr!("ui-help-clock-manage")),
                        row("", i18n::tr!("ui-help-clock-guest")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-clock-form"),
                    vec![
                        row("Tab / Shift+Tab", i18n::tr!("ui-help-clock-fields")),
                        row("0–9", i18n::tr!("ui-help-clock-input")),
                        row("← / →", i18n::tr!("ui-help-clock-cursor")),
                        row("+ / -", i18n::tr!("ui-help-clock-step")),
                        row("F3", i18n::tr!("ui-help-clock-alarm")),
                        row("F4", i18n::tr!("ui-help-clock-countdown")),
                        row("Enter", i18n::tr!("ui-help-clock-confirm")),
                        row("Esc", i18n::tr!("ui-help-clock-cancel")),
                    ],
                ),
            ],
        ),
        PageHelpScreen::Setup => (
            i18n::tr!("ui-help-setup-title"),
            vec![
                section(
                    i18n::tr!("ui-help-setup-steps"),
                    vec![
                        row("F10 / Ctrl+Enter", i18n::tr!("ui-help-auth-submit")),
                        row("Enter", i18n::tr!("ui-help-setup-enter")),
                        row("Alt+← / Esc", i18n::tr!("ui-help-auth-back")),
                        row("F9", i18n::tr!("ui-help-auth-defaults")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-setup-options"),
                    vec![
                        row("Tab / Shift+Tab", i18n::tr!("ui-help-auth-focus")),
                        row("← / →", i18n::tr!("ui-help-auth-choice")),
                        row("↑ / ↓", i18n::tr!("ui-help-auth-list")),
                        row("PgUp / PgDn", i18n::tr!("ui-help-auth-page")),
                        row("Home / End", i18n::tr!("ui-help-auth-ends")),
                        row("Space", i18n::tr!("ui-help-auth-activate")),
                    ],
                ),
            ],
        ),
        PageHelpScreen::Script => (
            i18n::tr!("app-catalog-script-editor-name"),
            vec![
                section(
                    i18n::tr!("ui-help-script-debug"),
                    vec![
                        row("Ctrl+F5", i18n::tr!("script-help-run")),
                        row("F5", i18n::tr!("script-help-debug")),
                        row("Shift+F5", i18n::tr!("script-help-stop")),
                        row("F9", i18n::tr!("script-help-breakpoint")),
                        row("F7", i18n::tr!("script-help-step")),
                        row("F11 / Shift+F11", i18n::tr!("ui-help-script-functions")),
                        row("F8", i18n::tr!("script-help-vim")),
                        row("F10", i18n::tr!("script-help-menu")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-script-panes"),
                    vec![
                        row("F6 / Shift+F6", i18n::tr!("script-help-panes")),
                        row("Tab / Shift+Tab", i18n::tr!("script-help-controls")),
                        row("Enter", i18n::tr!("script-help-expression")),
                        row("Ctrl+Enter", i18n::tr!("ui-help-script-evaluate")),
                    ],
                ),
                terminal_output(),
                section(
                    i18n::tr!("ui-help-script-margin"),
                    vec![row("", i18n::tr!("script-help-markers"))],
                ),
                editor_window(),
            ],
        ),
        PageHelpScreen::Editor => (
            i18n::tr!("ui-help-editor-title"),
            vec![
                section(
                    i18n::tr!("ui-help-editor-text"),
                    vec![
                        row("Ctrl/Cmd+O", i18n::tr!("ui-help-editor-open-preview")),
                        row("Ctrl/Cmd+S", i18n::tr!("ui-help-editor-save")),
                        row("Ctrl/Cmd+F", i18n::tr!("ui-help-editor-find")),
                        row("Tab / Shift+Tab", i18n::tr!("ui-help-editor-indent")),
                        row("Shift+F10", i18n::tr!("ui-help-editor-menu")),
                        row("F6", i18n::tr!("ui-help-editor-focus")),
                        row("F8", i18n::tr!("ui-help-editor-vim")),
                        row("F1", i18n::tr!("ui-help-vim-help")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-editor-preview"),
                    vec![
                        row("R", i18n::tr!("ui-help-editor-reload")),
                        row("PgUp / PgDn", i18n::tr!("ui-help-editor-scroll-picture")),
                        row("Home / End", i18n::tr!("ui-help-editor-preview-ends")),
                        row("+ / = / -", i18n::tr!("ui-help-editor-zoom-picture")),
                        row("← → ↑ ↓", i18n::tr!("ui-help-editor-pan-preview")),
                    ],
                ),
                section(
                    i18n::tr!("ui-help-editor-settings"),
                    vec![
                        row("Tab / Shift+Tab", i18n::tr!("ui-help-explorer-focus")),
                        row("Ctrl+S", i18n::tr!("ui-help-settings-number-save-all")),
                        row("Esc", i18n::tr!("ui-help-editor-settings-cancel")),
                    ],
                ),
                editor_window(),
            ],
        ),
        PageHelpScreen::Video => (
            i18n::tr!("ui-help-video-title"),
            vec![section(
                i18n::tr!("ui-help-actions"),
                vec![
                    row("Space / K", i18n::tr!("ui-help-video-toggle")),
                    row("← / →", i18n::tr!("ui-help-video-seek")),
                    row("J / L", i18n::tr!("ui-help-video-jump")),
                    row("Home / End", i18n::tr!("ui-help-video-ends")),
                    row("[ / ] · < / >", i18n::tr!("ui-help-video-speed")),
                    row("↑ / ↓ · + / -", i18n::tr!("ui-help-video-volume")),
                    row("M", i18n::tr!("ui-help-video-mute")),
                    row("Tab / Shift+Tab", i18n::tr!("ui-help-pdf-focus")),
                    row("Ctrl/Cmd+O", i18n::tr!("ui-help-pdf-open")),
                    row("Ctrl+Q", i18n::tr!("ui-help-window-close")),
                ],
            )],
        ),
        PageHelpScreen::Pdf => (
            i18n::tr!("ui-help-pdf-title"),
            vec![section(
                i18n::tr!("ui-help-actions"),
                vec![
                    row("PgUp / PgDn", i18n::tr!("ui-help-pdf-pages")),
                    row("Ctrl/Cmd+G", i18n::tr!("ui-help-pdf-jump")),
                    row("R", i18n::tr!("ui-help-pdf-rotate")),
                    row("+ / = / -", i18n::tr!("ui-help-pdf-zoom")),
                    row("← → ↑ ↓", i18n::tr!("ui-help-editor-pan-preview")),
                    row("Tab / Shift+Tab", i18n::tr!("ui-help-pdf-focus")),
                    row("Ctrl/Cmd+O", i18n::tr!("ui-help-pdf-open")),
                    row("Ctrl+Q", i18n::tr!("ui-help-window-close")),
                ],
            )],
        ),
        PageHelpScreen::CommandLine => (
            i18n::tr!("ui-help-command-line-title"),
            vec![
                section(
                    i18n::tr!("ui-help-actions"),
                    vec![
                        row("Ctrl+Q", i18n::tr!("ui-help-command-line-close")),
                        row("", i18n::tr!("ui-help-terminal-native")),
                    ],
                ),
                terminal_output(),
            ],
        ),
    };
    if !matches!(
        screen,
        PageHelpScreen::Home
            | PageHelpScreen::Setup
            | PageHelpScreen::Launcher
            | PageHelpScreen::Editor
            | PageHelpScreen::Pdf
            | PageHelpScreen::Video
            | PageHelpScreen::Script
            | PageHelpScreen::CommandLine
    ) {
        sections.push(workspace_navigation());
    }
    if screen != PageHelpScreen::CommandLine {
        sections.push(reading_help());
    }
    PageHelpViewModel {
        title,
        sections,
        close_label: i18n::tr!("ui-help-close"),
    }
}

pub fn page_help_notification(
    help: &PageHelpViewModel,
    scroll_offset: usize,
) -> NotificationViewModel {
    let mut message = String::new();
    for section in &help.sections {
        if !message.is_empty() {
            message.push_str("\n\n");
        }
        message.push_str(&section.title);
        for row in &section.rows {
            message.push('\n');
            message.push_str(&row.keys);
            message.push_str("  ");
            message.push_str(&row.description);
        }
    }
    let mut model = NotificationViewModel::new(
        "page-help",
        NotificationLevel::Modal,
        NotificationTone::Info,
        help.title.clone(),
        message,
        vec![NotificationActionViewModel::new("close", help.close_label.clone()).cancel(true)],
    );
    model.stacked_actions = true;
    model.actions[0].selected = true;
    model.scroll_offset = scroll_offset;
    model.align_left = true;
    model.show_tone_prefix = false;
    model
}

pub fn render_page_help_overlay(
    frame: &mut ratatui::Frame<'_>,
    area: ratatui::layout::Rect,
    help: &PageHelpViewModel,
    scroll: usize,
    context: &crate::RenderContext,
) {
    let model = page_help_notification(help, scroll);
    crate::screens::notifications::render_notification_overlay_context(
        frame, area, &model, context,
    );
}

#[cfg(test)]
#[path = "../../tests/unit/screens/help/tests.rs"]
mod tests;

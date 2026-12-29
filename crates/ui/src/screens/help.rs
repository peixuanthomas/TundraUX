use crate::{
    NotificationActionViewModel, NotificationLevel, NotificationTone, NotificationViewModel,
};
use tundra_sdk::help::{Help, Section};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageHelpScreen {
    Pdf,
    Video,
    Management,
    Diagnostics,
}

impl PageHelpScreen {
    pub const ALL: [Self; 4] = [Self::Pdf, Self::Video, Self::Management, Self::Diagnostics];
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

impl PageHelpViewModel {
    pub fn application(help: Help) -> Self {
        let sections = help
            .sections
            .into_iter()
            .map(|group| match group {
                Section::Group { title, rows } => section(
                    title.render_current(),
                    rows.into_iter()
                        .map(|item| {
                            row(
                                &item.keys.render_current(),
                                item.description.render_current(),
                            )
                        })
                        .collect(),
                ),
                Section::ListSelection => list_selection(),
                Section::ManagementList => management_list(),
                Section::TerminalOutput => terminal_output(),
                Section::DocumentWindow => document_window(),
                Section::WindowList => workspace_navigation(false),
                Section::Workspace => workspace_navigation(true),
                Section::Reading => reading_help(),
            })
            .collect();
        Self {
            title: help.title.render_current(),
            sections,
            close_label: i18n::tr!("ui-help-close"),
        }
    }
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
    use tundra_sdk::{help::Key, management::ListCommand};
    section(
        i18n::tr!("ui-help-management-list"),
        vec![
            row(
                &format!("{} / {}", Key::Tab.label(), Key::BackTab.label()),
                i18n::tr!("ui-help-management-focus"),
            ),
            row(&Key::Enter.label(), i18n::tr!("ui-help-selection-actions")),
            row(
                &ListCommand::Details.keys(),
                i18n::tr!("ui-help-management-details"),
            ),
            row(
                &ListCommand::Search.keys(),
                i18n::tr!("ui-help-management-search"),
            ),
            row(
                &ListCommand::Refresh.keys(),
                i18n::tr!("ui-help-list-refresh"),
            ),
            row(
                &ListCommand::ClearInput.keys(),
                i18n::tr!("ui-help-management-clear"),
            ),
            row(
                &ListCommand::SortColumn.keys(),
                i18n::tr!("sdk-ui-help-sort"),
            ),
            row(
                &ListCommand::ReverseSort.keys(),
                i18n::tr!("sdk-ui-help-reverse"),
            ),
            row(
                &ListCommand::CurrentTask.keys(),
                i18n::tr!("management-current-task"),
            ),
            row(
                &format!(
                    "{} / {}",
                    ListCommand::PreviousPage.keys(),
                    ListCommand::NextPage.keys()
                ),
                i18n::tr!("ui-help-management-pages"),
            ),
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

fn document_window() -> PageHelpSection {
    section(
        i18n::tr!("ui-workspace-title"),
        vec![
            row("", i18n::tr!("ui-help-workspace-native")),
            row(
                &tundra_sdk::document::commands::shortcut(
                    tundra_sdk::document::commands::EditorMenuAction::Exit,
                )
                .unwrap(),
                i18n::tr!("ui-help-document-close-window"),
            ),
        ],
    )
}

fn workspace_navigation(full: bool) -> PageHelpSection {
    let mut rows = vec![
        row("w", i18n::tr!("ui-help-nav-windows")),
        row("n", i18n::tr!("ui-help-window-notifications")),
    ];
    if full {
        rows.extend([
            row("b", i18n::tr!("ui-help-window-minimize")),
            row("v", i18n::tr!("ui-help-window-side")),
            row("s", i18n::tr!("ui-help-window-stack")),
            row("← ↓ ↑ →  /  h j k l", i18n::tr!("ui-help-workspace-focus")),
            row("o", i18n::tr!("ui-help-workspace-maximize")),
            row("q", i18n::tr!("ui-help-workspace-close")),
            row("Shift+X", i18n::tr!("ui-help-workspace-kill")),
            row("Ctrl+W", i18n::tr!("ui-help-workspace-send")),
        ]);
    }
    section(i18n::tr!("ui-help-window-prefix"), rows)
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
        PageHelpScreen::Management => (
            i18n::tr!("ui-help-management-title"),
            vec![management_list()],
        ),
        PageHelpScreen::Diagnostics => (
            i18n::tr!("ui-help-diagnostics-title"),
            vec![
                section(
                    i18n::tr!("ui-help-actions"),
                    vec![
                        row("↑ / ↓", i18n::tr!("ui-help-rows")),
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
        PageHelpScreen::Video => (
            i18n::tr!("ui-help-video-title"),
            vec![section(
                i18n::tr!("ui-help-actions"),
                vec![
                    row("Space / K", i18n::tr!("ui-help-video-toggle")),
                    row("← / →", i18n::tr!("ui-help-video-seek")),
                    row("J / L", i18n::tr!("ui-help-video-jump")),
                    row("Page Up / Page Down", i18n::tr!("ui-help-video-queue")),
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
                    row("← → ↑ ↓", i18n::tr!("ui-help-preview-pan")),
                    row("Tab / Shift+Tab", i18n::tr!("ui-help-pdf-focus")),
                    row("Ctrl/Cmd+O", i18n::tr!("ui-help-pdf-open")),
                    row("Ctrl+Q", i18n::tr!("ui-help-window-close")),
                ],
            )],
        ),
    };
    if matches!(
        screen,
        PageHelpScreen::Management | PageHelpScreen::Diagnostics
    ) {
        sections.push(workspace_navigation(true));
    }
    sections.push(reading_help());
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

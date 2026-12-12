use super::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SettingsApplication {
    #[default]
    FileExplorer,
    Editor,
    CommandLine,
    Browser,
}

impl SettingsApplication {
    pub const ALL: [Self; 4] = [
        Self::FileExplorer,
        Self::Editor,
        Self::CommandLine,
        Self::Browser,
    ];

    pub fn label(self) -> String {
        match self {
            Self::FileExplorer => i18n::tr!("ui-settings-file-explorer"),
            Self::Editor => i18n::tr!("ui-settings-editor"),
            Self::CommandLine => i18n::tr!("shell-command-line"),
            Self::Browser => i18n::tr!("browser-title"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsApplicationsLayout {
    pub list: Rect,
    pub detail: Rect,
    pub options: Vec<(SettingsApplication, Rect)>,
}

impl SettingsApplicationsLayout {
    pub(super) fn new(area: Rect) -> Self {
        let width = SettingsApplication::ALL
            .iter()
            .map(|application| terminal_width(&application.label()) as u16 + 4)
            .max()
            .unwrap_or(0)
            .min(area.width / 3);
        let [list, _, detail] = Layout::horizontal([
            Constraint::Length(width),
            Constraint::Length(2),
            Constraint::Fill(1),
        ])
        .areas(area);
        let inner = Surface::new()
            .titled(i18n::tr!("ui-settings-application-list"))
            .inner(list);
        let height = SidebarWorkspaceLayout::list_item_height(inner.height);
        let options = SettingsApplication::ALL
            .into_iter()
            .enumerate()
            .map(|(index, application)| {
                (
                    application,
                    Rect::new(
                        inner.x,
                        inner.y.saturating_add(index as u16 * height),
                        inner.width,
                        height,
                    )
                    .intersection(inner),
                )
            })
            .collect();
        Self {
            list,
            detail,
            options,
        }
    }

    pub(super) fn render(
        &self,
        frame: &mut Frame<'_>,
        model: &SettingsViewModel,
        context: &RenderContext,
    ) {
        let focused = model.focus == super::SettingsFocus::Content
            && model.selected_field == SettingsField::ApplicationList;
        Surface::new()
            .titled(format!("  {}", i18n::tr!("ui-settings-application-list")))
            .raised(true)
            .focused(focused)
            .render_frame(frame, self.list, context);
        for (application, area) in &self.options {
            let active = *application == model.selected_application;
            let mut button = Button::new(
                format!("settings.application.{application:?}").to_ascii_lowercase(),
                application.label(),
            );
            button.set_focused(focused && active);
            SidebarWorkspaceLayout::render_navigation_button(
                frame, &button, *area, active, context,
            );
        }
    }
}

use super::*;
use crate::components::{ButtonEmphasis, TextInput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherEntryAction {
    Toolbar(LauncherToolbarAction),
    NewSession,
    Move,
    AddToHome,
    Name,
    Command,
    Icon,
    IcoPath,
    WaitForEnter,
    Remove,
}

impl LauncherEntryAction {
    pub fn label(self, text: &tundra_sdk::grid::EntryLabels) -> String {
        match self {
            Self::Toolbar(_) => String::new(),
            Self::NewSession => i18n::tr!("ui-workspace-new-session"),
            Self::Move => i18n::tr!("shell-move"),
            Self::AddToHome => text.add_to_home.clone(),
            Self::Name => text.name.clone(),
            Self::Command => text.command.clone(),
            Self::Icon => text.icon.clone(),
            Self::IcoPath => text.ico.clone(),
            Self::WaitForEnter => text.keep_screen.clone(),
            Self::Remove => i18n::tr!("shell-delete"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherContextMenu {
    pub editable: bool,
    pub labels: tundra_sdk::grid::EntryLabels,
    pub image_icons: bool,
    pub new_session: bool,
    pub move_item: Option<bool>,
    pub add_to_home: Option<bool>,
    pub toolbar: Vec<LauncherToolbarButtonViewModel>,
    pub anchor: (u16, u16),
    pub selected: usize,
    pub command_enabled: bool,
    pub wait_for_enter: Option<bool>,
}

impl LauncherContextMenu {
    pub fn actions(&self) -> impl Iterator<Item = LauncherEntryAction> + '_ {
        use LauncherEntryAction::*;
        self.toolbar
            .iter()
            .map(|button| Toolbar(button.action))
            .chain(self.new_session.then_some(NewSession))
            .chain(self.move_item.map(|_| Move))
            .chain(self.editable.then_some(Remove))
            .chain([Name, Command, Icon].into_iter().filter(|_| self.editable))
            .chain((self.editable && self.image_icons).then_some(IcoPath))
            .chain((self.editable && self.wait_for_enter.is_some()).then_some(WaitForEnter))
            .chain(self.add_to_home.map(|_| AddToHome))
    }

    pub fn enabled(&self, action: LauncherEntryAction) -> bool {
        match action {
            LauncherEntryAction::Toolbar(action) => self
                .toolbar
                .iter()
                .any(|button| button.action == action && button.enabled),
            LauncherEntryAction::NewSession => {
                self.new_session
                    && self.enabled(LauncherEntryAction::Toolbar(LauncherToolbarAction::Open))
            }
            LauncherEntryAction::Move => self.move_item == Some(true),
            LauncherEntryAction::AddToHome => self.add_to_home == Some(true),
            LauncherEntryAction::Command => self.command_enabled,
            _ => self.editable,
        }
    }

    pub fn label(&self, action: LauncherEntryAction) -> String {
        if let LauncherEntryAction::Toolbar(action) = action {
            self.toolbar
                .iter()
                .find(|button| button.action == action)
                .map(|button| button.label.clone())
                .unwrap_or_default()
        } else {
            action.label(&self.labels)
        }
    }

    fn button(&self, index: usize, action: LauncherEntryAction) -> Button {
        let label = self.label(action);
        let mut button = Button::new(format!("launcher.menu.{index}"), label.clone());
        if action == LauncherEntryAction::WaitForEnter {
            let checked = self.wait_for_enter.unwrap_or(false);
            button = Button::new(
                format!("launcher.menu.{index}"),
                format!(
                    "{label} [{}]",
                    i18n::tr!(if checked {
                        "settings-on"
                    } else {
                        "settings-off"
                    })
                ),
            )
            .with_bracketed_label(false)
            .with_capture_name(label)
            .with_capture_role("checkbox")
            .with_capture_selected(checked);
        }
        button.set_focused(self.selected == index);
        button.set_disabled(!self.enabled(action));
        if action == LauncherEntryAction::Remove {
            button = button.with_emphasis(ButtonEmphasis::Danger);
        }
        button
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherEntryEditor {
    pub id: String,
    pub action: LauncherEntryAction,
    pub labels: tundra_sdk::grid::EntryLabels,
    pub inputs: Vec<TextInput>,
    pub selected: usize,
    pub error: Option<String>,
}

impl LauncherEntryEditor {
    pub fn paste_rows(start: usize, value: &str) -> Option<Vec<String>> {
        let value = value.replace("\r\n", "\n");
        if value.chars().any(|c| c.is_control() && c != '\n') {
            return None;
        }
        let rows: Vec<_> = value.split('\n').map(str::to_owned).collect();
        (rows.len() <= tundra_sdk::grid::LAUNCHER_ICON_HEIGHT.saturating_sub(start)).then_some(rows)
    }

    pub fn icon_rows(icon: &str) -> Vec<String> {
        use tundra_sdk::grid::{LAUNCHER_ICON_HEIGHT, LAUNCHER_ICON_WIDTH};
        let mut lines = icon.split('\n');
        (0..LAUNCHER_ICON_HEIGHT)
            .map(|_| {
                let line: String = lines
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect();
                crate::components::truncate_to_terminal_width(&line, LAUNCHER_ICON_WIDTH)
            })
            .collect()
    }

    pub fn form(&self) -> crate::ManagementForm {
        crate::ManagementForm {
            identity: format!("launcher-edit:{}:{:?}", self.id, self.action),
            title: self.action.label(&self.labels),
            message: self.error.clone().unwrap_or_else(|| match self.action {
                LauncherEntryAction::Command => self.labels.command_help.clone(),
                LauncherEntryAction::Icon => self.labels.icon_help.clone(),
                LauncherEntryAction::IcoPath => self.labels.ico_help.clone(),
                _ => String::new(),
            }),
            fields: self
                .inputs
                .iter()
                .enumerate()
                .map(|(index, input)| crate::ManagementFormField {
                    id: format!("launcher.edit.{index}"),
                    label: if self.action == LauncherEntryAction::IcoPath {
                        self.labels.ico_path.clone()
                    } else {
                        self.action.label(&self.labels)
                    },
                    value: input.value().to_owned(),
                    input: Some(input.clone()),
                    ..Default::default()
                })
                .collect(),
            selected: self.selected,
            submit_label: Some(i18n::tr!("shell-save")),
            cancel_label: Some(i18n::tr!("shell-cancel")),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherEntryEditorLayout {
    pub area: Rect,
    pub canvas: Option<Rect>,
    pub inputs: Vec<Rect>,
    pub submit: Rect,
    pub cancel: Rect,
    pub form: Option<FormLayout>,
    chrome: DialogLayout,
}

pub fn launcher_context_menu_layout(main: Rect, menu: &LauncherContextMenu) -> (Rect, Vec<Rect>) {
    let width = menu
        .actions()
        .enumerate()
        .map(|(index, action)| menu.button(index, action).rendered_label_width())
        .max()
        .unwrap_or(0)
        .saturating_add(6)
        .min(usize::from(main.width)) as u16;
    let height = (menu.actions().count() as u16 + 2).min(main.height);
    let first = menu
        .selected
        .saturating_sub(usize::from(height.saturating_sub(2)).saturating_sub(1));
    let area = Rect::new(
        menu.anchor
            .0
            .min(main.right().saturating_sub(width))
            .max(main.x),
        menu.anchor
            .1
            .min(main.bottom().saturating_sub(height))
            .max(main.y),
        width,
        height,
    );
    let rows = (0..menu.actions().count())
        .map(|index| {
            let Some(row) = index
                .checked_sub(first)
                .filter(|&row| row < usize::from(height.saturating_sub(2)))
            else {
                return Rect::default();
            };
            Rect::new(area.x, area.y + 1 + row as u16, area.width, 1).intersection(area)
        })
        .collect();
    (area, rows)
}

pub fn launcher_entry_editor_layout(
    main: Rect,
    editor: &LauncherEntryEditor,
) -> LauncherEntryEditorLayout {
    if editor.action != LauncherEntryAction::Icon {
        let form = editor.form();
        let layout = form.layout(main);
        return LauncherEntryEditorLayout {
            area: layout.form,
            canvas: None,
            inputs: form
                .fields
                .iter()
                .enumerate()
                .map(|(index, field)| {
                    crate::components::form_field_input_area(&layout, index, field)
                })
                .collect(),
            submit: layout.submit,
            cancel: layout.cancel,
            chrome: layout.dialog,
            form: Some(layout),
        };
    }
    let area = crate::screens::shell::centered_rect(main, 58.min(main.width), 12.min(main.height));
    let chrome = launcher_icon_editor_chrome(area);
    let width = (tundra_sdk::grid::LAUNCHER_ICON_WIDTH as u16).min(chrome.body.width);
    let canvas_height = (tundra_sdk::grid::LAUNCHER_ICON_HEIGHT as u16).min(chrome.body.height);
    let canvas = Rect::new(
        chrome.body.x + chrome.body.width.saturating_sub(width) / 2,
        chrome.body.bottom().saturating_sub(canvas_height),
        width,
        canvas_height,
    );
    let inputs = (0..tundra_sdk::grid::LAUNCHER_ICON_HEIGHT)
        .map(|row| {
            Rect::new(
                canvas.x,
                canvas.y.saturating_add(row as u16),
                canvas.width,
                u16::from(row < usize::from(canvas.height)),
            )
        })
        .collect();
    let widths = [
        format!("Esc {}", i18n::tr!("shell-cancel")),
        format!("F10 {}", i18n::tr!("shell-save")),
    ]
    .map(|label| {
        (terminal_width(&label) as u16 + 2).min(chrome.footer.width.saturating_sub(1) / 2)
    });
    let actions = crate::right_aligned_actions(chrome.footer, &widths);
    LauncherEntryEditorLayout {
        area,
        canvas: Some(canvas),
        inputs,
        submit: actions[1],
        cancel: actions[0],
        chrome,
        form: None,
    }
}

fn launcher_icon_editor_chrome(area: Rect) -> DialogLayout {
    DialogLayout::with_min_body(
        area,
        1,
        None,
        tundra_sdk::grid::LAUNCHER_ICON_HEIGHT as u16 + 2,
    )
}

pub fn launcher_entry_overlay_area(main: Rect, model: &LauncherViewModel) -> Option<Rect> {
    launcher_layout(main, model).entry_overlay_area()
}

pub(super) fn render_entry_overlay(
    frame: &mut Frame<'_>,
    model: &LauncherViewModel,
    context: &RenderContext,
    launcher: &LauncherLayout,
) -> bool {
    if let (Some(editor), Some(layout)) = (&model.entry_editor, &launcher.entry_editor) {
        if let Some(form) = &layout.form {
            editor.form().render_in(frame, form, context);
            return true;
        }
        let chrome = &layout.chrome;
        chrome.render_frame(frame, &editor.action.label(&editor.labels), context);
        let message = editor.form().message;
        let canvas = layout.canvas.unwrap();
        frame.render_widget(
            Paragraph::new(message).wrap(Wrap { trim: false }),
            Rect::new(
                chrome.body.x,
                chrome.body.y,
                chrome.body.width,
                canvas.y.saturating_sub(chrome.body.y),
            ),
        );
        let theme = DialogLayout::body_theme(context);
        let background = if context.theme.raised == context.theme.surface {
            context.theme.muted
        } else {
            context.theme.raised
        };
        for (index, (input, area)) in editor.inputs.iter().zip(&layout.inputs).enumerate() {
            // The cursor must not push a fifth cell or a wide glyph out of the drawing.
            let mut input = input
                .clone()
                .with_background(background)
                .with_cursor_symbol("");
            input.set_focused(editor.selected == index);
            input.render_borderless_frame(frame, *area, &theme);
            if editor.selected == index && !area.is_empty() {
                let end = crate::components::byte_index_for_char(input.value(), input.cursor());
                let column = terminal_width(&input.value()[..end]) as u16;
                if column < area.width {
                    frame.buffer_mut()[(area.x + column, area.y)]
                        .set_style(Style::default().add_modifier(Modifier::REVERSED));
                }
            }
        }
        let mut save = Button::new(
            "launcher.edit.save",
            format!("F10 {}", i18n::tr!("shell-save")),
        )
        .with_emphasis(ButtonEmphasis::Primary);
        save.set_focused(editor.selected == editor.inputs.len());
        let footer = DialogLayout::footer_theme(context);
        save.render_inline_frame(frame, layout.submit, &footer);
        let mut cancel = Button::new(
            "launcher.edit.cancel",
            format!("Esc {}", i18n::tr!("shell-cancel")),
        );
        cancel.set_focused(editor.selected == editor.inputs.len() + 1);
        cancel.render_inline_frame(frame, layout.cancel, &footer);
        return true;
    }
    if let (Some(menu), Some((area, rows))) = (&model.context_menu, &launcher.context_menu) {
        frame.render_widget(ratatui::widgets::Clear, *area);
        Surface::new()
            .raised(true)
            .render_frame(frame, *area, context);
        let theme = DialogLayout::footer_theme(context);
        for (index, (action, row)) in menu.actions().zip(rows).enumerate() {
            menu.button(index, action)
                .with_background(context.theme.raised)
                .with_current(index == menu.selected)
                .render_borderless_frame(frame, *row, &theme);
        }
        return true;
    }
    false
}

pub(crate) fn render_custom_icon(frame: &mut Frame<'_>, area: Rect, icon: &str, style: Style) {
    let inner = crate::screens::shell::centered_rect(
        area,
        (tundra_sdk::grid::LAUNCHER_ICON_WIDTH as u16).min(area.width),
        (tundra_sdk::grid::LAUNCHER_ICON_HEIGHT as u16).min(area.height),
    );
    for (row, line) in icon.split('\n').take(usize::from(inner.height)).enumerate() {
        frame.render_widget(
            Paragraph::new(truncate_to_terminal_width(line, usize::from(inner.width))).style(style),
            Rect::new(inner.x, inner.y + row as u16, inner.width, 1),
        );
    }
}

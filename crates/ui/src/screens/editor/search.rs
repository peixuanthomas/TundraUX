use super::{
    EditorLayout, EditorSearchBar, EditorSearchControl as Control, editor_search_controls,
};
use crate::components::{ComponentEvent, TextClipboardAction, TextInput};
use crate::{InputEvent, InputPhase, Key, KeyEvent, MouseEvent};
use ratatui::layout::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorSearchAction {
    Consumed,
    Changed { query: bool },
    Next { backwards: bool },
    Replace { all: bool },
    Close,
}

use EditorSearchAction as Action;

impl EditorSearchBar {
    fn field(&mut self, control: Control) -> Option<&mut TextInput> {
        match control {
            Control::Query => Some(&mut self.query),
            Control::Replacement => Some(&mut self.replacement),
            _ => None,
        }
    }

    pub fn activate(&mut self, control: Control) -> Action {
        if !self.replace
            && matches!(
                control,
                Control::Replacement | Control::Replace | Control::ReplaceAll
            )
        {
            return Action::Consumed;
        }
        self.focus = Some(control);
        match control {
            Control::Query | Control::Replacement => return Action::Consumed,
            Control::MatchCase => self.options.case_sensitive = !self.options.case_sensitive,
            Control::WholeWord => self.options.whole_word = !self.options.whole_word,
            Control::Regex => self.options.regex = !self.options.regex,
            Control::Previous | Control::Next => {
                return Action::Next {
                    backwards: control == Control::Previous,
                };
            }
            Control::Close => return Action::Close,
            Control::Replace | Control::ReplaceAll => {
                return Action::Replace {
                    all: control == Control::ReplaceAll,
                };
            }
        }
        Action::Changed { query: true }
    }

    pub fn key(&mut self, key: &KeyEvent) -> Option<Action> {
        let control = self.focus?;
        let field = matches!(control, Control::Query | Control::Replacement);
        if !key.is_press_like()
            || (key.phase == InputPhase::Repeat
                && (key.key == Key::Enter
                    || (!field && matches!(key.key, Key::Char(' ') | Key::Space))))
        {
            return Some(Action::Consumed);
        }
        if key.key == Key::Escape {
            return Some(Action::Close);
        }
        if key.modifiers.control
            && let Some(input) = self.field(control)
        {
            match input.edit_word(key) {
                ComponentEvent::Changed(_) => {
                    return Some(Action::Changed {
                        query: control == Control::Query,
                    });
                }
                ComponentEvent::Consumed => return Some(Action::Consumed),
                _ if matches!(key.key, Key::Char('z' | 'Z' | 'y' | 'Y')) => {
                    return Some(Action::Consumed);
                }
                _ => {}
            }
        }
        if key.modifiers.alt
            || (key.modifiers.control
                && !matches!(key.key, Key::Char('a' | 'A') | Key::Enter)
                && TextClipboardAction::for_key(key).is_none())
            || matches!(key.key, Key::F(_))
        {
            return None;
        }
        if matches!(key.key, Key::Tab | Key::BackTab) {
            let controls = editor_search_controls(self.replace);
            let index = controls.iter().position(|&c| c == control).unwrap_or(0);
            let step = if key.key == Key::BackTab || key.modifiers.shift {
                controls.len() - 1
            } else {
                1
            };
            self.focus = Some(controls[(index + step) % controls.len()]);
            return Some(Action::Consumed);
        }
        if key.key == Key::Enter || (!field && matches!(key.key, Key::Char(' ') | Key::Space)) {
            let target = match control {
                Control::Query if key.modifiers.shift => Control::Previous,
                Control::Query => Control::Next,
                Control::Replacement if key.modifiers.control => Control::ReplaceAll,
                Control::Replacement => Control::Replace,
                other => other,
            };
            let action = self.activate(target);
            // Repeated searches leave the query or replacement ready to edit.
            if field {
                self.focus = Some(control);
            }
            return Some(action);
        }
        Some(
            self.edit(control, InputEvent::Key(key.clone()))
                .unwrap_or(Action::Consumed),
        )
    }

    pub fn paste(&mut self, text: &str) -> Option<Action> {
        self.edit(self.focus?, InputEvent::Paste(text.to_owned()))
    }

    fn edit(&mut self, control: Control, event: InputEvent) -> Option<Action> {
        let input = self.field(control)?;
        input.set_focused(true);
        Some(
            match input.handle_event_borderless(event, Rect::default()) {
                ComponentEvent::Changed(_) => Action::Changed {
                    query: control == Control::Query,
                },
                _ => Action::Consumed,
            },
        )
    }

    pub fn pointer(
        &mut self,
        layout: &EditorLayout,
        control: Control,
        mouse: MouseEvent,
    ) -> Option<Action> {
        let &(_, area) = layout
            .search_items
            .iter()
            .find(|(id, area)| *id == control && area.contains(mouse.coordinates().into()))?;
        let action = self.activate(control);
        if matches!(control, Control::Query | Control::Replacement) {
            let edit_area = TextInput::borderless_edit_area(area, &self.prefix(control));
            let input = self.field(control)?;
            input.set_focused(true);
            input.handle_event_borderless(InputEvent::Mouse(mouse), edit_area);
        }
        Some(action)
    }
}

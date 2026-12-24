use super::model::{ClockCreateDialogFocus, ClockCreateDialogViewModel};
use crate::components::FormEvent;
use crate::{InputEvent, Key, MouseButton, MouseEventKind};
use ratatui::layout::Rect;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeInput {
    pub values: [u8; 3],
    pub(super) limits: [u8; 3],
    cursor: usize,
    pending_digit: bool,
}

impl Default for TimeInput {
    fn default() -> Self {
        Self {
            values: [0; 3],
            limits: tundra_sdk::clock::TIME_LIMITS,
            cursor: 2,
            pending_digit: false,
        }
    }
}

impl TimeInput {
    pub(super) fn cursor(&self) -> usize {
        self.cursor
    }

    fn reset_cursor(&mut self) {
        self.cursor = 2;
        self.pending_digit = false;
    }

    fn move_cursor(&mut self, direction: i8) {
        self.cursor = self.cursor.saturating_add_signed(direction.into()).min(2);
        self.pending_digit = false;
    }

    fn adjust(&mut self, field: usize, delta: i8) {
        let limit = i16::from(self.limits[field]) + 1;
        self.values[field] =
            (i16::from(self.values[field]) + i16::from(delta)).rem_euclid(limit) as u8;
        self.reset_cursor();
    }

    fn insert(&mut self, field: usize, character: char) -> bool {
        let Some(digit) = character.to_digit(10) else {
            return false;
        };
        let digit = digit as u8;
        let current = self.values[field];
        let value = match self.cursor {
            0 => digit * 10 + current % 10,
            1 => current / 10 * 10 + digit,
            _ if self.pending_digit => current * 10 + digit,
            _ => digit,
        };
        if value > self.limits[field] {
            return false;
        }
        self.values[field] = value;
        self.pending_digit = self.cursor == 2 && !self.pending_digit;
        self.cursor = (self.cursor + 1).min(2);
        true
    }

    fn backspace(&mut self, field: usize) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        let value = &mut self.values[field];
        if self.cursor == 0 {
            *value %= 10;
        } else {
            *value = *value / 10 * 10;
        }
        self.pending_digit = false;
        true
    }
}

impl ClockCreateDialogViewModel {
    pub fn handle_event(&mut self, event: InputEvent, area: Rect) -> FormEvent {
        if self.focus == ClockCreateDialogFocus::Input
            && let InputEvent::Key(key) = &event
        {
            let changed = match key.key {
                Key::Char(sign @ ('+' | '=' | '-')) => {
                    self.input
                        .adjust(self.active_field, if sign == '-' { -1 } else { 1 });
                    true
                }
                Key::Char(digit) if digit.is_ascii_digit() => {
                    self.input.insert(self.active_field, digit)
                }
                Key::Backspace => self.input.backspace(self.active_field),
                Key::Left | Key::Right => {
                    self.input
                        .move_cursor(if key.key == Key::Left { -1 } else { 1 });
                    false
                }
                _ => return self.handle_form(event, area),
            };
            if changed {
                self.error = None;
            }
            return FormEvent::Changed;
        }
        if let InputEvent::Mouse(mouse) = &event
            && mouse.kind == MouseEventKind::Down(MouseButton::Left)
        {
            let (layout, _) = super::layout::clock_create_dialog_layout(area, self);
            let hit = |area: Rect| area.contains(mouse.coordinates().into());
            for field in 0..3 {
                if hit(layout.increments[field]) || hit(layout.decrements[field]) {
                    self.select(field);
                    self.input
                        .adjust(field, if hit(layout.increments[field]) { 1 } else { -1 });
                    self.error = None;
                    return FormEvent::Changed;
                }
                if hit(layout.labels[field]) || hit(layout.values[field]) {
                    self.select(field);
                    return FormEvent::Changed;
                }
            }
        }
        self.handle_form(event, area)
    }

    fn handle_form(&mut self, event: InputEvent, area: Rect) -> FormEvent {
        let mut form = self.dialog();
        let previous = form.selected;
        let result = match event {
            InputEvent::Mouse(mouse) => form.handle_confirmed_pointer(mouse, area),
            event => form.handle_event(event, area),
        };
        if form.selected != previous {
            self.select(form.selected);
        }
        self.interaction = form.interaction_state();
        for (value, field) in self.input.values.iter_mut().zip(form.fields) {
            *value = field.value.parse().unwrap();
        }
        result
    }

    fn select(&mut self, index: usize) {
        self.focus = match index {
            0..=2 => {
                self.active_field = index;
                ClockCreateDialogFocus::Input
            }
            3 => ClockCreateDialogFocus::CreateAlarm,
            4 => ClockCreateDialogFocus::CreateCountdown,
            _ => ClockCreateDialogFocus::Cancel,
        };
        self.input.reset_cursor();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_second_digit_keeps_the_first_and_cursor_edits_replace_one_digit() {
        let mut input = TimeInput::default();
        assert!(input.insert(0, '2'));
        assert!(!input.insert(0, '4'));
        assert!(!input.insert(0, 'x'));
        assert!(input.insert(0, '3'));
        assert_eq!(input.values[0], 23);
        input.move_cursor(-1);
        assert!(input.backspace(0));
        assert!(!input.backspace(0));
        assert_eq!(input.values[0], 3);
        assert!(input.insert(0, '1'));
        assert!(input.insert(0, '8'));
        assert_eq!(input.values[0], 18);
        assert_eq!(input.cursor(), 2);
    }

    #[test]
    fn declared_limits_apply_to_keyboard_buttons_and_pointer_hits() {
        let mut dialog = ClockCreateDialogViewModel::with_limits([11, 39, 49]);
        for area in [Rect::new(0, 1, 108, 18), Rect::new(2, 1, 180, 48)] {
            let (layout, _) = super::super::layout::clock_create_dialog_layout(area, &dialog);
            let down = layout.decrements[0];
            dialog.handle_event(
                InputEvent::mouse_down(MouseButton::Left, (down.x, down.y)),
                area,
            );
            assert_eq!(dialog.input.values[0], 11);
            dialog.handle_event(InputEvent::key(Key::Char('+')), area);
            assert_eq!(dialog.input.values[0], 0);
            dialog.handle_event(InputEvent::key(Key::Char('1')), area);
            dialog.handle_event(InputEvent::key(Key::Char('2')), area);
            assert_eq!(dialog.input.values[0], 1);
            dialog.input.adjust(0, -1);
        }
    }

    #[test]
    fn stepping_wraps_each_field_and_starts_a_fresh_number() {
        let mut input = TimeInput::default();
        for (field, limit) in [23, 59, 59].into_iter().enumerate() {
            input.adjust(field, -1);
            assert_eq!(input.values[field], limit);
            input.adjust(field, 1);
            assert_eq!(input.values[field], 0);
            input.insert(field, '1');
            input.adjust(field, 1);
            input.insert(field, '2');
            assert_eq!(input.values[field], 2);
        }
    }
}

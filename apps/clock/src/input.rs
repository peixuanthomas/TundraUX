use super::FIELD_LIMITS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeInput {
    pub values: [u8; 3],
    cursor: usize,
    pending_digit: bool,
}

impl Default for TimeInput {
    fn default() -> Self {
        Self {
            values: [0; 3],
            cursor: 2,
            pending_digit: false,
        }
    }
}

impl TimeInput {
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn reset_cursor(&mut self) {
        self.cursor = 2;
        self.pending_digit = false;
    }

    pub fn move_cursor(&mut self, direction: i8) {
        self.cursor = self.cursor.saturating_add_signed(direction.into()).min(2);
        self.pending_digit = false;
    }

    pub fn adjust(&mut self, field: usize, delta: i8) {
        let limit = i16::from(FIELD_LIMITS[field]) + 1;
        self.values[field] =
            (i16::from(self.values[field]) + i16::from(delta)).rem_euclid(limit) as u8;
        self.reset_cursor();
    }

    pub fn insert(&mut self, field: usize, character: char) -> bool {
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
        if value > FIELD_LIMITS[field] {
            return false;
        }
        self.values[field] = value;
        self.pending_digit = self.cursor == 2 && !self.pending_digit;
        self.cursor = (self.cursor + 1).min(2);
        true
    }

    pub fn backspace(&mut self, field: usize) -> bool {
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

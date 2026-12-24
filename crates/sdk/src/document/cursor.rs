//! Shared settings for cursor acceleration in document templates.
use crate::{Text, help::Key, settings::Field};

const TIME: (u32, u32, u32) = (250, 10_000, 250);
const HORIZONTAL: (u32, u32, u32) = (2, 16, 1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    pub enabled: bool,
    pub delay_ms: u32,
    pub ramp_ms: u32,
    pub horizontal: u8,
    pub vertical: u8,
}

impl Preferences {
    pub fn normalized(mut self) -> Self {
        self.delay_ms = self.delay_ms.clamp(TIME.0, TIME.1);
        self.ramp_ms = self.ramp_ms.clamp(TIME.0, TIME.1);
        self.horizontal = self
            .horizontal
            .clamp(HORIZONTAL.0 as u8, HORIZONTAL.1 as u8);
        self.vertical = self.vertical.clamp(1, self.vertical_max());
        self
    }

    fn vertical_max(self) -> u8 {
        self.horizontal.saturating_sub(1).clamp(1, 8)
    }

    pub fn limits(self) -> [(u32, u32, u32); 4] {
        [TIME, TIME, HORIZONTAL, (1, self.vertical_max().into(), 1)]
    }

    pub fn number(self, field: Field) -> Option<(u32, u32, u32, u32)> {
        let (value, index) = match field {
            Field::CursorDelay => (self.delay_ms, 0),
            Field::CursorRamp => (self.ramp_ms, 1),
            Field::CursorHorizontalStep => (self.horizontal.into(), 2),
            Field::CursorVerticalStep => (self.vertical.into(), 3),
            _ => return None,
        };
        let (min, max, step) = self.limits()[index];
        Some((value, min, max, step))
    }

    pub fn with_number(mut self, field: Field, value: u32) -> Self {
        match field {
            Field::CursorDelay => self.delay_ms = value,
            Field::CursorRamp => self.ramp_ms = value,
            Field::CursorHorizontalStep => self.horizontal = value as u8,
            Field::CursorVerticalStep => self.vertical = value as u8,
            _ => unreachable!("cursor numbers use the fields exposed by Preferences::number"),
        }
        self.normalized()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub title: Text,
    pub message: Text,
    pub editable: bool,
    pub fields: Vec<FormField>,
    pub actions: Vec<FormAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormField {
    pub id: &'static str,
    pub label: Text,
    pub shortcut: Option<Key>,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Enabled(bool),
    Number {
        preference: Field,
        value: u32,
        limits: (u32, u32, u32),
        display: Text,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    RestoreDefaults,
    Save,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormAction {
    pub id: &'static str,
    pub label: Text,
    pub shortcut: Key,
    pub action: Action,
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREFS: Preferences = Preferences {
        enabled: true,
        delay_ms: 500,
        ramp_ms: 1000,
        horizontal: 9,
        vertical: 4,
    };

    #[test]
    fn the_two_forms_share_ranges_and_vertical_steps_stay_below_horizontal_steps() {
        let prefs = Preferences {
            delay_ms: 0,
            ramp_ms: u32::MAX,
            horizontal: 1,
            vertical: 10,
            ..PREFS
        }
        .normalized();
        assert_eq!((prefs.delay_ms, prefs.ramp_ms), (250, 10_000));
        assert_eq!((prefs.horizontal, prefs.vertical), (2, 1));
        assert_eq!(prefs.number(Field::CursorVerticalStep), Some((1, 1, 1, 1)));
        assert_eq!(prefs.limits()[3], (1, 1, 1));
        let narrowed = PREFS.with_number(Field::CursorHorizontalStep, 3);
        assert_eq!((narrowed.horizontal, narrowed.vertical), (3, 2));
        assert_eq!(prefs.number(Field::AnimationSpeed), None);
    }
}

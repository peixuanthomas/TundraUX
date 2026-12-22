use std::time::{Duration, Instant};
use tundra_sdk::settings::Field;

const TIME: (u32, u32, u32) = (250, 10_000, 250);
const HORIZONTAL: (u32, u32, u32) = (2, 16, 1);
// Legacy terminals send repeated presses without releases.
const REPEAT_GAP: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hold {
    pub direction: Direction,
    started_at: Instant,
    last_event_at: Instant,
    reports_repeat: bool,
}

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

    pub fn steps(
        self,
        hold: &mut Option<Hold>,
        direction: Direction,
        repeat: bool,
        now: Instant,
    ) -> u8 {
        if !self.enabled {
            *hold = None;
            return 1;
        }
        let restart = hold.is_none_or(|state| {
            state.direction != direction
                || (!repeat
                    && (state.reports_repeat
                        || now.saturating_duration_since(state.last_event_at) > REPEAT_GAP))
        });
        if restart {
            *hold = Some(Hold {
                direction,
                started_at: now,
                last_event_at: now,
                reports_repeat: repeat,
            });
            return 1;
        }
        let state = hold.as_mut().unwrap();
        state.last_event_at = now;
        state.reports_repeat |= repeat;
        let held = now.saturating_duration_since(state.started_at).as_millis();
        let maximum = match direction {
            Direction::Left | Direction::Right => self.horizontal,
            Direction::Up | Direction::Down => self.vertical,
        };
        let ramp = u128::from(self.ramp_ms.max(1));
        let elapsed = held.saturating_sub(self.delay_ms.into()).min(ramp);
        let extra =
            (u128::from(maximum.saturating_sub(1)) * elapsed * elapsed).div_ceil(ramp * ramp);
        1 + extra as u8
    }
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

    #[test]
    fn acceleration_resets_on_direction_changes_and_fresh_presses() {
        let mut held = None;
        let now = Instant::now();
        let mut steps = |direction, repeat, time| {
            PREFS.steps(
                &mut held,
                direction,
                repeat,
                now + Duration::from_millis(time),
            )
        };
        assert_eq!(steps(Direction::Left, false, 0), 1);
        assert_eq!(steps(Direction::Left, true, 500), 1);
        assert_eq!(steps(Direction::Left, true, 1000), 3);
        assert_eq!(steps(Direction::Left, true, 1600), 9);
        assert_eq!(steps(Direction::Left, false, 1610), 1);
        assert_eq!(steps(Direction::Down, true, 1620), 1);
        assert_eq!(steps(Direction::Down, true, 3200), 4);
    }
}

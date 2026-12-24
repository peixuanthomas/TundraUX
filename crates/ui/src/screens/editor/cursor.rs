use crate::{Key as InputKey, KeyEvent as KeyInput};
use std::time::{Duration, Instant};
use tundra_sdk::document::cursor::Preferences;

// Legacy terminals send repeated presses without releases.
const REPEAT_GAP: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorCursorDirection {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorCursorAccelerationState {
    pub direction: EditorCursorDirection,
    started_at: Instant,
    last_event_at: Instant,
    reports_repeat: bool,
}

pub fn editor_cursor_direction(key: &KeyInput) -> Option<EditorCursorDirection> {
    if key.has_non_shift_modifier() {
        return None;
    }
    match key.key {
        InputKey::Left => Some(EditorCursorDirection::Left),
        InputKey::Right => Some(EditorCursorDirection::Right),
        InputKey::Up => Some(EditorCursorDirection::Up),
        InputKey::Down => Some(EditorCursorDirection::Down),
        _ => None,
    }
}

pub fn editor_cursor_steps(
    prefs: Preferences,
    hold: &mut Option<EditorCursorAccelerationState>,
    direction: EditorCursorDirection,
    repeat: bool,
    now: Instant,
) -> u8 {
    if !prefs.enabled {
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
        *hold = Some(EditorCursorAccelerationState {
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
        EditorCursorDirection::Left | EditorCursorDirection::Right => prefs.horizontal,
        EditorCursorDirection::Up | EditorCursorDirection::Down => prefs.vertical,
    };
    let ramp = u128::from(prefs.ramp_ms.max(1));
    let elapsed = held.saturating_sub(prefs.delay_ms.into()).min(ramp);
    let extra = (u128::from(maximum.saturating_sub(1)) * elapsed * elapsed).div_ceil(ramp * ramp);
    1 + extra as u8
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
    fn acceleration_resets_on_direction_changes_and_fresh_presses() {
        let mut held = None;
        let now = Instant::now();
        let mut steps = |direction, repeat, time| {
            editor_cursor_steps(
                PREFS,
                &mut held,
                direction,
                repeat,
                now + Duration::from_millis(time),
            )
        };
        assert_eq!(steps(EditorCursorDirection::Left, false, 0), 1);
        assert_eq!(steps(EditorCursorDirection::Left, true, 500), 1);
        assert_eq!(steps(EditorCursorDirection::Left, true, 1000), 3);
        assert_eq!(steps(EditorCursorDirection::Left, true, 1600), 9);
        assert_eq!(steps(EditorCursorDirection::Left, false, 1610), 1);
        assert_eq!(steps(EditorCursorDirection::Down, true, 1620), 1);
        assert_eq!(steps(EditorCursorDirection::Down, true, 3200), 4);
    }
}

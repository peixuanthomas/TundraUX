use ratatui::layout::Rect;
use std::time::Duration;

use crate::{ANIMATION_FRAME_INTERVAL, MotionFrame, MotionTimings};

/// Stage durations before applying the user's overall speed percentage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MotionPhases {
    pub acceleration: Duration,
    pub cruise: Duration,
    pub deceleration: Duration,
}

impl MotionPhases {
    pub fn from_millis(phases: [u16; 3]) -> Self {
        Self {
            acceleration: Duration::from_millis(u64::from(phases[0])),
            cruise: Duration::from_millis(u64::from(phases[1])),
            deceleration: Duration::from_millis(u64::from(phases[2])),
        }
    }

    pub fn for_duration(duration: Duration) -> Self {
        Self {
            acceleration: duration / 4,
            cruise: duration / 2,
            deceleration: duration / 4,
        }
    }

    pub fn duration(self) -> Duration {
        self.acceleration + self.cruise + self.deceleration
    }

    pub fn progress(self, value: u16) -> u16 {
        if value == 0 {
            return 0;
        }
        if value >= 1_000 || self.duration().is_zero() {
            return 1_000;
        }
        let acceleration = self.acceleration.as_secs_f64();
        let cruise = self.cruise.as_secs_f64();
        let deceleration = self.deceleration.as_secs_f64();
        let total = acceleration + cruise + deceleration;
        let elapsed = total * f64::from(value) / 1_000.0;
        let speed = 1.0 / (cruise + (acceleration + deceleration) / 2.0);
        let position = if elapsed < acceleration {
            speed * elapsed * elapsed / (2.0 * acceleration)
        } else if elapsed < acceleration + cruise {
            speed * (acceleration / 2.0 + elapsed - acceleration)
        } else {
            let remaining = total - elapsed;
            1.0 - speed * remaining * remaining / (2.0 * deceleration)
        };
        (position * 1_000.0).round() as u16
    }
}

/// Position in thousandths: accelerate for 25% of the time, cruise for 50%,
/// then decelerate for 25%, with continuous speed and no overshoot.
pub fn ease_in_out_cruise(value: u16) -> u16 {
    MotionPhases::from_millis([250, 500, 250]).progress(value)
}

/// A reversible panel opening, in thousandths, using the shared motion clock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PanelMotion {
    value: u16,
    start: u16,
    target: u16,
    started_at: Duration,
    duration: Duration,
    phases: MotionPhases,
}

impl PanelMotion {
    pub fn new(value: u16) -> Self {
        let value = value.min(1_000);
        Self {
            value,
            start: value,
            target: value,
            ..Self::default()
        }
    }

    pub fn value(self) -> u16 {
        self.value
    }

    pub fn next_redraw_in(self, frame: MotionFrame) -> Option<Duration> {
        if frame.reduced_motion {
            return None;
        }
        let remaining = self
            .duration
            .saturating_sub(frame.now.saturating_sub(self.started_at));
        (!remaining.is_zero()).then_some(remaining.min(ANIMATION_FRAME_INTERVAL))
    }

    pub fn update(&mut self, target: u16, frame: MotionFrame, duration: Duration) -> bool {
        self.update_with_phases(target, frame, MotionPhases::for_duration(duration))
    }

    pub fn update_with_phases(
        &mut self,
        target: u16,
        frame: MotionFrame,
        phases: MotionPhases,
    ) -> bool {
        let target = target.min(1_000);
        if target != self.target {
            self.start = self.value;
            self.target = target;
            self.started_at = frame.now;
            self.duration = MotionTimings::resolve(frame, phases.duration());
            self.phases = phases;
        }
        let elapsed = frame.now.saturating_sub(self.started_at);
        if frame.reduced_motion || elapsed >= self.duration {
            *self = Self::new(target);
            return false;
        }
        let normalized = (elapsed.as_millis() * 1_000 / self.duration.as_millis().max(1)) as u16;
        let phase = i32::from(self.phases.progress(normalized));
        let start = i32::from(self.start);
        self.value = (start + (i32::from(target) - start) * phase / 1_000) as u16;
        true
    }
}

/// Grow the trailing pane while folding the adjacent pane along their shared edge.
pub fn expand_trailing_pane(list: Rect, details: Rect, amount: u16) -> (Rect, Rect) {
    let amount = u32::from(amount.min(1_000));
    let mut list = list;
    let mut details = details;
    if list.x < details.x {
        let distance = details.x.saturating_sub(list.x);
        let shift = (u32::from(distance) * amount / 1_000) as u16;
        list.width = list.width.saturating_sub(shift);
        details.x -= shift;
        details.width += shift;
    } else {
        let distance = details.y.saturating_sub(list.y);
        let shift = (u32::from(distance) * amount / 1_000) as u16;
        list.height = list.height.saturating_sub(shift);
        details.y -= shift;
        details.height += shift;
    }
    (
        if list.is_empty() {
            Rect::default()
        } else {
            list
        },
        details,
    )
}

use std::collections::{HashMap, HashSet};

use std::time::Duration;
use ui::MotionFrame;
use ui::animate::{Time, Tween};

/// Frame-persistent visual state, kept out of AppState and persisted preferences.
#[derive(Default)]
pub(super) struct SpringProgress {
    values: HashMap<String, ProgressValue>,
}

#[derive(Default)]
struct ProgressValue {
    tween: Tween<f64>,
    target: f64,
    ends_at: Duration,
}

#[cfg(test)]
#[path = "../../tests/unit/session/spring_progress.rs"]
mod tests;

impl SpringProgress {
    pub(super) fn update(
        &mut self,
        content: &mut dyn ui::ScreenContent,
        frame: MotionFrame,
    ) -> bool {
        let mut seen = HashSet::new();
        content.progress(&mut |key, percent| self.present(key, percent, frame, &mut seen));
        // Leaving a screen or losing a sample cancels its animations and timer demand.
        self.values.retain(|key, _| seen.contains(key));
        self.values.values().any(|value| value.tween.is_running())
    }

    pub(super) fn next_redraw_in(&self, frame: MotionFrame) -> Option<Duration> {
        self.values
            .values()
            .filter(|value| value.tween.is_running())
            .map(|value| {
                value
                    .ends_at
                    .saturating_sub(frame.now)
                    .min(ui::ANIMATION_FRAME_INTERVAL)
            })
            .min()
    }

    fn present(
        &mut self,
        key: String,
        percent: Option<u16>,
        frame: MotionFrame,
        seen: &mut HashSet<String>,
    ) -> Option<u16> {
        let target = f64::from(percent?.min(100)) / 100.0;
        let first_visit = seen.insert(key.clone());
        let value = self.values.entry(key).or_default();
        if first_visit {
            let duration = ui::MotionTimings::resolve(frame, Duration::from_millis(200));
            value.tween.spec.duration = duration;
            if value.target != target {
                value.ends_at = frame.now.saturating_add(duration);
                value.target = target;
            }
            value.tween.to(target);
            value.tween.advance(Time::new(frame.now, frame.delta));
            if frame.reduced_motion || target == 1.0 {
                value.tween.finish();
            }
        }
        Some(((*value.tween).clamp(0.0, 1.0) * 10_000.0).round() as u16)
    }
}

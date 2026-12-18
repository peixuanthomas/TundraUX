use std::time::Duration;

use ratatui::{style::Color, text::Line};

const COUNT: u8 = b'~' - b' ' + 1;

/// Rolls printable ASCII characters independently until they match the target.
/// Keep the same instance for the entire animation. Non-ASCII lines are static.
pub struct RollText<'a> {
    /// Foreground for both the animation and the completed line.
    pub color: Color,
    text: &'a str,
    steps: Vec<u8>,
    duration: Duration,
}

impl<'a> RollText<'a> {
    pub const FRAME_INTERVAL: Duration = Duration::from_millis(20);

    pub fn new(text: &'a str) -> Self {
        // A random distance gives each position a random start, including a full
        // turn when the first character happens to match its target.
        let steps = if text.bytes().all(|byte| (b' '..=b'~').contains(&byte)) {
            text.bytes().map(|_| fastrand::u8(1..=COUNT)).collect()
        } else {
            Vec::new()
        };
        let duration = Self::FRAME_INTERVAL * u32::from(steps.iter().copied().max().unwrap_or(0));
        Self {
            color: crate::ThemeTokens::default().accent,
            text,
            steps,
            duration,
        }
    }

    pub fn duration(&self) -> Duration {
        self.duration
    }

    pub fn frame(&self, elapsed: Duration) -> Line<'a> {
        if elapsed >= self.duration {
            return Line::styled(self.text, self.color);
        }
        let tick = (elapsed.as_millis() / Self::FRAME_INTERVAL.as_millis()) as u8;
        let text = self
            .text
            .bytes()
            .zip(&self.steps)
            .map(|(target, steps)| {
                let remaining = steps.saturating_sub(tick);
                char::from(b' ' + (target - b' ' + COUNT - remaining) % COUNT)
            })
            .collect::<String>();
        Line::styled(text, self.color)
    }
}

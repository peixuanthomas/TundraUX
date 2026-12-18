use std::time::Duration;
use ui::components::RollText;

#[test]
fn rolling_and_final_frames_use_the_same_foreground() {
    for text in ["Tundra", "中文"] {
        let mut roll = RollText::new(text);
        assert_eq!(
            roll.frame(Duration::ZERO).style.fg,
            Some(ui::ThemeTokens::default().accent)
        );
        roll.color = ratatui::style::Color::Cyan;
        for elapsed in [Duration::ZERO, roll.duration()] {
            assert_eq!(roll.frame(elapsed).style.fg, Some(roll.color));
        }
    }
}

#[test]
fn printable_positions_advance_every_twenty_ms_and_stop_on_their_target() {
    let target = "Welcome, TundraUX! ~";
    let roll = RollText::new(target);
    let mut previous = roll.frame(Duration::ZERO).to_string();
    assert_eq!(roll.frame(Duration::from_millis(19)).to_string(), previous);
    for step in 1..=95 {
        let elapsed = Duration::from_millis(step * 20);
        let current = roll.frame(elapsed).to_string();
        assert_eq!(current.len(), target.len());
        for ((before, after), goal) in previous.bytes().zip(current.bytes()).zip(target.bytes()) {
            let expected = match before {
                _ if step > 1 && before == goal => goal,
                b'~' => b' ',
                _ => before + 1,
            };
            assert_eq!(after, expected);
        }
        assert_eq!(current == target, elapsed >= roll.duration());
        previous = current;
    }
    assert_eq!(previous, target);
    assert_eq!(roll.frame(Duration::MAX).to_string(), target);
}

#[test]
fn non_ascii_and_empty_lines_finish_immediately() {
    for text in ["", "Welcome, 冰原!", "e\u{301}", "UX🌈"] {
        let roll = RollText::new(text);
        assert_eq!(roll.duration(), Duration::ZERO);
        assert_eq!(roll.frame(Duration::ZERO).to_string(), text);
    }
}

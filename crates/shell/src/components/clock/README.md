# Shell Clock

Clock uses the [Tundra SDK](../../../../sdk/README.md) to validate alarms and countdowns, select entries by ID and request changes. Clock supplies localized scheduler errors even when its window is closed. A completed write can only finish its matching request. An incoming snapshot keeps the current selection when another window changes a different entry.

Clock supplies the field limits used for validation to the [time form](../../../../ui/src/screens/clock/input.rs). UI handles cursor movement, digit replacement, wrapping adjustments, focus and pointer input.

The shared scheduler owns deadlines and storage. It can send due entries to Clock after the window closes. Clock groups ordinary reminders and offers snooze only for strong daily alarms. Clock checks the latest entry again before requesting a five-minute snooze. A failed write restores the reminder. [Reminder messages](reminders.rs) keep a single summary during storage retries. Different reminders share a combined notice until the scheduler reports a successful save through the SDK. The scheduler receives a time of day or a duration and never parses form input.

Run `cargo test --locked -p shell --lib components::clock::` to exercise writes, cross-window selection, reminder actions and both languages without a renderer.

[Keyboard help](help.rs) covers managing alerts and entering times. The form, shortcuts and help share the SDK keys for creating an alarm or a countdown. A repeated press cannot submit a second time.

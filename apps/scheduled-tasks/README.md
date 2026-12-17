# app-scheduled-tasks

The app chooses between the step-by-step form and the advanced task editor. The current schedule determines whether Pause or Resume is available. When an edit starts, the app fills in daily, weekly and one-time fields from the existing cron or systemd rule. Expressions that cannot be represented in those fields stay unchanged in the advanced editor. The host supplies the current date and native task data, then requests a preview before applying the draft.

Run `cargo test --locked -p app-scheduled-tasks` to test the SDK application and both languages without a terminal or access to the managed system.

[Keyboard help](src/help.rs) covers batch controls and the limits of scheduled task history.
